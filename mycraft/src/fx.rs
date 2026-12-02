use crate::resources::*;
use bevy::asset::uuid::Uuid;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use rand::RngExt;
use std::hash::{Hash, Hasher};

// ---------- pooled FX materials (the particle FPS fix) ----------
//
// Every particle used to `materials.add(...)` its own StandardMaterial and
// then rewrite it every frame to fade it out. Each unique material is its own
// bind group + draw call, and each rewrite re-uploads it — with projectile
// trails emitting every frame that was hundreds of material uploads per frame.
// Now FX draw from a bounded palette of shared materials keyed by their look;
// fading swaps the handle to a pre-quantized step instead of mutating.
// Shared mesh + shared material = the renderer batches them.

/// How an FX material blends.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum FxBlend {
    Opaque,
    Blend,
    Add,
}

/// The look of a pooled FX material (everything except the texture).
#[derive(Clone, Copy)]
pub struct FxLook {
    pub color: Color,
    pub emissive: LinearRgba,
    pub blend: FxBlend,
    pub unlit: bool,
}

impl FxLook {
    /// Plain opaque (optionally glowing) cube color.
    pub fn solid(color: Color, emissive: f32) -> Self {
        Self {
            color,
            emissive: LinearRgba::from(color) * emissive,
            blend: FxBlend::Opaque,
            unlit: false,
        }
    }

    /// The same look faded to `f` (1 = full, 0 = gone): alpha and glow scale
    /// down together. `f` is quantized so the palette stays small.
    pub fn faded(self, f: f32) -> Self {
        let f = fade_step(f) as f32 / FADE_STEPS as f32;
        Self {
            color: self.color.with_alpha(self.color.alpha() * f),
            emissive: self.emissive * f,
            ..self
        }
    }
}

/// Number of discrete fade levels a pooled material can take.
const FADE_STEPS: u8 = 12;

/// Quantize a 0..1 fade amount to a step index (0..=FADE_STEPS).
fn fade_step(f: f32) -> u8 {
    (f.clamp(0.0, 1.0) * FADE_STEPS as f32).ceil() as u8
}

/// Namespace for FX material/mesh UUIDs ("mycraft fx" in hex-ish).
const FX_UUID_NS: u64 = 0x6d79_6372_6166_7466;

fn fx_uuid(hash: u64) -> Uuid {
    Uuid::from_u64_pair(FX_UUID_NS, hash)
}

/// Get (or create once) the shared material for `look` (+ optional texture).
pub fn fx_material(
    materials: &mut Assets<StandardMaterial>,
    look: FxLook,
    tex: Option<&Handle<Image>>,
) -> Handle<StandardMaterial> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // 8-bit color + 1/16 emissive quantization keeps the key space bounded
    // even for computed colors
    let c = look.color.to_srgba();
    for v in [c.red, c.green, c.blue, c.alpha] {
        ((v.clamp(0.0, 1.0) * 255.0).round() as u8).hash(&mut h);
    }
    for v in [look.emissive.red, look.emissive.green, look.emissive.blue] {
        ((v.max(0.0) * 16.0).round() as u32).hash(&mut h);
    }
    look.blend.hash(&mut h);
    look.unlit.hash(&mut h);
    tex.map(|t| t.id()).hash(&mut h);
    let uuid = fx_uuid(h.finish());
    if !materials.contains(uuid) {
        let alpha_mode = match look.blend {
            FxBlend::Opaque => AlphaMode::Opaque,
            FxBlend::Blend => AlphaMode::Blend,
            FxBlend::Add => AlphaMode::Add,
        };
        let _ = materials.insert(
            uuid,
            StandardMaterial {
                base_color: look.color,
                base_color_texture: tex.cloned(),
                emissive: look.emissive,
                alpha_mode,
                unlit: look.unlit,
                cull_mode: if look.blend == FxBlend::Opaque {
                    Some(bevy::render::render_resource::Face::Back)
                } else {
                    None
                },
                ..default()
            },
        );
    }
    Handle::from(uuid)
}

