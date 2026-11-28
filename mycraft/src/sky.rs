use crate::resources::*;
use crate::textures::BlockMats;
use crate::world;
use bevy::light::NotShadowCaster;
use bevy::pbr::{DistanceFog, FogFalloff, MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use rand::RngExt;

// ---------- day / night cycle ----------

/// Time of day: `t` in 0..1 (0.0 = midnight, 0.25 = sunrise, 0.5 = noon).
#[derive(Resource)]
pub struct TimeOfDay {
    pub t: f32,
    pub day: u32,
    /// seconds for a full day/night cycle
    pub cycle_len: f32,
}

impl Default for TimeOfDay {
    fn default() -> Self {
        Self {
            t: 0.3, // start in the morning
            day: 1,
            cycle_len: 90.0,
        }
    }
}

impl TimeOfDay {
    pub fn is_night(&self) -> bool {
        self.sun_elevation() < -0.05
    }

    /// Sun elevation, -1..1 (sin of the sun angle).
    pub fn sun_elevation(&self) -> f32 {
        (self.t * std::f32::consts::TAU).sin()
    }

    /// 0 = deep night, 1 = full day.
    pub fn day_factor(&self) -> f32 {
        (self.sun_elevation() * 2.5 + 0.35).clamp(0.0, 1.0)
    }

    pub fn clock_string(&self) -> String {
        let total_min = (self.t * 24.0 * 60.0) as u32;
        format!("{:02}:{:02}", total_min / 60, total_min % 60)
    }
}

fn advance_time(mut tod: ResMut<TimeOfDay>) {
    let old = tod.t;
    tod.t += 1.0 / tod.cycle_len;
    if tod.t >= 1.0 {
        tod.t -= 1.0;
        tod.day += 1;
    }
    let _ = old;
}

// ---------- sky material (custom shader) ----------

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, Component)]
struct SkyMaterial {
    #[uniform(0)]
    sun_dir_day: Vec4,
    #[uniform(1)]
    zenith: Vec4,
    #[uniform(2)]
    horizon: Vec4,
    #[uniform(3)]
    misc: Vec4, // x = star alpha, yzw = camera pos
    #[uniform(4)]
    clock: Vec4, // x = time, y = sunset factor
}

impl Material for SkyMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/sky.wgsl".into()
    }
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // we view the dome from inside — don't cull back faces
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Component)]
struct SkyDome;

#[derive(Component)]
struct SunLight;

fn setup_sky(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut sky_materials: ResMut<Assets<SkyMaterial>>,
) {
    let mat = sky_materials.add(SkyMaterial {
        sun_dir_day: Vec4::new(0.0, 1.0, 0.0, 1.0),
        zenith: Vec4::new(0.3, 0.55, 0.9, 1.0),
        horizon: Vec4::new(0.7, 0.85, 1.0, 1.0),
        misc: Vec4::new(0.0, 0.0, 0.0, 0.0),
        clock: Vec4::ZERO,
    });
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(400.0))),
        MeshMaterial3d(mat),
        Transform::from_xyz(0.0, 0.0, 0.0),
        NotShadowCaster,
        SkyDome,
    ));

    // the sun/moon rig: one directional light that morphs between them
    commands.spawn((
        DirectionalLight {
            shadows_enabled: true,
            ..default()
        },
        Transform::from_xyz(-14.0, 22.0, -8.0).looking_at(Vec3::ZERO, Vec3::Y),
        SunLight,
    ));
}

