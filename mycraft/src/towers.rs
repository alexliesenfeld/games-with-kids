use crate::player::{Player, REACH};
use crate::resources::*;
use crate::textures::BlockMats;
use crate::world;
use bevy::input::gamepad::{Gamepad, GamepadButton};
use rand::RngExt;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::render::render_resource::{RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::prelude::*;

// ---------- laser beam material (custom shader) ----------

#[derive(bevy::render::render_resource::AsBindGroup, Asset, TypePath, Debug, Clone, Component)]
struct LaserMaterial {
    #[uniform(0)]
    color_time: Vec4,
    #[uniform(1)]
    beam_start: Vec4,
    #[uniform(2)]
    beam_dir: Vec4,
}

impl Material for LaserMaterial {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        "shaders/laser.wgsl".into()
    }
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TowerKind {
    Archer,
    SnowGolem,
    Cannon,
    Blaze,
    EnderCrystal,
}

impl TowerKind {
    /// (cost, range, cooldown s, damage, splash radius)
    pub fn stats(self) -> (u32, f32, f32, f32, f32) {
        match self {
            TowerKind::Archer => (50, 6.0, 0.55, 8.0, 0.0),
            TowerKind::SnowGolem => (75, 4.0, 1.1, 2.0, 0.0), // snowball hit + chill
            TowerKind::Cannon => (120, 7.0, 2.2, 18.0, 1.8),
            TowerKind::Blaze => (150, 5.0, 1.2, 4.0, 0.0), // damage + sets fire
            TowerKind::EnderCrystal => (200, 6.5, 1.6, 14.0, 0.0), // chain lightning
        }
    }

    /// Level-scaled stats: each level ×1.4 damage, ×1.15 range, ×0.88 cooldown.
    pub fn scaled(self, level: u32) -> (u32, f32, f32, f32, f32) {
        let (cost, range, cd, dmg, splash) = self.stats();
        let l = (level - 1) as f32;
        (
            cost,
            range * 1.15f32.powf(l),
            cd * 0.88f32.powf(l),
            dmg * 1.4f32.powf(l),
            splash * 1.1f32.powf(l),
        )
    }

    /// Cost to upgrade TO this level (level 2 costs base, 3 costs 2x base).
    pub fn upgrade_cost(self, to_level: u32) -> u32 {
        self.stats().0 * (to_level - 1)
    }

    pub fn name(self) -> &'static str {
        match self {
            TowerKind::Archer => "Archer Tower",
            TowerKind::SnowGolem => "Snow Tower",
            TowerKind::Cannon => "TNT Cannon",
            TowerKind::Blaze => "Blaze Tower",
            TowerKind::EnderCrystal => "Ender Crystal",
        }
    }

    #[allow(dead_code)]
    pub fn color(self) -> Color {
        match self {
            TowerKind::Archer => Color::srgb(0.55, 0.38, 0.20),
            TowerKind::SnowGolem => Color::srgb(0.92, 0.94, 0.97),
            TowerKind::Cannon => Color::srgb(0.25, 0.25, 0.28),
            TowerKind::Blaze => Color::srgb(0.9, 0.45, 0.1),
            TowerKind::EnderCrystal => Color::srgb(0.55, 0.2, 0.8),
        }
    }

    pub fn all() -> [TowerKind; 5] {
        [
            TowerKind::Archer,
            TowerKind::SnowGolem,
            TowerKind::Cannon,
            TowerKind::Blaze,
            TowerKind::EnderCrystal,
        ]
    }
}

/// Resource: which tower type the player has selected in the build menu.
#[derive(Resource, Default)]
pub struct SelectedTower(pub Option<TowerKind>);

/// A clicked tower (for the upgrade/sell panel).
#[derive(Resource, Default)]
pub struct SelectedTowerEntity(pub Option<Entity>);

/// Action requested from the tower panel buttons.
#[derive(Resource, Default)]
pub struct PanelAction(pub Option<PanelRequest>);

/// Shared beam mesh for lasers.
#[derive(Resource, Clone)]
pub struct LaserMesh(pub Handle<Mesh>);

/// A laser beam fading out over its lifetime.
#[derive(Component)]
pub struct LaserBeam {
    pub timer: Timer,
    /// initial x/y thickness, kept so both glow layers fade proportionally
    pub base: f32,
}

#[derive(Clone, Copy)]
pub enum PanelRequest {
    Upgrade,
    Sell,
}