/// Shared meshes created once and reused by key (FX shapes, merged tower
/// bodies) — every user of a key draws the same mesh, so they batch.
pub fn fx_mesh(meshes: &mut Assets<Mesh>, key: u64, make: impl FnOnce() -> Mesh) -> Handle<Mesh> {
    let uuid = fx_uuid(key);
    if !meshes.contains(uuid) {
        let _ = meshes.insert(uuid, make());
    }
    Handle::from(uuid)
}

const MESH_SPHERE: u64 = 1;
const MESH_RING: u64 = 2;
const MESH_DISC: u64 = 3;

/// Soft cap on live cube particles; beyond it the oldest are culled first.
const MAX_PARTICLES: usize = if cfg!(target_family = "wasm") { 350 } else { 700 };
/// Cap on live flash point lights (each one costs per-pixel lighting work).
const MAX_FLASH_LIGHTS: usize = if cfg!(target_family = "wasm") { 6 } else { 12 };

// ---------- soft sprite particles (Kenney Particle Pack, CC0) ----------
//
// The voxel-cube particles stay for debris/sparks, but smoke, fireballs,
// muzzle flashes and magic hits use these soft alpha sprites on camera-
// facing billboards — a big visual quality jump over hard cubes.

/// Sprite handles from `assets/particles/` (Kenney Particle Pack, CC0).
#[derive(Resource)]
pub struct ParticleSprites {
    pub smoke: [Handle<Image>; 6],
    pub fire: [Handle<Image>; 2],
    pub muzzle: [Handle<Image>; 3],
    pub spark: [Handle<Image>; 2],
    pub magic: [Handle<Image>; 3],
}

/// Shared 1×1 quad mesh (normal +Z) for all sprite FX.
#[derive(Resource)]
pub struct ParticleQuad(pub Handle<Mesh>);

pub fn setup_particle_sprites(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let load = |i: usize, base: &str| server.load(format!("{base}{i:02}.png"));
    commands.insert_resource(ParticleSprites {
        smoke: std::array::from_fn(|i| load(i + 1, "particles/smoke_")),
        fire: std::array::from_fn(|i| load(i + 1, "particles/fire_")),
        muzzle: std::array::from_fn(|i| load(i + 1, "particles/muzzle_")),
        spark: std::array::from_fn(|i| load(i + 1, "particles/spark_")),
        magic: std::array::from_fn(|i| load(i + 1, "particles/magic_")),
    });
    commands.insert_resource(ParticleQuad(
        meshes.add(Mesh::from(bevy::math::primitives::Plane3d {
            half_size: Vec2::splat(0.5),
            normal: Dir3::Z,
        })),
    ));
}

/// A camera-facing soft sprite that grows, drifts and fades out.
#[derive(Component)]
pub struct SpriteFx {
    pub age: f32,
    pub life: f32,
    pub size: f32,
    pub grow: f32,
    pub vel: Vec3,
    pub spin: f32,
    pub start_alpha: f32,
    pub emissive: f32,
    pub tint: Color,
    pub tex: Handle<Image>,
    /// pooled fade step currently shown
    pub step: u8,
}

/// Pooled sprite material for a given fade progress `k` (0 = fresh, 1 = gone):
/// ease-out alpha (fast pop, smooth landing) and a faster emissive decay.
fn sprite_material(
    materials: &mut Assets<StandardMaterial>,
    tex: &Handle<Image>,
    tint: Color,
    start_alpha: f32,
    emissive: f32,
    step: u8,
) -> Handle<StandardMaterial> {
    let k = 1.0 - step as f32 / FADE_STEPS as f32;
    let look = FxLook {
        color: tint.with_alpha(start_alpha * (1.0 - k).powi(2)),
        emissive: LinearRgba::from(tint) * emissive * (1.0 - k).powi(3),
        blend: FxBlend::Blend,
        unlit: true,
    };
    fx_material(materials, look, Some(tex))
}

