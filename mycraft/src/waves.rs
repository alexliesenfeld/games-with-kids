use crate::mobs::spawn_mob;
use crate::resources::*;
use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::prelude::*;
use rand::seq::SliceRandom;

#[derive(PartialEq, Clone, Copy)]
pub enum Phase {
    Intermission,
    Active,
}

#[derive(Resource)]
pub struct WaveState {
    pub phase: Phase,
    pub timer: Timer,
    pub spawn_timer: Timer,
    pub queue: Vec<MobKind>,
    pub announce: String,
    pub next_lane: usize,
}

impl Default for WaveState {
    fn default() -> Self {
        Self {
            phase: Phase::Intermission,
            timer: Timer::from_seconds(6.0, TimerMode::Once),
            spawn_timer: Timer::from_seconds(1.0, TimerMode::Repeating),
            queue: Vec::new(),
            announce: String::new(),
            next_lane: 0,
        }
    }
}

/// Which mobs attack in wave `n`. Gets nastier over time.
/// Playtest decision: real (exploding, green) creepers are rare — at most 1–2
/// per wave from wave 4 on — everything else is zombies/skeletons/spiders.
fn build_wave(n: u32) -> Vec<MobKind> {
    let count = 4 + n * 2;
    let mut kinds = Vec::new();
    for i in 0..count {
        let kind = if n >= 6 && i % 9 == 8 {
            MobKind::Enderman
        } else if n >= 6 && i == 0 {
            // one healer per wave from wave 6 — she keeps the others alive,
            // so she becomes a priority target
            MobKind::Witch
        } else if n >= 5 && i % 11 == 10 {
            // tanky armored bruiser
            MobKind::WitherSkeleton
        } else if n >= 3 && i % 7 == 6 {
            // splits into two fast slimelets on death
            MobKind::Slime
        } else if n >= 3 && i % 3 == 2 {
            MobKind::Spider
        } else if n >= 2 && i % 2 == 1 {
            MobKind::Skeleton
        } else {
            MobKind::Zombie
        };
        kinds.push(kind);
    }
    // max 1–2 real creepers per wave (they explode and wreck towers)
    let creepers = if n >= 8 { 2 } else if n >= 4 { 1 } else { 0 };
    for _ in 0..creepers {
        kinds.push(MobKind::Creeper);
    }
    if n % 5 == 0 {
        kinds.push(MobKind::BossZombie); // boss every 5th wave!
    }
    let mut rng = rand::rng();
    kinds.shuffle(&mut rng);
    kinds
}

fn wave_system(
    mut commands: Commands,
    time: Res<Time>,
    cube: Res<CubeMesh>,
    textures: Res<crate::textures::Textures>,
    hearts: Res<crate::textures::HeartMats>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    lib: Res<crate::audio::SoundLibrary>,
    mut game: ResMut<Game>,
    mut state: ResMut<WaveState>,
    mobs: Query<&Mob>,
    waypoints: Res<Waypoints>,
) {
    if game.game_over {
        return;
    }
    match state.phase {
        Phase::Intermission => {
            state.timer.tick(time.delta());
            let secs = state.timer.remaining_secs().ceil() as u32;
            state.announce = format!("Wave {} incoming in {}s...", game.wave, secs);
            if state.timer.just_finished() {
                state.queue = build_wave(game.wave);
                state.spawn_timer = Timer::from_seconds(
                    (1.3 - 0.06 * game.wave as f32).max(0.45),
                    TimerMode::Repeating,
                );
                state.phase = Phase::Active;
                state.announce = format!("Wave {} — defend!", game.wave);
                crate::audio::play(&mut commands, &lib.jingle_wave_start, 0.7, 1.0);
            }
        }
        Phase::Active => {
            // drip-feed mobs onto the lane
            state.spawn_timer.tick(time.delta());
            if state.spawn_timer.is_finished() {
                if let Some(kind) = state.queue.pop() {
                    let lane = state.next_lane;
                    state.next_lane = (state.next_lane + 1) % waypoints.0.len();
                    let wp = waypoints.0[lane][0];
                    spawn_mob(&mut commands, kind, lane, wp, game.wave, &cube, &textures, &hearts, &mut materials);
                    // no per-mob sound — the wave-start jingle is the only
                    // "enemies incoming" warning (per-mob got spammy)
                }
            }
            state.announce = format!(
                "Wave {} — {} monsters left",
                game.wave,
                state.queue.len() + mobs.iter().count()
            );
            // wave cleared when queue empty and lane empty
            if state.queue.is_empty() && mobs.iter().count() == 0 {
                let bonus = 20 + game.wave * 5;
                game.emeralds += bonus;
                game.wave += 1;
                state.phase = Phase::Intermission;
                state.timer = Timer::from_seconds(8.0, TimerMode::Once);
                state.announce = format!("Wave cleared! +{} emeralds", bonus);
                crate::audio::play(&mut commands, &lib.jingle_victory, 0.7, 1.0);
            }
        }
    }
}

/// Game over check + restart on R.
fn game_over(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    lib: Res<crate::audio::SoundLibrary>,
    mut game: ResMut<Game>,
    mut state: ResMut<WaveState>,
    mut selected: ResMut<crate::towers::SelectedTower>,
    mobs: Query<Entity, With<Mob>>,
    towers: Query<Entity, With<Tower>>,
    projectiles: Query<Entity, With<Projectile>>,
) {
    if game.base_hp <= 0 && !game.game_over {
        game.game_over = true;
        crate::audio::play(&mut commands, &lib.game_over, 0.8, 1.0);
        crate::audio::play(&mut commands, &lib.jingle_defeat, 0.8, 1.0);
    }
    let pad_restart = gamepads
        .iter()
        .any(|pad| pad.just_pressed(GamepadButton::Start));
    if game.game_over && (keys.just_pressed(KeyCode::KeyR) || pad_restart) {
        crate::audio::play(&mut commands, &lib.ui_confirm, 0.7, 1.0);
        for e in mobs.iter().chain(towers.iter()).chain(projectiles.iter()) {
            commands.entity(e).despawn();
        }
        *game = Game::default();
        *state = WaveState::default();
        selected.0 = None;
    }
}

/// Low base HP: a tense heartbeat thud so the player feels the danger.
fn low_hp_heartbeat(
    mut commands: Commands,
    time: Res<Time>,
    game: Res<Game>,
    lib: Res<crate::audio::SoundLibrary>,
    mut timer: ResMut<HeartbeatTimer>,
) {
    if game.game_over || game.base_hp > 5 || game.base_hp <= 0 {
        timer.0.reset();
        return;
    }
    timer.0.tick(time.delta());
    if timer.0.just_finished() {
        crate::audio::play(&mut commands, &lib.base_hit, 0.4, 0.55);
    }
}

#[derive(Resource)]
struct HeartbeatTimer(Timer);

impl Default for HeartbeatTimer {
    fn default() -> Self {
        Self(Timer::from_seconds(1.1, TimerMode::Repeating))
    }
}

pub struct WavePlugin;

impl Plugin for WavePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WaveState>()
            .init_resource::<HeartbeatTimer>()
            .add_systems(
                Update,
                (wave_system, game_over, low_hp_heartbeat)
                    .run_if(in_state(crate::menu::GameState::InGame)),
            );
    }
}
