use crate::resources::*;
use crate::world;
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::input::gamepad::{Gamepad, GamepadAxis};
use bevy::prelude::*;

/// The player character (Steve) running around the map.
#[derive(Component)]
pub struct Player {
    pub vy: f32,
    pub grounded: bool,
}

/// Click-to-move destination on the ground (world XZ). Set by clicking an
/// empty map spot (towers.rs `build_click`); any manual input cancels it.
#[derive(Resource, Default)]
pub struct MoveTarget(pub Option<Vec2>);

/// Where the player starts.
pub const SPAWN_TILE: (i32, i32) = (4, 12);
/// How close the player must be to a tile to build on it.
pub const REACH: f32 = 5.5;
const MOVE_SPEED: f32 = 5.5;
/// Every key that walks Steve (Q/E alias A/D).
const MOVE_KEYS: [KeyCode; 6] = [
    KeyCode::KeyW,
    KeyCode::KeyA,
    KeyCode::KeyS,
    KeyCode::KeyD,
    KeyCode::KeyQ,
    KeyCode::KeyE,
];
const JUMP_V: f32 = 5.5;

struct Palette {
    cube: Handle<Mesh>,
    skin: Handle<StandardMaterial>,
    hair: Handle<StandardMaterial>,
    shirt: Handle<StandardMaterial>,
    pants: Handle<StandardMaterial>,
    shoe: Handle<StandardMaterial>,
    eye_white: Handle<StandardMaterial>,
    eye_blue: Handle<StandardMaterial>,
    nose: Handle<StandardMaterial>,
}

fn cube_at(p: &mut ChildSpawnerCommands, pal: &Palette, m: &Handle<StandardMaterial>, pos: Vec3, scale: Vec3) {
    p.spawn((
        Mesh3d(pal.cube.clone()),
        MeshMaterial3d(m.clone()),
        Transform::from_translation(pos).with_scale(scale),
    ));
}

/// Leg or arm: pivot at shoulder/hip, mesh hangs below, animated swing.
fn limb_at(
    p: &mut ChildSpawnerCommands,
    pal: &Palette,
    m: &Handle<StandardMaterial>,
    pivot: Vec3,
    length: f32,
    thickness: f32,
    limb: Limb,
    tip: Option<(&Handle<StandardMaterial>, Vec3, Vec3)>,
) {
    p.spawn((
        Transform::from_translation(pivot),
        Visibility::default(),
        limb,
    ))
    .with_children(|l| {
        l.spawn((
            Mesh3d(pal.cube.clone()),
            MeshMaterial3d(m.clone()),
            Transform::from_xyz(0.0, -length / 2.0, 0.0)
                .with_scale(Vec3::new(thickness, length, thickness)),
        ));
        if let Some((tm, tpos, tscale)) = tip {
            l.spawn((
                Mesh3d(pal.cube.clone()),
                MeshMaterial3d(tm.clone()),
                Transform::from_translation(tpos).with_scale(tscale),
            ));
        }
    });
}