/// Spawn one billboard sprite FX.
#[allow(clippy::too_many_arguments)]
pub fn sprite_fx(
    commands: &mut Commands,
    quad: &ParticleQuad,
    materials: &mut Assets<StandardMaterial>,
    tex: Handle<Image>,
    pos: Vec3,
    size: f32,
    life: f32,
    vel: Vec3,
    grow: f32,
    tint: Color,
    emissive: f32,
) {
    let step = FADE_STEPS;
    let mat = sprite_material(materials, &tex, tint, tint.alpha(), emissive, step);
    commands.spawn((
        NotShadowCaster,
        Mesh3d(quad.0.clone()),
        MeshMaterial3d(mat),
        Transform::from_translation(pos).with_scale(Vec3::splat(size)),
        SpriteFx {
            age: 0.0,
            life,
            size,
            grow,
            vel,
            spin: rand::rng().random_range(-2.0..2.0),
            start_alpha: tint.alpha(),
            emissive,
            tint,
            tex,
            step,
        },
    ));
}

/// Billboard the sprite FX toward the camera, grow + drift + fade them.
fn sprite_fx_update(
    time: Res<Time>,
    mut commands: Commands,
    camera: Single<&GlobalTransform, With<Camera3d>>,
    mut fx: Query<(Entity, &mut Transform, &mut SpriteFx, &mut MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let dt = time.delta_secs();
    let cam_pos = camera.translation();
    for (entity, mut tf, mut fx, mut mat) in fx.iter_mut() {
        fx.age += dt;
        if fx.age >= fx.life {
            commands.entity(entity).despawn();
            continue;
        }
        let to_cam = (cam_pos - tf.translation).normalize_or_zero();
        if to_cam.length_squared() > 0.0001 {
            // face the camera; slow spin keeps puffs from looking static
            tf.rotation = Quat::from_rotation_arc(Vec3::Z, to_cam)
                * Quat::from_rotation_z(fx.spin * fx.age);
        }
        tf.translation += fx.vel * dt;
        fx.size = (fx.size + fx.grow * dt).max(0.01);
        tf.scale = Vec3::splat(fx.size);
        let step = fade_step(1.0 - fx.age / fx.life);
        if step != fx.step {
            fx.step = step;
            mat.0 = sprite_material(&mut materials, &fx.tex, fx.tint, fx.start_alpha, fx.emissive, step);
        }
    }
}

/// A ring of soft smoke sprite puffs — the replacement for cube smoke.
#[allow(clippy::too_many_arguments)]
pub fn smoke_sprites(
    commands: &mut Commands,
    sprites: &ParticleSprites,
    quad: &ParticleQuad,
    materials: &mut Assets<StandardMaterial>,
    pos: Vec3,
    count: u32,
    size: f32,
    tint: Color,
) {
    let mut rng = rand::rng();
    for i in 0..count {
        let tex = sprites.smoke[i as usize % sprites.smoke.len()].clone();
        let ang = rng.random_range(0.0..std::f32::consts::TAU);
        let r = rng.random_range(0.1..0.45);
        sprite_fx(
            commands,
            quad,
            materials,
            tex,
            pos + Vec3::new(ang.cos() * r, rng.random_range(0.0..0.5), ang.sin() * r),
            size * rng.random_range(0.7..1.15),
            rng.random_range(0.9..1.6),
            Vec3::new(
                rng.random_range(-0.25..0.25),
                rng.random_range(0.55..1.1),
                rng.random_range(-0.25..0.25),
            ),
            size * 0.35,
            tint,
            0.0,
        );
    }
}

// ---------- spawn helpers ----------

/// Tunables for a particle burst.
#[derive(Clone, Copy)]
pub struct Burst {
    pub count: u32,
    pub speed: f32,
    pub size: f32,
    /// upward bias of the initial velocity (0..1 range of dir.y)
    pub up: f32,
    pub life: (f32, f32),
    pub gravity: f32,
    pub drag: f32,
    /// tumble spin magnitude
    pub spin: f32,
    /// emissive boost (0 = matte, >1 = bloom glow)
    pub emissive: f32,
}

impl Default for Burst {
    fn default() -> Self {
        Self {
            count: 8,
            speed: 2.5,
            size: 0.2,
            up: 0.6,
            life: (0.35, 0.7),
            gravity: 1.0,
            drag: 1.5,
            spin: 4.0,
            emissive: 0.0,
        }
    }
}

/// Core burst spawner: small cubes flying outward with spin, gravity, drag.
/// The cubes share one pooled material per color and shrink away instead
/// of fading (alpha on an opaque material never did anything anyway).
pub fn burst(
    commands: &mut Commands,
    pos: Vec3,
    color: Color,
    cube: &CubeMesh,
    materials: &mut Assets<StandardMaterial>,
    b: Burst,
) {
    let mut rng = rand::rng();
    let mat = fx_material(materials, FxLook::solid(color.with_alpha(1.0), b.emissive), None);
    for _ in 0..b.count {
        let dir = Vec3::new(
            rng.random_range(-1.0..1.0),
            rng.random_range(b.up * 0.4..b.up * 1.6).max(0.05),
            rng.random_range(-1.0..1.0),
        )
        .normalize_or_zero();
        let vel = dir * rng.random_range(0.4..b.speed.max(0.45));
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mat.clone()),
            NotShadowCaster,
            Transform::from_xyz(pos.x, pos.y + 0.4, pos.z)
                .with_scale(Vec3::splat(rng.random_range(b.size * 0.5..b.size)))
                .with_rotation(Quat::from_rotation_z(rng.random_range(0.0..std::f32::consts::TAU))),
            Particle {
                velocity: vel,
                timer: Timer::from_seconds(rng.random_range(b.life.0..b.life.1), TimerMode::Once),
                spin: Vec3::new(
                    rng.random_range(-b.spin..b.spin),
                    rng.random_range(-b.spin..b.spin),
                    rng.random_range(-b.spin..b.spin),
                ),
                gravity: b.gravity,
                drag: b.drag,
            },
        ));
    }
}

