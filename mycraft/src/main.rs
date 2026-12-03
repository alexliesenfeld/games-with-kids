mod audio;
#[cfg(target_family = "wasm")]
mod audio_web;
#[cfg(target_family = "wasm")]
mod web_input;
mod camera;
mod fx;
mod menu;
mod mobs;
mod player;
mod render_scale;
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
use crate::resources::FullscreenPref;
use crate::textures::BlockMats;
use crate::towers::{TowerKind, spawn_tower};

fn setup_camera_and_light(mut commands: Commands, scene: Res<render_scale::SceneTarget>) {
    // the CameraRig resource (from CameraPlugin) drives this camera every frame;
    // the sun/moon light comes from SkyPlugin
    //
    // Modern post stack (HANDOFF §3c):
    // - Bloom (auto-enables Hdr) for lasers/lava/sun glow
    // - Tonemapping::TonyMcMapface — filmic curve; keeps bloom highlights
    //   desaturating to white instead of clipping
    // - Msaa::Off + Fxaa — SSAO requires MSAA off; FXAA covers edge smoothing
    // - ScreenSpaceAmbientOcclusion — contact shadows where cubes meet ground
    //   (native only; the WebGL2 fallback can't compile the SSAO pass)
    // - spatial audio: sounds played via audio::play_at pan/attenuate
    //   relative to this listener (ears ~40 cm apart)
    // - renders into the render-scale image (render_scale.rs), which the
    //   window camera upscales — caps the 3D pixel cost on 4K/Retina
    let mut cam = commands.spawn((
        Camera3d::default(),
        render_scale::scene_render_target(&scene),
        Transform::from_xyz(0.0, 21.0, 25.0),
        bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
        Msaa::Off,
        bevy::anti_alias::fxaa::Fxaa::default(),
        bevy::audio::SpatialListener::new(0.4),
        sky::camera_fog(),
    ));
    // Bloom is the single most expensive post effect on WebGL2 (~15
    // fullscreen passes); the native build keeps it, the browser build
    // trades the glow halo for framerate (playtest: 35 fps fullscreen).
    if !cfg!(target_family = "wasm") {
        cam.insert(bevy::post_process::bloom::Bloom {
            intensity: 0.25,
            ..default()
        });
    }
    if !cfg!(target_family = "wasm") {
        cam.insert(render_scale::ssao());
    }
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

/// Browser stub: no file system to save screenshots to.
#[cfg(target_family = "wasm")]
fn screenshot_key() {}

/// F12 saves a screenshot of the primary window to the project root.
/// Also auto-captures one shot shortly after launch when `MYCRAFT_SHOT_DIR`
/// is set (used by automated visual checks). Desktop only — browsers can't
/// write files to disk like this.
#[cfg(not(target_family = "wasm"))]
fn screenshot_key(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut n: Local<u32>,
    mut auto_done: Local<bool>,
) {
    let auto = std::env::var_os("MYCRAFT_SHOT_DIR").is_some();
    // MYCRAFT_SHOT_TIMES="9.5,9.7,…" overrides the schedule (burst captures
    // to catch projectiles mid-flight)
    let times: Option<Vec<f32>> = std::env::var("MYCRAFT_SHOT_TIMES")
        .ok()
        .map(|v| v.split(',').filter_map(|t| t.trim().parse().ok()).collect());
    let (due, due2) = match &times {
        Some(times) => (
            auto && times.get(*n as usize).is_some_and(|t| time.elapsed_secs() > *t),
            false,
        ),
        // auto mode: three timed captures (menu, early game, later game)
        None => (
            auto && !*auto_done && time.elapsed_secs() > 6.0,
            auto && *auto_done && *n < 3 && time.elapsed_secs() > 14.0 + 6.0 * (*n - 1) as f32,
        ),
    };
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

/// Apply the fullscreen preference. On the web this calls the Fullscreen API
/// directly — must run inside the click/key gesture (Safari requires user
/// activation). On desktop the window-mode sync system picks up the pref.
pub fn apply_fullscreen(on: bool) {
    #[cfg(target_family = "wasm")]
    web_input::set_fullscreen(on);
}

/// F toggles fullscreen; the pref drives the menu checkbox state.
#[cfg(target_family = "wasm")]
fn fullscreen_key(keys: Res<ButtonInput<KeyCode>>, mut pref: ResMut<FullscreenPref>) {
    if keys.just_pressed(KeyCode::KeyF) {
        pref.0 = !pref.0;
        apply_fullscreen(pref.0);
    }
}

#[cfg(not(target_family = "wasm"))]
fn fullscreen_key(keys: Res<ButtonInput<KeyCode>>, mut pref: ResMut<FullscreenPref>) {
    if keys.just_pressed(KeyCode::KeyF) {
        pref.0 = !pref.0;
    }
}

/// Desktop: react to fullscreen pref changes (menu checkbox, F key) by
/// toggling the window mode.
#[cfg(not(target_family = "wasm"))]
fn fullscreen_pref_sync(
    pref: Res<FullscreenPref>,
    mut window: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
) {
    if !pref.is_changed() {
        return;
    }
    if let Ok(mut w) = window.single_mut() {
        w.mode = if pref.0 {
            bevy::window::WindowMode::BorderlessFullscreen(bevy::window::MonitorSelection::Current)
        } else {
            bevy::window::WindowMode::Windowed
        };
    }
}

/// Browser: nothing to sync — the Fullscreen API is called in the gesture
/// handler (checkbox click / F key) where user activation is available.
#[cfg(target_family = "wasm")]
fn fullscreen_pref_sync() {}

fn main() {
    // Browser-only startup plumbing (no-op on desktop): pointer capture on
    // right-drag so camera orbiting works outside the window without the
    // pointer-lock banner.
    fn web_startup() {
        #[cfg(target_family = "wasm")]
        web_input::setup();
    }

    // Controller fix: this Xbox Wireless Controller firmware UUID is missing
    // from gilrs' bundled macOS gamecontrollerdb, so its buttons map to
    // nothing. Inject the standard Xbox mapping before gilrs starts.
    // (desktop only — env vars don't exist / set_var panics in the browser)
    #[cfg(not(target_family = "wasm"))]
    if std::env::var_os("SDL_GAMECONTROLLERCONFIG").is_none() {
        // safe: single-threaded startup, before any thread spawns
        unsafe { std::env::set_var(
            "SDL_GAMECONTROLLERCONFIG",
            "030000005e040000220b000022050000,Xbox Wireless Controller,a:b0,b:b1,back:b10,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b12,leftshoulder:b6,leftstick:b13,lefttrigger:a5,leftx:a0,lefty:a1,rightshoulder:b7,rightstick:b14,righttrigger:a4,rightx:a2,righty:a3,start:b11,x:b3,y:b4,platform:Mac OS X,",
        ) }
    }

    // On the web, assets are fetched over HTTP relative to the page — the
    // desktop's absolute {CARGO_MANIFEST_DIR} path doesn't exist there.
    let asset_path: String = if cfg!(target_family = "wasm") {
        "assets".into()
    } else {
        format!("{}/assets", env!("CARGO_MANIFEST_DIR"))
    };

    let plugins = DefaultPlugins
                .set(AssetPlugin {
                    // resolve assets relative to the project, not the binary
                    file_path: asset_path,
                    ..default()
                })
                .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Mycraft Defense".into(),
                    // MYCRAFT_WINDOW=WxH overrides the window size (perf
                    // testing at fullscreen-equivalent resolutions)
                    resolution: std::env::var("MYCRAFT_WINDOW")
                        .ok()
                        .and_then(|v| {
                            let v = v.replace(['x', 'X', ','], " ");
                            let mut it = v.split_whitespace().filter_map(|n| n.parse::<u32>().ok());
                            let w = it.next()?;
                            let h = it.next()?;
                            Some(bevy::window::WindowResolution::new(w, h))
                        })
                        .unwrap_or_else(|| {
                            bevy::window::WindowResolution::new(1280, 800)
                        }),
                    // (no scale-factor override: the 3D pixel cost is capped
                    // by render_scale.rs instead, so the HUD keeps its normal
                    // size on Retina/4K screens instead of shrinking to half)
                    // MYCRAFT_NO_VSYNC: uncapped frame rate for benchmarks
                    // (vsync-locked FPS hides real frame cost)
                    present_mode: if std::env::var_os("MYCRAFT_NO_VSYNC").is_some() {
                        bevy::window::PresentMode::AutoNoVsync
                    } else {
                        bevy::window::PresentMode::AutoVsync
                    },
                    // web: stretch the canvas to fill the browser window and
                    // stop the page from eating space/arrows/scroll
                    fit_canvas_to_parent: true,
                    prevent_default_event_handling: true,
                    ..default()
                }),
                ..default()
            });
    // MYCRAFT_NO_AUDIO (desktop test runs): skip the audio OUTPUT. macOS
    // CoreAudio can hang `AudioOutputUnitStart` forever when the output device
    // is wedged, which stalls the game at launch. The asset types stay
    // registered so all sound code runs unchanged — it just isn't played.
    let no_audio = std::env::var_os("MYCRAFT_NO_AUDIO").is_some();
    let mut app = App::new();
    if no_audio {
        app.add_plugins(plugins.disable::<bevy::audio::AudioPlugin>())
            .init_asset::<bevy::audio::AudioSource>()
            .init_asset_loader::<bevy::audio::AudioLoader>();
    } else {
        app.add_plugins(plugins);
    }
    app
        .insert_resource(ClearColor(Color::srgb(0.55, 0.78, 0.92)))
        .insert_resource(bevy::light::GlobalAmbientLight {
            brightness: 300.0,
            ..default()
        })
        .insert_resource(resources::Game::default())
        .init_resource::<resources::FullscreenPref>()
        .insert_resource(resources::Waypoints(Vec::new()))
        .add_systems(Update, screenshot_key)
        .add_systems(Update, fullscreen_key)
        // desktop-only helper; a no-op on wasm (fullscreen is applied in the
        // click/key gesture handler there)
        .add_systems(Update, fullscreen_pref_sync)
        .add_systems(Update, fps_probe)
        .add_systems(Startup, web_startup)
        .add_systems(
            Startup,
            (
                textures::build_textures,
                textures::build_block_mats,
                setup_shared_meshes,
                world::init_blueprint,
                world::build_map,
                sky::spawn_torches,
                sky::spawn_fireflies,
                render_scale::setup_scene_target,
                setup_camera_and_light,
                ui::setup_ui,
            )
                .chain(),
        )
        // a fresh procedural map every time a new game starts
        .add_systems(
            OnEnter(crate::menu::GameState::InGame),
            (
                world::regen_blueprint,
                world::build_map,
                sky::spawn_torches,
                sky::spawn_fireflies,
            )
                .chain(),
        )
        .add_systems(Update, (world::animate_water, world::animate_decor))
        .add_plugins(bevy::pbr::MaterialPlugin::<textures::WaterMaterial>::default())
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
            render_scale::RenderScalePlugin,
        ))
        // MYCRAFT_GPU_DIAG: per-pass CPU/GPU timings in the log (profiling)
        .add_plugins(GpuDiagnostics)
        // automated visual checks: skip the menu and capture the generated map
        .add_systems(Update, auto_play)
        .add_systems(Update, demo_towers)
        .add_systems(
            Update,
            (showcase, stress_test).run_if(in_state(crate::menu::GameState::InGame)),
        )
        .run();
}

