//! Main menu → game flow (HANDOFF §3c "main menu → game → pause").
//!
//! Bevy `States`-driven: the app boots into [`GameState::Menu`], which shows a
//! full-screen menu over a live view of the world; pressing Start (button,
//! click, keyboard, or gamepad) transitions to [`GameState::InGame`], which
//! enables every gameplay system. The settings screen remains available in
//! both states. Music: calm loop in the menu, battle loop during waves —
//! crossfaded by the audio module's `MusicTrack` resource.

use crate::audio::{self, MusicTrack};
use crate::resources::*;
use crate::textures::Textures;
use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::prelude::*;
use rand::RngExt;

/// High-level app state.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, States)]
pub enum GameState {
    /// Main menu overlay; gameplay systems paused.
    #[default]
    Menu,
    /// Full gameplay.
    InGame,
}

/// Root of the menu overlay UI.
#[derive(Component)]
struct MainMenu;

/// The big "PLAY" button.
#[derive(Component)]
struct PlayButton;

/// The menu's "Play in fullscreen" checkbox (label updated on toggle).
#[derive(Component)]
struct FullscreenBox;

/// Label text for the fullscreen checkbox at its current state.
fn fullscreen_label(on: bool) -> String {
    if on {
        "[ x ]  Play in fullscreen".to_string()
    } else {
        "[  ]  Play in fullscreen".to_string()
    }
}

/// Menu music controller: (re)start the calm menu loop whenever we're in the
/// menu and it isn't already playing. Sets `MusicTrack` so this runs once per
/// entry — previously it spawned a new loop EVERY FRAME while in the menu,
/// stacking hundreds of overlapping music players.
fn menu_on_enter(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut track: ResMut<MusicTrack>,
    music: Query<Entity, With<audio::MusicTag>>,
) {
    if *track != MusicTrack::Menu {
        for e in music.iter() {
            commands.entity(e).despawn();
        }
        audio::start_music(&mut commands, &server, MusicTrack::Menu);
        *track = MusicTrack::Menu;
    }
}

/// Build the menu overlay. Textures may not exist yet if we entered the state
/// during the first frame — retry next frame via `menu_setup_retry`.
fn menu_setup(mut commands: Commands, textures: Option<Res<Textures>>, fullscreen: Res<FullscreenPref>) {
    let Some(textures) = textures else {
        return; // Startup textures not built yet; OnEnter runs before them on boot
    };
    menu_build(&mut commands, &textures, &fullscreen);
}

