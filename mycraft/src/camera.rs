use crate::player::{deadzone, Player};
use crate::resources::*;
use bevy::input::gamepad::{Gamepad, GamepadAxis, GamepadButton};
use bevy::prelude::*;
use rand::RngExt;

/// Third-person camera: orbits the player. Right-drag rotates, wheel zooms.
/// Rotation speed and Y inversion come from the `Settings` resource
/// (settings screen, P key).
fn camera_follow(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<bevy::input::mouse::MouseWheel>,
    gamepads: Query<&Gamepad>,
    settings: Res<crate::resources::Settings>,
    window: Single<&Window>,
    mut rig: ResMut<CameraRig>,
    player: Single<&Transform, With<Player>>,
    mut cam: Query<&mut Transform, (With<Camera3d>, Without<Player>)>,
) {
    let player_pos = player.translation;

    // Smoothing rates. Look is nearly 1:1 (a very fast chase just to melt
    // mouse-sampling steps — anything slower reads as "laggy" when dragging);
    // zoom keeps a visible ease so wheel flicks glide instead of snapping.
    let look_k = (60.0 * time.delta_secs()).min(1.0);
    let zoom_k = (12.0 * time.delta_secs()).min(1.0);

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
            rig.target_dist = (rig.target_dist * 0.8).clamp(4.0, 30.0);
        }
        if pad.just_pressed(GamepadButton::DPadDown) {
            rig.target_dist = (rig.target_dist * 1.25).clamp(4.0, 30.0);
        }
    }

    // ---- rotate: right-mouse drag (deltas accumulate into the targets) ----
    if mouse.pressed(MouseButton::Right) {
        if let Some(cursor) = window.cursor_position() {
            LAST_POS.with(|lp| {
                if let Some(prev) = lp.get() {
                    let d = cursor - prev;
                    let s = settings.mouse_sensitivity;
                    // 0.003 rad/pixel ≈ half the old speed; the smoothing pass
                    // below makes the reduced rate feel responsive again.
                    rig.target_yaw -= d.x * 0.003 * s;
                    rig.target_pitch = (rig.target_pitch
                        + d.y * 0.0026 * s * if settings.invert_y { -1.0 } else { 1.0 })
                        .clamp(0.15, 1.35);
                }
                lp.set(Some(cursor));
            });
        }
    } else {
        LAST_POS.with(|lp| lp.set(None));
    }

    // ---- zoom: mouse wheel sets a target; `dist` eases toward it ----
    for ev in wheel.read() {
        rig.target_dist = (rig.target_dist
            * (-ev.y * 0.07 * settings.zoom_sensitivity).exp())
        .clamp(4.0, 30.0);
    }

    // ---- smoothly follow the player ----
    let target_focus = player_pos + Vec3::Y * 1.3;
    let follow = (8.0 * time.delta_secs()).min(1.0);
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

thread_local! {
    static LAST_POS: std::cell::Cell<Option<Vec2>> = const { std::cell::Cell::new(None) };
}

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CameraRig>()
            .add_systems(Update, camera_follow);
    }
}