/// `MYCRAFT_GPU_DIAG`: log Bevy's render diagnostics (per-pass GPU time via
/// timestamp queries) every few seconds — how the render-scale budget and
/// post effects were sized.
struct GpuDiagnostics;

impl Plugin for GpuDiagnostics {
    fn build(&self, app: &mut App) {
        if debug_flag("gpudiag") {
            app.add_plugins((
                bevy::render::diagnostic::RenderDiagnosticsPlugin,
                bevy::diagnostic::LogDiagnosticsPlugin {
                    wait_duration: std::time::Duration::from_secs(4),
                    ..default()
                },
            ));
        }
    }
}

/// Env-gated FPS probe (MYCRAFT_FPS_LOG=1): logs average FPS every 2 s.
/// Also logs the draw-relevant scene stats: live FX particles/sprites vs.
/// the number of materials they use, and how many point lights are active.
#[allow(clippy::too_many_arguments)]
fn fps_probe(
    time: Res<Time>,
    materials: Res<Assets<StandardMaterial>>,
    particles: Query<(), With<resources::Particle>>,
    sprites: Query<(), With<fx::SpriteFx>>,
    lights: Query<&ViewVisibility, With<PointLight>>,
    meshes: Query<(&Mesh3d, &MeshMaterial3d<StandardMaterial>, &ViewVisibility)>,
    mut frames: Local<u32>,
    mut acc: Local<f32>,
    mut on: Local<Option<bool>>,
) {
    if !*on.get_or_insert_with(|| std::env::var_os("MYCRAFT_FPS_LOG").is_some()) {
        return;
    }
    *frames += 1;
    *acc += time.delta_secs();
    if *acc >= 2.0 {
        // visible meshes vs distinct (mesh, material) pairs: entities sharing
        // both are drawn as one instanced batch, so the pair count is the
        // (upper bound of the) main-pass draw count — a load-independent
        // perf metric
        let mut visible = 0;
        let mut pairs = std::collections::HashSet::new();
        for (mesh, mat, vis) in meshes.iter() {
            if vis.get() {
                visible += 1;
                pairs.insert((mesh.0.id(), mat.0.id()));
            }
        }
        bevy::log::info!(
            "FPS: {:.1} | {} visible meshes in {} mesh+material batches | {} particles + {} sprites, {} StandardMaterials, {} point lights visible",
            *frames as f32 / *acc,
            visible,
            pairs.len(),
            particles.iter().count(),
            sprites.iter().count(),
            materials.len(),
            lights.iter().filter(|v| v.get()).count(),
        );
        *frames = 0;
        *acc = 0.0;
    }
}