pub fn spawn_tower(
    commands: &mut Commands,
    kind: TowerKind,
    tile: (i32, i32),
    cube: &CubeMesh,
    mats: &BlockMats,
    materials: &mut Assets<StandardMaterial>,
) {
    let p = world::tile_to_world(tile.0, tile.1);
    let (_, _, cd, _, _) = kind.stats();

    // glowing specialty materials: ice core (snow), flame licks (blaze),
    // ender crystal — emissive so Bloom picks them up at night
    let mut glow = |color: Color, strength: f32| {
        materials.add(StandardMaterial {
            base_color: color,
            emissive: LinearRgba::from(color) * strength,
            ..default()
        })
    };
    let ice_glow = glow(Color::srgb(0.65, 0.85, 1.0), 1.4);
    let fire_glow = glow(Color::srgb(1.0, 0.55, 0.1), 2.2);
    let crystal_glow = glow(Color::srgb(0.75, 0.35, 1.0), 2.0);

    commands
        .spawn((Transform::from_xyz(p.x, 0.0, p.y), Visibility::default()))
        .with_children(|c| {
            // shared stepped cobblestone base for every tower
            c.spawn((
                Mesh3d(cube.0.clone()),
                MeshMaterial3d(mats.cobble.clone()),
                Transform::from_xyz(0.0, 0.15, 0.0).with_scale(Vec3::new(0.9, 0.3, 0.9)),
            ));
            c.spawn((
                Mesh3d(cube.0.clone()),
                MeshMaterial3d(mats.stone.clone()),
                Transform::from_xyz(0.0, 0.45, 0.0).with_scale(Vec3::new(0.65, 0.3, 0.65)),
            ));
            // aiming head on a pivot so it can rotate toward targets
            c.spawn((
                Transform::from_xyz(0.0, 0.95, 0.0),
                Visibility::default(),
                TowerHead,
                Recoil { kick: 0.0 },
            ))
                .with_children(|h| match kind {
                    // ---- Archer: a great bow — curved limbs + string ----
                    TowerKind::Archer => {
                        let wood = mats.planks.clone();
                        // central grip, forward of the pivot
                        h.spawn((
                            Mesh3d(cube.0.clone()),
                            MeshMaterial3d(wood.clone()),
                            Transform::from_xyz(0.0, 0.0, 0.42)
                                .with_scale(Vec3::new(0.11, 0.34, 0.11)),
                        ));
                        // upper & lower limbs angled back into the arc
                        for side in [-1.0f32, 1.0] {
                            h.spawn((
                                Mesh3d(cube.0.clone()),
                                MeshMaterial3d(wood.clone()),
                                Transform::from_xyz(0.0, side * 0.24, 0.30)
                                    .with_rotation(Quat::from_rotation_x(side * 0.85))
                                    .with_scale(Vec3::new(0.09, 0.5, 0.09)),
                            ));
                        }
                        // string between the limb tips
                        h.spawn((
                            Mesh3d(cube.0.clone()),
                            MeshMaterial3d(mats.snow.clone()),
                            Transform::from_xyz(0.0, 0.0, 0.02)
                                .with_scale(Vec3::new(0.025, 0.98, 0.025)),
                        ));
                        // arrow nocked on the string
                        h.spawn((
                            Mesh3d(cube.0.clone()),
                            MeshMaterial3d(wood.clone()),
                            Transform::from_xyz(0.0, 0.0, 0.3)
                                .with_scale(Vec3::new(0.05, 0.05, 0.55)),
                        ));
                    }
                    // ---- Snow Tower: packed-snow blockwork with an ice core ----
                    TowerKind::SnowGolem => {
                        h.spawn((
                            Mesh3d(cube.0.clone()),
                            MeshMaterial3d(mats.snow.clone()),
                            Transform::from_xyz(0.0, -0.1, 0.0)
                                .with_scale(Vec3::new(0.6, 0.55, 0.6)),
                        ));
                        h.spawn((
                            Mesh3d(cube.0.clone()),
                            MeshMaterial3d(mats.snow.clone()),
                            Transform::from_xyz(0.0, 0.3, 0.0)
                                .with_scale(Vec3::new(0.44, 0.4, 0.44)),
                        ));
                        // glowing ice core showing between the blocks
                        h.spawn((
                            Mesh3d(cube.0.clone()),
                            MeshMaterial3d(ice_glow.clone()),
                            Transform::from_xyz(0.0, 0.08, 0.0)
                                .with_scale(Vec3::new(0.5, 0.5, 0.5)),
                        ));
                        // snowball "muzzle" in the mouth of the top block
                        h.spawn((
                            Mesh3d(cube.0.clone()),
                            MeshMaterial3d(mats.snow.clone()),
                            Transform::from_xyz(0.0, 0.3, 0.26)
                                .with_scale(Vec3::splat(0.18)),
                        ));
                    }
                    // ---- TNT Cannon: dark iron mount + real TNT block ----
                    TowerKind::Cannon => {
                        h.spawn((
                            Mesh3d(cube.0.clone()),
                            MeshMaterial3d(mats.stone.clone()),
                            Transform::from_xyz(0.0, -0.05, -0.05)
                                .with_scale(Vec3::new(0.52, 0.35, 0.52)),
                        ));
                        // the TNT charge
                        h.spawn((
                            Mesh3d(cube.0.clone()),
                            MeshMaterial3d(mats.tnt.clone()),
                            Transform::from_xyz(0.0, 0.28, 0.0).with_scale(Vec3::splat(0.48)),
                        ));
                        // stubby dark barrel poking out of the block
                        h.spawn((
                            Mesh3d(cube.0.clone()),
                            MeshMaterial3d(mats.cobble.clone()),
                            Transform::from_xyz(0.0, 0.3, 0.36)
                                .with_scale(Vec3::new(0.2, 0.2, 0.34)),
                        ));
                    }
                    // ---- Blaze: obsidian brazier with orbiting fire ----
                    TowerKind::Blaze => {
                        h.spawn((
                            Mesh3d(cube.0.clone()),
                            MeshMaterial3d(mats.cobble.clone()),
                            Transform::from_xyz(0.0, -0.15, 0.0)
                                .with_scale(Vec3::new(0.5, 0.3, 0.5)),
                        ));
                        // blazing core
                        h.spawn((
                            Mesh3d(cube.0.clone()),
                            MeshMaterial3d(mats.tnt.clone()),
                            Transform::from_xyz(0.0, 0.2, 0.0).with_scale(Vec3::splat(0.34)),
                        ));
                        // orbiting flame licks (animated in tower_flair)
                        for i in 0..3 {
                            h.spawn((
                                Mesh3d(cube.0.clone()),
                                MeshMaterial3d(fire_glow.clone()),
                                Transform::from_xyz(0.0, 0.2, 0.0).with_scale(Vec3::splat(0.14)),
                                OrbitFlame {
                                    phase: i as f32 * std::f32::consts::TAU / 3.0,
                                },
                            ));
                        }
                    }
                    // ---- Ender Crystal: floating rotating purple crystal ----
                    TowerKind::EnderCrystal => {
                        h.spawn((
                            Mesh3d(cube.0.clone()),
                            MeshMaterial3d(mats.stone.clone()),
                            Transform::from_xyz(0.0, -0.2, 0.0)
                                .with_scale(Vec3::new(0.42, 0.3, 0.42)),
                        ));
                        // bedrock-style claws holding the crystal
                        for side in [-1.0f32, 1.0] {
                            h.spawn((
                                Mesh3d(cube.0.clone()),
                                MeshMaterial3d(mats.cobble.clone()),
                                Transform::from_xyz(side * 0.2, -0.05, 0.0)
                                    .with_rotation(Quat::from_rotation_z(side * 0.7))
                                    .with_scale(Vec3::new(0.1, 0.4, 0.1)),
                            ));
                        }
                        h.spawn((
                            Mesh3d(cube.0.clone()),
                            MeshMaterial3d(crystal_glow.clone()),
                            Transform::from_xyz(0.0, 0.4, 0.0)
                                .with_rotation(Quat::from_rotation_z(0.6))
                                .with_scale(Vec3::new(0.3, 0.44, 0.3)),
                            CrystalCore,
                        ));
                    }
                });
        })
        .insert(Tower {
            kind,
            cooldown: Timer::from_seconds(cd, TimerMode::Repeating),
            level: 1,
        });
}