fn spawn_player(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut mat = |r: f32, g: f32, b: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
            ..default()
        })
    };
    let pal = Palette {
        cube: meshes.add(Mesh::from(Cuboid::new(1.0, 1.0, 1.0))),
        skin: mat(0.87, 0.68, 0.53),
        hair: mat(0.28, 0.17, 0.10),
        shirt: mat(0.13, 0.55, 0.58),
        pants: mat(0.20, 0.27, 0.55),
        shoe: mat(0.35, 0.25, 0.18),
        eye_white: mat(0.95, 0.95, 0.95),
        eye_blue: mat(0.25, 0.45, 0.65),
        nose: mat(0.78, 0.58, 0.45),
    };

    let p = world::tile_to_world(SPAWN_TILE.0, SPAWN_TILE.1);
    // Minecraft pixel proportions (same 0.044 px unit as the mobs): 12 px
    // legs, 8×12×4 px torso, 4 px limbs, 8 px head — 32 px ≈ 1.4 units
    let px = crate::mobs::PX;
    let leg_h = 12.0 * px;
    let body_h = 12.0 * px;
    let limb = 4.0 * px;
    let head_s = 8.0 * px;
    let head_y = leg_h + body_h + head_s / 2.0;

    commands
        .spawn((
            Transform::from_xyz(p.x, 0.0, p.y),
            Visibility::default(),
            Player {
                vy: 0.0,
                grounded: true,
            },
            WalkSeed(0.0),
        ))
        .with_children(|mut body| {
            // ---- legs (blue pants, brown shoes) ----
            for (i, side) in [-1.0, 1.0].into_iter().enumerate() {
                limb_at(
                    &mut body,
                    &pal,
                    &pal.pants,
                    Vec3::new(side * 2.0 * px, leg_h, 0.0),
                    leg_h,
                    limb,
                    Limb {
                        phase: i as f32 * std::f32::consts::PI,
                        amp: 0.6,
                        base_x: 0.0,
                        base_z: 0.0,
                    },
                    // shoe: a clear 1 cm shell around the pants (a 2% margin
                    // z-fought with the leg and flickered)
                    Some((&pal.shoe, Vec3::new(0.0, -leg_h + 1.5 * px - 0.004, 0.3 * px + 0.005), Vec3::new(limb + 0.02, 3.0 * px, limb + 0.03))),
                );
            }
            // ---- torso: cyan shirt ----
            cube_at(&mut body, &pal, &pal.shirt, Vec3::new(0.0, leg_h + body_h / 2.0, 0.0), Vec3::new(8.0 * px, body_h, 4.0 * px));
            // ---- arms (skin, swinging), right outside the torso ----
            for (i, side) in [-1.0, 1.0].into_iter().enumerate() {
                limb_at(
                    &mut body,
                    &pal,
                    &pal.skin,
                    Vec3::new(side * 6.0 * px, leg_h + body_h - px, 0.0),
                    body_h,
                    limb,
                    Limb {
                        phase: i as f32 * std::f32::consts::PI,
                        amp: 0.5,
                        base_x: 0.0,
                        base_z: 0.0,
                    },
                    // cyan short sleeve over the shoulder: a clear 1 cm shell
                    // around the arm, top raised above the arm's top face (it
                    // used to share that face and sit 3 mm off the sides →
                    // skin and shirt z-fought, flickering at the shoulders)
                    Some((&pal.shirt, Vec3::new(0.0, -2.0 * px, 0.0), Vec3::new(limb + 0.02, 4.0 * px + 0.01, limb + 0.02))),
                );
            }
            // ---- head: skin cube with hair cap + back hair, eyes, mouth ----
            cube_at(&mut body, &pal, &pal.skin, Vec3::new(0.0, head_y, 0.0), Vec3::splat(head_s));
            cube_at(&mut body, &pal, &pal.hair, Vec3::new(0.0, head_y + head_s / 2.0 - px, 0.0), Vec3::new(head_s * 1.04, 2.0 * px + 0.01, head_s * 1.04));
            cube_at(&mut body, &pal, &pal.hair, Vec3::new(0.0, head_y + px, -head_s / 2.0 + px), Vec3::new(head_s * 1.04, 6.0 * px, 2.0 * px + 0.01));
            for side in [-1.0, 1.0] {
                cube_at(&mut body, &pal, &pal.eye_white, Vec3::new(side * 2.0 * px, head_y, head_s / 2.0 + 0.004), Vec3::new(2.0 * px, px, 0.008));
                cube_at(&mut body, &pal, &pal.eye_blue, Vec3::new(side * 1.5 * px, head_y, head_s / 2.0 + 0.008), Vec3::new(px, px, 0.008));
            }
            cube_at(&mut body, &pal, &pal.nose, Vec3::new(0.0, head_y - 2.0 * px, head_s / 2.0 + 0.004), Vec3::new(4.0 * px, px, 0.008));
        });
}

/// WASD movement relative to the camera, jumping, and world-bounds clamping.
/// Also walks Steve to `MoveTarget` when the player clicked the ground.
fn player_movement(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    rig: Res<CameraRig>,
    mut move_target: ResMut<MoveTarget>,
    player: Single<(&mut Transform, &mut Player), With<Player>>,
) {
    let (mut tf, mut pl) = player.into_inner();

    // horizontal input in camera space: WASD or left stick
    let mut input = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) {
        input += Vec2::Y;
    }
    if keys.pressed(KeyCode::KeyS) {
        input -= Vec2::Y;
    }
    // Q/E are aliases for A/D (strafe left/right)
    if keys.any_pressed([KeyCode::KeyA, KeyCode::KeyQ]) {
        input -= Vec2::X;
    }
    if keys.any_pressed([KeyCode::KeyD, KeyCode::KeyE]) {
        input += Vec2::X;
    }
    // gamepad left stick (deadzone applied so resting sticks don't drift)
    for pad in gamepads.iter() {
        if let Some(x) = pad.get(GamepadAxis::LeftStickX) {
            input.x += deadzone(x);
        }
        if let Some(y) = pad.get(GamepadAxis::LeftStickY) {
            input.y += deadzone(y);
        }
    }

    if input != Vec2::ZERO {
        // any manual input overrides and cancels click-to-move
        move_target.0 = None;
        // keyboard input is digital (normalize to full speed); analog stick
        // input keeps its magnitude so slight tilts = walking slowly
        let mag = input.length().min(1.0);
        input = input / input.length() * mag;
        // camera-relative: forward = where the camera looks (flattened)
        let fwd = Vec2::new(-rig.yaw.sin(), -rig.yaw.cos());
        let right = Vec2::new(rig.yaw.cos(), -rig.yaw.sin());
        let dir = (fwd * input.y + right * input.x).normalize();
        tf.translation.x += dir.x * MOVE_SPEED * mag * time.delta_secs();
        tf.translation.z += dir.y * MOVE_SPEED * mag * time.delta_secs();
        // face movement direction — eased, not snapped (snappy look, no twitch)
        let angle = dir.y.atan2(dir.x);
        let want = Quat::from_rotation_y(-angle + std::f32::consts::FRAC_PI_2);
        tf.rotation = tf.rotation.slerp(want, (14.0 * time.delta_secs()).min(1.0));
    } else if let Some(dst) = move_target.0 {
        // click-to-move: walk straight to the clicked point, stop on arrival
        let to = dst - Vec2::new(tf.translation.x, tf.translation.z);
        if to.length() <= 0.3 {
            move_target.0 = None;
        } else {
            let dir = to / to.length();
            tf.translation.x += dir.x * MOVE_SPEED * time.delta_secs();
            tf.translation.z += dir.y * MOVE_SPEED * time.delta_secs();
            let angle = dir.y.atan2(dir.x);
            let want = Quat::from_rotation_y(-angle + std::f32::consts::FRAC_PI_2);
            tf.rotation = tf.rotation.slerp(want, (14.0 * time.delta_secs()).min(1.0));
        }
    }

    // jump
    if keys.just_pressed(KeyCode::Space) && pl.grounded {
        pl.vy = JUMP_V;
        pl.grounded = false;
    }
    pl.vy -= 16.0 * time.delta_secs();
    tf.translation.y += pl.vy * time.delta_secs();
    if tf.translation.y <= 0.0 {
        tf.translation.y = 0.0;
        pl.vy = 0.0;
        pl.grounded = true;
    }

    // stay on the map
    let half = world::GRID as f32 / 2.0;
    tf.translation.x = tf.translation.x.clamp(-half, half);
    tf.translation.z = tf.translation.z.clamp(-half, half);
}

