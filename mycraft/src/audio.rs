//! Real, licensed (CC0) audio: Kenney.nl sample packs in `assets/sounds/`.
//!
//! Architecture (HANDOFF.md §3b):
//! - [`SoundLibrary`] — one `Handle<AudioSource>` per logical sound, plus variant
//!   arrays (e.g. five snow footsteps) so repeated plays rotate takes and get
//!   randomized pitch/volume — no two hits sound identical.
//! - [`AudioSettings`] — master/music/sfx/ui faders. Bevy 0.18 has no built-in
//!   channel API (it was removed in 0.17), so we mix the engine-idiomatic way:
//!   the *caller* declares the channel (UI sounds are non-spatial + `UiTag`,
//!   jingles are music-channel), and [`spawn_oneshot`] bakes the channel
//!   multiplier into the spawned volume. Long-lived sinks (music bed) are
//!   re-scaled live by [`apply_channel_volumes`].
//! - [`play()`] / [`play_at()`] / [`play_variants()`] — one-shot helpers.
//!   `play_at` uses spatial audio (`PlaybackSettings::with_spatial(true)` +
//!   the `SpatialListener` on the camera) so tower shots/explosions pan and
//!   attenuate with the camera.
//!
//! Licenses: every file under `assets/sounds/` is Creative Commons Zero (CC0)
//! (Kenney.nl), see `assets/sounds/LICENSE-KENNEY-CC0.txt`. Safe for a
//! commercial release; credit is appreciated but not required.

use bevy::audio::{AudioSink, AudioSinkPlayback, Volume};
use bevy::prelude::*;
use rand::RngExt;

// ---------------------------------------------------------------------------
// Channel model & settings
// ---------------------------------------------------------------------------

/// Mixing channel for a one-shot. Decides which fader scales its volume.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Channel {
    /// Jingles / future music bed.
    Music,
    /// Gameplay sounds (shots, impacts, coins…).
    Sfx,
    /// Menu sounds.
    Ui,
}

/// User-facing audio settings. The settings screen (menu flow, §3c) will read
/// and write these; fader changes apply to the next one-shots immediately and
/// to the music bed live.
#[derive(Resource, Clone, Debug)]
pub struct AudioSettings {
    /// Global fader applied to all channels.
    pub master: f32,
    pub music: f32,
    pub sfx: f32,
    pub ui: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            master: 1.0,
            music: 0.65,
            sfx: 0.9,
            ui: 0.8,
        }
    }
}

impl AudioSettings {
    #[inline]
    fn multiplier(&self, channel: Channel) -> f32 {
        let ch = match channel {
            Channel::Music => self.music,
            Channel::Sfx => self.sfx,
            Channel::Ui => self.ui,
        };
        self.master * ch
    }
}

/// Tag for the looping music bed entity (long-lived, live-faded).
#[derive(Component)]
pub struct MusicTag;

// ---------------------------------------------------------------------------
// Per-sound mix data
// ---------------------------------------------------------------------------

/// Per-sound relative loudness, tuned by ear against the mix.
fn base_volume(tag: &str) -> f32 {
    match tag {
        // loud, attention-grabbing
        "explosion_big" | "cannon_fire" => 1.0,
        "explosion" | "explosion_crunch" => 0.9,
        "jingle_wave_start" | "jingle_victory" | "jingle_defeat" | "game_over" => 0.8,
        // mid
        "build_place" | "upgrade" | "powerup" | "mob_spawn" | "laser_heavy" => 0.7,
        "sword_hit" | "mob_death" | "base_hit" | "shield_hit" | "tower_sell" => 0.65,
        "coins" | "sell_refund" | "arrow_hit" | "hit_light" => 0.55,
        "laser_light" | "laser_small" | "enderman_teleport" | "pick_tower" => 0.5,
        // ui
        "ui_click" | "ui_rollover" | "ui_confirm" | "ui_error" => 0.6,
        // footsteps and anything unnamed sit in the background
        _ => 0.5,
    }
}