/// Backwards-compatible poof: a quick colored cube burst.
#[allow(clippy::too_many_arguments)]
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
    burst(
        commands,
        pos,
        color,
        cube,
        materials,
        Burst {
            count,
            speed,
            size,
            ..default()
        },
    );
}

/// Rising embers: bright, fast-fading, negative gravity (they float up).
pub fn embers(
    commands: &mut Commands,
    pos: Vec3,
    cube: &CubeMesh,
    materials: &mut Assets<StandardMaterial>,
    count: u32,
) {
    burst(
        commands,
        pos,
        Color::srgb(1.0, 0.6, 0.15),
        cube,
        materials,
        Burst {
            count,
            speed: 1.6,
            size: 0.09,
            up: 1.4,
            life: (0.4, 0.9),
            gravity: -2.2,
            drag: 0.8,
            spin: 2.0,
            emissive: 2.5,
        },
    );
}

/// One bright cube that pops at a position and vanishes (muzzle flash).
pub fn flash(
    commands: &mut Commands,
    pos: Vec3,
    color: Color,
    cube: &CubeMesh,
    materials: &mut Assets<StandardMaterial>,
) {
    let mat = fx_material(materials, FxLook::solid(color, 3.0), None);
    commands.spawn((
        Mesh3d(cube.0.clone()),
        MeshMaterial3d(mat),
        NotShadowCaster,
        Transform::from_xyz(pos.x, pos.y, pos.z).with_scale(Vec3::splat(0.22)),
        Particle {
            velocity: Vec3::ZERO,
            timer: Timer::from_seconds(0.09, TimerMode::Once),
            spin: Vec3::ZERO,
            gravity: 0.0,
            drag: 0.0,
        },
    ));
}

