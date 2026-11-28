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
fn build_wave(n: u32) -> Vec<MobKind> {
    let count = 4 + n * 2;
    let mut kinds = Vec::new();
    for i in 0..count {
        let kind = if n >= 6 && i % 9 == 8 {
            MobKind::Enderman
        } else if n >= 4 && i % 5 == 4 {
            MobKind::Creeper
        } else if n >= 3 && i % 3 == 2 {
            MobKind::Spider
        } else if n >= 2 && i % 2 == 1 {
            MobKind::Skeleton
        } else {
            MobKind::Zombie
        };
        kinds.push(kind);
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
                    spawn_mob(&mut commands, kind, lane, wp, &cube, &mut materials);
                    crate::audio::play_at(&mut commands, &lib.mob_spawn, wp, 0.5, 1.0);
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
        selected.0 = Some(crate::towers::TowerKind::Archer);
    }
}

pub struct WavePlugin;

impl Plugin for WavePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WaveState>()
            .add_systems(
                Update,
                (wave_system, game_over).run_if(in_state(crate::menu::GameState::InGame)),
            );
    }
}