/// The actual overlay builder, also used by the one-frame retry.
fn menu_build(commands: &mut Commands, textures: &Textures, fullscreen: &FullscreenPref) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(14.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.05, 0.09, 0.55)),
            Pickable::default(),
            MainMenu,
        ))
        .with_children(|p| {
            // title
            p.spawn(Node {
                margin: UiRect::bottom(Val::Px(24.0)),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(14.0),
                ..default()
            })
            .with_children(|t| {
                t.spawn((
                    ImageNode::new(textures.emerald_icon.clone()),
                    Node {
                        width: Val::Px(44.0),
                        height: Val::Px(44.0),
                        ..default()
                    },
                ));
                t.spawn(crate::ui::text_node(
                    "MYCRAFT DEFENSE".to_string(),
                    46.0,
                    crate::ui::ACCENT,
                ));
            });
            // subtitle
            p.spawn(crate::ui::text_node(
                "defend the fortress from the monster waves".to_string(),
                15.0,
                crate::ui::TEXT_DIM,
            ));
            // PLAY button
            p.spawn((
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(46.0), Val::Px(14.0)),
                    margin: UiRect::top(Val::Px(18.0)),
                    border_radius: BorderRadius::all(Val::Px(12.0)),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.15, 0.5, 0.3, 0.95)),
                PlayButton,
            ))
            .with_children(|b| {
                b.spawn(crate::ui::text_node(
                    "PLAY".to_string(),
                    24.0,
                    crate::ui::TEXT,
                ));
            })
            .observe(
                |click: On<Pointer<Click>>, mut next: ResMut<NextState<GameState>>,
                 mut commands: Commands, lib: Res<audio::SoundLibrary>| {
                    info!("menu: game started (PLAY clicked, {:?})", click.button);
                    next.set(GameState::InGame);
                    audio::play(&mut commands, &lib.ui_confirm, 0.8, 1.0);
                },
            )
            .observe(
                |_: On<Pointer<Over>>, mut bg: Query<&mut BackgroundColor, With<PlayButton>>,
                 mut commands: Commands, lib: Res<audio::SoundLibrary>| {
                    if let Ok(mut c) = bg.single_mut() {
                        c.0 = Color::srgba(0.2, 0.65, 0.38, 0.95);
                    }
                    audio::play(&mut commands, &lib.ui_rollover, 0.5, 1.1);
                },
            )
            .observe(
                |_: On<Pointer<Out>>, mut bg: Query<&mut BackgroundColor, With<PlayButton>>| {
                    if let Ok(mut c) = bg.single_mut() {
                        c.0 = Color::srgba(0.15, 0.5, 0.3, 0.95);
                    }
                },
            );
            // fullscreen checkbox
            p.spawn((
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                    border_radius: BorderRadius::all(Val::Px(8.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.12, 0.18, 0.28, 0.9)),
                FullscreenBox,
            ))
            .with_children(|b| {
                b.spawn((
                    crate::ui::text_node(fullscreen_label(fullscreen.0), 15.0, crate::ui::TEXT),
                    FullscreenBox,
                ));
            })
            .observe(
                |_: On<Pointer<Click>>,
                 mut pref: ResMut<FullscreenPref>,
                 mut text: Query<&mut Text, With<FullscreenBox>>,
                 mut commands: Commands,
                 lib: Res<audio::SoundLibrary>| {
                    pref.0 = !pref.0;
                    // apply inside the click gesture (browsers require user
                    // activation for the Fullscreen API)
                    crate::apply_fullscreen(pref.0);
                    if let Ok(mut t) = text.single_mut() {
                        t.0 = fullscreen_label(pref.0);
                    }
                    audio::play(&mut commands, &lib.ui_click, 0.6, 1.0);
                },
            );
            // hint
            p.spawn(crate::ui::text_node(
                "click PLAY  ·  press Enter  ·  or press Start on your gamepad".to_string(),
                13.0,
                crate::ui::TEXT_DIM,
            ));
        });
}

/// Start the game: keyboard (Enter/Space), gamepad Start, or the button.
fn menu_input(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut next: ResMut<NextState<GameState>>,
    mut commands: Commands,
    lib: Res<audio::SoundLibrary>,
) {
    let enter = keys.just_pressed(KeyCode::Enter);
    let space = keys.just_pressed(KeyCode::Space);
    let pad_start = gamepads
        .iter()
        .any(|pad| pad.just_pressed(GamepadButton::Start));
    if enter || space || pad_start {
        info!("menu: game started (enter={enter} space={space} gamepad start={pad_start})");
        next.set(GameState::InGame);
        audio::play(&mut commands, &lib.ui_confirm, 0.8, 1.0);
    }
}

/// Switch the music to the battle loop when the first wave becomes active.
/// Switch to battle music when the first wave marches, then rotate through
/// the battle playlist: a crossfade to the next melody every 1–2 minutes.
fn music_director(
    mut commands: Commands,
    time: Res<Time>,
    server: Res<AssetServer>,
    wave: Res<crate::waves::WaveState>,
    game: Res<Game>,
    mut track: ResMut<MusicTrack>,
    music: Query<(Entity, &audio::MusicFade)>,
    mut next_switch: Local<f32>,
) {
    if game.game_over {
        return;
    }
    let next = match *track {
        // battle: when mobs are actually marching (random first track)
        MusicTrack::Menu | MusicTrack::None if wave.phase == crate::waves::Phase::Active => {
            rand::rng().random_range(0..audio::BATTLE_PLAYLIST.len())
        }
        MusicTrack::Battle(n) => {
            *next_switch -= time.delta_secs();
            if *next_switch > 0.0 {
                return;
            }
            (n + 1) % audio::BATTLE_PLAYLIST.len()
        }
        _ => return,
    };
    // crossfade: the old track fades out while the new one fades in
    audio::music_fade_out(&mut commands, &music);
    audio::start_music(&mut commands, &server, MusicTrack::Battle(next));
    *track = MusicTrack::Battle(next);
    *next_switch = rand::rng().random_range(60.0..120.0);
    info!("music: {} for {:.0} s", audio::BATTLE_PLAYLIST[next], *next_switch);
}

