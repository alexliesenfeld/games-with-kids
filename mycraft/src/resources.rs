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
    /// Bouncy green jelly cube — splits into two Slimelets on death.
    Slime,
    /// The small half of a split slime: quick, weak.
    Slimelet,
    /// Armored black skeleton — slow, tanky, hits hard.
    WitherSkeleton,
    /// Healer: pulses a purple aura that heals nearby mobs.
    Witch,
}

impl MobKind {
    /// (hp, speed, reward emeralds, base damage, visual scale)
    /// Visual scale multiplies the Minecraft-pixel model (mobs.rs): 1.0 is
    /// Steve-sized; endermen get their height from their long limbs.
    /// Playtest: all mobs got +30% HP, then ×4 (2026-11-29 — towers fire at
    /// their real rate since the reload-timer fix). Hearts show HP as a
    /// fraction of max, so every mob still shows 3 hearts.
    pub fn stats(self) -> (f32, f32, u32, i32, f32) {
        match self {
            MobKind::Zombie => (156.0, 1.2, 5, 1, 1.0),
            MobKind::Skeleton => (104.0, 1.8, 4, 1, 1.0),
            MobKind::Creeper => (132.0, 1.5, 8, 4, 1.0),
            MobKind::Spider => (116.0, 2.2, 6, 1, 1.0),
            MobKind::Enderman => (312.0, 1.6, 12, 2, 1.0),
            MobKind::BossZombie => (1144.0, 0.8, 30, 6, 1.8),
            MobKind::Slime => (184.0, 0.75, 6, 2, 1.1),
            MobKind::Slimelet => (52.0, 1.7, 2, 1, 0.55),
            MobKind::WitherSkeleton => (340.0, 1.0, 10, 3, 1.3),
            MobKind::Witch => (240.0, 0.9, 12, 2, 1.0),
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
            // slime jelly: translucent outer, brighter core
            MobKind::Slime => (Color::srgb(0.36, 0.78, 0.36), Color::srgb(0.5, 0.95, 0.5)),
            MobKind::Slimelet => (Color::srgb(0.42, 0.85, 0.42), Color::srgb(0.55, 1.0, 0.55)),
            MobKind::WitherSkeleton => (Color::srgb(0.13, 0.11, 0.11), Color::srgb(0.18, 0.15, 0.15)),
            MobKind::Witch => (Color::srgb(0.32, 0.18, 0.52), Color::srgb(0.45, 0.62, 0.35)),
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
    /// Points earned for kills this run (see mobs.rs: kill = mob max_hp).
    pub score: u32,
    pub game_over: bool,
    /// red flash energy 0..1 for the damage vignette (decays every frame)
    pub vignette: f32,
}

/// User wants the game in fullscreen — toggled by the menu checkbox and the
/// F key (the checkbox shows this state; applied via main.rs
/// `apply_fullscreen` / the desktop window-mode sync).
#[derive(Resource, Default)]
pub struct FullscreenPref(pub bool);

/// User settings, edited live by the settings screen (P key / Start button).
/// Graphics toggles take effect immediately; audio faders are read by the
/// audio module every frame.
#[derive(Resource, Clone)]
pub struct Settings {    /// Camera orbit speed multiplier (right-drag / right stick).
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
    /// 3D render resolution budget: 0 = Low, 1 = Medium, 2 = High (see
    /// `render_scale.rs`; the HUD always renders at full resolution).
    pub resolution: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mouse_sensitivity: 0.5,
            zoom_sensitivity: 0.6,
            invert_y: false,
            // WebGL2 fallback can't run SSAO — default it off in the browser;
            // native keeps full contact shadows.
            // (MYCRAFT_SSAO=0 / MYCRAFT_SHADOWS=0: A/B perf measurements)
            ssao: !cfg!(target_family = "wasm") && std::env::var("MYCRAFT_SSAO").map_or(true, |v| v != "0"),
            shadows: std::env::var("MYCRAFT_SHADOWS").map_or(true, |v| v != "0"),
            resolution: 2,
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
            // enough for the cheapest tower + a buffer so the first build
            // never feels locked out
            emeralds: 200,
            base_hp: 20,
            max_base_hp: 20,
            wave: 1,
            score: 0,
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

/// A tower's turret: the yaw pivot on top of the (static) tower body. Only
/// rotates around Y — buildings never tilt.
#[derive(Component)]
pub struct TowerHead;

/// The weapon on a tower's turret: the pitch pivot (child of `TowerHead`).
/// `muzzle` is where shots leave, in this pivot's local space; `rest` is the
/// pivot's resting local position (recoil kicks back from it).
#[derive(Component)]
pub struct TowerBarrel {
    pub muzzle: Vec3,
    pub rest: Vec3,
}

/// Direct links from a tower root to its turret pivots, so systems don't
/// have to walk the hierarchy every frame.
#[derive(Component)]
pub struct TowerRig {
    pub head: Entity,
    pub barrel: Entity,
}

/// Blaze tower: small fire cube orbiting the head (animated in tower_flair).
#[derive(Component)]
pub struct OrbitFlame {
    /// angle offset around the orbit
    pub phase: f32,
}

/// Ender crystal: the floating purple core (spins + bobs in tower_flair).
#[derive(Component)]
pub struct CrystalCore;

/// Recoil state for a tower weapon: kicks back on fire, springs forward.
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

/// A cube particle (debris, sparks, embers, smoke).
#[derive(Component)]
pub struct Particle {
    pub velocity: Vec3,
    pub timer: Timer,
    /// angular velocity (rad/s) — debris spins as it flies
    pub spin: Vec3,
    /// gravity multiplier (1 = normal, 0 = floaty smoke, negative = rises)
    pub gravity: f32,
    /// horizontal drag per second
    pub drag: f32,
}

/// One-shot screen shake request: consumed by the camera each frame.
#[derive(Component)]
pub struct ShakeFx(pub f32);

/// A mob flashes white when hit (timer runs down, then normal colors return).
#[derive(Component)]
pub struct HitFlash(pub Timer);

/// A dying mob: shrinks + sinks into the ground, then despawns.
#[derive(Component)]
pub struct Dying(pub Timer);

/// A freshly spawned mob / tower pops in with a scale bounce.
#[derive(Component)]
pub struct SpawnPop(pub Timer);

/// A freshly built tower pops in with a scale bounce (root scale animation).
#[derive(Component)]
pub struct BuildPop(pub Timer);

/// Endermen blink forward every few seconds — but only `left` times: they
/// chain-blinked across whole lanes and towers couldn't catch them.
#[derive(Component)]
pub struct Teleport {
    pub timer: Timer,
    pub left: u8,
}

/// A tower built by the player. `hp` is damaged by creeper blasts; Steve can
/// repair it (panel button) when standing close.
#[derive(Component)]
pub struct Tower {
    pub kind: super::towers::TowerKind,
    pub cooldown: Timer,
    pub level: u32,
    pub hp: f32,
    pub max_hp: f32,
    /// Windup animation progress in seconds — builds while a target is in
    /// range and the cooldown is done; the shot fires when it reaches
    /// `windup_time(kind)`. Drives the per-kind draw/flex/glow animations.
    pub charge: f32,
    /// The mob this tower is engaging. Picked once per frame by
    /// `tower_targeting` and shared by aiming and shooting, so the turret
    /// always looks at exactly what it shoots.
    pub target: Option<Entity>,
    /// True once the weapon points along the planned launch direction —
    /// shots only release when aimed.
    pub on_target: bool,
}

/// While a tower is being upgraded by Steve it cannot shoot.
#[derive(Component)]
pub struct Upgrading {
    pub timer: Timer,
}

/// A tower scorched by a creeper blast: smokes/embers until repaired.
#[derive(Component)]
pub struct TowerBurning(pub Timer);

/// Brief stagger when a mob is hit by a projectile: pushes the mob
/// `distance` world units along `dir` over the timer (ease-out). Kept small —
/// a strong push let rapid-fire archers hold mobs in place.
#[derive(Component)]
pub struct Knockback {
    pub dir: Vec3,
    pub distance: f32,
    pub timer: Timer,
}

/// An arrow / snowball / TNT / fireball in flight. Flies a time-parametrized
/// ballistic path from `start` (the muzzle) to `end` (the predicted impact
/// point, re-aimed each frame while the target lives): monotonic progress,
/// no hovering or backtracking, and it always lands where it was aimed.
#[derive(Component)]
pub struct Projectile {
    pub target: Entity,
    pub damage: f32,
    pub splash: f32,
    /// snowball: freeze (slow + blue tint) the target for this many seconds
    pub freeze: f32,
    pub style: ProjStyle,
    /// launch position (the muzzle)
    pub start: Vec3,
    /// impact position
    pub end: Vec3,
    /// apex height of the arc above the straight start→end line (0 = straight)
    pub arc: f32,
    /// seconds flown / total flight time
    pub t: f32,
    pub dur: f32,
    /// accumulated tumble rotation (TNT blocks spin on their arc)
    pub tumble: f32,
    /// spawn scale — pulse effects multiply this (fireballs breathe)
    pub base_scale: Vec3,
    /// trail emission accumulator (trails emit by time, not per frame)
    pub trail: f32,
}

impl Projectile {
    /// Position along the flight path at progress `u` (0..1).
    pub fn point(&self, u: f32) -> Vec3 {
        self.start.lerp(self.end, u) + Vec3::Y * (4.0 * self.arc * u * (1.0 - u))
    }

    /// Flight direction (unnormalized) at progress `u`.
    pub fn heading(&self, u: f32) -> Vec3 {
        (self.end - self.start) + Vec3::Y * (4.0 * self.arc * (1.0 - 2.0 * u))
    }
}

/// Mob velocity on the ground (world units/s), written by `mob_movement` —
/// towers lead their shots with it.
#[derive(Component, Default)]
pub struct MobVelocity(pub Vec3);

/// Remaining path distance to the base, written by `mob_movement` — towers
/// target the mob that is furthest along ("first"), like every classic TD.
#[derive(Component, Default)]
pub struct PathProgress(pub f32);

/// Visual/mechanical style of a projectile: drives mesh, trail and hit fx.
#[derive(Clone, Copy, PartialEq, Debug)]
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

/// (Legacy single-cube build ghost — replaced by the full translucent tower
/// model `BuildGhostModel` in towers.rs.)
#[derive(Component)]
#[allow(dead_code)]
pub struct BuildGhost;

/// Range circle shown around the build ghost.
#[derive(Component)]
pub struct RangeRing;

/// Legacy green HP bar (replaced by 3 red hearts — see `Heart` in mobs.rs).
#[derive(Component)]
#[allow(dead_code)]
pub struct HealthBar;

/// One heart above a mob's head: full / half / empty by HP fraction.
#[derive(Component)]
pub struct Heart {
    /// 0 = leftmost … 2 = rightmost
    pub index: u32,
}

/// The player's base at the end of the path.
#[derive(Component)]
pub struct Base;
