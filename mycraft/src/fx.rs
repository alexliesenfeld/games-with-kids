use crate::resources::*;
use bevy::prelude::*;
use rand::RngExt;

/// Spawn a burst of small cubes that fly outward and fade.
pub fn poof(
    commands: &mut Commands,
    pos: Vec3,
    color: Color,
    cube: &CubeMesh,
    materials: &mut Assets<StandardMaterial>,
    count: u32,
    speed: f32,
    size: f32,
) {
    let mut rng = rand::rng();
    for _ in 0..count {
        let dir = Vec3::new(
            rng.random_range(-1.0..1.0),
            rng.random_range(0.2..1.4),
            rng.random_range(-1.0..1.0),
        )
        .normalize_or_zero();
        let vel = dir * rng.random_range(0.4..speed);
        let mat = materials.add(StandardMaterial {
            base_color: color.with_alpha(0.9),
            ..default()
        });
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_xyz(pos.x, pos.y + 0.5, pos.z).with_scale(Vec3::splat(
                rng.random_range(size * 0.5..size),
            )),
            Particle {
                velocity: vel,
                timer: Timer::from_seconds(rng.random_range(0.35..0.7), TimerMode::Once),
                mat,
            },
        ));
    }
}

/// One bright cube that pops at a position and vanishes (muzzle flash).
pub fn flash(
    commands: &mut Commands,
    pos: Vec3,
    color: Color,
    cube: &CubeMesh,
    materials: &mut Assets<StandardMaterial>,
) {
    let mat = materials.add(StandardMaterial {
        base_color: color,
        emissive: LinearRgba::from(color) * 3.0,
        ..default()
    });
    commands.spawn((
        Mesh3d(cube.0.clone()),
        MeshMaterial3d(mat.clone()),
        Transform::from_xyz(pos.x, pos.y, pos.z).with_scale(Vec3::splat(0.22)),
        Particle {
            velocity: Vec3::ZERO,
            timer: Timer::from_seconds(0.09, TimerMode::Once),
            mat,
        },
    ));
}

fn particle_update(
    mut commands: Commands,
    time: Res<Time>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut particles: Query<(Entity, &mut Transform, &mut Particle)>,
) {
    for (entity, mut tf, mut p) in particles.iter_mut() {
        p.timer.tick(time.delta());
        if p.timer.is_finished() {
            commands.entity(entity).despawn();
            continue;
        }
        let frac = p.timer.fraction(); // 1 -> 0
        p.velocity.y -= 6.0 * time.delta_secs(); // gravity
        tf.translation += p.velocity * time.delta_secs();
        if tf.translation.y < 0.05 {
            tf.translation.y = 0.05;
            p.velocity.y = -p.velocity.y * 0.3; // little bounce
        }
        tf.scale = Vec3::splat(tf.scale.x * (1.0 - 2.5 * time.delta_secs()).max(0.05));
        if let Some(mat) = materials.get_mut(&p.mat) {
            mat.base_color = mat.base_color.with_alpha(frac);
        }
    }
}

pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, particle_update);
    }
}