/// Update sun position, light color, sky uniforms, fog and ambient every frame.
fn sky_update(
    tod: Res<TimeOfDay>,
    camera: Single<&Transform, (With<Camera3d>, Without<SkyDome>, Without<SunLight>)>,
    mut dome: Single<&mut Transform, (With<SkyDome>, Without<Camera3d>, Without<SunLight>)>,
    mut sun: Single<(&mut Transform, &mut DirectionalLight), (With<SunLight>, Without<Camera3d>, Without<SkyDome>)>,
    mut sky_mat: Single<&mut SkyMaterial>,
    mut ambient: ResMut<bevy::light::GlobalAmbientLight>,
    mut fog: Query<&mut DistanceFog>,
) {
    let angle = tod.t * std::f32::consts::TAU;
    // sun travels east -> up -> west, tilted a little toward +z
    let sun_dir = Vec3::new(angle.cos(), angle.sin(), 0.3).normalize();
    let day = tod.day_factor();
    let night = 1.0 - day;

    // sky dome follows the camera
    dome.translation = camera.translation;

    // light: sun by day, moon (opposite, dim blue) by night
    let is_day = sun_dir.y > -0.05;
    let light_dir = if is_day { sun_dir } else { -sun_dir };
    let (light_tf, light) = &mut *sun;
    let focus = Vec3::ZERO;
    light_tf.translation = light_dir * 60.0;
    light_tf.look_at(focus, Vec3::Y);
    if is_day {
        let elev = sun_dir.y.clamp(0.0, 1.0);
        // warm at dawn/dusk, white at noon
        let warmth = 1.0 - elev;
        light.color = Color::srgb(1.0, 0.85 + 0.13 * elev, 0.7 - 0.35 * warmth);
        light.illuminance = 8000.0 * day.clamp(0.02, 1.0);
    } else {
        light.color = Color::srgb(0.45, 0.55, 0.95);
        light.illuminance = 600.0;
    }

    // sky shader colors
    let sunset = ((sun_dir.y.abs() * 6.0) - 0.6).clamp(0.0, 1.0); // near horizon?
    let warm_horizon = Vec4::new(0.95, 0.55, 0.3, 1.0);
    let day_horizon = Vec4::new(0.72, 0.85, 1.0, 1.0);
    let night_horizon = Vec4::new(0.10, 0.13, 0.24, 1.0);
    let day_zenith = Vec4::new(0.28, 0.52, 0.92, 1.0);
    let night_zenith = Vec4::new(0.02, 0.03, 0.09, 1.0);
    let horizon = if is_day {
        day_horizon.lerp(warm_horizon, sunset * 0.85)
    } else {
        night_horizon.lerp(warm_horizon * 0.5, sunset * 0.4)
    };
    let zenith = day_zenith.lerp(night_zenith, night);

    sky_mat.sun_dir_day = Vec4::new(sun_dir.x, sun_dir.y, sun_dir.z, day);
    sky_mat.zenith = zenith;
    sky_mat.horizon = horizon;
    sky_mat.misc = Vec4::new(night * 0.9, camera.translation.x, camera.translation.y, camera.translation.z);
    let sunset = ((sun_dir.y.abs() * 6.0) - 0.6).clamp(0.0, 1.0);
    sky_mat.clock = Vec4::new(tod.t * 100.0, sunset, 0.0, 0.0);

    // ambient: bright day, deep blue night
    ambient.brightness = 40.0 + 280.0 * day;
    ambient.color = Color::srgb(0.5 + 0.5 * day, 0.55 + 0.45 * day, 0.9 - 0.25 * day);

    // fog matches the horizon
    let fog_color = Color::srgb(horizon.x, horizon.y, horizon.z);
    if let Ok(mut f) = fog.single_mut() {
        f.color = fog_color;
        let fc = fog_color.to_srgba();
        f.directional_light_color = Color::srgba(fc.red, fc.green, fc.blue, 0.5);
    }
}

// ---------- torches ----------

#[derive(Component)]
struct Torch {
    flicker_phase: f32,
}

