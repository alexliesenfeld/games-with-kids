use bevy::prelude::*;
use std::collections::HashSet;

/// What kind of monster is marching down the lane.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MobKind {
    Zombie,
    Skeleton,
    Creeper,
    Spider,
    Enderman,
    BossZombie,
}

impl MobKind {
    /// (hp, speed, reward emeralds, base damage, visual scale)
    pub fn stats(self) -> (f32, f32, u32, i32, f32) {
        match self {
            MobKind::Zombie => (30.0, 1.2, 5, 1, 1.0),
            MobKind::Skeleton => (20.0, 1.8, 4, 1, 1.0),
            MobKind::Creeper => (25.0, 1.5, 8, 4, 1.0),
            MobKind::Spider => (22.0, 2.2, 6, 1, 1.0),
            MobKind::Enderman => (60.0, 1.6, 12, 2, 1.25),
            MobKind::BossZombie => (220.0, 0.8, 30, 6, 1.9),
        }
    }

    pub fn colors(self) -> (Color, Color) {
        match self {
            MobKind::Zombie => (Color::srgb(0.16, 0.48, 0.20), Color::srgb(0.22, 0.62, 0.28)),
            MobKind::Skeleton => (Color::srgb(0.85, 0.85, 0.80), Color::srgb(0.92, 0.92, 0.88)),
            MobKind::Creeper => (Color::srgb(0.20, 0.72, 0.28), Color::srgb(0.12, 0.55, 0.18)),
            MobKind::Spider => (Color::srgb(0.18, 0.14, 0.16), Color::srgb(0.30, 0.08, 0.10)),
            MobKind::Enderman => (Color::srgb(0.05, 0.05, 0.08), Color::srgb(0.10, 0.10, 0.14)),
            MobKind::BossZombie => (Color::srgb(0.10, 0.32, 0.14), Color::srgb(0.16, 0.45, 0.20)),
        }
    }
}

/// Global game state: money, base health, wave number, selected tower.
#[derive(Resource)]
pub struct Game {
    pub emeralds: u32,
    pub base_hp: i32,
    pub max_base_hp: i32,
    pub wave: u32,
    pub game_over: bool,
    /// red flash energy 0..1 for the damage vignette (decays every frame)
    pub vignette: f32,
}

/// User settings, edited live by the settings screen (P key / Start button).
/// Graphics toggles take effect immediately; audio faders are read by the
/// audio module every frame.
#[derive(Resource, Clone)]
pub struct Settings {
    /// Camera orbit speed multiplier (right-drag / right stick).
    /// 1.0 was tuned way too hot for mouse deltas — 0.5 is the new default.
    pub mouse_sensitivity: f32,
    /// Zoom wheel speed multiplier (1.0 = legacy, 0.6 = new gentler default).
    pub zoom_sensitivity: f32,
    /// Flip vertical camera orbit.
    pub invert_y: bool,
    /// Screen-space ambient occlusion (contact shadows), toggled by removing
    /// the camera component in `apply_graphics_settings`.
    pub ssao: bool,
    /// Sun/moon shadow rendering, toggled per light in `apply_graphics_settings`.
    pub shadows: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mouse_sensitivity: 0.5,
            zoom_sensitivity: 0.6,
            invert_y: false,
            ssao: true,
            shadows: true,
        }
    }
}

impl Settings {
    /// Step a volume-style slider by `dir` (+1/-1), clamped 0..1.
    pub fn adjust(value: f32, dir: i32) -> f32 {
        (value + dir as f32 * 0.1).clamp(0.0, 1.0)
    }

    /// Step sensitivity by 0.1, clamped 0.2..2.5.
    pub fn adjust_sensitivity(value: f32, dir: i32) -> f32 {
        (value + dir as f32 * 0.1).clamp(0.2, 2.5)
    }
}

impl Default for Game {
    fn default() -> Self {
        Self {
            emeralds: 150,
            base_hp: 20,
            max_base_hp: 20,
            wave: 1,
            game_over: false,
            vignette: 0.0,
        }
    }
}

/// Tiles the player may not build on (path, decorations, base).
#[derive(Resource, Default)]
pub struct Blocked(pub HashSet<(i32, i32)>);

/// Per-lane world-space waypoints. Each lane is a Vec of points.
#[derive(Resource, Clone)]
pub struct Waypoints(pub Vec<Vec<Vec3>>);

/// Which lane a mob marches along.
#[derive(Component)]
pub struct LaneId(pub usize);

/// Mob is on fire (blaze tower) — damage over time.
#[derive(Component)]
pub struct Burning {
    pub dps: f32,
    pub total: Timer,
    pub poof: Timer,
}

/// Shared cube mesh for everything blocky.
#[derive(Resource, Clone)]
pub struct CubeMesh(pub Handle<Mesh>);

// ---------- markers ----------

#[derive(Component)]
pub struct Mob {
    pub kind: MobKind,
    pub hp: f32,
    pub max_hp: f32,
    pub speed: f32,
    pub reward: u32,
    pub damage: i32,
}

/// Index of the waypoint the mob is currently walking toward.
#[derive(Component)]
pub struct PathIdx(pub usize);

/// Mob was hit by a snow golem — slowed while the timer runs.
#[derive(Component)]
pub struct Frozen(pub Timer);