fn channel_of(tag: &str) -> Channel {
    match tag {
        "jingle_wave_start" | "jingle_victory" => Channel::Music,
        "ui_click" | "ui_rollover" | "ui_confirm" | "ui_error" => Channel::Ui,
        _ => Channel::Sfx,
    }
}

// ---------------------------------------------------------------------------
// Sound library
// ---------------------------------------------------------------------------

/// Logical sounds loaded from `assets/sounds/`. Variant arrays hold extra takes
/// of the same sound (footsteps, lasers) for rotation + pitch randomization.
///
/// `sword_hit`, `laser_variants` and `upgrade` are loaded for upcoming triggers
/// (melee mobs, per-crystal laser variety, panel stings) — kept ready so adding
/// them is a one-liner. Remove if never used.
#[allow(dead_code)]
#[derive(Resource, Clone)]
pub struct SoundLibrary {
    // combat
    pub arrow_hit: Handle<AudioSource>,
    pub sword_hit: Handle<AudioSource>,
    pub hit_light: Handle<AudioSource>,
    pub mob_death: Handle<AudioSource>,
    pub mob_spawn: Handle<AudioSource>,
    pub base_hit: Handle<AudioSource>,
    pub shield_hit: Handle<AudioSource>,
    // towers
    pub cannon_fire: Handle<AudioSource>,
    pub explosion: Handle<AudioSource>,
    pub explosion_big: Handle<AudioSource>,
    pub explosion_crunch: Handle<AudioSource>,
    pub laser_light: Handle<AudioSource>,
    pub laser_heavy: Handle<AudioSource>,
    pub laser_small: Handle<AudioSource>,
    pub laser_variants: Vec<Handle<AudioSource>>,
    pub powerup: Handle<AudioSource>,
    pub enderman_teleport: Handle<AudioSource>,
    // economy / build
    pub build_place: Handle<AudioSource>,
    pub tower_sell: Handle<AudioSource>,
    pub coins: Handle<AudioSource>,
    pub sell_refund: Handle<AudioSource>,
    pub upgrade: Handle<AudioSource>,
    pub pick_tower: Handle<AudioSource>,
    // stingers
    pub jingle_wave_start: Handle<AudioSource>,
    pub jingle_victory: Handle<AudioSource>,
    pub jingle_defeat: Handle<AudioSource>,
    pub game_over: Handle<AudioSource>,
    // ui
    pub ui_click: Handle<AudioSource>,
    pub ui_rollover: Handle<AudioSource>,
    pub ui_confirm: Handle<AudioSource>,
    pub ui_error: Handle<AudioSource>,
    // player
    pub footstep_snow: Vec<Handle<AudioSource>>,
    pub footstep_grass: Vec<Handle<AudioSource>>,
}