// ---------- dynamic light flashes ----------

/// A short-lived point light that pops at full intensity and decays —
/// explosion flashes, muzzle flashes, lightning. The big juice of the look.
#[derive(Component)]
pub struct LightFlash {
    pub timer: Timer,
    pub peak: f32,
}

pub fn light_flash(
    commands: &mut Commands,
    pos: Vec3,
    color: Color,
    intensity: f32,
    range: f32,
    secs: f32,
) {
    commands.spawn((
        PointLight {
            color,
            intensity,
            range,
            shadows_enabled: false,
            ..default()
        },
        Transform::from_translation(pos),
        LightFlash {
            timer: Timer::from_seconds(secs, TimerMode::Once),
            peak: intensity,
        },
    ));
}

fn light_flash_update(
    mut commands: Commands,
    time: Res<Time>,
    mut flashes: Query<(Entity, &mut LightFlash, &mut PointLight)>,
) {
    // every live point light adds per-pixel lighting cost; when a big fight
    // stacks up flashes, drop the dimmest instead of letting them pile up
    let mut live = flashes.iter().count();
    for (e, mut flash, mut light) in flashes.iter_mut() {
        flash.timer.tick(time.delta());
        let f = flash.timer.fraction_remaining(); // 1 -> 0
        if flash.timer.is_finished() || (live > MAX_FLASH_LIGHTS && f < 0.6) {
            commands.entity(e).despawn();
            live -= 1;
            continue;
        }
        // punchy pop then fast decay
        light.intensity = flash.peak * f * f;
    }
}

// ---------- screen shake ----------

/// Request camera shake (consumed by `apply_shake` into the CameraRig).
pub fn shake(commands: &mut Commands, amount: f32) {
    commands.spawn(ShakeFx(amount));
}

fn apply_shake(
    mut commands: Commands,
    mut rig: ResMut<CameraRig>,
    requests: Query<(Entity, &ShakeFx)>,
) {
    for (e, s) in requests.iter() {
        rig.add_shake(s.0);
        commands.entity(e).despawn();
    }
}

// ---------- explosions ----------

/// Expanding/fading explosion shell (fireball).
#[derive(Component)]
pub struct ExplosionFx {
    pub timer: Timer,
    /// final scale
    pub peak: f32,
    pub step: u8,
}

/// Shockwave ring: a flat additive ring that expands fast and fades.
#[derive(Component)]
pub struct ShockRing {
    pub timer: Timer,
    pub peak: f32,
    pub look: FxLook,
    pub step: u8,
}

/// Fireball look at fade `f` (1 = fresh): white-hot glow decays, alpha
/// burns away last.
fn fireball_look(f: f32) -> FxLook {
    let f = fade_step(f) as f32 / FADE_STEPS as f32;
    FxLook {
        color: Color::srgba(1.0, 0.35 + 0.3 * f, 0.1, f.max(0.05) * 0.9),
        emissive: LinearRgba::rgb(2.2 * f, 0.9 * f, 0.15 * f),
        blend: FxBlend::Blend,
        unlit: false,
    }
}