pub fn spawn_torches(
    mut commands: Commands,
    cube: Res<CubeMesh>,
    mats: Res<BlockMats>,
    bp: Res<crate::world::MapBlueprint>,
) {
    let roads = &bp.roads;
    let mut rng = rand::rng();

    for (lane_idx, lane) in roads.iter().enumerate() {
        let mut sorted: Vec<(i32, i32)> = lane.iter().copied().collect();
        sorted.sort();
        for (n, (i, j)) in sorted.iter().enumerate() {
            // every ~7th road tile, plus torches at the lane start
            if n % 7 != 0 && n != 0 {
                continue;
            }
            // put the torch just off the road edge
            let side = if (i + j) % 2 == 0 { 1 } else { -1 };
            let t = if roads.iter().any(|r| lane_idx != 0 && r.contains(&(i + side, *j))) {
                (*i, j + side)
            } else {
                (i + side, *j)
            };
            if !world::in_bounds(t) || roads.iter().any(|r| r.contains(&t)) {
                continue;
            }
            let p = world::tile_to_world(t.0, t.1);
            commands
                .spawn((
                    Mesh3d(cube.0.clone()),
                    MeshMaterial3d(mats.log.clone()),
                    Transform::from_xyz(p.x, 0.35, p.y).with_scale(Vec3::new(0.12, 0.7, 0.12)),
                    Torch {
                        flicker_phase: rng.random_range(0.0..std::f32::consts::TAU),
                    },
                    crate::world::MapPiece,
                ))
                .with_children(|c| {
                    // flame block + point light (on at night)
                    c.spawn((
                        Mesh3d(cube.0.clone()),
                        MeshMaterial3d(mats.tnt.clone()),
                        Transform::from_xyz(0.0, 0.45, 0.0).with_scale(Vec3::splat(0.16)),
                    ));
                    c.spawn((
                        PointLight {
                            color: Color::srgb(1.0, 0.6, 0.25),
                            intensity: 0.0, // driven by day/night
                            range: 8.0,
                            shadows_enabled: false,
                            ..default()
                        },
                        Transform::from_xyz(0.0, 0.55, 0.0),
                    ));
                });
        }
    }

    // torches around the base fortress
    let b = world::tile_to_world(bp.base.0, bp.base.1);
    for (dx, dz) in [(-1.5, -1.5), (1.5, -1.5), (-1.5, 1.5), (1.5, 1.5)] {
        commands
            .spawn((
                Mesh3d(cube.0.clone()),
                MeshMaterial3d(mats.log.clone()),
                Transform::from_xyz(b.x + dx, 0.35, b.y + dz)
                    .with_scale(Vec3::new(0.12, 0.7, 0.12)),
                Torch {
                    flicker_phase: rng.random_range(0.0..std::f32::consts::TAU),
                },
                crate::world::MapPiece,
            ))
            .with_children(|c| {
                c.spawn((
                    Mesh3d(cube.0.clone()),
                    MeshMaterial3d(mats.tnt.clone()),
                    Transform::from_xyz(0.0, 0.45, 0.0).with_scale(Vec3::splat(0.16)),
                ));
                c.spawn((
                    PointLight {
                        color: Color::srgb(1.0, 0.6, 0.25),
                        intensity: 0.0,
                        range: 9.0,
                        shadows_enabled: false,
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.55, 0.0),
                ));
            });
    }
}

/// Flicker torch flames and fade their lights in at night.
fn torch_flicker(
    tod: Res<TimeOfDay>,
    time: Res<Time>,
    torches: Query<(&Torch, &Children)>,
    mut flames: Query<(&mut Transform, &mut MeshMaterial3d<StandardMaterial>), Without<PointLight>>,
    mut lights: Query<(&mut PointLight, &mut Transform), (With<PointLight>, Without<MeshMaterial3d<StandardMaterial>>)>,
    materials: Res<Assets<StandardMaterial>>,
) {
    let night = 1.0 - tod.day_factor();
    for (torch, children) in torches.iter() {
        let t = time.elapsed_secs() * 9.0 + torch.flicker_phase;
        let flick = 0.75 + 0.25 * (t.sin() + 0.6 * (t * 2.7).sin()) * 0.5;
        for child in children.iter() {
            if let Ok((mut tf, mat)) = flames.get_mut(child) {
                tf.scale = Vec3::splat(0.16 * flick);
                if let Some(m) = materials.get(&mat.0) {
                    let _ = m;
                }
            }
            if let Ok((mut light, mut ltf)) = lights.get_mut(child) {
                light.intensity = 2600.0 * night * flick;
                ltf.translation.y = 0.55 + 0.04 * (t * 1.7).sin();
            }
        }
    }
}

// ---------- fog setup ----------

fn setup_fog(mut commands: Commands, camera: Single<Entity, With<Camera3d>>) {
    commands.entity(*camera).insert(DistanceFog {
        color: Color::srgb(0.72, 0.85, 1.0),
        directional_light_color: Color::srgba(1.0, 0.9, 0.7, 0.5),
        directional_light_exponent: 8.0,
        falloff: FogFalloff::Exponential { density: 0.012 },
    });
}

pub struct SkyPlugin;

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TimeOfDay>()
            .add_plugins(MaterialPlugin::<SkyMaterial>::default())
            .add_systems(Startup, (setup_sky, setup_fog))
            .add_systems(
                Update,
                (advance_time, sky_update, torch_flicker).chain(),
            );
    }
}
