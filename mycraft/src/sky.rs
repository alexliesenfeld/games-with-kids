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
    /// real seconds the sun is up (06:00 → 18:00)
    pub day_len: f32,
    /// real seconds from sunset to sunrise (18:00 → 06:00)
    pub night_len: f32,
}

impl Default for TimeOfDay {
    fn default() -> Self {
        Self {
            t: 0.3, // start in the morning
            day: 1,
            // long days, short nights (playtest: a 90 s full cycle was way
            // too fast; night is the darker, harder half, so it's shorter)
            day_len: 240.0,
            night_len: 90.0,
        }
    }
}

impl TimeOfDay {
    pub fn is_night(&self) -> bool {
        self.sun_elevation() < -0.05
    }

    /// Sun elevation, -1..1 (sin of the sun angle).
    pub fn sun_elevation(&self) -> f32 {
        self.sun_dir().y
    }

    /// Unit direction toward the sun: rises in the east at 06:00, peaks at
    /// noon (t = 0.5), sets at 18:00, lowest at midnight — in step with the
    /// HUD clock (the old angle `t·τ` put noon at 06:00 and midnight at 18:00).
    pub fn sun_dir(&self) -> Vec3 {
        let angle = (self.t - 0.25) * std::f32::consts::TAU;
        Vec3::new(angle.cos(), angle.sin(), 0.3).normalize()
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

fn advance_time(time: Res<Time>, mut tod: ResMut<TimeOfDay>) {
    // each half of the clock (sun up 06–18, sun down 18–06) is half of `t`
    let sun_up = (0.25..0.75).contains(&tod.t);
    let half_len = if sun_up { tod.day_len } else { tod.night_len };
    tod.t += time.delta_secs() * 0.5 / half_len;
    if tod.t >= 1.0 {
        tod.t -= 1.0;
        tod.day += 1;
    }
}

// ---------- sky material (custom shader) ----------

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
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
    mut tod: ResMut<TimeOfDay>,
) {
    // MYCRAFT_TIME=0..1 starts at a given time of day (visual checks of
    // dusk/night without waiting for the cycle)
    if let Some(t) = std::env::var("MYCRAFT_TIME").ok().and_then(|v| v.parse::<f32>().ok()) {
        tod.t = t.rem_euclid(1.0);
    }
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
    // Shadow cascades sized to the island: Bevy's default is 4 cascades out
    // to 150 units — every shadow caster rendered 4× per frame, mostly for
    // distances that are fog or empty lowland here. 2 cascades out to 60
    // cover the whole 40×40 map from any zoom, at sharper resolution. (WebGL2
    // keeps the builder's single cascade.)
    let cascades = bevy::light::CascadeShadowConfigBuilder::default();
    commands.spawn((
        DirectionalLight {
            shadows_enabled: true,
            ..default()
        },
        bevy::light::CascadeShadowConfigBuilder {
            num_cascades: cascades.num_cascades.min(2),
            first_cascade_far_bound: 20.0,
            maximum_distance: 60.0,
            ..cascades
        }
        .build(),
        Transform::from_xyz(-14.0, 22.0, -8.0).looking_at(Vec3::ZERO, Vec3::Y),
        SunLight,
    ));
}

/// Update sun position, light color, sky uniforms, fog and ambient every frame.
fn sky_update(
    time: Res<Time>,
    tod: Res<TimeOfDay>,
    camera: Single<&Transform, (With<Camera3d>, Without<SkyDome>, Without<SunLight>)>,
    dome: Single<(&mut Transform, &MeshMaterial3d<SkyMaterial>), (With<SkyDome>, Without<Camera3d>, Without<SunLight>)>,
    mut sun: Single<(&mut Transform, &mut DirectionalLight), (With<SunLight>, Without<Camera3d>, Without<SkyDome>)>,
    // the material is an ASSET behind the dome's handle — the old
    // `Single<&mut SkyMaterial>` looked for a component nobody has, so Bevy
    // silently skipped this whole system: no day/night sky, sun, fog or
    // ambient changes ever happened
    mut sky_materials: ResMut<Assets<SkyMaterial>>,
    mut ambient: ResMut<bevy::light::GlobalAmbientLight>,
    mut fog: Query<&mut DistanceFog>,
) {
    // sun travels east -> up -> west, tilted a little toward +z
    let sun_dir = tod.sun_dir();
    let day = tod.day_factor();
    let night = 1.0 - day;

    // sky dome follows the camera
    let (mut dome_tf, dome_mat) = dome.into_inner();
    dome_tf.translation = camera.translation;
    let Some(sky_mat) = sky_materials.get_mut(&dome_mat.0) else {
        return;
    };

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
        // bright moonlight: night is moody but the battlefield stays readable
        light.illuminance = 1200.0;
    }

    // sky shader colors
    // 1 while the sun/moon sits near the horizon, 0 once it's higher than
    // ~15° (the old formula was inverted: full sunset glow at midday)
    let sunset = (1.0 - sun_dir.y.abs() * 4.0).clamp(0.0, 1.0);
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
    // shader animation clock (clouds drift, stars twinkle): real time, so it
    // doesn't snap back at midnight like the time of day would
    sky_mat.clock = Vec4::new(time.elapsed_secs_wrapped(), sunset, 0.0, 0.0);