/// The big cinematic explosion: fireball + shockwave ring + smoke column +
/// spinning debris + light flash + screen shake. TNT impacts & creeper booms.
/// `scale` < 1 keeps the TNT cannon's blast compact (playtest: the smoke used
/// to cover the whole screen); the creeper's base blast uses > 1.
#[allow(clippy::too_many_arguments)]
pub fn explosion(
    commands: &mut Commands,
    pos: Vec3,
    cube: &CubeMesh,
    materials: &mut Assets<StandardMaterial>,
    meshes: &mut Assets<Mesh>,
    sprites: &ParticleSprites,
    quad: &ParticleQuad,
    scale: f32,
) {
    let at = Vec3::new(pos.x, pos.y + 0.5, pos.z);
    let smoke_n = (6.0 * scale).max(2.0) as u32; // TNT stays compact
    let smoke_size = 0.55 / scale.max(0.6); // smaller blasts -> smaller puffs

    // fireball sphere
    commands.spawn((
        NotShadowCaster,
        Mesh3d(fx_mesh(meshes, MESH_SPHERE, || Sphere::new(0.5).into())),
        MeshMaterial3d(fx_material(materials, fireball_look(1.0), None)),
        Transform::from_translation(at).with_scale(Vec3::splat(0.4 * scale)),
        ExplosionFx {
            timer: Timer::from_seconds(0.45, TimerMode::Once),
            peak: 2.6 * scale,
            step: FADE_STEPS,
        },
    ));

    // soft fire sprite overlays (Kenney CC0) — the hot bloom of the blast
    for i in 0..2 {
        sprite_fx(
            commands,
            quad,
            materials,
            sprites.fire[i].clone(),
            at + Vec3::Y * 0.1 * i as f32,
            1.1 * scale,
            0.35 + 0.1 * i as f32,
            Vec3::Y * 0.4,
            2.2 * scale,
            Color::srgba(1.0, 0.85, 0.5, 0.95),
            3.0,
        );
    }

    // shockwave ring on the ground (flat, additive, expands outward)
    ground_ring(
        commands,
        at,
        Color::srgb(1.0, 0.75, 0.35),
        5.5 * scale,
        0.5,
        meshes,
        materials,
    );

    // smoke column + embers + dirt debris
    smoke_sprites(
        commands,
        sprites,
        quad,
        materials,
        at,
        smoke_n,
        smoke_size,
        Color::srgba(0.62, 0.6, 0.58, 0.8),
    );
    embers(commands, at, cube, materials, (10.0 * scale).max(3.0) as u32);
    // Minecraft-style blocky fire column: hot cubes shooting upward
    fire_column(commands, at, cube, materials, (7.0 * scale).max(3.0) as u32);
    // charred ground that slowly fades away
    scorch(commands, at, meshes, materials, scale);
    let dirt = fx_material(materials, FxLook::solid(Color::srgb(0.35, 0.28, 0.2), 0.0), None);
    let mut rng = rand::rng();
    for _ in 0..(10.0 * scale).max(3.0) as u32 {
        let dir = Vec3::new(
            rng.random_range(-1.0..1.0),
            rng.random_range(0.6..1.8),
            rng.random_range(-1.0..1.0),
        )
        .normalize_or_zero();
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(dirt.clone()),
            NotShadowCaster,
            Transform::from_translation(at)
                .with_scale(Vec3::splat(rng.random_range(0.1..0.24) * scale)),
            Particle {
                velocity: dir * rng.random_range(2.0..5.0) * scale,
                timer: Timer::from_seconds(rng.random_range(0.4..0.85), TimerMode::Once),
                spin: Vec3::new(
                    rng.random_range(-9.0..9.0),
                    rng.random_range(-9.0..9.0),
                    rng.random_range(-9.0..9.0),
                ),
                gravity: 1.0,
                drag: 1.2,
            },
        ));
    }

    // light flash + shake: the punch that sells the boom (shake kept gentle —
    // playtest feedback: the old amount read as "shutter", not "hit")
    light_flash(
        commands,
        at + Vec3::Y * 0.6,
        Color::srgb(1.0, 0.65, 0.3),
        26000.0 * scale,
        14.0 * scale,
        0.35,
    );
    shake(commands, 0.28 * scale);
}