/// Click a tower with R? No — simpler: right-click upgrades the nearest tower
/// within 1 tile of the click point.
fn upgrade_tower_simple(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    cube: Res<CubeMesh>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut game: ResMut<Game>,
    mut towers: Query<(Entity, &Transform, &mut Tower)>,
    lib: Res<crate::audio::SoundLibrary>,
    ui_blocked: Res<crate::ui::UiBlocked>,
) {
    if !mouse.just_pressed(MouseButton::Right) || game.game_over {
        return;
    }
    if ui_blocked.0 {
        return;
    }
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let (camera, cam_tf) = *camera;
    let Ok(ray) = camera.viewport_to_world(cam_tf, cursor) else {
        return;
    };
    if ray.direction.y >= -0.0001 {
        return;
    }
    let t = -ray.origin.y / ray.direction.y;
    let hit = ray.origin + ray.direction * t;

    // nearest tower within 1.2 tiles of the click
    let mut best: Option<(Entity, f32)> = None;
    for (entity, tf, _tower) in towers.iter() {
        let d = Vec2::new(tf.translation.x - hit.x, tf.translation.z - hit.z).length();
        if d < 1.2 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((entity, d));
        }
    }
    let Some((entity, _)) = best else {
        return;
    };
    let tp = towers.get(entity).map(|(_, tf, _)| tf.translation).unwrap_or_default();
    if let Ok((_, _, mut tower)) = towers.get_mut(entity) {
        if try_upgrade(&mut commands, &mut game, &mut tower, &cube, &mut materials, tp) {
            crate::audio::play_at(&mut commands, &lib.powerup, tp + Vec3::Y, 0.7, 1.0);
        } else {
            crate::audio::play(&mut commands, &lib.ui_error, 0.6, 1.0);
        }
    }
}

// ---------- shared build / upgrade helpers ----------

/// Try to build the selected tower on `tile`. Returns true on success.
#[allow(clippy::too_many_arguments)]
fn try_build_at(
    commands: &mut Commands,
    tile: (i32, i32),
    kind: TowerKind,
    game: &mut Game,
    blocked: &Blocked,
    is_occupied: impl Fn((i32, i32)) -> bool,
    player_pos: Vec3,
    cube: &CubeMesh,
    mats: &BlockMats,
    materials: &mut Assets<StandardMaterial>,
) -> bool {
    if !world::in_bounds(tile) || blocked.0.contains(&tile) || is_occupied(tile) {
        return false;
    }
    let p = world::tile_to_world(tile.0, tile.1);
    if Vec2::new(player_pos.x - p.x, player_pos.z - p.y).length() > REACH {
        return false; // too far from Steve
    }
    let cost = kind.stats().0;
    if game.emeralds < cost {
        return false;
    }
    game.emeralds -= cost;
    spawn_tower(commands, kind, tile, cube, mats, materials);
    true
}

/// Tile-occupancy check shared by mouse and controller building.
fn tile_occupied(towers: &Query<&Transform, With<Tower>>, tile: (i32, i32)) -> bool {
    let off = (world::GRID - 1) as f32 / 2.0;
    towers.iter().any(|tf| {
        ((tf.translation.x + off).floor() as i32, (tf.translation.z + off).floor() as i32) == tile
    })
}

/// Upgrade a tower entity, paying the cost. Returns true on success.
fn try_upgrade(
    commands: &mut Commands,
    game: &mut Game,
    tower: &mut Tower,
    cube: &CubeMesh,
    materials: &mut Assets<StandardMaterial>,
    tower_pos: Vec3,
) -> bool {
    if tower.level >= 3 {
        return false;
    }
    let cost = tower.kind.upgrade_cost(tower.level + 1);
    if game.emeralds < cost {
        return false;
    }
    game.emeralds -= cost;
    tower.level += 1;
    let (_, _, cd, _, _) = tower.kind.scaled(tower.level);
    tower.cooldown = Timer::from_seconds(cd, TimerMode::Repeating);
    crate::fx::poof(
        commands,
        tower_pos + Vec3::Y * 1.2,
        Color::srgb(1.0, 0.9, 0.3),
        cube,
        materials,
        10,
        2.5,
        0.2,
    );
    // golden badge floats above the tower: one star per level beyond 1
    let badge_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.82, 0.2),
        emissive: LinearRgba::rgb(1.0, 0.82, 0.2) * 2.0,
        ..default()
    });
    let badge_level = tower.level;
    commands.spawn((
        Transform::from_xyz(tower_pos.x, 0.0, tower_pos.z),
        Visibility::default(),
    ))
    .with_children(|p| {
        p.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(badge_mat),
            Transform::from_xyz(0.0, 1.75 + 0.16 * badge_level as f32, 0.0)
                .with_scale(Vec3::splat(0.14 + 0.05 * (badge_level - 2) as f32)),
            LevelBadge { level: badge_level },
        ));
    });
    true
}

/// Process the panel buttons / hotkeys (U = upgrade, X = sell, Esc = close).
fn tower_panel_actions(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    cube: Res<CubeMesh>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut game: ResMut<Game>,
    mut selected_entity: ResMut<SelectedTowerEntity>,
    mut action: ResMut<PanelAction>,
    mut towers: Query<(Entity, &Transform, &mut Tower)>,
    lib: Res<crate::audio::SoundLibrary>,
    ui_blocked: Res<crate::ui::UiBlocked>,
) {
    // settings overlay open: it owns the keyboard
    if ui_blocked.0 {
        return;
    }
    // close on Esc
    if keys.just_pressed(KeyCode::Escape) {
        selected_entity.0 = None;
    }
    let mut request = action.0.take();
    if keys.just_pressed(KeyCode::KeyU) {
        request = Some(PanelRequest::Upgrade);
    }
    if keys.just_pressed(KeyCode::KeyX) {
        request = Some(PanelRequest::Sell);
    }
    let Some(selected) = selected_entity.0 else {
        return;
    };
    let Some(req) = request else {
        return;
    };
    let Ok((_, tf, mut tower)) = towers.get_mut(selected) else {
        selected_entity.0 = None;
        return;
    };
    match req {
        PanelRequest::Upgrade => {
            if try_upgrade(&mut commands, &mut game, &mut tower, &cube, &mut materials, tf.translation) {
                crate::audio::play_at(&mut commands, &lib.powerup, tf.translation + Vec3::Y, 0.7, 1.0);
            } else {
                crate::audio::play(&mut commands, &lib.ui_error, 0.6, 1.0);
            }
        }
        PanelRequest::Sell => {
            // 70% refund of everything invested (base * level)
            let refund = tower.kind.stats().0 * tower.level * 7 / 10;
            game.emeralds += refund;
            commands.entity(selected).despawn();
            selected_entity.0 = None;
            crate::fx::poof(&mut commands, tf.translation, Color::srgb(0.6, 0.9, 1.0), &cube, &mut materials, 8, 2.0, 0.2);
            // wood-crack + coin take layered: dismantle then payout
            crate::audio::play_at(&mut commands, &lib.tower_sell, tf.translation, 0.7, 1.0);
            crate::audio::play_at(&mut commands, &lib.sell_refund, tf.translation + Vec3::Y, 0.6, 1.05);
        }
    }
}

// ---------- gamepad build controls ----------