/// Per-mob random lane offset so monsters don't walk in single file.
#[derive(Component)]
pub struct LaneOffset(pub f32);

/// Creeper body block — strobes white while its fuse is lit.
#[derive(Component)]
pub struct FuseBody;

/// Per-mob random phase so walk cycles aren't synchronized.
#[derive(Component)]
pub struct WalkSeed(pub f32);

/// An animated limb: pivot entity with the mesh hanging below it.
#[derive(Component)]
pub struct Limb {
    /// phase offset (PI for opposite swing)
    pub phase: f32,
    /// swing amplitude in radians
    pub amp: f32,
    /// rest pose rotation.x (e.g. zombie arms point forward)
    pub base_x: f32,
    /// rest pose rotation.z (spider legs splay outward)
    pub base_z: f32,
}

/// The rotatable top block of a tower that aims at targets.
#[derive(Component)]
pub struct TowerHead;

/// Blaze tower: small fire cube orbiting the head (animated in tower_flair).
#[derive(Component)]
pub struct OrbitFlame {
    /// angle offset around the orbit
    pub phase: f32,
}

/// Ender crystal: the floating purple core (spins + bobs in tower_flair).
#[derive(Component)]
pub struct CrystalCore;

/// Recoil state for a tower head: kicks back on fire, springs forward.
#[derive(Component)]
pub struct Recoil {
    /// 0 = rest, 1 = fully kicked back
    pub kick: f32,
}

/// Floating star/medal above a tower: one per upgrade level beyond 1.
#[derive(Component)]
pub struct LevelBadge {
    /// which level this badge marks (2 or 3)
    pub level: u32,
}

/// Little green bar above a mob's head.
#[derive(Component)]
pub struct Particle {
    pub velocity: Vec3,
    pub timer: Timer,
    pub mat: Handle<StandardMaterial>,
}

/// Endermen blink forward every few seconds.
#[derive(Component)]
pub struct Teleport(pub Timer);

/// A tower built by the player.
#[derive(Component)]
pub struct Tower {
    pub kind: super::towers::TowerKind,
    pub cooldown: Timer,
    pub level: u32,
}

/// An arrow / snowball / TNT / fireball flying toward a mob.
#[derive(Component)]
pub struct Projectile {
    pub target: Entity,
    pub speed: f32,
    pub damage: f32,
    pub splash: f32,
    /// vertical arc height (0 = flies straight)
    pub arc: f32,
    /// launch position, for computing the arc
    pub start: Vec3,
    /// total horizontal distance at launch
    pub start_dist: f32,
    /// snowball: freeze (slow + blue tint) the target for this many seconds
    pub freeze: f32,
    pub style: ProjStyle,
}

/// Visual/mechanical style of a projectile: drives mesh, trail and hit fx.
#[derive(Clone, Copy, PartialEq)]
pub enum ProjStyle {
    /// thin wooden arrow, points along its velocity
    Arrow,
    /// white snowball: small hit + chills the target blue
    Snow,
    /// a real TNT block on a high arc, big visible explosion
    Tnt,
    /// blazing fireball: sets the target on fire
    Fire,
}

/// Camera control rig: orbits `focus` at `dist`, `yaw`/`pitch` in radians.
/// `yaw`/`pitch`/`dist` are the *rendered* values; input drives the `target_*`
/// twins and the rendered values chase them every frame (exponential smoothing)
/// so mouse look and zoom feel fluid instead of steppy.
/// Also carries screen-shake state, decayed in `camera_follow`.
#[derive(Resource)]
pub struct CameraRig {
    pub focus: Vec3,
    pub dist: f32,
    pub yaw: f32,
    pub pitch: f32,
    /// input-driven zoom target; `dist` approaches it smoothly
    pub target_dist: f32,
    /// input-driven look targets; `yaw`/`pitch` approach them smoothly
    pub target_yaw: f32,
    pub target_pitch: f32,
    /// remaining shake energy (0 = still); triggers random offsets
    pub shake: f32,
}

impl CameraRig {
    /// Add `amount` seconds of shake energy (clamped).
    pub fn add_shake(&mut self, amount: f32) {
        self.shake = (self.shake + amount).clamp(0.0, 1.2);
    }
}

impl Default for CameraRig {
    fn default() -> Self {
        Self {
            focus: Vec3::new(0.0, 1.3, 0.0),
            dist: 11.0,
            yaw: 0.8,
            pitch: 0.55,
            target_dist: 11.0,
            target_yaw: 0.8,
            target_pitch: 0.55,
            shake: 0.0,
        }
    }
}

/// Red flash / vignette overlay when the base takes damage. Alpha driven by
/// `Game::vignette` (set in waves.rs on base hits, decayed in `update_hud`).
#[derive(Component)]
pub struct DamageVignette;

/// Translucent build-preview cube following the mouse.
#[derive(Component)]
pub struct BuildGhost;

/// Range circle shown around the build ghost.
#[derive(Component)]
pub struct RangeRing;

/// Little green bar above a mob's head.
#[derive(Component)]
pub struct HealthBar;

/// Decorative tree / flower / rock — blocks building but never moves.
#[derive(Component)]
pub struct Decoration;

/// The player's base at the end of the path.
#[derive(Component)]
pub struct Base;