fn explosion_update(
    mut commands: Commands,
    time: Res<Time>,
    mut shells: Query<(Entity, &mut ExplosionFx, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (e, mut fx, mut tf, mut mat) in shells.iter_mut() {
        fx.timer.tick(time.delta());
        if fx.timer.is_finished() {
            commands.entity(e).despawn();
            continue;
        }
        let f = fx.timer.fraction_remaining(); // 1 -> 0
        // expand fast, then coast: scale = peak * (1 - f^2.2)
        let grow = 1.0 - f.powf(2.2);
        tf.scale = Vec3::splat(0.4 + (fx.peak - 0.4) * grow);
        let step = fade_step(f);
        if step != fx.step {
            fx.step = step;
            mat.0 = fx_material(&mut materials, fireball_look(f), None);
        }
    }
}

fn shock_ring_update(
    mut commands: Commands,
    time: Res<Time>,
    mut rings: Query<(Entity, &mut ShockRing, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (e, mut ring, mut tf, mut mat) in rings.iter_mut() {
        ring.timer.tick(time.delta());
        if ring.timer.is_finished() {
            commands.entity(e).despawn();
            continue;
        }
        let f = ring.timer.fraction_remaining(); // 1 -> 0
        // expand fast then coast; fade with remaining life
        let grow = 1.0 - f.powf(2.6);
        let s = 0.3 + (ring.peak - 0.3) * grow;
        tf.scale = Vec3::splat(s);
        let step = fade_step(f);
        if step != ring.step {
            ring.step = step;
            mat.0 = fx_material(&mut materials, ring.look.faded(f), None);
        }
    }
}

/// A flat colored ring expanding on the ground and fading (shockwaves, frost
/// pops, spell impacts).
pub fn ground_ring(
    commands: &mut Commands,
    pos: Vec3,
    color: Color,
    peak: f32,
    secs: f32,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let c = color.to_srgba();
    let look = FxLook {
        color: Color::srgba(c.red, c.green, c.blue, 0.8),
        emissive: LinearRgba::from(color) * 1.8,
        blend: FxBlend::Add,
        unlit: true,
    };
    let mut ring_tf = Transform::from_translation(Vec3::new(pos.x, 0.08, pos.z));
    ring_tf.rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    commands.spawn((
        NotShadowCaster,
        Mesh3d(fx_mesh(meshes, MESH_RING, || {
            bevy::math::primitives::Annulus::new(0.82, 1.0).into()
        })),
        MeshMaterial3d(fx_material(materials, look, None)),
        ring_tf.with_scale(Vec3::splat(0.3)),
        ShockRing {
            timer: Timer::from_seconds(secs, TimerMode::Once),
            peak,
            look,
            step: FADE_STEPS,
        },
    ));
}

/// Blocky fire column: hot emissive cubes shooting straight up and fading —
/// the Minecraft-style pillar of fire after a blast.
pub fn fire_column(
    commands: &mut Commands,
    pos: Vec3,
    cube: &CubeMesh,
    materials: &mut Assets<StandardMaterial>,
    count: u32,
) {
    let mut rng = rand::rng();
    // white-hot core → orange rim
    let hot = fx_material(materials, FxLook::solid(Color::srgb(1.0, 0.85, 0.45), 2.5), None);
    let rim = fx_material(materials, FxLook::solid(Color::srgb(1.0, 0.45, 0.1), 2.5), None);
    for _ in 0..count {
        let mat = if rng.random_bool(0.4) { hot.clone() } else { rim.clone() };
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mat),
            NotShadowCaster,
            Transform::from_xyz(
                pos.x + rng.random_range(-0.35..0.35),
                pos.y + 0.2,
                pos.z + rng.random_range(-0.35..0.35),
            )
            .with_scale(Vec3::splat(rng.random_range(0.14..0.3))),
            Particle {
                velocity: Vec3::new(
                    rng.random_range(-0.5..0.5),
                    rng.random_range(3.5..6.0),
                    rng.random_range(-0.5..0.5),
                ),
                timer: Timer::from_seconds(rng.random_range(0.3..0.6), TimerMode::Once),
                spin: Vec3::splat(rng.random_range(1.0..4.0)),
                gravity: 0.2, // nearly ballistic, decelerating at the top
                drag: 0.8,
            },
        ));
    }
}