/// `MYCRAFT_SHOWCASE` (desktop) / `?showcase` (web): line up every tower and
/// every mob kind next to Steve, mobs frozen in place and unkillable, camera
/// low and close — the visual check for proportions and turret aiming.
#[allow(clippy::too_many_arguments)]
fn showcase(
    mut commands: Commands,
    cube: Res<CubeMesh>,
    mats: Res<BlockMats>,
    textures: Res<textures::Textures>,
    hearts: Res<textures::HeartMats>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut rig: ResMut<resources::CameraRig>,
    mut player: Single<&mut Transform, With<Player>>,
    mut mobs: Query<&mut resources::Mob>,
    mut decor: Query<&mut Visibility, (With<world::MapPiece>, Without<bevy::light::NotShadowCaster>)>,
    mut done: Local<bool>,
) {
    if !debug_flag("showcase") {
        return;
    }
    // clear the stage: hide trees/huts/rocks/castle (ground stays)
    for mut vis in decor.iter_mut() {
        vis.set_if_neq(Visibility::Hidden);
    }
    // keep the lineup frozen + alive (towers keep shooting at it), and pin
    // the camera so stray pointer input can't move the shot
    for mut mob in mobs.iter_mut() {
        mob.speed = 0.0;
        mob.hp = mob.max_hp;
    }
    let cam: Vec<f32> = std::env::var("MYCRAFT_CAM")
        .ok()
        .map(|v| v.split(',').filter_map(|t| t.trim().parse().ok()).collect())
        .unwrap_or_default();
    // look at the lineup from the front (+Z), low and close
    rig.target_yaw = cam.first().copied().unwrap_or(0.0);
    rig.target_pitch = cam.get(1).copied().unwrap_or(0.18);
    rig.target_dist = cam.get(2).copied().unwrap_or(15.0);
    if *done {
        return;
    }
    *done = true;
    // MYCRAFT_CAM's optional 4th/5th values move Steve (the camera focus)
    player.translation = Vec3::new(cam.get(3).copied().unwrap_or(0.0), 0.0, cam.get(4).copied().unwrap_or(2.0));
    player.rotation = Quat::IDENTITY;
    for (n, kind) in TowerKind::all().iter().enumerate() {
        let tile = world::world_to_tile(Vec2::new(-6.0 + n as f32 * 3.0, -1.5));
        spawn_tower(&mut commands, *kind, tile, &cube, &mats, &mut materials, &mut meshes, None);
    }
    use resources::MobKind::*;
    for (n, kind) in [Zombie, Skeleton, Creeper, Spider, Enderman, Witch, WitherSkeleton, Slime, Slimelet, BossZombie]
        .into_iter()
        .enumerate()
    {
        // leave a gap in the middle of the row for Steve
        let x = if n < 5 { -7.0 + n as f32 * 1.4 } else { 1.6 + (n - 5) as f32 * 1.45 };
        let pos = Vec3::new(x, 0.0, 2.0);
        let e = mobs::spawn_mob(&mut commands, kind, 0, pos, 1, &cube, &textures, &hearts, &mut materials);
        commands.entity(e).insert(resources::PathIdx(0));
    }
}

