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

/// An expanding, fading explosion: fireball sphere + shockwave ring + ground
/// flash of light. Used for TNT cannon impacts.
pub fn explosion(
    commands: &mut Commands,
    pos: Vec3,
    cube: &CubeMesh,
    materials: &mut Assets<StandardMaterial>,
    meshes: &mut Assets<Mesh>,
) {
    let fire = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.55, 0.15),
        emissive: LinearRgba::rgb(2.2, 0.9, 0.15),
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let smoke = materials.add(StandardMaterial {
        base_color: Color::srgba(0.25, 0.22, 0.2, 0.55),
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let at = Vec3::new(pos.x, pos.y + 0.5, pos.z);
    commands.spawn((
        Mesh3d(meshes.add(bevy::math::primitives::Sphere::new(0.5))),
        MeshMaterial3d(fire.clone()),
        Transform::from_translation(at).with_scale(Vec3::splat(0.4)),
        ExplosionFx {
            timer: Timer::from_seconds(0.45, TimerMode::Once),
            mat: fire.clone(),
            is_fire: true,
            peak: 2.4,
        },
    ));
    // lingering smoke shell, slower and bigger
    commands.spawn((
        Mesh3d(meshes.add(bevy::math::primitives::Sphere::new(0.5))),
        MeshMaterial3d(smoke.clone()),
        Transform::from_translation(at + Vec3::Y * 0.3).with_scale(Vec3::splat(0.5)),
        ExplosionFx {
            timer: Timer::from_seconds(0.8, TimerMode::Once),
            mat: smoke,
            is_fire: false,
            peak: 3.2,
        },
    ));
    // dirt chunks thrown outward
    let mut rng = rand::rng();
    for _ in 0..8 {
        let mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.35, 0.28, 0.2),
            ..default()
        });
        let dir = Vec3::new(
            rng.random_range(-1.0..1.0),
            rng.random_range(0.6..1.6),
            rng.random_range(-1.0..1.0),
        )
        .normalize_or_zero();
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(at).with_scale(Vec3::splat(rng.random_range(0.1..0.22))),
            Particle {
                velocity: dir * rng.random_range(2.0..4.5),
                timer: Timer::from_seconds(rng.random_range(0.4..0.8), TimerMode::Once),
                mat,
            },
        ));
    }
}

/// Expanding/fading explosion shell (fireball or smoke).
#[derive(Component)]
pub struct ExplosionFx {
    pub timer: Timer,
    /// the material to fade out (owned by this shell)
    pub mat: Handle<StandardMaterial>,
    /// fire shells glow (emissive ramps down); smoke shells just fade
    pub is_fire: bool,
    /// final scale
    pub peak: f32,
}

fn explosion_update(
    mut commands: Commands,
    time: Res<Time>,
    mut shells: Query<(Entity, &mut ExplosionFx, &mut Transform)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (e, mut fx, mut tf) in shells.iter_mut() {
        fx.timer.tick(time.delta());
        let f = fx.timer.fraction(); // 1 -> 0
        if fx.timer.is_finished() {
            commands.entity(e).despawn();
            continue;
        }
        // expand fast, then coast: scale = peak * (1 - f^2.2)
        let grow = 1.0 - f.powf(2.2);
        tf.scale = Vec3::splat(0.4 + (fx.peak - 0.4) * grow);
        if let Some(m) = materials.get_mut(&fx.mat) {
            if fx.is_fire {
                // fireball: white-hot glow decays, alpha burns away last
                m.emissive = LinearRgba::rgb(2.2 * f, 0.9 * f, 0.15 * f);
                m.base_color = Color::srgba(1.0, 0.35 + 0.3 * f, 0.1, f.max(0.05) * 0.9);
            } else {
                m.base_color = Color::srgba(0.25, 0.22, 0.2, 0.55 * f);
            }
        }
    }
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
        app.add_systems(Update, (particle_update, explosion_update));
    }
}