/// Charred ground under an explosion: a flat dark circle that fades over
/// several seconds so blasts leave a (temporary) mark on the world.
#[derive(Component)]
pub struct ScorchDecal {
    pub timer: Timer,
    pub step: u8,
}

fn scorch_look() -> FxLook {
    FxLook {
        color: Color::srgba(0.05, 0.04, 0.035, 0.55),
        emissive: LinearRgba::BLACK,
        blend: FxBlend::Blend,
        unlit: true,
    }
}

pub fn scorch(
    commands: &mut Commands,
    pos: Vec3,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    scale: f32,
) {
    let mut tf = Transform::from_translation(Vec3::new(pos.x, 0.045, pos.z))
        .with_scale(Vec3::splat(scale * 1.6));
    tf.rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    commands.spawn((
        NotShadowCaster,
        Mesh3d(fx_mesh(meshes, MESH_DISC, || {
            bevy::math::primitives::Circle::new(0.5).into()
        })),
        MeshMaterial3d(fx_material(materials, scorch_look(), None)),
        tf,
        ScorchDecal {
            timer: Timer::from_seconds(6.0, TimerMode::Once),
            step: FADE_STEPS,
        },
    ));
}

fn scorch_fade(
    mut commands: Commands,
    time: Res<Time>,
    mut decals: Query<(Entity, &mut ScorchDecal, &mut MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (e, mut decal, mut mat) in decals.iter_mut() {
        decal.timer.tick(time.delta());
        if decal.timer.is_finished() {
            commands.entity(e).despawn();
            continue;
        }
        // slow fade over the last half of its life
        let f = (decal.timer.fraction_remaining() / 0.5).min(1.0);
        let step = fade_step(f);
        if step != decal.step {
            decal.step = step;
            mat.0 = fx_material(&mut materials, scorch_look().faded(f), None);
        }
    }
}

// ---------- particle simulation ----------

fn particle_update(
    mut commands: Commands,
    time: Res<Time>,
    mut particles: Query<(Entity, &mut Transform, &mut Particle)>,
) {
    let dt = time.delta_secs();
    // over budget (huge fights): cull the particles closest to death first
    let live = particles.iter().count();
    let cull_below = if live > MAX_PARTICLES {
        let mut remaining: Vec<f32> = particles
            .iter()
            .map(|(_, _, p)| p.timer.remaining_secs())
            .collect();
        let excess = live - MAX_PARTICLES;
        remaining.select_nth_unstable_by(excess, f32::total_cmp);
        remaining[excess]
    } else {
        f32::NEG_INFINITY
    };
    for (entity, mut tf, mut p) in particles.iter_mut() {
        p.timer.tick(time.delta());
        if p.timer.is_finished() || p.timer.remaining_secs() < cull_below {
            commands.entity(entity).despawn();
            continue;
        }
        p.velocity.y -= 6.0 * p.gravity * dt;
        // horizontal drag
        let drag_f = (1.0 - p.drag * dt).max(0.0);
        p.velocity.x *= drag_f;
        p.velocity.z *= drag_f;
        tf.translation += p.velocity * dt;
        if tf.translation.y < 0.05 {
            tf.translation.y = 0.05;
            p.velocity.y = -p.velocity.y * 0.3; // little bounce
            p.velocity.x *= 0.6;
            p.velocity.z *= 0.6;
        }
        // spin the debris
        tf.rotate(Quat::from_scaled_axis(p.spin * dt));
        // opaque cubes shrink away (soft smoke is sprite-based)
        tf.scale = Vec3::splat(tf.scale.x * (1.0 - 2.5 * dt).max(0.05));
    }
}

pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_particle_sprites).add_systems(
            Update,
            (
                particle_update,
                sprite_fx_update,
                explosion_update,
                shock_ring_update,
                light_flash_update,
                scorch_fade,
                apply_shake,
            ),
        );
    }
}
