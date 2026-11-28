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

/// Where the player starts.
pub const SPAWN_TILE: (i32, i32) = (4, 12);
/// How close the player must be to a tile to build on it.
pub const REACH: f32 = 5.5;
const MOVE_SPEED: f32 = 5.5;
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
    let leg_h = 0.55;
    let body_h = 0.55;
    let head_s = 0.42;
    let head_y = leg_h + body_h + head_s / 2.0;

    commands
        .spawn((
            Transform::from_xyz(p.x, 0.0, p.y).with_scale(Vec3::splat(0.9)),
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
                    Vec3::new(side * 0.13, leg_h, 0.0),
                    leg_h,
                    0.24,
                    Limb {
                        phase: i as f32 * std::f32::consts::PI,
                        amp: 0.6,
                        base_x: 0.0,
                        base_z: 0.0,
                    },
                    Some((&pal.shoe, Vec3::new(0.0, -leg_h + 0.07, -0.03), Vec3::new(0.26, 0.14, 0.32))),
                );
            }
            // ---- torso: cyan shirt ----
            cube_at(&mut body, &pal, &pal.shirt, Vec3::new(0.0, leg_h + body_h / 2.0, 0.0), Vec3::new(0.5, body_h, 0.28));
            // ---- arms (skin, swinging) ----
            for (i, side) in [-1.0, 1.0].into_iter().enumerate() {
                limb_at(
                    &mut body,
                    &pal,
                    &pal.skin,
                    Vec3::new(side * 0.36, leg_h + body_h - 0.04, 0.0),
                    0.5,
                    0.22,
                    Limb {
                        phase: i as f32 * std::f32::consts::PI,
                        amp: 0.5,
                        base_x: 0.0,
                        base_z: 0.0,
                    },
                    None,
                );
            }
            // ---- head: skin cube with hair cap and face ----
            cube_at(&mut body, &pal, &pal.skin, Vec3::new(0.0, head_y, 0.0), Vec3::splat(head_s));
            cube_at(&mut body, &pal, &pal.hair, Vec3::new(0.0, head_y + head_s * 0.42, 0.0), Vec3::new(head_s * 1.04, head_s * 0.2, head_s * 1.04));
            for side in [-1.0, 1.0] {
                cube_at(&mut body, &pal, &pal.eye_white, Vec3::new(side * 0.09, head_y + 0.02, head_s / 2.0 + 0.02), Vec3::new(0.1, 0.09, 0.03));
                cube_at(&mut body, &pal, &pal.eye_blue, Vec3::new(side * 0.12, head_y + 0.02, head_s / 2.0 + 0.035), Vec3::new(0.05, 0.09, 0.03));
            }
            cube_at(&mut body, &pal, &pal.nose, Vec3::new(0.0, head_y - 0.05, head_s / 2.0 + 0.025), Vec3::new(0.06, 0.07, 0.04));
        });
}

/// WASD movement relative to the camera, jumping, and world-bounds clamping.
fn player_movement(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    rig: Res<CameraRig>,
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
    if keys.pressed(KeyCode::KeyA) {
        input -= Vec2::X;
    }
    if keys.pressed(KeyCode::KeyD) {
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
        // face movement direction
        let angle = dir.y.atan2(dir.x);
        tf.rotation = Quat::from_rotation_y(-angle + std::f32::consts::FRAC_PI_2);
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
    player: Single<(&Transform, &Player), With<Player>>,
    lib: Res<crate::audio::SoundLibrary>,
    mut step_timer: ResMut<FootstepTimer>,
) {
    let mut moving = keys.any_pressed([KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD]);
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
    player: Query<(&Children, &Player), With<Player>>,
    mut limbs: Query<(&Limb, &mut Transform)>,
) {
    let mut moving = keys.any_pressed([KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD]);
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
            .add_systems(Startup, spawn_player)
            .add_systems(
                Update,
                (player_movement, player_limb_animation, player_footsteps)
                    .run_if(in_state(crate::menu::GameState::InGame)),
            );
    }
}