/// `MYCRAFT_STRESS` / `?stress`: lots of money, ~24 towers of every kind
/// along both lanes and fast, big waves — the FPS benchmark scene.
#[allow(clippy::too_many_arguments)]
fn stress_test(
    mut commands: Commands,
    cube: Res<CubeMesh>,
    mats: Res<BlockMats>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    bp: Res<world::MapBlueprint>,
    blocked: Res<resources::Blocked>,
    mut game: ResMut<resources::Game>,
    mut done: Local<bool>,
) {
    if !debug_flag("stress") || *done {
        return;
    }
    *done = true;
    game.emeralds = 99_999;
    game.base_hp = 9_999;
    let mut placed = 0;
    let kinds = TowerKind::all();
    for lane in &bp.roads {
        let mut tiles: Vec<(i32, i32)> = lane.iter().copied().collect();
        tiles.sort();
        for (i, j) in tiles.into_iter().step_by(5) {
            for t in [(i + 2, j), (i, j + 2), (i - 2, j), (i, j - 2)] {
                if world::in_bounds(t) && !blocked.0.contains(&t) {
                    spawn_tower(&mut commands, kinds[placed % kinds.len()], t, &cube, &mats, &mut materials, &mut meshes, None);
                    placed += 1;
                    break;
                }
            }
            if placed >= 24 {
                break;
            }
        }
    }
    bevy::log::info!("stress: {placed} towers");
}