    // ambient: bright day, deep blue night
    ambient.brightness = 130.0 + 190.0 * day;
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
    // only every second road torch carries a real point light (each one
    // costs per-pixel lighting at night); the lit ones reach a bit further,
    // so the road still reads as a chain of warm pools
    let mut lit = false;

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
                    Transform::from_xyz(p.x, 0.34, p.y).with_scale(Vec3::new(0.12, 0.7, 0.12)),
                    Torch {
                        flicker_phase: rng.random_range(0.0..std::f32::consts::TAU),
                    },
                    crate::world::MapPiece,
                ))
                .with_children(|c| {
                    // flame-textured fire block + point light (on at night)
                    c.spawn((
                        Mesh3d(cube.0.clone()),
                        MeshMaterial3d(mats.flame.clone()),
                        Transform::from_xyz(0.0, 0.45, 0.0).with_scale(Vec3::splat(0.16)),
                    ));
                    lit = !lit;
                    if lit {
                        c.spawn((
                            PointLight {
                                color: Color::srgb(1.0, 0.6, 0.25),
                                intensity: 0.0, // driven by day/night
                                range: 10.0,
                                shadows_enabled: false,
                                ..default()
                            },
                            Transform::from_xyz(0.0, 0.55, 0.0),
                        ));
                    }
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
                Transform::from_xyz(b.x + dx, 0.34, b.y + dz)
                    .with_scale(Vec3::new(0.12, 0.7, 0.12)),
                Torch {
                    flicker_phase: rng.random_range(0.0..std::f32::consts::TAU),
                },
                crate::world::MapPiece,
            ))
            .with_children(|c| {
                c.spawn((
                    Mesh3d(cube.0.clone()),
                    MeshMaterial3d(mats.flame.clone()),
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
    mut lights: Query<(&mut PointLight, &mut Transform, &mut Visibility), (With<PointLight>, Without<MeshMaterial3d<StandardMaterial>>)>,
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
            if let Ok((mut light, mut ltf, mut vis)) = lights.get_mut(child) {
                light.intensity = 7000.0 * night * flick;
                ltf.translation.y = 0.55 + 0.04 * (t * 1.7).sin();
                // by day the torch lights are off entirely: hidden lights
                // skip clustering and per-pixel shading (~35 of them)
                let want = if night > 0.02 { Visibility::Inherited } else { Visibility::Hidden };
                vis.set_if_neq(want);
            }
        }
    }
}

// ---------- fireflies (night ambience) ----------

/// A tiny glowing cube that wanders around at night.
#[derive(Component)]
pub struct Firefly {
    pub base: Vec3,
    pub phase: f32,
}

/// Spawn a handful of fireflies scattered over the map (needs CubeMesh, so it
/// runs chained after `setup_shared_meshes` in main.rs).
pub fn spawn_fireflies(
    mut commands: Commands,
    cube: Res<CubeMesh>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.75, 1.0, 0.35),
        emissive: LinearRgba::rgb(1.6, 2.4, 0.6),
        ..default()
    });
    let mut rng = rand::rng();
    let half = world::GRID as f32 / 2.0 - 2.0;
    for _ in 0..26 {
        let base = Vec3::new(
            rng.random_range(-half..half),
            rng.random_range(0.6..2.2),
            rng.random_range(-half..half),
        );
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mat.clone()),
            NotShadowCaster,
            // invisible until night (firefly_update scales them in)
            Transform::from_translation(base).with_scale(Vec3::ZERO),
            Firefly {
                base,
                phase: rng.random_range(0.0..std::f32::consts::TAU),
            },
            crate::world::MapPiece,
        ));
    }
}

/// Fireflies wander in lazy lissajous paths and only glow at night.
fn firefly_update(
    tod: Res<TimeOfDay>,
    time: Res<Time>,
    mut flies: Query<(&Firefly, &mut Transform)>,
) {
    let night = 1.0 - tod.day_factor();
    if night < 0.05 {
        // daytime: keep them hidden (they used to glow all through the first
        // day at their spawn size)
        for (_, mut tf) in flies.iter_mut() {
            if tf.scale != Vec3::ZERO {
                tf.scale = Vec3::ZERO;
            }
        }
        return;
    }
    let t = time.elapsed_secs();
    for (fly, mut tf) in flies.iter_mut() {
        let p = fly.phase;
        tf.translation = Vec3::new(
            fly.base.x + (t * 0.43 + p).sin() * 1.6 + (t * 1.7 + p * 2.0).sin() * 0.3,
            fly.base.y + (t * 0.9 + p * 3.0).sin() * 0.5,
            fly.base.z + (t * 0.31 + p * 1.7).cos() * 1.6,
        );
        // blink: mostly on, brief off — classic firefly
        let blink = if (t * 0.7 + p * 5.0).sin() > -0.55 { 1.0 } else { 0.15 };
        let s = 0.05 * night * blink;
        tf.scale = Vec3::splat(s.max(0.0));
    }
}

// ---------- fog ----------

/// The camera's distance fog (colors are driven by `sky_update`). Spawned
/// WITH the camera: the old Startup `setup_fog` looked the camera up with a
/// `Single`, raced the camera spawn, and when it lost Bevy silently skipped
/// it — no fog at all, so the lowland beyond the island showed as a flat
/// lime-green plane instead of fading into the horizon.
pub fn camera_fog() -> DistanceFog {
    DistanceFog {
        color: Color::srgb(0.72, 0.85, 1.0),
        directional_light_color: Color::srgba(1.0, 0.9, 0.7, 0.5),
        directional_light_exponent: 8.0,
        // squared falloff: the island stays crisp (~7% fog at 20 units)
        // while the lowland beyond it fully dissolves into the horizon color
        // (playtest: 0.016 was a touch too hazy)
        falloff: FogFalloff::ExponentialSquared { density: 0.0135 },
    }
}

pub struct SkyPlugin;

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TimeOfDay>()
            .add_plugins(MaterialPlugin::<SkyMaterial>::default())
            .add_systems(Startup, setup_sky)
            .add_systems(
                Update,
                (advance_time, sky_update, torch_flicker, firefly_update).chain(),
            );
    }
}
