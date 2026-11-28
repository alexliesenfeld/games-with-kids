mod audio;
mod camera;
mod fx;
mod menu;
mod mobs;
mod player;
mod resources;
mod sky;
mod textures;
mod towers;
mod ui;
mod waves;
mod world;
use bevy::prelude::*;
use crate::player::Player;
use crate::resources::CubeMesh;
use crate::textures::BlockMats;
use crate::towers::{TowerKind, spawn_tower};

fn setup_camera_and_light(mut commands: Commands) {
    // the CameraRig resource (from CameraPlugin) drives this camera every frame;
    // the sun/moon light comes from SkyPlugin
    //
    // Modern post stack (HANDOFF §3c):
    // - Bloom (auto-enables Hdr) for lasers/lava/sun glow
    // - Tonemapping::TonyMcMapface — filmic curve; keeps bloom highlights
    //   desaturating to white instead of clipping
    // - Msaa::Off + Fxaa — SSAO requires MSAA off; FXAA covers edge smoothing
    // - ScreenSpaceAmbientOcclusion — contact shadows where cubes meet ground
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 21.0, 25.0),
        bevy::post_process::bloom::Bloom {
            intensity: 0.25,
            ..default()
        },
        bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
        Msaa::Off,
        bevy::anti_alias::fxaa::Fxaa::default(),
        bevy::pbr::ScreenSpaceAmbientOcclusion::default(),
        // spatial audio: sounds played via audio::play_at pan/attenuate
        // relative to this listener (ears ~40 cm apart)
        bevy::audio::SpatialListener::new(0.4),
    ));
}

fn setup_shared_meshes(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(resources::CubeMesh(
        meshes.add(Mesh::from(Cuboid::new(1.0, 1.0, 1.0))),
    ));
    // seed one material so the assets map is warm; individual colors added on demand
    materials.add(StandardMaterial {
        base_color: Color::WHITE,
        ..default()
    });
}

/// F12 saves a screenshot of the primary window to the project root.
/// Also auto-captures one shot shortly after launch when `MYCRAFT_SHOT_DIR`
/// is set (used by automated visual checks).
fn screenshot_key(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut n: Local<u32>,
    mut auto_done: Local<bool>,
) {
    let auto = std::env::var_os("MYCRAFT_SHOT_DIR").is_some();
    // auto mode: three timed captures (menu, early game, later game)
    let due = auto && !*auto_done && time.elapsed_secs() > 6.0;
    let due2 = auto && *auto_done && *n < 3 && time.elapsed_secs() > 14.0 + 6.0 * (*n - 1) as f32;
    if keys.just_pressed(KeyCode::F12) || due || due2 {
        if due {
            *auto_done = true;
        }
        let dir = std::env::var("MYCRAFT_SHOT_DIR").unwrap_or_else(|_| ".".into());
        let path = format!("{}/screenshot-{}.png", dir, *n);
        *n += 1;
        commands
            .spawn(bevy::render::view::screenshot::Screenshot::primary_window())
            .observe(bevy::render::view::screenshot::save_to_disk(path));
    }
}

fn main() {
    // Controller fix: this Xbox Wireless Controller firmware UUID is missing
    // from gilrs' bundled macOS gamecontrollerdb, so its buttons map to
    // nothing. Inject the standard Xbox mapping before gilrs starts.
    if std::env::var_os("SDL_GAMECONTROLLERCONFIG").is_none() {
        // safe: single-threaded startup, before any thread spawns
        unsafe { std::env::set_var(
            "SDL_GAMECONTROLLERCONFIG",
            "030000005e040000220b000022050000,Xbox Wireless Controller,a:b0,b:b1,back:b10,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b12,leftshoulder:b6,leftstick:b13,lefttrigger:a5,leftx:a0,lefty:a1,rightshoulder:b7,rightstick:b14,righttrigger:a4,rightx:a2,righty:a3,start:b11,x:b3,y:b4,platform:Mac OS X,",
        ) }
    }

    App::new()
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    // resolve assets relative to the project, not the binary
                    file_path: format!("{}/assets", env!("CARGO_MANIFEST_DIR")),
                    ..default()
                })
                .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Mycraft Defense".into(),
                    resolution: bevy::window::WindowResolution::new(1280, 800),
                    ..default()
                }),
                ..default()
            }),
        )
        .insert_resource(ClearColor(Color::srgb(0.55, 0.78, 0.92)))
        .insert_resource(bevy::light::GlobalAmbientLight {
            brightness: 300.0,
            ..default()
        })
        .insert_resource(resources::Game::default())
        .insert_resource(resources::Waypoints(Vec::new()))
        .add_systems(Update, screenshot_key)
        .add_systems(
            Startup,
            (
                textures::build_textures,
                textures::build_block_mats,
                setup_shared_meshes,
                world::init_blueprint,
                world::build_map,
                sky::spawn_torches,
                setup_camera_and_light,
                ui::setup_ui,
            )
                .chain(),
        )
        // a fresh procedural map every time a new game starts
        .add_systems(
            OnEnter(crate::menu::GameState::InGame),
            (world::regen_blueprint, world::build_map, sky::spawn_torches).chain(),
        )
        .add_systems(Update, world::animate_water)
        .add_plugins((
            mobs::MobPlugin,
            towers::TowerPlugin,
            waves::WavePlugin,
            ui::UiPlugin,
            fx::FxPlugin,
            camera::CameraPlugin,
            player::PlayerPlugin,
            sky::SkyPlugin,
            audio::AudioPlugin,
            menu::MenuPlugin,
        ))
        // automated visual checks: skip the menu and capture the generated map
        .add_systems(Update, auto_play)
        .add_systems(Update, demo_towers)
        .run();
}

/// When `MYCRAFT_DEMO_TOWERS` is set, build one of every tower near the player
/// spawn once textures/meshes exist (visual verification of the redesign).
fn demo_towers(
    mut commands: Commands,
    cube: Option<Res<CubeMesh>>,
    mats: Option<Res<BlockMats>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    player: Query<&Transform, With<Player>>,
    mut done: Local<bool>,
) {
    if std::env::var_os("MYCRAFT_DEMO_TOWERS").is_none() || *done {
        return;
    }
    let (Some(cube), Some(mats), Ok(player)) = (cube, mats, player.single()) else {
        return; // Startup systems haven't run yet — retry next frame
    };
    *done = true;
    let p = player.translation;
    let base = world::world_to_tile(Vec2::new(p.x, p.z));
    for (n, kind) in TowerKind::all().iter().enumerate() {
        let tile = (base.0 + (n as i32 % 3) * 2 - 2, base.1 + (n as i32 / 3) * 2 - 2);
        spawn_tower(&mut commands, *kind, tile, &cube, &mats, &mut materials);
    }
    bevy::log::info!("demo towers spawned around {:?}", base);
}

/// When `MYCRAFT_AUTO_PLAY` is set, start the game automatically ~8s after
/// boot (used by automated visual checks — the map rebuild happens on PLAY).
fn auto_play(
    time: Res<Time>,
    mut next: ResMut<NextState<crate::menu::GameState>>,
    mut done: Local<bool>,
) {
    if std::env::var_os("MYCRAFT_AUTO_PLAY").is_some() && !*done && time.elapsed_secs() > 8.0 {
        *done = true;
        next.set(crate::menu::GameState::InGame);
    }
}