/// Cached debug flag lookup (see `want_flag`) — safe to call every frame.
pub fn debug_flag(name: &'static str) -> bool {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<&'static str, bool>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let mut cache = cache.lock().unwrap();
    *cache.entry(name).or_insert_with(|| want_flag(name))
}

/// When `MYCRAFT_DEMO_TOWERS` is set, build one of every tower near the player
/// spawn once textures/meshes exist (visual verification of the redesign).
fn demo_towers(
    mut commands: Commands,
    cube: Option<Res<CubeMesh>>,
    mats: Option<Res<BlockMats>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    player: Query<&Transform, With<Player>>,
    mut done: Local<bool>,
) {
    if !debug_flag("demo") || *done {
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
        spawn_tower(&mut commands, *kind, tile, &cube, &mats, &mut materials, &mut meshes, None);
    }
    bevy::log::info!("demo towers spawned around {:?}", base);
}

/// When `MYCRAFT_AUTO_PLAY` is set (desktop) or the URL contains `play`
/// (browser), start the game automatically ~8s after boot (used by automated
/// visual checks — the map rebuild happens on PLAY).
fn auto_play(
    time: Res<Time>,
    mut next: ResMut<NextState<crate::menu::GameState>>,
    mut done: Local<bool>,
) {
    if debug_flag("play") && !*done && time.elapsed_secs() > 8.0 {
        *done = true;
        next.set(crate::menu::GameState::InGame);
    }
}

/// Flag source helper: env var on desktop, URL query/hash in the browser.
/// Keeps the automated-check hooks working on both platforms.
fn want_flag(name: &str) -> bool {
    #[cfg(target_family = "wasm")]
    {
        // URL like http://host/?play&demo → search "?play&demo"
        web_sys::window()
            .and_then(|w| w.location().search().ok())
            .map(|q| {
                q.contains(&format!("{name}=1")) || q.contains(&format!("&{name}&"))
                    || q.starts_with(&format!("?{name}&")) || q.ends_with(&format!("&{name}"))
                    || q == format!("?{name}")
            })
            .unwrap_or(false)
    }
    #[cfg(not(target_family = "wasm"))]
    {
        match name {
            "play" => std::env::var_os("MYCRAFT_AUTO_PLAY").is_some(),
            "demo" => std::env::var_os("MYCRAFT_DEMO_TOWERS").is_some(),
            "showcase" => std::env::var_os("MYCRAFT_SHOWCASE").is_some(),
            "stress" => std::env::var_os("MYCRAFT_STRESS").is_some(),
            "aimlog" => std::env::var_os("MYCRAFT_AIM_LOG").is_some(),
            "gpudiag" => std::env::var_os("MYCRAFT_GPU_DIAG").is_some(),
            _ => false,
        }
    }
}