fn load_library(server: &AssetServer) -> SoundLibrary {
    // All samples are WAV (PCM) — see start_music() note on why not OGG.
    let h = |name: &str| server.load(format!("sounds/{name}.wav"));
    let hs = |names: &[&str]| -> Vec<Handle<AudioSource>> {
        names.iter().map(|n| h(n)).collect()
    };
    SoundLibrary {
        arrow_hit: h("arrow_hit"),
        sword_hit: h("sword_hit"),
        hit_light: h("hit_light"),
        mob_death: h("mob_death"),
        mob_spawn: h("mob_spawn"),
        base_hit: h("base_hit"),
        shield_hit: h("shield_hit"),
        cannon_fire: h("cannon_fire"),
        explosion: h("explosion"),
        explosion_big: h("explosion_big"),
        explosion_crunch: h("explosion_crunch"),
        laser_light: h("laser_light"),
        laser_heavy: h("laser_heavy"),
        laser_small: h("laser_small"),
        laser_variants: hs(&["laser_small", "laser_light", "laser_heavy"]),
        powerup: h("powerup"),
        enderman_teleport: h("enderman_teleport"),
        build_place: h("build_place"),
        tower_sell: h("tower_sell"),
        coins: h("coins"),
        sell_refund: h("sell_refund"),
        upgrade: h("upgrade"),
        pick_tower: h("pick_tower"),
        jingle_wave_start: h("jingle_wave_start"),
        jingle_victory: h("jingle_victory"),
        jingle_defeat: h("jingle_defeat"),
        game_over: h("game_over"),
        ui_click: h("ui_click"),
        ui_rollover: h("ui_rollover"),
        ui_confirm: h("ui_confirm"),
        ui_error: h("ui_error"),
        footstep_snow: hs(&[
            "source_packs/footstep_snow_000",
            "source_packs/footstep_snow_001",
            "source_packs/footstep_snow_002",
            "source_packs/footstep_snow_003",
            "source_packs/footstep_snow_004",
        ]),
        footstep_grass: hs(&[
            "source_packs/footstep_grass_000",
            "source_packs/footstep_grass_001",
            "source_packs/footstep_grass_002",
            "source_packs/footstep_grass_003",
            "source_packs/footstep_grass_004",
        ]),
    }
}

/// Load all sounds at startup. Asset loads are lazy & async — a one-shot fired
/// before its file finished loading simply plays a beat later, which is fine
/// for a tower defense.
fn setup_library(mut commands: Commands, server: Res<AssetServer>) {
    let lib = load_library(&server);
    commands.insert_resource(lib);
    commands.init_resource::<AudioSettings>();
}

// ---------------------------------------------------------------------------
// Playback helpers
// ---------------------------------------------------------------------------

/// Fire a global (non-spatial) one-shot, e.g. UI, coins, jingles.
/// `vol` is relative (1.0 = full), multiplied by the sound's mix volume.
pub fn play(commands: &mut Commands, sfx: &Handle<AudioSource>, vol: f32, speed: f32) {
    spawn_oneshot(commands, sfx, None, vol, speed);
}

/// Fire a spatial one-shot at `pos` — pans and attenuates relative to the
/// camera's `SpatialListener`. Use for tower shots, impacts, explosions.
pub fn play_at(
    commands: &mut Commands,
    sfx: &Handle<AudioSource>,
    pos: Vec3,
    vol: f32,
    speed: f32,
) {
    spawn_oneshot(commands, sfx, Some(pos), vol, speed);
}

/// Rotate through `handles` with randomized take + pitch/volume jitter.
/// Optional `pos` makes it spatial (footsteps around Steve, etc.).
pub fn play_variants(
    commands: &mut Commands,
    handles: &[Handle<AudioSource>],
    pos: Option<Vec3>,
    vol: f32,
    base_speed: f32,
) {
    if handles.is_empty() {
        return;
    }
    let mut rng = rand::rng();
    let h = &handles[rng.random_range(0..handles.len())];
    let speed = base_speed * rng.random_range(0.94..1.06);
    let vol = vol * rng.random_range(0.9..1.0);
    spawn_oneshot(commands, h, pos, vol, speed);
}