/// Footsteps for Steve: variant + pitch randomized, timed to the walk cycle.
/// Snow or grass depending on where he stands (the map is snowy terrain with
/// grass patches; we pick by tile for variety).
fn player_footsteps(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    move_target: Res<MoveTarget>,
    player: Single<(&Transform, &Player), With<Player>>,
    lib: Res<crate::audio::SoundLibrary>,
    mut step_timer: ResMut<FootstepTimer>,
) {
    let mut moving = keys.any_pressed(MOVE_KEYS) || move_target.0.is_some();
    for pad in gamepads.iter() {
        if let Some(x) = pad.get(GamepadAxis::LeftStickX) {
            if x.abs() > 0.25 {
                moving = true;
            }
        }
        if let Some(y) = pad.get(GamepadAxis::LeftStickY) {
            if y.abs() > 0.25 {
                moving = true;
            }
        }
    }
    let grounded = player.1.grounded;
    if !moving || !grounded {
        step_timer.0.reset();
        return;
    }
    step_timer.0.tick(time.delta());
    if step_timer.0.just_finished() {
        let (tf, _pl) = *player;
        // snow is the map's base terrain; alternate grass for variety
        let snowy = (tf.translation.x + tf.translation.z).rem_euclid(7.0) < 5.0;
        let steps = if snowy {
            &lib.footstep_snow
        } else {
            &lib.footstep_grass
        };
        crate::audio::play_variants(&mut commands, steps, Some(tf.translation), 0.55, 1.0);
    }
}

#[derive(Resource)]
struct FootstepTimer(Timer);

impl Default for FootstepTimer {
    fn default() -> Self {
        Self(Timer::from_seconds(0.34, TimerMode::Repeating))
    }
}

/// Swing the player's limbs while walking; gentle idle sway otherwise.
fn player_limb_animation(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    move_target: Res<MoveTarget>,
    player: Query<(&Children, &Player), With<Player>>,
    mut limbs: Query<(&Limb, &mut Transform)>,
) {
    let mut moving = keys.any_pressed(MOVE_KEYS) || move_target.0.is_some();
    for pad in gamepads.iter() {
        if let Some(x) = pad.get(GamepadAxis::LeftStickX) {
            if x.abs() > 0.25 {
                moving = true;
            }
        }
        if let Some(y) = pad.get(GamepadAxis::LeftStickY) {
            if y.abs() > 0.25 {
                moving = true;
            }
        }
    }
    for (children, _pl) in player.iter() {
        let phase = time.elapsed_secs() * (if moving { 9.0 } else { 2.0 });
        for child in children.iter() {
            if let Ok((limb, mut tf)) = limbs.get_mut(child) {
                let amp = if moving { limb.amp } else { limb.amp * 0.12 };
                let swing = (phase + limb.phase).sin() * amp;
                tf.rotation =
                    Quat::from_rotation_x(limb.base_x + swing) * Quat::from_rotation_z(limb.base_z);
            }
        }
    }
}

/// Stick deadzone so resting controllers don't drift.
pub fn deadzone(v: f32) -> f32 {
    if v.abs() < 0.18 {
        0.0
    } else {
        (v.abs() - 0.18) / (1.0 - 0.18) * v.signum()
    }
}

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FootstepTimer>()
            .init_resource::<MoveTarget>()
            .add_systems(Startup, spawn_player)
            .add_systems(
                Update,
                (player_movement, player_limb_animation, player_footsteps)
                    .run_if(in_state(crate::menu::GameState::InGame)),
            );
    }
}