/// Controller: LB/RB cycle towers · RT builds ahead of Steve · LT upgrades · B deselects.
#[allow(clippy::too_many_arguments)]
fn controller_build(
    mut commands: Commands,
    gamepads: Query<&Gamepad>,
    cube: Res<CubeMesh>,
    mats: Res<BlockMats>,
    blocked: Res<Blocked>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    player: Single<&Transform, With<Player>>,
    mut game: ResMut<Game>,
    mut selected: ResMut<SelectedTower>,
    mut selected_entity: ResMut<SelectedTowerEntity>,
    mut towers: Query<(Entity, &Transform, &mut Tower)>,
    tower_ts: Query<&Transform, With<Tower>>,
    lib: Res<crate::audio::SoundLibrary>,
) {
    for pad in gamepads.iter() {
        // cycle tower selection
        if pad.just_pressed(GamepadButton::RightTrigger) || pad.just_pressed(GamepadButton::LeftTrigger) {
            let all = TowerKind::all();
            let dir: i32 = if pad.just_pressed(GamepadButton::RightTrigger) { 1 } else { -1 };
            let idx = match selected.0 {
                Some(k) => all.iter().position(|&x| x == k).unwrap_or(0) as i32,
                None => 0,
            };
            let next = ((idx + dir + all.len() as i32) % all.len() as i32) as usize;
            selected.0 = Some(all[next]);
        }
        if pad.just_pressed(GamepadButton::East) {
            selected.0 = None;
            selected_entity.0 = None;
        }
        // Y: sell the tower we're facing
        if pad.just_pressed(GamepadButton::West) && !game.game_over {
            let pt = player.translation;
            let f3 = player.rotation * Vec3::Z;
            let fwd = Vec2::new(f3.x, f3.z).normalize_or_zero();
            let aim = pt + Vec3::new(fwd.x * 2.0, 0.0, fwd.y * 2.0);
            let mut best: Option<(Entity, f32)> = None;
            for (e, tf, _) in towers.iter() {
                let d = Vec2::new(tf.translation.x - aim.x, tf.translation.z - aim.z).length();
                if d < 3.5 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
                    best = Some((e, d));
                }
            }
            if let Some((e, _)) = best {
                let tp = towers.get(e).map(|(_, tf, _)| tf.translation).unwrap_or_default();
                if let Ok((_, _, tower)) = towers.get_mut(e) {
                    let refund = tower.kind.stats().0 * tower.level * 7 / 10;
                    game.emeralds += refund;
                    commands.entity(e).despawn();
                    selected_entity.0 = None;
                    crate::fx::poof(&mut commands, tp, Color::srgb(0.6, 0.9, 1.0), &cube, &mut materials, 8, 2.0, 0.2);
                    crate::audio::play_at(&mut commands, &lib.tower_sell, tp, 0.7, 1.0);
                    crate::audio::play_at(&mut commands, &lib.sell_refund, tp + Vec3::Y, 0.6, 1.05);
                }
            }
        }
        if game.game_over {
            continue;
        }

        let pt = player.translation;
        // facing = where Steve looks (model faces +z, rotated by yaw)
        let f3 = player.rotation * Vec3::Z;
        let fwd = Vec2::new(f3.x, f3.z).normalize_or_zero();

        // RT: build on the tile ~2.5 ahead
        if pad.just_pressed(GamepadButton::RightTrigger2) {
            if let Some(kind) = selected.0 {
                let aim = pt + Vec3::new(fwd.x * 2.5, 0.0, fwd.y * 2.5);
                let tile = world::world_to_tile(Vec2::new(aim.x, aim.z));
                try_build_at(
                    &mut commands,
                    tile,
                    kind,
                    &mut game,
                    &blocked,
                    |t| tile_occupied(&tower_ts, t),
                    pt,
                    &cube,
                    &mats,
                    &mut materials,
                );
            }
        }

        // LT: upgrade the tower we're facing
        if pad.just_pressed(GamepadButton::LeftTrigger2) {
            let aim = pt + Vec3::new(fwd.x * 2.0, 0.0, fwd.y * 2.0);
            let mut best: Option<(Entity, f32)> = None;
            for (e, tf, _) in towers.iter() {
                let d = Vec2::new(tf.translation.x - aim.x, tf.translation.z - aim.z).length();
                if d < 3.5 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
                    best = Some((e, d));
                }
            }
            if let Some((e, _)) = best {
                let pos = towers.get(e).map(|(_, tf, _)| tf.translation).unwrap_or_default();
                if let Ok((_, _, mut tower)) = towers.get_mut(e) {
                    try_upgrade(&mut commands, &mut game, &mut tower, &cube, &mut materials, pos);
                }
            }
        }
    }
}

// ---------- build ghost preview ----------

fn setup_ghost(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let ghost_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.4, 1.0, 0.4, 0.4),
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Mesh::from(Cuboid::new(1.0, 1.0, 1.0)))),
        MeshMaterial3d(ghost_mat),
        Transform::from_xyz(0.0, 0.0, 0.0),
        Visibility::Hidden,
        BuildGhost,
    ));
    // Range indicator: a flat translucent disc (the actual shootable area)
    // with a thin torus border. NOTE: Torus::new(minor, major) — the old
    // Torus::new(5.9, 6.1) built a donut with a near-max-thickness tube that
    // looked like an arch, not a range circle (owner report).
    let ring_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 0.6, 0.16),
        alpha_mode: AlphaMode::Blend,
        unlit: true, // flat overlay look — no shading artifacts
        cull_mode: None,
        ..default()
    });
    // Circle is in the XY plane; rotate -90° about X so its face points UP.
    let mut ring_tf = Transform::from_xyz(0.0, 0.06, 0.0);
    ring_tf.rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    commands
        .spawn((
            Mesh3d(meshes.add(Mesh::from(bevy::math::primitives::Circle::new(6.0)))),
            MeshMaterial3d(ring_mat.clone()),
            ring_tf,
            Visibility::Hidden,
            RangeRing,
        ))
        .with_children(|ring| {
            // crisp border: thin torus (minor 0.09, major 6.0), same plane
            let border_mat = materials.add(StandardMaterial {
                base_color: Color::srgba(1.0, 1.0, 0.6, 0.6),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                cull_mode: None,
                ..default()
            });
            ring.spawn((
                Mesh3d(meshes.add(Mesh::from(bevy::math::primitives::Torus::new(
                    0.09, 6.0,
                )))),
                MeshMaterial3d(border_mat),
            ));
        });
    commands.insert_resource(LaserMesh(meshes.add(Mesh::from(Cuboid::new(1.0, 1.0, 1.0)))));
}