/// The single spawn path for every one-shot in the game.
///
/// Channel + base volume are derived from the asset's file stem (`coins`,
/// `ui_click`, …), so adding a new sound requires zero mix bookkeeping.
/// `PlaybackSettings::DESPAWN` cleans the entity up when playback ends.
#[cfg_attr(target_family = "wasm", allow(unused_variables))]
fn spawn_oneshot(
    commands: &mut Commands,
    handle: &Handle<AudioSource>,
    pos: Option<Vec3>,
    vol: f32,
    speed: f32,
) {
    let tag = handle
        .path()
        .and_then(|p| p.path().file_stem())
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let channel = channel_of(tag);
    let settings = settings_cache::get();
    let v = base_volume(tag) * vol * settings.multiplier(channel);

    // Browser: rodio has no wasm output — route through Web Audio instead.
    // (spatial panning is approximated as plain volume for now)
    #[cfg(target_family = "wasm")]
    {
        let path = handle
            .path()
            .map(|p| p.path().to_string_lossy().to_string())
            .unwrap_or_default();
        crate::audio_web::play(&path, v, speed, false);
        let _ = pos;
        return;
    }

    #[cfg(not(target_family = "wasm"))]
    {
        let mut entity = commands.spawn((
            AudioPlayer::new(handle.clone()),
            PlaybackSettings::DESPAWN
                .with_volume(Volume::Linear(v))
                .with_speed(speed),
        ));
        if let Some(pos) = pos {
            // Spatial one-shot: a Transform (GlobalTransform auto-added) marks the
            // emitter; `with_spatial(true)` routes it through the camera listener.
            entity.insert((
                Transform::from_translation(pos),
                PlaybackSettings::DESPAWN
                    .with_volume(Volume::Linear(v))
                    .with_speed(speed)
                    .with_spatial(true),
            ));
        }
    }
}

/// Cached `AudioSettings` so the free-function helpers can see the faders
/// without threading a `Res` through every call site. Kept in sync each frame
/// by [`sync_settings_cache`]; the settings screen doesn't exist yet, so the
/// values are currently constant.
mod settings_cache {
    use super::AudioSettings;
    use std::sync::atomic::{AtomicU64, Ordering};

    // Pack the four f32 faders into 256 bits? No — 4×f32 = 128 bits; use two u64s.
    static LO: AtomicU64 = AtomicU64::new(0);
    static HI: AtomicU64 = AtomicU64::new(0);

    fn pack(s: &AudioSettings) -> (u64, u64) {
        let f = |v: f32| v.to_bits() as u64;
        (f(s.master) | (f(s.music) << 32), f(s.sfx) | (f(s.ui) << 32))
    }

    fn unpack(lo: u64, hi: u64) -> AudioSettings {
        let bits = |w: u64, shift: u32| f32::from_bits((w >> shift) as u32);
        AudioSettings {
            master: bits(lo, 0),
            music: bits(lo, 32),
            sfx: bits(hi, 0),
            ui: bits(hi, 32),
        }
    }

    pub fn set(s: &AudioSettings) {
        let (lo, hi) = pack(s);
        LO.store(lo, Ordering::Relaxed);
        HI.store(hi, Ordering::Relaxed);
    }

    pub fn get() -> AudioSettings {
        unpack(LO.load(Ordering::Relaxed), HI.load(Ordering::Relaxed))
    }
}

/// Mirror `AudioSettings` into the lock-free cache used by the play helpers.
fn sync_settings_cache(settings: Res<AudioSettings>) {
    if settings.is_changed() {
        settings_cache::set(&settings);
    }
}

// ---------------------------------------------------------------------------
// Music bed
// ---------------------------------------------------------------------------

/// Which looping track the music bed is on. Drives crossfades.
#[derive(Resource, Clone, Copy, PartialEq, Debug, Default)]
pub enum MusicTrack {
    /// None started yet.
    #[default]
    None,
    /// Calm/mysterious loop — menus, between-wave calm.
    Menu,
    /// Combat music: entry `n` of [`BATTLE_PLAYLIST`].
    Battle(usize),
}

/// Battle music (CC0 "Abstraction" loops, see assets/music/LICENSE-…). The
/// music director rotates through it — a new melody every 1–2 minutes
/// (playtest: one 28 s loop for the whole game got monotonous). Each track
/// loops seamlessly until its turn is over.
pub const BATTLE_PLAYLIST: [&str; 5] = [
    "music/battle_loop",
    "music/battle_what_a_view",
    "music/battle_mysterious_traveler",
    "music/battle_coral_reef",
    "music/battle_hope_of_rain",
];

/// Volume envelope of the current track (for crossfading).
#[derive(Component)]
pub struct MusicFade {
    /// target linear volume; approached at `fade_speed` per second
    pub target: f32,
    /// current linear volume
    pub current: f32,
    /// volume units per second
    pub fade_speed: f32,
}