/// Remove the menu overlay when leaving the menu state.
fn menu_on_exit(mut commands: Commands, menu: Query<Entity, With<MainMenu>>) {
    for e in menu.iter() {
        commands.entity(e).despawn();
    }
}

/// One-frame retry: on boot, `OnEnter(Menu)` can run before Startup textures
/// exist. If we're in the menu but no overlay exists yet, build it now.
fn menu_setup_retry(
    mut commands: Commands,
    textures: Option<Res<Textures>>,
    fullscreen: Res<FullscreenPref>,
    menu: Query<(), With<MainMenu>>,
) {
    let Some(textures) = textures else {
        return;
    };
    if menu.is_empty() {
        menu_build(&mut commands, &textures, &fullscreen);
    }
}

/// Restart from game-over returns to the menu (fresh start, plays calm loop).
fn game_over_to_menu(
    game: Res<Game>,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut next: ResMut<NextState<GameState>>,
) {
    if !game.game_over {
        return;
    }
    let restart = keys.just_pressed(KeyCode::KeyR)
        || gamepads
            .iter()
            .any(|pad| pad.just_pressed(GamepadButton::Start));
    if restart {
        next.set(GameState::Menu);
        // full reset happens in waves::game_over; music switches back in Menu
    }
}

/// Return to the menu also resets the run so "PLAY" starts a fresh game.
#[allow(clippy::too_many_arguments)]
fn reset_on_menu_enter(
    mut game: ResMut<Game>,
    mut state: ResMut<crate::waves::WaveState>,
    mut selected: ResMut<crate::towers::SelectedTower>,
    mut selected_entity: ResMut<crate::towers::SelectedTowerEntity>,
    mut tod: ResMut<crate::sky::TimeOfDay>,
    mut player: Query<&mut Transform, With<crate::player::Player>>,
    mobs: Query<Entity, With<Mob>>,
    towers: Query<Entity, With<Tower>>,
    projectiles: Query<Entity, With<Projectile>>,
    mut commands: Commands,
) {
    for e in mobs.iter().chain(towers.iter()).chain(projectiles.iter()) {
        commands.entity(e).despawn();
    }
    *game = Game::default();
    *state = crate::waves::WaveState::default();
    // a fresh run starts with nothing in hand: pick a tower (1–5) to build
    selected.0 = None;
    selected_entity.0 = None;
    // …in the morning, with Steve back at his spawn point
    *tod = crate::sky::TimeOfDay::default();
    let (i, j) = crate::player::SPAWN_TILE;
    let spawn = crate::world::tile_to_world(i, j);
    for mut tf in player.iter_mut() {
        tf.translation = Vec3::new(spawn.x, 0.0, spawn.y);
    }
}

/// "New game" (pause screen button / N / gamepad Start there): restart the
/// run right away. Goes through the menu state for one frame so the normal
/// reset (`reset_on_menu_enter`) and map rebuild (OnEnter(InGame)) run.
#[derive(Resource, Default)]
pub struct NewGameRequested(pub bool);

fn new_game_request(
    mut request: ResMut<NewGameRequested>,
    state: Res<State<GameState>>,
    mut next: ResMut<NextState<GameState>>,
) {
    if !request.0 {
        return;
    }
    match state.get() {
        GameState::InGame => next.set(GameState::Menu),
        GameState::Menu => {
            next.set(GameState::InGame);
            request.0 = false;
        }
    }
}

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<GameState>()
            .init_resource::<NewGameRequested>()
            .add_systems(OnEnter(GameState::Menu), (reset_on_menu_enter, menu_setup))
            .add_systems(OnExit(GameState::Menu), menu_on_exit)
            .add_systems(
                Update,
                (menu_input, menu_setup_retry, menu_on_enter).run_if(in_state(GameState::Menu)),
            )
            .add_systems(Update, music_director)
            .add_systems(Update, (game_over_to_menu, new_game_request));
    }
}