/// Spawn an animated laser beam from `from` to `to`.
fn spawn_laser(
    commands: &mut Commands,
    from: Vec3,
    to: Vec3,
    color: Vec3,
    laser_mesh: &LaserMesh,
    laser_mats: &mut Assets<LaserMaterial>,
    cube: &CubeMesh,
    materials: &mut Assets<StandardMaterial>,
) {
    let mid = (from + to) / 2.0;
    let len = from.distance(to).max(0.1);
    let dir = (to - from).normalize_or_zero();
    let quat = Quat::from_rotation_arc(Vec3::Z, dir);
    let freq = 1.6 / len; // ~10 stripes along the beam
    let mut new_mat = |rgb: Vec3| {
        laser_mats.add(LaserMaterial {
            color_time: Vec4::new(rgb.x, rgb.y, rgb.z, rand::rng().random_range(0.0..10.0)),
            beam_start: Vec4::new(from.x, from.y, from.z, 0.0),
            beam_dir: Vec4::new(dir.x, dir.y, dir.z, freq),
        })
    };
    // hot white-violet core
    commands.spawn((
        Mesh3d(laser_mesh.0.clone()),
        MeshMaterial3d(new_mat(color * 0.7 + Vec3::ONE * 0.45)),
        Transform::from_translation(mid)
            .with_rotation(quat)
            .with_scale(Vec3::new(0.09, 0.09, len)),
        LaserBeam {
            timer: Timer::from_seconds(0.22, TimerMode::Once),
            base: 0.09,
        },
    ));
    // wide colored glow sheath around the core
    commands.spawn((
        Mesh3d(laser_mesh.0.clone()),
        MeshMaterial3d(new_mat(color)),
        Transform::from_translation(mid)
            .with_rotation(quat)
            .with_scale(Vec3::new(0.26, 0.26, len)),
        LaserBeam {
            timer: Timer::from_seconds(0.22, TimerMode::Once),
            base: 0.26,
        },
    ));
    // crackling energy sparks along the beam
    let mut rng = rand::rng();
    let spark_col = Color::srgb(
        (color.x + 0.6).min(1.0),
        (color.y + 0.4).min(1.0),
        (color.z + 0.6).min(1.0),
    );
    for _ in 0..5 {
        let f = rng.random_range(0.15..0.95);
        let p = from + (to - from) * f + Vec3::Y * 0.1;
        crate::fx::poof(commands, p, spark_col, cube, materials, 1, 1.0, 0.08);
    }
}

/// Fade beams out and despawn them.
fn laser_fade(
    mut commands: Commands,
    time: Res<Time>,
    mut beams: Query<(Entity, &mut LaserBeam, &mut Transform)>,
) {
    for (e, mut beam, mut tf) in beams.iter_mut() {
        beam.timer.tick(time.delta());
        if beam.timer.is_finished() {
            commands.entity(e).despawn();
            continue;
        }
        let f = beam.timer.fraction(); // 1 -> 0
        let w = beam.base * f.max(0.08);
        tf.scale.x = w;
        tf.scale.y = w;
    }
}