/// Start (or switch) the looping music bed with a crossfade. Spawning a new
/// track fades it in while `music_fade_out` fades the old one and despawns it.
#[cfg_attr(target_family = "wasm", allow(unused_variables))]
pub fn start_music(commands: &mut Commands, server: &AssetServer, track: MusicTrack) {
    let file = match track {
        MusicTrack::None => return,
        MusicTrack::Menu => "music/menu_loop",
        MusicTrack::Battle(n) => BATTLE_PLAYLIST[n % BATTLE_PLAYLIST.len()],
    };
    // Browser: Web Audio looping source (the JS side stops the previous track)
    #[cfg(target_family = "wasm")]
    {
        let settings = settings_cache::get();
        crate::audio_web::play(
            &format!("{file}.wav"),
            settings.multiplier(Channel::Music),
            1.0,
            true,
        );
        return;
    }
    #[cfg(not(target_family = "wasm"))]
    {
        commands.spawn((
            // WAV (PCM), not OGG: Vorbis decoding per-sample inside rodio's realtime
            // callback caused audible stutter at startup. PCM = trivial memcpy.
            AudioPlayer::new(server.load(format!("{file}.wav"))),
            PlaybackSettings::LOOP,
            MusicTag,
            MusicFade {
                target: 1.0,
                current: 0.0,
                fade_speed: 0.8,
            },
        ));
    }
}

/// Fade out and despawn every currently playing music entity.
pub fn music_fade_out(commands: &mut Commands, music: &Query<(Entity, &MusicFade)>) {
    for (e, fade) in music.iter() {
        // will be despawned by the fade system once silent
        commands.entity(e).insert(MusicFade {
            target: 0.0,
            current: fade.current,
            fade_speed: 1.2,
        });
    }
}

/// Approach each track's target volume; despawn silent fading-out tracks.
fn music_fade_tick(
    mut commands: Commands,
    time: Res<Time>,
    mut music: Query<(Entity, &mut AudioSink, &mut MusicFade)>,
) {
    for (e, mut sink, mut fade) in music.iter_mut() {
        let delta = fade.target - fade.current;
        let step = fade.fade_speed * time.delta_secs();
        fade.current = if delta.abs() <= step {
            fade.target
        } else {
            fade.current + step * delta.signum()
        };
        sink.set_volume(Volume::Linear(fade.current));
        if fade.target == 0.0 && fade.current == 0.0 {
            commands.entity(e).despawn();
        }
    }
}

/// Re-scale long-lived sinks when the user moves a fader. One-shots bake their
/// channel multiplier at spawn; the music bed can outlive several fader moves,
/// so it gets applied live here.
fn apply_channel_volumes(
    settings: Res<AudioSettings>,
    mut music: Query<&mut AudioSink, With<MusicTag>>,
) {
    if !settings.is_changed() {
        return;
    }
    for mut sink in music.iter_mut() {
        let v = settings.multiplier(Channel::Music);
        sink.set_volume(Volume::Linear(v));
    }
}

// ---------------------------------------------------------------------------
// Plugin
// ---------------------------------------------------------------------------

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        // Rodio's spatial gain falls off as 1/distance² with *scaled* world
        // units. At the default scale of 1.0, a tower 15 units from the camera
        // plays at 1/225 volume — effectively silent, which is why gameplay
        // SFX "didn't exist". Compress world space so typical camera→action
        // distances (5–25 units) land near the 1.0 gain cap with a gentle roll.
        app.insert_resource(bevy::audio::DefaultSpatialScale(
            bevy::audio::SpatialScale::new(0.12),
        ));
        app.init_resource::<MusicTrack>()
            .add_systems(Startup, setup_library)
            .add_systems(
                Update,
                (
                    sync_settings_cache,
                    apply_channel_volumes,
                    music_fade_tick,
                ),
            );
    }
}
