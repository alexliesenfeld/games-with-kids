use crate::player::{deadzone, Player};
use crate::resources::*;
use bevy::input::gamepad::{Gamepad, GamepadAxis, GamepadButton};
use bevy::prelude::*;
use rand::RngExt;

/// Where the mouse cursor points on the ground plane (y = 0), if anywhere.
/// Shared by building, the build ghost and right-click upgrades.
pub fn cursor_ground_point(
    window: &Window,
    camera: &Camera,
    cam_tf: &GlobalTransform,
) -> Option<Vec3> {
    let cursor = window.cursor_position()?;
    let ray = camera.viewport_to_world(cam_tf, cursor).ok()?;
    if ray.direction.y >= -0.0001 {
        return None;
    }
    let t = -ray.origin.y / ray.direction.y;
    Some(ray.origin + ray.direction * t)
}

/// True for exactly one frame when the right button was *clicked* (pressed +
/// released with < 8 px movement) — used for tower upgrades, so starting a
/// camera orbit drag never accidentally upgrades a tower anymore.
#[derive(Resource, Default)]
pub struct RightClick(pub bool);

/// Distinguish right-CLICK (upgrade) from right-DRAG (orbit): add up the raw
/// mouse movement while the button is held; only a near-still press+release
/// counts. (Raw deltas, not cursor positions: during a drag the cursor is
/// locked in place on desktop, so its position never changes.)
fn right_click_detector(
    mouse: Res<ButtonInput<MouseButton>>,
    mut motion: MessageReader<bevy::input::mouse::MouseMotion>,
    mut click: ResMut<RightClick>,
    mut held: Local<bool>,
    mut moved: Local<f32>,
) {
    click.0 = false;
    let delta: f32 = motion.read().map(|m| m.delta.length()).sum();
    if mouse.just_pressed(MouseButton::Right) {
        *held = true;
        *moved = 0.0;
    } else if *held {
        *moved += delta;
    }
    if *held && mouse.just_released(MouseButton::Right) {
        // it's a click only if the mouse barely moved
        click.0 = *moved < 8.0;
        *held = false;
    }
}