#[allow(clippy::too_many_arguments)]
fn ghost_preview(
    mut ghost_vis: Single<&mut Visibility, With<BuildGhost>>,
    mut ring_vis: Single<&mut Visibility, (With<RangeRing>, Without<BuildGhost>)>,
    mut ghost: Single<&mut Transform, With<BuildGhost>>,
    mut ring: Single<&mut Transform, (With<RangeRing>, Without<BuildGhost>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    ghost_mat: Query<&MeshMaterial3d<StandardMaterial>, With<BuildGhost>>,
    ring_mat: Query<
        &MeshMaterial3d<StandardMaterial>,
        (With<RangeRing>, Without<BuildGhost>),
    >,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    selected: Res<SelectedTower>,
    blocked: Res<Blocked>,
    player: Query<&Transform, (With<Player>, Without<BuildGhost>, Without<RangeRing>)>,
    towers: Query<&Transform, (With<Tower>, Without<BuildGhost>, Without<RangeRing>)>,
    game: Res<Game>,
) {
    if game.game_over || selected.0.is_none() {
        **ghost_vis = Visibility::Hidden;
        **ring_vis = Visibility::Hidden;
        return;
    }
    let kind = selected.0.unwrap();
    let range = kind.stats().1;

    let Some(cursor) = window.cursor_position() else {
        **ghost_vis = Visibility::Hidden;
        **ring_vis = Visibility::Hidden;
        return;
    };
    let (camera, cam_tf) = *camera;
    let Ok(ray) = camera.viewport_to_world(cam_tf, cursor) else {
        return;
    };
    if ray.direction.y >= -0.0001 {
        return;
    }
    let t = -ray.origin.y / ray.direction.y;
    let hit = ray.origin + ray.direction * t;
    let tile = world::world_to_tile(Vec2::new(hit.x, hit.z));

    if !world::in_bounds(tile) {
        **ghost_vis = Visibility::Hidden;
        **ring_vis = Visibility::Hidden;
        return;
    }

    let p = world::tile_to_world(tile.0, tile.1);
    let player_dist = player
        .iter()
        .next()
        .map(|pt| Vec2::new(pt.translation.x - p.x, pt.translation.z - p.y).length())
        .unwrap_or(f32::INFINITY);
    let in_reach = player_dist <= REACH;
    let occupied = blocked.0.contains(&tile)
        || towers.iter().any(|tf| {
            let off = (world::GRID - 1) as f32 / 2.0;
            ((tf.translation.x + off).floor() as i32, (tf.translation.z + off).floor() as i32) == tile
        });
    let affordable = game.emeralds >= kind.stats().0;
    let valid = !occupied && affordable && in_reach;

    **ghost_vis = Visibility::Visible;
    **ring_vis = Visibility::Visible;
    ghost.translation = Vec3::new(p.x, 0.0, p.y);
    ring.translation = Vec3::new(p.x, 0.06, p.y);
    ring.scale = Vec3::splat(range / 6.0); // torus built with radius 6

    if let Ok(mat_handle) = ghost_mat.single() {
        if let Some(mat) = materials.get_mut(&mat_handle.0) {
            mat.base_color = if valid {
                Color::srgba(0.4, 1.0, 0.4, 0.4)
            } else {
                Color::srgba(1.0, 0.3, 0.3, 0.4)
            };
        }
    }
    // the range disc follows the same green/red validity signal (border keeps
    // its own material, so only the disc entity's material is touched)
    if let Ok(mat_handle) = ring_mat.single() {
        if let Some(mat) = materials.get_mut(&mat_handle.0) {
            mat.base_color = if valid {
                Color::srgba(0.55, 1.0, 0.55, 0.16)
            } else {
                Color::srgba(1.0, 0.35, 0.35, 0.18)
            };
        }
    }
}

/// Left-click on the ground to place the selected tower (must be in reach).
#[allow(clippy::too_many_arguments)]
/// Keyboard tower selection (1–5 pick, Esc deselect). Split from
/// `place_towers` to stay under the 16-parameter system limit.
fn tower_selection(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut selected: ResMut<SelectedTower>,
    lib: Res<crate::audio::SoundLibrary>,
    ui_blocked: Res<crate::ui::UiBlocked>,
) {
    if ui_blocked.0 {
        return;
    }
    for (code, kind) in [
        (KeyCode::Digit1, TowerKind::Archer),
        (KeyCode::Digit2, TowerKind::SnowGolem),
        (KeyCode::Digit3, TowerKind::Cannon),
        (KeyCode::Digit4, TowerKind::Blaze),
        (KeyCode::Digit5, TowerKind::EnderCrystal),
    ] {
        if keys.just_pressed(code) {
            selected.0 = Some(kind);
            crate::audio::play(&mut commands, &lib.ui_rollover, 0.5, 1.1);
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        selected.0 = None;
    }
}

fn place_towers(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    cube: Res<CubeMesh>,
    mats: Res<BlockMats>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    blocked: Res<Blocked>,
    player: Query<&Transform, With<Player>>,
    mut game: ResMut<Game>,
    mut selected: ResMut<SelectedTower>,
    mut selected_entity: ResMut<SelectedTowerEntity>,
    towers: Query<(Entity, &Transform, &Tower)>,
    interactions: Query<&Interaction, With<Button>>,
    lib: Res<crate::audio::SoundLibrary>,
    ui_blocked: Res<crate::ui::UiBlocked>,
) {
    if game.game_over || selected.0.is_none() || !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    // settings overlay open: clicks belong to the UI
    if ui_blocked.0 {
        return;
    }
    if interactions.iter().any(|i| *i != Interaction::None) {
        return;
    }

    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let (camera, cam_tf) = *camera;
    let Ok(ray) = camera.viewport_to_world(cam_tf, cursor) else {
        return;
    };
    if ray.direction.y >= -0.0001 {
        return;
    }
    let t = -ray.origin.y / ray.direction.y;
    let hit = ray.origin + ray.direction * t;

    let tile = world::world_to_tile(Vec2::new(hit.x, hit.z));
    if !world::in_bounds(tile) || blocked.0.contains(&tile) {
        return;
    }
    let off = (world::GRID - 1) as f32 / 2.0;

    // clicked ON a tower? open the upgrade/sell panel instead of building
    for (e, tf, _tower) in towers.iter() {
        let ttile = ((tf.translation.x + off).floor() as i32, (tf.translation.z + off).floor() as i32);
        if ttile == tile {
            selected_entity.0 = Some(e);
            selected.0 = None;
            crate::audio::play(&mut commands, &lib.pick_tower, 0.5, 1.0);
            return;
        }
    }
    selected_entity.0 = None;

    let kind = selected.0.unwrap();
    let cost = kind.stats().0;
    // must be standing near enough to build there
    let in_reach = player.iter().any(|pt| {
        Vec2::new(pt.translation.x - hit.x, pt.translation.z - hit.z).length() <= REACH
    });
    if !in_reach {
        return;
    }
    if game.emeralds < cost {
        crate::audio::play(&mut commands, &lib.ui_error, 0.6, 1.0); // can't afford
        return;
    }
    game.emeralds -= cost;
    spawn_tower(&mut commands, kind, tile, &cube, &mats, &mut materials);
    crate::audio::play_at(&mut commands, &lib.build_place, hit.with_y(0.5), 0.7, 1.0);
}

/// Tower heads smoothly track the nearest mob in range.
fn tower_aim(
    time: Res<Time>,
    towers: Query<(&GlobalTransform, &Tower, &Children)>,
    mobs: Query<&GlobalTransform, (With<Mob>, Without<Tower>)>,
    mut heads: Query<&mut Transform, With<TowerHead>>,
) {
    for (tower_tf, tower, children) in towers.iter() {
        let tp = tower_tf.translation();
        let (_, range, _, _, _) = tower.kind.scaled(tower.level);
        let mut best: Option<Vec3> = None;
        let mut best_d = f32::INFINITY;
        for m_tf in mobs.iter() {
            let d = m_tf.translation().distance(tp);
            if d <= range && d < best_d {
                best_d = d;
                best = Some(m_tf.translation());
            }
        }
        for child in children.iter() {
            if let Ok(mut head) = heads.get_mut(child) {
                match best {
                    Some(target) => {
                        let to = target - tp;
                        let want = Quat::from_rotation_y(-to.z.atan2(to.x));
                        head.rotation = head.rotation.slerp(want, 8.0 * time.delta_secs());
                    }
                    None => {
                        let t = time.elapsed_secs() * 0.5;
                        let want = Quat::from_rotation_y(t.sin() * 0.7);
                        head.rotation = head.rotation.slerp(want, 2.0 * time.delta_secs());
                    }
                }
            }
        }
    }
}

/// Towers look for targets and shoot.
#[allow(clippy::too_many_arguments)]
fn tower_shooting(
    mut commands: Commands,
    time: Res<Time>,
    cube: Res<CubeMesh>,
    mats: Res<BlockMats>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut towers: Query<(&GlobalTransform, &Children, &mut Tower)>,
    heads: Query<&GlobalTransform, With<TowerHead>>,
    mut recoil_heads: Query<&mut Recoil, With<TowerHead>>,
    mut mobs: Query<(Entity, &mut Mob, &GlobalTransform), (With<Mob>, Without<Tower>)>,
    laser_mesh: Res<LaserMesh>,
    mut laser_mats: ResMut<Assets<LaserMaterial>>,
    lib: Res<crate::audio::SoundLibrary>,
) {
    for (tower_tf, children, mut tower) in towers.iter_mut() {
        let (_, range, _, damage, splash) = tower.kind.scaled(tower.level);
        let tp = tower_tf.translation();

        match tower.kind {
            TowerKind::EnderCrystal => {
                // chain lightning: instant zap, chains to nearby mobs
                tower.cooldown.tick(time.delta());
                if !tower.cooldown.is_finished() {
                    continue;
                }
                let mut targets: Vec<(Entity, Vec3)> = mobs
                    .iter()
                    .filter(|(_, _, tf)| tf.translation().distance(tp) <= range)
                    .map(|(e, _, tf)| (e, tf.translation()))
                    .collect();
                if targets.is_empty() {
                    continue;
                }
                targets.sort_by(|a, b| {
                    a.1.distance(tp).total_cmp(&b.1.distance(tp))
                });
                tower.cooldown.reset();

                // muzzle origin at the tower head
                let mut origin = tp + Vec3::Y * 0.9;
                for child in children.iter() {
                    if let Ok(h_tf) = heads.get(child) {
                        origin = h_tf.translation();
                    }
                }

                // primary target + up to 2 chained (60% / 36% damage), each link a laser
                let mut mult = 1.0f32;
                let mut prev = origin;
                let purple = Vec3::new(0.75, 0.35, 1.0);
                for (e, pos) in targets.iter().take(3) {
                    let aim = *pos + Vec3::Y * 0.6;
                    spawn_laser(
                        &mut commands,
                        prev,
                        aim,
                        purple,
                        &laser_mesh,
                        &mut laser_mats,
                        &cube,
                        &mut materials,
                    );
                    if let Ok((_, mut mob, _)) = mobs.get_mut(*e) {
                        mob.hp -= damage * mult;
                    }
                    crate::fx::flash(&mut commands, aim, Color::srgb(0.9, 0.5, 1.0), &cube, &mut materials);
                    prev = aim;
                    mult *= 0.6;
                }
                crate::audio::play_at(&mut commands, &lib.laser_heavy, origin, 0.6, 1.0);
                crate::audio::play_at(&mut commands, &lib.laser_small, origin + Vec3::Y * 0.3, 0.4, 1.2);
                trigger_recoil(children, &mut recoil_heads);
            }
            _ => {
                tower.cooldown.tick(time.delta());
                if !tower.cooldown.is_finished() {
                    continue;
                }
                let mut best: Option<(Entity, f32)> = None;
                for (m_entity, _, m_tf) in mobs.iter() {
                    let d = m_tf.translation().distance(tp);
                    if d <= range && best.map(|(_, bd)| d < bd).unwrap_or(true) {
                        best = Some((m_entity, d));
                    }
                }
                let Some((target, target_dist)) = best else {
                    continue;
                };
                tower.cooldown.reset();

                let start = {
                    let mut s = tp + Vec3::Y * 0.5;
                    for child in children.iter() {
                        if let Ok(h_tf) = heads.get(child) {
                            s = h_tf.translation() + h_tf.forward() * 0.4;
                        }
                    }
                    s
                };
                crate::fx::flash(&mut commands, start, Color::srgb(1.0, 0.9, 0.4), &cube, &mut materials);
                // muzzle flash: bigger burst of sparks at the barrel
                crate::fx::poof(
                    &mut commands,
                    start,
                    match tower.kind {
                        TowerKind::Blaze => Color::srgb(1.0, 0.6, 0.1),
                        TowerKind::Cannon => Color::srgb(1.0, 0.8, 0.3),
                        TowerKind::SnowGolem => Color::srgb(0.85, 0.93, 1.0),
                        _ => Color::srgb(1.0, 0.9, 0.5),
                    },
                    &cube,
                    &mut materials,
                    3,
                    1.4,
                    0.1,
                );
                let (snd, spd) = match tower.kind {
                    TowerKind::Cannon => (&lib.cannon_fire, 1.0), // deep thump
                    TowerKind::Blaze => (&lib.laser_light, 0.85), // fire whoosh
                    TowerKind::SnowGolem => (&lib.shield_hit, 1.15), // frosty thunk
                    _ => (&lib.arrow_hit, 0.8),                   // bow twang
                };
                crate::audio::play_at(&mut commands, snd, start, 0.5, spd);
                trigger_recoil(children, &mut recoil_heads);

                // per-kind projectile look & feel
                let (style, arc, scale, color, emissive, mat) = match tower.kind {
                    // a real arrow: long thin stick
                    TowerKind::Archer => (
                        ProjStyle::Arrow,
                        0.0,
                        Vec3::new(0.06, 0.06, 0.5),
                        Color::srgb(0.72, 0.53, 0.28),
                        0.6,
                        None,
                    ),
                    // packed snowball with a frosty glow
                    TowerKind::SnowGolem => (
                        ProjStyle::Snow,
                        0.0,
                        Vec3::splat(0.22),
                        Color::srgb(0.93, 0.97, 1.0),
                        0.9,
                        None,
                    ),
                    // an actual TNT block, lobbed on a high arc
                    TowerKind::Cannon => (
                        ProjStyle::Tnt,
                        2.5,
                        Vec3::splat(0.32),
                        Color::srgb(1.0, 0.3, 0.2),
                        0.0,
                        Some(mats.tnt.clone()),
                    ),
                    // roaring fireball
                    _ => (
                        ProjStyle::Fire,
                        0.0,
                        Vec3::splat(0.22),
                        Color::srgb(1.0, 0.55, 0.15),
                        3.0,
                        None,
                    ),
                };
                let mesh_mat = mat.unwrap_or_else(|| {
                    materials.add(StandardMaterial {
                        base_color: color,
                        emissive: LinearRgba::from(color) * emissive,
                        ..default()
                    })
                });
                let speed = match tower.kind {
                    TowerKind::Archer => 16.0,
                    TowerKind::SnowGolem => 10.0,
                    TowerKind::Blaze => 10.0,
                    _ => 9.0,
                };
                commands.spawn((
                    Mesh3d(cube.0.clone()),
                    MeshMaterial3d(mesh_mat),
                    Transform::from_xyz(start.x, start.y, start.z).with_scale(scale),
                    Projectile {
                        target,
                        speed,
                        damage,
                        splash,
                        arc,
                        start,
                        start_dist: target_dist.max(0.5),
                        freeze: if style == ProjStyle::Snow { 1.6 } else { 0.0 },
                        style,
                    },
                ));
            }
        }
    }
}

/// Move projectiles into their targets and apply damage.
#[allow(clippy::too_many_arguments)]
fn projectile_update(
    mut commands: Commands,
    time: Res<Time>,
    cube: Res<CubeMesh>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut projectiles: Query<(Entity, &mut Transform, &Projectile)>,
    mut mobs: Query<(Entity, &mut Mob, &GlobalTransform)>,
    lib: Res<crate::audio::SoundLibrary>,
) {
    for (p_entity, mut p_tf, proj) in projectiles.iter_mut() {
        // glowing/smoky trail behind the projectile
        let trail = match proj.style {
            ProjStyle::Fire => (Color::srgb(1.0, 0.5, 0.1), 1.0),
            ProjStyle::Tnt => (Color::srgb(0.45, 0.42, 0.4), 0.9),
            ProjStyle::Snow => (Color::srgb(0.75, 0.9, 1.0), 0.7),
            ProjStyle::Arrow => (Color::srgb(1.0, 0.9, 0.5), 0.4),
        };
        crate::fx::poof(
            &mut commands,
            p_tf.translation,
            trail.0,
            &cube,
            &mut materials,
            1,
            0.5,
            0.12 * trail.1,
        );
        let Ok((_, mut mob, m_tf)) = mobs.get_mut(proj.target) else {
            commands.entity(p_entity).despawn(); // target gone
            continue;
        };
        let target_pos = m_tf.translation() + Vec3::Y * 0.6;
        let flat_from = Vec2::new(p_tf.translation.x, p_tf.translation.z);
        let flat_to = Vec2::new(target_pos.x, target_pos.z);
        let flat_dist = flat_from.distance(flat_to);
        let step = proj.speed * time.delta_secs();

        if flat_dist <= step.max(0.25) {
            // hit!
            mob.hp -= proj.damage;
            let hit_pos = m_tf.translation();
            match proj.style {
                ProjStyle::Fire => {
                    commands.entity(proj.target).insert(Burning {
                        dps: proj.damage * 0.5,
                        total: Timer::from_seconds(3.0, TimerMode::Once),
                        poof: Timer::from_seconds(0.5, TimerMode::Repeating),
                    });
                    crate::audio::play_at(&mut commands, &lib.explosion_crunch, hit_pos, 0.5, rand::rng().random_range(0.95..1.1));
                }
                ProjStyle::Snow => {
                    // chill: slows the mob and tints it icy blue (frozen_tint)
                    commands
                        .entity(proj.target)
                        .insert(Frozen(Timer::from_seconds(proj.freeze, TimerMode::Once)));
                    crate::fx::poof(
                        &mut commands,
                        hit_pos,
                        Color::srgb(0.75, 0.9, 1.0),
                        &cube,
                        &mut materials,
                        5,
                        1.4,
                        0.14,
                    );
                    crate::audio::play_at(&mut commands, &lib.shield_hit, hit_pos, 0.5, rand::rng().random_range(1.0..1.15));
                }
                ProjStyle::Tnt => {
                    crate::audio::play_at(&mut commands, &lib.explosion_crunch, hit_pos, 0.5, rand::rng().random_range(0.9..1.05));
                }
                ProjStyle::Arrow => {
                    crate::audio::play_at(&mut commands, &lib.hit_light, hit_pos, 0.5, rand::rng().random_range(0.95..1.1));
                }
            }
            if proj.splash > 0.0 {
                for (other, mut other_mob, other_tf) in mobs.iter_mut() {
                    if other != proj.target
                        && other_tf.translation().distance(hit_pos) <= proj.splash
                    {
                        other_mob.hp -= proj.damage * 0.6;
                    }
                }
                // the big visible boom: fireball + shockwave ring + sparks
                crate::fx::explosion(&mut commands, hit_pos, &cube, &mut materials, &mut meshes);
                crate::audio::play_at(&mut commands, &lib.explosion, hit_pos, 0.7, rand::rng().random_range(0.9..1.1));
            }
            commands.entity(p_entity).despawn();
        } else {
            let dir = (flat_to - flat_from).normalize();
            p_tf.translation.x += dir.x * step;
            p_tf.translation.z += dir.y * step;
            if proj.arc > 0.0 {
                let progress = (1.0 - flat_dist / proj.start_dist).clamp(0.0, 1.0);
                let base_y = proj.start.y.lerp(target_pos.y, progress);
                p_tf.translation.y = base_y + (progress * std::f32::consts::PI).sin() * proj.arc;
                p_tf.rotation = Quat::from_rotation_x(-(progress * std::f32::consts::PI).cos() * 0.8);
            } else {
                let to_target = target_pos - p_tf.translation;
                p_tf.translation.y += to_target.y.signum() * step * 0.4
                    * (to_target.y.abs() / (flat_dist + 0.001)).clamp(0.0, 1.0);
                let want = Quat::from_rotation_y(-dir.y.atan2(dir.x));
                p_tf.rotation = want;
                // arrows fly point-first: align the long axis with the shot line
                if proj.style == ProjStyle::Arrow {
                    let pitch = (to_target.y).atan2(flat_dist);
                    p_tf.rotation = Quat::from_rotation_y(-dir.y.atan2(dir.x))
                        * Quat::from_rotation_x(-pitch);
                }
            }
        }
    }
}

/// Idle flair: blaze flames orbit their core, the ender crystal spins & bobs.
fn tower_flair(
    time: Res<Time>,
    mut flames: Query<(&OrbitFlame, &mut Transform), Without<CrystalCore>>,
    mut crystals: Query<&mut Transform, (With<CrystalCore>, Without<OrbitFlame>)>,
) {
    let t = time.elapsed_secs();
    for (flame, mut tf) in flames.iter_mut() {
        let a = t * 2.4 + flame.phase;
        tf.translation = Vec3::new(
            a.cos() * 0.42,
            0.2 + 0.1 * (t * 3.1 + flame.phase).sin(),
            a.sin() * 0.42,
        );
        // flames flicker in size
        let s = 0.13 + 0.04 * (t * 7.0 + flame.phase * 2.0).sin();
        tf.scale = Vec3::splat(s);
    }
    for mut tf in crystals.iter_mut() {
        tf.rotation = Quat::from_rotation_y(t * 1.7) * Quat::from_rotation_z(0.6);
        tf.translation.y = 0.4 + 0.09 * (t * 2.1).sin();
    }
}

/// Kick a tower's head back: sets its Recoil to full. Called on fire.
fn trigger_recoil(
    children: &Children,
    recoil_heads: &mut Query<&mut Recoil, With<TowerHead>>,
) {
    for child in children.iter() {
        if let Ok(mut recoil) = recoil_heads.get_mut(child) {
            recoil.kick = 1.0;
        }
    }
}

/// Spring the tower heads back from recoil after firing.
fn tower_recoil(
    time: Res<Time>,
    towers: Query<(&Tower, &Children)>,
    mut heads: Query<(&mut Transform, &mut Recoil), With<TowerHead>>,
) {
    for (_tower, children) in towers.iter() {
        for child in children.iter() {
            if let Ok((mut tf, mut recoil)) = heads.get_mut(child) {
                if recoil.kick > 0.0 {
                    // exponential recovery: fast at first, smooth landing
                    recoil.kick = (recoil.kick - 6.0 * time.delta_secs()).max(0.0);
                }
                // kick shoves the head back along its facing (-Z local) and dips it
                tf.translation.z = -recoil.kick * 0.18;
                tf.translation.y = 0.95 - recoil.kick * 0.06;
            }
        }
    }
}

/// Bob the golden level badges gently so upgrades read as alive.
fn badge_bob(time: Res<Time>, mut badges: Query<(&LevelBadge, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (badge, mut tf) in badges.iter_mut() {
        // per-level phase offset so multiple stars don't move in lockstep
        let phase = t * 2.0 + badge.level as f32 * 1.3;
        tf.translation.y = 1.75 + 0.16 * badge.level as f32 + (phase.sin()) * 0.04;
    }
}

pub struct TowerPlugin;

impl Plugin for TowerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<LaserMaterial>::default())
            .init_resource::<SelectedTower>()
            .init_resource::<SelectedTowerEntity>()
            .init_resource::<PanelAction>()
            .add_systems(Startup, setup_ghost)
            .add_systems(
                Update,
                (
                    ghost_preview,
                    tower_selection,
                    place_towers,
                    upgrade_tower_simple,
                    controller_build,
                    tower_panel_actions,
                    laser_fade,
                    tower_aim,
                    tower_recoil,
                    badge_bob,
                    tower_flair,
                    tower_shooting,
                    projectile_update,
                )
                    .run_if(in_state(crate::menu::GameState::InGame)),
            );
    }
}