/// Third-person camera: orbits the player. Right-drag rotates, wheel zooms.
/// Rotation speed and Y inversion come from the `Settings` resource
/// (settings screen, P key).
///
/// Right-drag orbit uses raw `MouseMotion` deltas (not cursor position):
/// in the browser we grab the pointer via Pointer Lock while dragging, so
/// the cursor physically can't leave the window — and turning never dies
/// mid-drag. On desktop this behaves identically to the old position diff.
fn camera_follow(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut motion: MessageReader<bevy::input::mouse::MouseMotion>,
    mut wheel: MessageReader<bevy::input::mouse::MouseWheel>,
    gamepads: Query<&Gamepad>,
    settings: Res<crate::resources::Settings>,
    mut rig: ResMut<CameraRig>,
    player: Single<&Transform, With<Player>>,
    mut cam: Query<&mut Transform, (With<Camera3d>, Without<Player>)>,
) {
    let player_pos = player.translation;

    // Smoothing rates — tuned for snappiness (playtest: follow felt floaty,
    // zoom eased too long). Look is 1:1 with the pointer.
    let look_k = (60.0 * time.delta_secs()).min(1.0);
    let zoom_k = (18.0 * time.delta_secs()).min(1.0);

    // ---- gamepad: right stick rotates, d-pad zooms ----
    for pad in gamepads.iter() {
        if let Some(x) = pad.get(GamepadAxis::RightStickX) {
            rig.target_yaw -= deadzone(x) * 2.4 * settings.mouse_sensitivity * time.delta_secs();
        }
        if let Some(y) = pad.get(GamepadAxis::RightStickY) {
            let dy = deadzone(y) * 1.8 * settings.mouse_sensitivity
                * if settings.invert_y { -1.0 } else { 1.0 };
            rig.target_pitch = (rig.target_pitch + dy * time.delta_secs()).clamp(0.15, 1.35);
        }
        if pad.just_pressed(GamepadButton::DPadUp) {
            rig.target_dist = (rig.target_dist * 0.87).clamp(4.0, 30.0);
        }
        if pad.just_pressed(GamepadButton::DPadDown) {
            rig.target_dist = (rig.target_dist * 1.15).clamp(4.0, 30.0);
        }
    }

    // ---- keyboard: arrow keys rotate the camera (Q/E are A/D walk aliases) ----
    let kb = 2.2 * time.delta_secs();
    if keys.pressed(KeyCode::ArrowLeft) {
        rig.target_yaw += kb;
    }
    if keys.pressed(KeyCode::ArrowRight) {
        rig.target_yaw -= kb;
    }

    // ---- rotate: right-mouse drag via raw motion deltas ----
    // (in the browser, `web_input.rs` captures the pointer on right-drag so
    // the deltas keep flowing even outside the window — no pointer lock, so
    // no Chrome "pointer hidden" banner)
    if mouse.pressed(MouseButton::Right) {
        let (mut dx, mut dy) = (0.0f32, 0.0f32);
        for ev in motion.read() {
            dx += ev.delta.x;
            dy += ev.delta.y;
        }
        let s = settings.mouse_sensitivity;
        // 0.003 rad/pixel ≈ half the old speed; the smoothing pass below
        // makes the reduced rate feel responsive again.
        rig.target_yaw -= dx * 0.003 * s;
        rig.target_pitch = (rig.target_pitch
            + dy * 0.0026 * s * if settings.invert_y { -1.0 } else { 1.0 })
            .clamp(0.15, 1.35);
    }

    // ---- zoom: mouse wheel sets a target; `dist` eases toward it ----
    // (browsers report PIXEL deltas — ~±100+ per notch — while desktop reports
    // LINES; normalize so one notch feels the same everywhere)
    for ev in wheel.read() {
        let y = match ev.unit {
            bevy::input::mouse::MouseScrollUnit::Pixel => ev.y / 100.0,
            _ => ev.y,
        };
        rig.target_dist = (rig.target_dist
            * (-y * 0.028 * settings.zoom_sensitivity).exp())
        .clamp(4.0, 30.0);
    }

    // ---- smoothly follow the player ----
    let target_focus = player_pos + Vec3::Y * 1.3;
    let follow = (12.0 * time.delta_secs()).min(1.0);
    rig.focus = rig.focus.lerp(target_focus, follow);

    // ---- chase the look/zoom targets ----
    rig.yaw += (rig.target_yaw - rig.yaw) * look_k;
    rig.pitch += (rig.target_pitch - rig.pitch) * look_k;
    rig.dist += (rig.target_dist - rig.dist) * zoom_k;

    if let Ok(mut tf) = cam.single_mut() {
        let dir = Vec3::new(
            rig.yaw.sin() * rig.pitch.cos(),
            rig.pitch.sin(),
            rig.yaw.cos() * rig.pitch.cos(),
        );
        tf.translation = rig.focus + dir * rig.dist;
        tf.look_at(rig.focus, Vec3::Y);

        // ---- screen shake (explosions, base hits) ----
        if rig.shake > 0.0 {
            // decay
            rig.shake = (rig.shake - 2.2 * time.delta_secs()).max(0.0);
            // random offset & roll scaled by remaining energy
            let mut rng = rand::rng();
            let e = rig.shake * rig.shake; // ease-in: gentle start, punchy peak
            let off = Vec3::new(
                rng.random_range(-1.0..1.0),
                rng.random_range(-0.4..0.4),
                rng.random_range(-1.0..1.0),
            ) * e * 0.35;
            tf.translation += off;
            tf.rotate_z(rng.random_range(-1.0..1.0) * e * 0.035);
        }
    }
}

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CameraRig>()
            .init_resource::<RightClick>()
            .add_systems(Update, right_click_detector)
            // PostUpdate: the camera always sees this frame's player position,
            // so following never lags a frame behind the movement (and it
            // must run before transforms propagate, or the rendered view is
            // still last frame's)
            .add_systems(
                PostUpdate,
                camera_follow.before(bevy::transform::TransformSystems::Propagate),
            );
    }
}
