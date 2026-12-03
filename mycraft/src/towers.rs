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
        // base (cost, range, cooldown, damage, splash)
        let (cost, range, cd, dmg, splash) = match self {
            TowerKind::Archer => (50, 6.0, 0.34, 8.0, 0.0), // ~3 shots/s: the rapid-fire tower
            TowerKind::SnowGolem => (75, 4.0, 1.1, 2.0, 0.0), // snowball hit + chill
            TowerKind::Cannon => (120, 7.0, 2.2, 18.0, 1.8),
            TowerKind::Blaze => (150, 5.0, 1.2, 4.0, 0.0), // damage + sets fire
            TowerKind::EnderCrystal => (200, 6.5, 1.6, 14.0, 0.0), // chain lightning
        };
        // the windup draw now runs before every shot and adds to the fire
        // cycle — subtract it from the reload so the effective rate of fire
        // is unchanged (playtest: towers felt like they stopped shooting)
        (cost, range, (cd - windup_time(self)).max(0.2), dmg, splash)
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
    /// Steve repairs a creeper-damaged tower (only when standing in reach).
    Repair,
}

/// Marker for the translucent build-preview model (not a real Tower).
#[derive(Component)]
pub struct BuildGhostModel;

/// The shared translucent material used by every cube of the ghost model.
#[derive(Resource, Clone)]
pub struct GhostMat(pub Handle<StandardMaterial>);

/// Which ghost model is currently spawned (rebuilt when the selection changes).
#[derive(Resource, Default)]
pub struct GhostTower {
    pub entity: Option<Entity>,
    pub kind: Option<TowerKind>,
}

/// Spawns a tower's cube parts: moving parts as children of the turret
/// pivots, static body parts collected for merging (`fixed`).
struct Parts<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    cube: Handle<Mesh>,
    statics: Vec<(Handle<StandardMaterial>, Vec3, Vec3)>,
}

impl Parts<'_, '_, '_> {
    /// A static body block (tower-root space): merged with the other static
    /// blocks of the same material into one shared mesh per tower kind.
    fn fixed(&mut self, mat: &Handle<StandardMaterial>, pos: Vec3, scale: Vec3) {
        self.statics.push((mat.clone(), pos, scale));
    }

    fn cube(&mut self, parent: Entity, mat: &Handle<StandardMaterial>, pos: Vec3, scale: Vec3) -> Entity {
        self.commands
            .spawn((
                Mesh3d(self.cube.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(pos).with_scale(scale),
                ChildOf(parent),
            ))
            .id()
    }

    fn cube_rot(&mut self, parent: Entity, mat: &Handle<StandardMaterial>, pos: Vec3, rot: Quat, scale: Vec3) -> Entity {
        let e = self.cube(parent, mat, pos, scale);
        self.commands
            .entity(e)
            .insert(Transform::from_translation(pos).with_rotation(rot).with_scale(scale));
        e
    }

    /// An empty transform node (rotation pivot) under `parent`.
    fn pivot(&mut self, parent: Entity, pos: Vec3) -> Entity {
        self.commands
            .spawn((Transform::from_translation(pos), Visibility::default(), ChildOf(parent)))
            .id()
    }
}

/// Height of the turret pivot (top of the static tower body) per kind.
/// Low foundations (playtest: the ~2.5–3 tall towers were too high — the
/// "fundament" ate most of it); whole towers stand ~1.3–1.8.
fn turret_height(kind: TowerKind) -> f32 {
    match kind {
        TowerKind::Archer => 1.07,
        TowerKind::SnowGolem => 0.28,
        TowerKind::Cannon => 0.65,
        TowerKind::Blaze => 0.97,
        TowerKind::EnderCrystal => 1.1,
    }
}

/// Weapon pivot rest position (in turret space) and the muzzle (in weapon
/// space) per kind — where shots visibly leave the tower.
fn weapon_mount(kind: TowerKind) -> (Vec3, Vec3) {
    match kind {
        TowerKind::Archer => (Vec3::new(0.0, 0.28, 0.0), Vec3::new(0.0, 0.05, 0.5)),
        TowerKind::SnowGolem => (Vec3::new(0.0, 1.12, 0.0), Vec3::new(0.0, -0.08, 0.32)),
        TowerKind::Cannon => (Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.0, 0.0, 0.56)),
        TowerKind::Blaze => (Vec3::new(0.0, 0.42, 0.0), Vec3::new(0.0, 0.0, 0.26)),
        TowerKind::EnderCrystal => (Vec3::new(0.0, 0.45, 0.0), Vec3::ZERO),
    }
}

/// Golden level badges float here (tower-local), above the tallest part.
const BADGE_Y: f32 = 2.1;

#[allow(clippy::too_many_arguments)]
pub fn spawn_tower(
    commands: &mut Commands,
    kind: TowerKind,
    tile: (i32, i32),
    cube: &CubeMesh,
    mats: &BlockMats,
    materials: &mut Assets<StandardMaterial>,
    meshes: &mut Assets<Mesh>,
    ghost_mat: Option<Handle<StandardMaterial>>,
) -> Entity {
    use crate::fx::{FxBlend, FxLook, fx_material};
    let p = world::tile_to_world(tile.0, tile.1);
    let (_, _, cd, _, _) = kind.stats();
    let ghost = ghost_mat.is_some();

    // in ghost mode every cube shares one translucent material, so the whole
    // model reads as a 50%-opacity preview of what will be built
    let gm = |m: &Handle<StandardMaterial>| -> Handle<StandardMaterial> {
        ghost_mat.clone().unwrap_or_else(|| m.clone())
    };
    // tower-specific colors come from the shared FX palette — emissive ones
    // (ice, fire, crystal) glow under Bloom at night
    let mut look = |look: FxLook| match &ghost_mat {
        Some(g) => g.clone(),
        None => fx_material(materials, look, None),
    };
    let ice = look(FxLook::solid(Color::srgb(0.65, 0.85, 1.0), 1.4));
    let crystal = look(FxLook::solid(Color::srgb(0.75, 0.35, 1.0), 2.0));
    let obsidian = look(FxLook::solid(Color::srgb(0.09, 0.06, 0.13), 0.0));
    let iron = look(FxLook::solid(Color::srgb(0.32, 0.32, 0.35), 0.0));
    let coal = look(FxLook::solid(Color::srgb(0.06, 0.06, 0.06), 0.0));
    let pumpkin = look(FxLook::solid(Color::srgb(0.88, 0.5, 0.12), 0.0));
    let lantern = look(FxLook::solid(Color::srgb(1.0, 0.75, 0.25), 2.0));
    let rod = look(FxLook::solid(Color::srgb(1.0, 0.78, 0.25), 1.8));
    let fuse = look(FxLook::solid(Color::srgb(1.0, 0.55, 0.1), 2.2));
    let glass = look(FxLook {
        color: Color::srgba(0.85, 0.6, 1.0, 0.3),
        emissive: LinearRgba::rgb(0.4, 0.15, 0.6),
        blend: FxBlend::Blend,
        unlit: false,
    });

    let root = commands
        .spawn((Transform::from_xyz(p.x, 0.0, p.y), Visibility::default()))
        .id();
    if ghost {
        commands.entity(root).insert(BuildGhostModel);
    } else {
        commands.entity(root).insert((
            Tower {
                kind,
                // Once: stays "ready" after reloading until the next shot
                // resets it (a Repeating timer is only finished for the
                // single frame it wraps — that starved the windup)
                cooldown: Timer::from_seconds(cd, TimerMode::Once),
                level: 1,
                hp: 100.0,
                max_hp: 100.0,
                charge: 0.0,
                target: None,
                on_target: false,
            },
            // pop-in bounce when the tower is built
            BuildPop(Timer::from_seconds(0.3, TimerMode::Once)),
        ));
    }

    let (weapon_rest, muzzle) = weapon_mount(kind);
    let mut b = Parts {
        commands,
        cube: cube.0.clone(),
        statics: Vec::new(),
    };
    // shared cobblestone plinth
    b.fixed(&gm(&mats.cobble), Vec3::new(0.0, 0.1, 0.0), Vec3::new(0.96, 0.2, 0.96));
    // turret (yaw only) on top of the static body, weapon (pitch) on the turret
    let head = b.pivot(root, Vec3::Y * turret_height(kind));
    let barrel = b.pivot(head, weapon_rest);
    b.commands.entity(head).insert(TowerHead);
    b.commands.entity(barrel).insert((
        TowerBarrel {
            muzzle,
            rest: weapon_rest,
        },
        Recoil { kick: 0.0 },
    ));
    let windup = |part: WindupKind| WindupPart { tower: root, part };

    match kind {
        // ---- Archer: stone footing, log-framed plank keep, crenellated
        // platform, swivelling crossbow on top ----
        TowerKind::Archer => {
            b.fixed(&gm(&mats.stone), Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.8, 0.2, 0.8));
            b.fixed(&gm(&mats.planks), Vec3::new(0.0, 0.675, 0.0), Vec3::new(0.6, 0.55, 0.6));
            for sx in [-1.0f32, 1.0] {
                for sz in [-1.0f32, 1.0] {
                    b.fixed(&gm(&mats.log), Vec3::new(sx * 0.32, 0.68, sz * 0.32), Vec3::new(0.17, 0.6, 0.17));
                    // corner merlons on the platform
                    b.fixed(&gm(&mats.log), Vec3::new(sx * 0.4, 1.2, sz * 0.4), Vec3::new(0.2, 0.26, 0.2));
                }
            }
            // arrow slits on all four faces
            for (dx, dz) in [(0.0, 1.0), (0.0, -1.0), (1.0, 0.0), (-1.0, 0.0)] {
                let size = if dx == 0.0 { Vec3::new(0.08, 0.22, 0.02) } else { Vec3::new(0.02, 0.22, 0.08) };
                b.fixed(&coal, Vec3::new(dx * 0.31, 0.7, dz * 0.31), size);
            }
            // platform floor
            b.fixed(&gm(&mats.planks), Vec3::new(0.0, 1.01, 0.0), Vec3::new(1.0, 0.12, 1.0));
            // swivel post
            b.cube(head, &gm(&mats.log), Vec3::new(0.0, 0.1, 0.0), Vec3::new(0.12, 0.2, 0.12));
            // crossbow: stock, grip, flexing limbs, loaded bolt
            b.cube(barrel, &gm(&mats.planks), Vec3::new(0.0, 0.0, 0.08), Vec3::new(0.1, 0.1, 0.62));
            b.cube(barrel, &gm(&mats.log), Vec3::new(0.0, -0.08, -0.12), Vec3::new(0.08, 0.12, 0.08));
            let bow = b.cube(barrel, &gm(&mats.log), BOW_REST, Vec3::new(0.62, 0.06, 0.07));
            b.commands.entity(bow).insert(windup(WindupKind::Bow));
            b.cube(barrel, &iron, Vec3::new(0.0, 0.07, 0.44), Vec3::new(0.05, 0.05, 0.1));
        }
        // ---- Snow Tower: a real snow golem (two snow blocks, stick arms,
        // carved pumpkin head) on an ice plate — it turns and nods to aim,
        // spitting snowballs from its mouth ----
        TowerKind::SnowGolem => {
            b.fixed(&ice, Vec3::new(0.0, 0.24, 0.0), Vec3::new(0.8, 0.08, 0.8));
            // ice spikes on the plate corners
            for sx in [-1.0f32, 1.0] {
                for sz in [-1.0f32, 1.0] {
                    b.fixed(&ice, Vec3::new(sx * 0.33, 0.36, sz * 0.33), Vec3::new(0.08, 0.18, 0.08));
                }
            }
            // golem body (turns with the turret)
            b.cube(head, &gm(&mats.snow), Vec3::new(0.0, 0.25, 0.0), Vec3::splat(0.5));
            b.cube(head, &gm(&mats.snow), Vec3::new(0.0, 0.71, 0.0), Vec3::splat(0.42));
            // stick arms raised outward
            for side in [-1.0f32, 1.0] {
                b.cube_rot(
                    head,
                    &gm(&mats.log),
                    Vec3::new(side * 0.36, 0.77, 0.0),
                    Quat::from_rotation_z(side * 0.45),
                    Vec3::new(0.42, 0.05, 0.05),
                );
            }
            // pumpkin head = the weapon pivot: carved glowing face + stem
            b.cube(barrel, &pumpkin, Vec3::ZERO, Vec3::splat(0.4));
            for side in [-1.0f32, 1.0] {
                b.cube(barrel, &lantern, Vec3::new(side * 0.09, 0.06, 0.205), Vec3::new(0.08, 0.08, 0.02));
            }
            b.cube(barrel, &lantern, Vec3::new(0.0, -0.08, 0.205), Vec3::new(0.2, 0.05, 0.02));
            b.cube(barrel, &gm(&mats.log), Vec3::new(0.0, 0.24, 0.0), Vec3::new(0.06, 0.08, 0.06));
            let ball = b.cube(barrel, &gm(&mats.snow), SNOWBALL_REST, Vec3::splat(0.14));
            b.commands.entity(ball).insert(windup(WindupKind::Snowball));
        }
        // ---- TNT Cannon: stone-brick bunker with merlons; a wheeled iron
        // cannon on a turntable, TNT ammo block with a sparking fuse ----
        TowerKind::Cannon => {
            b.fixed(&gm(&mats.stone_bricks), Vec3::new(0.0, 0.425, 0.0), Vec3::new(0.84, 0.45, 0.84));
            for sx in [-1.0f32, 1.0] {
                for sz in [-1.0f32, 1.0] {
                    b.fixed(&gm(&mats.cobble), Vec3::new(sx * 0.34, 0.735, sz * 0.34), Vec3::new(0.2, 0.17, 0.2));
                }
            }
            b.cube(head, &iron, Vec3::new(0.0, 0.03, 0.0), Vec3::new(0.56, 0.06, 0.56));
            for side in [-1.0f32, 1.0] {
                b.cube(head, &gm(&mats.planks), Vec3::new(side * 0.2, 0.21, 0.0), Vec3::new(0.08, 0.3, 0.5));
                b.cube(head, &gm(&mats.log), Vec3::new(side * 0.26, 0.17, 0.05), Vec3::new(0.06, 0.28, 0.28));
            }
            let tnt = b.cube(head, &gm(&mats.tnt), CHARGE_REST, Vec3::splat(0.3));
            b.commands.entity(tnt).insert(windup(WindupKind::Charge));
            let spark = b.cube(head, &fuse, CHARGE_REST + Vec3::new(0.0, 0.19, 0.0), Vec3::splat(0.07));
            b.commands.entity(spark).insert(FuseSpark);
            // the barrel itself (slides back while charging)
            let tube = b.cube(barrel, &iron, CANNON_TUBE_REST, Vec3::new(0.22, 0.22, 0.78));
            b.commands.entity(tube).insert(windup(WindupKind::Barrel));
            b.cube(barrel, &coal, Vec3::new(0.0, 0.0, 0.5), Vec3::new(0.28, 0.28, 0.07));
            b.cube(barrel, &iron, Vec3::new(0.0, 0.0, -0.3), Vec3::new(0.12, 0.12, 0.08));
        }
        // ---- Blaze: obsidian pillar with a fire brazier; a floating blaze
        // (flame core with a face, orbiting fire rods) turns to aim ----
        TowerKind::Blaze => {
            b.fixed(&obsidian, Vec3::new(0.0, 0.475, 0.0), Vec3::new(0.6, 0.55, 0.6));
            b.fixed(&gm(&mats.cobble), Vec3::new(0.0, 0.26, 0.0), Vec3::new(0.7, 0.12, 0.7));
            // brazier walls + glowing fire bed
            for side in [-1.0f32, 1.0] {
                b.fixed(&gm(&mats.cobble), Vec3::new(0.0, 0.86, side * 0.34), Vec3::new(0.8, 0.22, 0.12));
                b.fixed(&gm(&mats.cobble), Vec3::new(side * 0.34, 0.86, 0.0), Vec3::new(0.12, 0.22, 0.56));
            }
            b.fixed(&gm(&mats.flame), Vec3::new(0.0, 0.78, 0.0), Vec3::new(0.56, 0.06, 0.56));
            // orbiting blaze rods (animated in tower_flair)
            for i in 0..4 {
                let r = b.cube(head, &rod, Vec3::new(0.0, 0.42, 0.0), Vec3::new(0.08, 0.34, 0.08));
                b.commands.entity(r).insert(OrbitFlame {
                    phase: i as f32 * std::f32::consts::TAU / 4.0,
                });
            }
            let core = b.cube(barrel, &gm(&mats.flame), Vec3::ZERO, Vec3::splat(BLAZE_CORE_SIZE));
            b.commands.entity(core).insert(windup(WindupKind::Core));
            for side in [-1.0f32, 1.0] {
                b.cube(barrel, &coal, Vec3::new(side * 0.08, 0.04, 0.175), Vec3::new(0.07, 0.05, 0.02));
            }
            if !ghost {
                // warm flickering point light so the brazier lights the area
                b.commands.spawn((
                    PointLight {
                        color: Color::srgb(1.0, 0.55, 0.15),
                        intensity: 900.0,
                        range: 7.0,
                        shadows_enabled: false,
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.4, 0.0),
                    BlazeLight,
                    ChildOf(head),
                ));
            }
        }
        // ---- Ender Crystal: short obsidian End pillar + bedrock block; the
        // crystal floats above in a spinning glass frame with orbit shards ----
        TowerKind::EnderCrystal => {
            b.fixed(&obsidian, Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.66, 0.6, 0.66));
            b.fixed(&gm(&mats.cobble), Vec3::new(0.0, 0.95, 0.0), Vec3::new(0.46, 0.3, 0.46));
            let core = b.cube(barrel, &crystal, Vec3::ZERO, Vec3::splat(0.26));
            b.commands.entity(core).insert(CrystalCore);
            let frame = b.cube(barrel, &glass, Vec3::ZERO, Vec3::splat(0.46));
            b.commands.entity(frame).insert(CrystalFrame);
            for i in 0..3 {
                let s = b.cube(barrel, &crystal, Vec3::ZERO, Vec3::splat(0.08));
                b.commands.entity(s).insert(OrbitShard {
                    phase: i as f32 * std::f32::consts::TAU / 3.0,
                });
            }
            if !ghost {
                b.commands.spawn((
                    PointLight {
                        color: Color::srgb(0.65, 0.3, 1.0),
                        intensity: 700.0,
                        range: 6.5,
                        shadows_enabled: false,
                        ..default()
                    },
                    Transform::default(),
                    CrystalLight,
                    ChildOf(barrel),
                ));
            }
        }
    }
    // ---- static body: one merged mesh per material, shared by every tower
    // of this kind (~20 cube entities → 2–5; identical meshes batch) ----
    let mut groups: Vec<(Handle<StandardMaterial>, Vec<(Vec3, Vec3)>)> = Vec::new();
    for (mat, pos, scale) in std::mem::take(&mut b.statics) {
        match groups.iter_mut().find(|(m, _)| *m == mat) {
            Some((_, cubes)) => cubes.push((pos, scale)),
            None => groups.push((mat, vec![(pos, scale)])),
        }
    }
    for (i, (mat, cubes)) in groups.into_iter().enumerate() {
        // groups come out in the same order for every tower of a kind, so the
        // (kind, ghost, group) key always names the same geometry
        let key = 0x544f_5752_0000_0000 | (kind as u64) << 16 | (ghost as u64) << 8 | i as u64;
        let mesh = crate::fx::fx_mesh(meshes, key, || world::merged_cubes(&cubes));
        commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::default(), ChildOf(root)));
    }
    commands.entity(root).insert(TowerRig { head, barrel });
    root
}

/// Fuse spark on the TNT cannon flickers.
#[derive(Component)]
struct FuseSpark;

/// Blaze brazier point light (flickers in tower_flair).
#[derive(Component)]
struct BlazeLight;

/// Ender crystal aura point light (pulses in tower_flair).
#[derive(Component)]
struct CrystalLight;

/// The ender crystal's translucent glass frame (counter-spins the core).
#[derive(Component)]
struct CrystalFrame;

/// Small shard orbiting the ender crystal.
#[derive(Component)]
struct OrbitShard {
    phase: f32,
}

// ---- windup animation parts (per-kind "draw" before firing, driven by
// `tower_windup` from the owning tower's `Tower::charge`) ----

/// Which windup motion a part plays.
#[derive(Clone, Copy)]
enum WindupKind {
    /// archer: crossbow limbs pull back like a bowstring being drawn
    Bow,
    /// cannon: the barrel slides back into the carriage
    Barrel,
    /// cannon: the TNT ammo block swells
    Charge,
    /// snow golem: the snowball pulls into the mouth
    Snowball,
    /// blaze: the flame core swells
    Core,
}

#[derive(Component)]
struct WindupPart {
    tower: Entity,
    part: WindupKind,
}

// rest poses of the windup parts (spawn + animation share these)
const BOW_REST: Vec3 = Vec3::new(0.0, 0.02, 0.36);
const SNOWBALL_REST: Vec3 = Vec3::new(0.0, -0.08, 0.26);
const CHARGE_REST: Vec3 = Vec3::new(0.0, 0.21, -0.36);
const CANNON_TUBE_REST: Vec3 = Vec3::new(0.0, 0.0, 0.12);
const BLAZE_CORE_SIZE: f32 = 0.34;

/// How long a tower's windup draw takes before the shot releases.
pub fn windup_time(kind: TowerKind) -> f32 {
    match kind {
        TowerKind::Archer => 0.12, // snappy bow draw — the archer is the fast tower
        TowerKind::Cannon => 0.55,
        TowerKind::Blaze => 0.42,
        TowerKind::SnowGolem => 0.35,
        TowerKind::EnderCrystal => 0.3,
    }
}

/// Click a tower with R? No — simpler: right-click upgrades the nearest tower
/// within 1 tile of the click point.
fn upgrade_tower_simple(
    mut commands: Commands,
    right_click: Res<crate::camera::RightClick>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut game: ResMut<Game>,
    mut towers: Query<(Entity, &Transform, &mut Tower)>,
    lib: Res<crate::audio::SoundLibrary>,
    ui_blocked: Res<crate::ui::UiBlocked>,
) {
    // only a true right-CLICK (not a camera orbit drag) upgrades — see
    // `right_click_detector` in camera.rs
    if !right_click.0 || game.game_over {
        return;
    }
    if ui_blocked.0 {
        return;
    }
    let (camera, cam_tf) = *camera;
    let Some(hit) = crate::camera::cursor_ground_point(&window, camera, cam_tf) else {
        return;
    };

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
        if try_upgrade(&mut commands, &mut game, entity, &mut tower) {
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
    meshes: &mut Assets<Mesh>,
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
    spawn_tower(commands, kind, tile, cube, mats, materials, meshes, None);
    // placement juice: soil puffs where the tower lands
    let p = world::tile_to_world(tile.0, tile.1);
    crate::fx::poof(
        commands,
        Vec3::new(p.x, 0.1, p.y),
        Color::srgb(0.55, 0.45, 0.3),
        cube,
        materials,
        6,
        1.8,
        0.14,
    );
    true
}

/// Tile-occupancy check shared by mouse and controller building.
fn tile_occupied(towers: &Query<&Transform, With<Tower>>, tile: (i32, i32)) -> bool {
    towers.iter().any(|tf| tower_tile(tf) == tile)
}

/// The tile a tower stands on.
fn tower_tile(tf: &Transform) -> (i32, i32) {
    world::world_to_tile(Vec2::new(tf.translation.x, tf.translation.z))
}

/// Start an upgrade on a tower (Steve clicked it / pressed U). The tower pays
/// the cost now but only levels up when the cast finishes — and while casting
/// it cannot shoot. Returns true if the upgrade was started.
fn try_upgrade(
    commands: &mut Commands,
    game: &mut Game,
    entity: Entity,
    tower: &mut Tower,
) -> bool {
    if tower.level >= 3 {
        return false;
    }
    let cost = tower.kind.upgrade_cost(tower.level + 1);
    if game.emeralds < cost {
        return false;
    }
    game.emeralds -= cost;
    // 2.5 s upgrade cast; tower is inert while `Upgrading` is attached
    commands.entity(entity).insert(Upgrading {
        timer: Timer::from_seconds(2.5, TimerMode::Once),
    });
    true
}

/// Tick upgrade casts: sparks while building, then apply the level-up.
fn upgrade_progress(
    mut commands: Commands,
    time: Res<Time>,
    cube: Res<CubeMesh>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut towers: Query<(Entity, &Transform, &mut Tower, &mut Upgrading)>,
) {
    for (entity, tf, mut tower, mut up) in towers.iter_mut() {
        up.timer.tick(time.delta());
        // hammering sparks while Steve works on the tower
        if up.timer.just_finished() || (up.timer.fraction() * 10.0) as u32 % 2 == 0 {
            if rand::rng().random_bool(0.3) {
                crate::fx::poof(
                    &mut commands,
                    tf.translation + Vec3::Y * (0.8 + 0.5 * rand::rng().random::<f32>()),
                    Color::srgb(1.0, 0.9, 0.3),
                    &cube,
                    &mut materials,
                    1,
                    1.2,
                    0.1,
                );
            }
        }
        if !up.timer.is_finished() {
            continue;
        }
        commands.entity(entity).remove::<Upgrading>();
        // ---- level up! ----
        tower.level += 1;
        let (_, _, cd, _, _) = tower.kind.scaled(tower.level);
        tower.cooldown = Timer::from_seconds(cd, TimerMode::Once);
        crate::fx::poof(
            &mut commands,
            tf.translation + Vec3::Y * 1.2,
            Color::srgb(1.0, 0.9, 0.3),
            &cube,
            &mut materials,
            14,
            3.0,
            0.22,
        );
        crate::fx::light_flash(
            &mut commands,
            tf.translation + Vec3::Y * 1.2,
            Color::srgb(1.0, 0.85, 0.3),
            14000.0,
            8.0,
            0.3,
        );
        // golden badge floats above the tower: one star per level beyond 1.
        // A child of the tower, so selling/destroying it removes the badge.
        let badge_mat = crate::fx::fx_material(
            &mut materials,
            crate::fx::FxLook::solid(Color::srgb(1.0, 0.82, 0.2), 2.0),
            None,
        );
        let badge_level = tower.level;
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(badge_mat),
            Transform::from_xyz(0.0, BADGE_Y, 0.0)
                .with_scale(Vec3::splat(0.14 + 0.05 * (badge_level - 2) as f32)),
            LevelBadge { level: badge_level },
            ChildOf(entity),
        ));
    }
}

/// Steve repairs a creeper-damaged tower — only when standing close enough.
/// Costs a few emeralds. Returns true on success.
fn try_repair(
    game: &mut Game,
    tower: &mut Tower,
    player_pos: Vec3,
    tower_pos: Vec3,
) -> bool {
    const REPAIR_COST: u32 = 25;
    if tower.hp >= tower.max_hp {
        return false;
    }
    if Vec2::new(player_pos.x - tower_pos.x, player_pos.z - tower_pos.z).length() > REACH + 1.0 {
        return false; // Steve has to walk over first
    }
    if game.emeralds < REPAIR_COST {
        return false;
    }
    game.emeralds -= REPAIR_COST;
    tower.hp = tower.max_hp;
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
    player: Query<&Transform, With<Player>>,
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
    // (R, not E: E walks Steve right)
    if keys.just_pressed(KeyCode::KeyR) {
        request = Some(PanelRequest::Repair);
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
            if try_upgrade(&mut commands, &mut game, selected, &mut tower) {
                crate::audio::play_at(&mut commands, &lib.powerup, tf.translation + Vec3::Y, 0.7, 1.0);
            } else {
                crate::audio::play(&mut commands, &lib.ui_error, 0.6, 1.0);
            }
        }
        PanelRequest::Repair => {
            let pp = player.iter().next().map(|t| t.translation).unwrap_or_default();
            if try_repair(&mut game, &mut tower, pp, tf.translation) {
                commands.entity(selected).remove::<TowerBurning>();
                crate::fx::poof(&mut commands, tf.translation + Vec3::Y, Color::srgb(0.4, 1.0, 0.5), &cube, &mut materials, 10, 2.0, 0.18);
                crate::audio::play_at(&mut commands, &lib.build_place, tf.translation, 0.7, 1.1);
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
    mut meshes: ResMut<Assets<Mesh>>,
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
                if try_build_at(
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
                    &mut meshes,
                ) {
                    // building consumes the selection
                    selected.0 = None;
                }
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
                if let Ok((_, _, mut tower)) = towers.get_mut(e) {
                    try_upgrade(&mut commands, &mut game, e, &mut tower);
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
    // one translucent material shared by every cube of the ghost model —
    // tinted green/red each frame by validity in ghost_preview
    let ghost_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.4, 1.0, 0.4, 0.5),
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    commands.insert_resource(GhostMat(ghost_mat));
    // Range preview: ONE flat translucent disc — the actual shootable area.
    let ring_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 0.6, 0.12),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    // Circle is in the XY plane; rotate -90° about X so its face points UP.
    let mut ring_tf = Transform::from_xyz(0.0, 0.06, 0.0);
    ring_tf.rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    commands.spawn((
        Mesh3d(meshes.add(Mesh::from(bevy::math::primitives::Circle::new(6.0)))),
        MeshMaterial3d(ring_mat),
        ring_tf,
        Visibility::Hidden,
        RangeRing,
    ));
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

/// Respawn the translucent ghost model when the selected tower kind changes
/// (or remove it when nothing is selected). Split from `ghost_preview` to
/// stay under the 16-system-parameter limit.
fn ghost_rebuild(
    mut commands: Commands,
    cube: Res<CubeMesh>,
    mats: Res<BlockMats>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    ghost_mat: Res<GhostMat>,
    mut ghost: ResMut<GhostTower>,
    selected: Res<SelectedTower>,
    game: Res<Game>,
) {
    let want = if game.game_over { None } else { selected.0 };
    if ghost.kind == want {
        return;
    }
    if let Some(e) = ghost.entity.take() {
        commands.entity(e).despawn();
    }
    ghost.kind = want;
    if let Some(kind) = want {
        let e = spawn_tower(
            &mut commands,
            kind,
            (0, 0),
            &cube,
            &mats,
            &mut materials,
            &mut meshes,
            Some(ghost_mat.0.clone()),
        );
        ghost.entity = Some(e);
    }
}

/// Build-preview: position the translucent ghost tower model + range disc at
/// the cursor tile and tint them green/red by build validity.
#[allow(clippy::too_many_arguments)]
fn ghost_preview(
    mut materials: ResMut<Assets<StandardMaterial>>,
    ghost_mat: Res<GhostMat>,
    mut ring_vis: Single<&mut Visibility, (With<RangeRing>, Without<BuildGhostModel>)>,
    mut ring: Single<&mut Transform, (With<RangeRing>, Without<BuildGhostModel>)>,
    mut ghost_model: Query<(&mut Transform, &mut Visibility), (With<BuildGhostModel>, Without<RangeRing>)>,
    ring_mat: Query<
        &MeshMaterial3d<StandardMaterial>,
        (With<RangeRing>, Without<BuildGhostModel>),
    >,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    selected: Res<SelectedTower>,
    selected_entity: Res<SelectedTowerEntity>,
    blocked: Res<Blocked>,
    player: Query<&Transform, (With<Player>, Without<BuildGhostModel>, Without<RangeRing>)>,
    towers: Query<(&Transform, &Tower), (Without<BuildGhostModel>, Without<RangeRing>)>,
    game: Res<Game>,
) {
    let active = !game.game_over && selected.0.is_some();
    let (camera, cam_tf) = *camera;
    let hit = crate::camera::cursor_ground_point(&window, camera, cam_tf);
    let tile = hit.map(|h| world::world_to_tile(Vec2::new(h.x, h.z)));
    let in_map = tile.is_some_and(world::in_bounds);
    let kind = selected.0;
    let range = kind.map(|k| k.stats().1).unwrap_or(0.0);

    if !active || !in_map {
        if let Ok((_tf, mut gvis)) = ghost_model.single_mut() {
            *gvis = Visibility::Hidden;
        }
        // no build preview: show the selected tower's actual (level-scaled)
        // reach instead, so you can see what it covers
        let picked = selected_entity
            .0
            .and_then(|e| towers.get(e).ok())
            .filter(|_| !game.game_over);
        match picked {
            Some((tf, tower)) => {
                let (_, r, _, _, _) = tower.kind.scaled(tower.level);
                **ring_vis = Visibility::Visible;
                ring.translation = Vec3::new(tf.translation.x, 0.06, tf.translation.z);
                ring.scale = Vec3::splat(r / 6.0);
                set_ring_color(&mut materials, &ring_mat, true);
            }
            None => **ring_vis = Visibility::Hidden,
        }
        return;
    }
    let (kind, tile) = (kind.unwrap(), tile.unwrap());

    let p = world::tile_to_world(tile.0, tile.1);
    let player_dist = player
        .iter()
        .next()
        .map(|pt| Vec2::new(pt.translation.x - p.x, pt.translation.z - p.y).length())
        .unwrap_or(f32::INFINITY);
    let in_reach = player_dist <= REACH;
    let occupied = blocked.0.contains(&tile) || towers.iter().any(|(tf, _)| tower_tile(tf) == tile);
    let affordable = game.emeralds >= kind.stats().0;
    let valid = !occupied && affordable && in_reach;

    if let Ok((mut gtf, mut gvis)) = ghost_model.single_mut() {
        *gvis = Visibility::Visible;
        gtf.translation = Vec3::new(p.x, 0.0, p.y);
    }

    **ring_vis = Visibility::Visible;
    ring.translation = Vec3::new(p.x, 0.06, p.y);
    ring.scale = Vec3::splat(range / 6.0); // disc built with radius 6

    // tint the whole ghost model green/red by validity (write only on
    // change — every material write re-uploads it)
    let ghost_col = if valid {
        Color::srgba(0.4, 1.0, 0.4, 0.5)
    } else {
        Color::srgba(1.0, 0.3, 0.3, 0.5)
    };
    if materials.get(&ghost_mat.0).is_some_and(|m| m.base_color != ghost_col)
        && let Some(mat) = materials.get_mut(&ghost_mat.0)
    {
        mat.base_color = ghost_col;
    }
    set_ring_color(&mut materials, &ring_mat, valid);
}

/// Tint the range disc green (ok) or red (can't build) — only writes the
/// material when the color actually changes.
fn set_ring_color(
    materials: &mut Assets<StandardMaterial>,
    ring_mat: &Query<&MeshMaterial3d<StandardMaterial>, (With<RangeRing>, Without<BuildGhostModel>)>,
    valid: bool,
) {
    let want = if valid {
        Color::srgba(0.55, 1.0, 0.55, 0.16)
    } else {
        Color::srgba(1.0, 0.35, 0.35, 0.18)
    };
    if let Ok(handle) = ring_mat.single()
        && materials.get(&handle.0).is_some_and(|m| m.base_color != want)
        && let Some(mat) = materials.get_mut(&handle.0)
    {
        mat.base_color = want;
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

/// A left-click on the ground queued for building this frame (set by
/// `build_click`, consumed by `place_towers` — split so each system stays
/// under the 16-parameter limit).
#[derive(Resource, Default)]
pub struct PendingBuild(pub Option<((i32, i32), Vec3)>);

/// Handle the raw left-click: open the tower panel when clicking a tower,
/// otherwise queue the tile for `place_towers`.
fn build_click(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut selected: ResMut<SelectedTower>,
    mut selected_entity: ResMut<SelectedTowerEntity>,
    mut pending: ResMut<PendingBuild>,
    towers: Query<(Entity, &Transform, &Tower)>,
    interactions: Query<&Interaction, With<Button>>,
    player: Query<&Transform, With<Player>>,
    blocked: Res<Blocked>,
    game: Res<Game>,
    mut move_target: ResMut<crate::player::MoveTarget>,
    lib: Res<crate::audio::SoundLibrary>,
    ui_blocked: Res<crate::ui::UiBlocked>,
    // true while the current mouse press started a click-to-walk (steering)
    mut drag_walk: Local<bool>,
) {
    // (MoveTarget is NOT cleared here: this runs every frame, not just on
    // clicks — a click below replaces or cancels it explicitly)
    pending.0 = None;
    if ui_blocked.0 || game.game_over {
        return;
    }
    // hold-to-walk: while the button that started a walk stays down, keep
    // retargeting to the cursor's ground point (Diablo-style steering)
    if !mouse.pressed(MouseButton::Left) {
        *drag_walk = false;
        return;
    }
    if !mouse.just_pressed(MouseButton::Left) {
        // mid-hold frames only steer an already-started walk — no panel, no build
        if !*drag_walk || move_target.0.is_none() {
            return;
        }
        let (camera, cam_tf) = *camera;
        if let Some(hit) = crate::camera::cursor_ground_point(&window, camera, cam_tf) {
            let tile = world::world_to_tile(Vec2::new(hit.x, hit.z));
            if world::in_bounds(tile) {
                move_target.0 = Some(Vec2::new(hit.x, hit.z));
            }
        }
        return;
    }
    if interactions.iter().any(|i| *i != Interaction::None) {
        return;
    }

    let (camera, cam_tf) = *camera;
    let Some(hit) = crate::camera::cursor_ground_point(&window, camera, cam_tf) else {
        return;
    };
    let tile = world::world_to_tile(Vec2::new(hit.x, hit.z));
    if !world::in_bounds(tile) {
        return;
    }

    // clicked ON a tower? open the upgrade/sell panel instead of building
    for (e, tf, _tower) in towers.iter() {
        if tower_tile(tf) == tile {
            selected_entity.0 = Some(e);
            selected.0 = None;
            move_target.0 = None;
            *drag_walk = false;
            crate::audio::play(&mut commands, &lib.pick_tower, 0.5, 1.0);
            return;
        }
    }
    selected_entity.0 = None;
    // the click means "build here" only with a picked tower, a free tile and
    // Steve in reach — anything else just walks him to the clicked spot
    let in_reach = player.iter().any(|pt| {
        Vec2::new(pt.translation.x - hit.x, pt.translation.z - hit.z).length() <= REACH
    });
    if selected.0.is_some() && !blocked.0.contains(&tile) && in_reach {
        pending.0 = Some((tile, hit));
        move_target.0 = None;
        *drag_walk = false;
    } else {
        move_target.0 = Some(Vec2::new(hit.x, hit.z));
        *drag_walk = true;
    }
}

/// Build the selected tower on the tile queued by `build_click`.
fn place_towers(
    mut commands: Commands,
    mut pending: ResMut<PendingBuild>,
    cube: Res<CubeMesh>,
    mats: Res<BlockMats>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    blocked: Res<Blocked>,
    player: Query<&Transform, With<Player>>,
    mut game: ResMut<Game>,
    selected: Res<SelectedTower>,
    lib: Res<crate::audio::SoundLibrary>,
) {
    let Some((tile, hit)) = pending.0.take() else {
        return;
    };
    if game.game_over || blocked.0.contains(&tile) {
        return;
    }
    let Some(kind) = selected.0 else {
        return;
    };
    // must be standing near enough to build there
    let in_reach = player.iter().any(|pt| {
        Vec2::new(pt.translation.x - hit.x, pt.translation.z - hit.z).length() <= REACH
    });
    if !in_reach {
        return;
    }
    let cost = kind.stats().0;
    if game.emeralds < cost {
        crate::audio::play(&mut commands, &lib.ui_error, 0.6, 1.0); // can't afford
        return;
    }
    game.emeralds -= cost;
    spawn_tower(&mut commands, kind, tile, &cube, &mats, &mut materials, &mut meshes, None);
    crate::audio::play_at(&mut commands, &lib.build_place, hit.with_y(0.5), 0.7, 1.0);
    // placement juice: dust ring on the ground + a couple of soil puffs
    crate::fx::ground_ring(&mut commands, hit, Color::srgb(0.7, 0.6, 0.45), 2.2, 0.4, &mut meshes, &mut materials);
    crate::fx::poof(&mut commands, hit.with_y(0.1), Color::srgb(0.55, 0.45, 0.3), &cube, &mut materials, 6, 1.8, 0.14);
}

// ---------- targeting, aiming, firing ----------

/// Horizontal (ground-plane) distance — tower ranges are circles on the
/// ground, exactly like the range disc shows them.
fn flat_dist(a: Vec3, b: Vec3) -> f32 {
    Vec2::new(a.x - b.x, a.z - b.z).length()
}

/// Seconds a projectile of this kind takes to fly `dist` (horizontal).
fn flight_time(kind: TowerKind, dist: f32) -> f32 {
    match kind {
        TowerKind::Archer => 0.05 + dist / 18.0,
        TowerKind::SnowGolem => 0.05 + dist / 11.0,
        TowerKind::Blaze => 0.05 + dist / 10.0,
        // TNT is lobbed: hang time grows slowly with distance
        TowerKind::Cannon => 0.6 + dist * 0.07,
        TowerKind::EnderCrystal => 0.0,
    }
}

/// Apex height of the projectile's arc above the straight line to the target.
fn arc_height(kind: TowerKind, dist: f32) -> f32 {
    match kind {
        TowerKind::Archer => 0.05 * dist,
        TowerKind::SnowGolem => 0.1 * dist,
        TowerKind::Cannon => 1.2 + 0.22 * dist,
        TowerKind::Blaze | TowerKind::EnderCrystal => 0.0,
    }
}

/// Weapon pitch limits (radians; negative = barrel up). Steep enough to hit
/// a mob right next to the tower from the top of a ~2.5 tall body.
fn pitch_limits(kind: TowerKind) -> (f32, f32) {
    match kind {
        // the TNT mortar lobs nearly straight up at mobs right next to it
        TowerKind::Cannon => (-1.52, 0.6),
        // low towers look UP at big mobs right next to them, down at small ones
        _ => (-1.3, 1.45),
    }
}

/// Turret turn rate (exponential approach, 1/s): light weapons snap, the
/// heavy cannon swings.
fn turn_rate(kind: TowerKind) -> f32 {
    match kind {
        TowerKind::Archer => 18.0,
        TowerKind::Cannon => 7.0,
        _ => 12.0,
    }
}

/// A planned shot: where it lands, how long it flies, its arc, and the
/// launch direction the weapon must point along.
struct ShotPlan {
    end: Vec3,
    dur: f32,
    arc: f32,
    launch_dir: Vec3,
}

/// Lead the target: fly to where the mob WILL be when the projectile
/// arrives (fixed-point iteration — flight time depends on the distance).
fn plan_shot(kind: TowerKind, from: Vec3, target_feet: Vec3, vel: Vec3, aim_h: f32) -> ShotPlan {
    let aim = target_feet + Vec3::Y * aim_h;
    let mut end = aim;
    let mut dur = 0.0;
    for _ in 0..3 {
        dur = flight_time(kind, flat_dist(from, end));
        end = aim + vel * dur;
    }
    let arc = arc_height(kind, flat_dist(from, end));
    // initial tangent of the arc path (see `Projectile::heading`)
    let launch = (end - from) + Vec3::Y * (4.0 * arc);
    ShotPlan {
        end,
        dur: dur.max(0.05),
        arc,
        launch_dir: launch.normalize_or(Vec3::Z),
    }
}

/// Pick each tower's target. A tower keeps its target while it stays alive
/// and in range (no head flip-flopping); otherwise it takes the in-range mob
/// furthest along its lane — the one closest to the base.
fn tower_targeting(
    mut towers: Query<(&GlobalTransform, &mut Tower, Has<Upgrading>)>,
    mobs: Query<(Entity, &GlobalTransform, &PathProgress), (With<Mob>, Without<Dying>)>,
) {
    for (tower_tf, mut tower, upgrading) in towers.iter_mut() {
        if upgrading {
            tower.target = None;
            continue;
        }
        let tp = tower_tf.translation();
        let (_, range, _, _, _) = tower.kind.scaled(tower.level);
        let keep = tower
            .target
            .and_then(|t| mobs.get(t).ok())
            .is_some_and(|(_, m_tf, _)| flat_dist(m_tf.translation(), tp) <= range);
        if keep {
            continue;
        }
        // mobs in range, most urgent (closest to the base) first
        let mut in_range: Vec<(Entity, f32)> = mobs
            .iter()
            .filter(|(_, m_tf, _)| flat_dist(m_tf.translation(), tp) <= range)
            .map(|(e, _, p)| (e, p.0))
            .collect();
        if in_range.is_empty() {
            tower.target = None;
            continue;
        }
        in_range.sort_by(|a, b| a.1.total_cmp(&b.1));
        tower.target = Some(if tower.kind == TowerKind::SnowGolem && in_range.len() > 1 {
            // snow towers spread across the urgent mobs — a row of frozen
            // golems covering the same street shouldn't all fire at one mob.
            // Deterministic per tower position, so nearby snow towers land on
            // different targets while a tower's choice stays stable.
            let h = tp.x.to_bits() as u64 ^ (tp.z.to_bits() as u64).rotate_left(17);
            let pick = (h.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) as usize % in_range.len();
            in_range[pick].0
        } else {
            in_range[0].0
        });
    }
}

/// Turrets swing (yaw) and weapons tilt (pitch) along the planned launch
/// direction of the NEXT shot — lead and arc included — so what you see the
/// tower point at is exactly where the projectile will go. The tower body
/// never tilts. `Tower::on_target` gates the release in `tower_shooting`.
fn tower_aim(
    time: Res<Time>,
    mut towers: Query<(&GlobalTransform, &mut Tower, &TowerRig)>,
    mobs: Query<(&GlobalTransform, &Mob, &MobVelocity)>,
    mut heads: Query<&mut Transform, (With<TowerHead>, Without<TowerBarrel>)>,
    mut barrels: Query<(&mut Transform, &GlobalTransform, &TowerBarrel), Without<TowerHead>>,
) {
    let dt = time.delta_secs();
    for (tower_tf, mut tower, rig) in towers.iter_mut() {
        let Ok(mut head) = heads.get_mut(rig.head) else {
            continue;
        };
        let Ok((mut weapon, weapon_gtf, mount)) = barrels.get_mut(rig.barrel) else {
            continue;
        };
        let muzzle = weapon_gtf.transform_point(mount.muzzle);
        let plan = tower.target.and_then(|t| mobs.get(t).ok()).map(|(m_tf, mob, vel)| {
            plan_shot(tower.kind, muzzle, m_tf.translation(), vel.0, crate::mobs::aim_height(mob.kind))
        });
        let k = (turn_rate(tower.kind) * dt).min(1.0);
        match plan {
            Some(plan) => {
                let dir = plan.launch_dir;
                let yaw = Quat::from_rotation_y(dir.x.atan2(dir.z)); // +Z is the barrel
                let (lo, hi) = pitch_limits(tower.kind);
                let flat = Vec2::new(dir.x, dir.z).length();
                // positive X rotation tips +Z down
                let ideal = (-dir.y).atan2(flat);
                let pitch = Quat::from_rotation_x(ideal.clamp(lo, hi));
                head.rotation = head.rotation.slerp(yaw, k);
                // the crystal's core is round — it only turns, never tilts
                if tower.kind == TowerKind::EnderCrystal {
                    weapon.rotation = Quat::IDENTITY;
                    let now = head.rotation * Vec3::Z;
                    tower.on_target = Vec2::new(now.x, now.z).angle_to(Vec2::new(dir.x, dir.z)).abs() < 0.1;
                } else {
                    weapon.rotation = weapon.rotation.slerp(pitch, k);
                    // compare with the UNclamped launch line: a shot the
                    // weapon can't point along is never released
                    let now = head.rotation * weapon.rotation * Vec3::Z;
                    tower.on_target = now.angle_between(dir) < 0.1;
                }
            }
            None => {
                // idle: slow look-around scan, weapon level (per-tower phase
                // so a row of towers doesn't sweep in lockstep)
                let tp = tower_tf.translation();
                let t = time.elapsed_secs() * 0.5 + tp.x * 0.7 + tp.z * 1.3;
                head.rotation = head
                    .rotation
                    .slerp(Quat::from_rotation_y(t.sin() * 0.9), (2.0 * dt).min(1.0));
                let rest = if tower.kind == TowerKind::Cannon { -0.25 } else { 0.0 };
                weapon.rotation = weapon
                    .rotation
                    .slerp(Quat::from_rotation_x(rest), (3.0 * dt).min(1.0));
                tower.on_target = false;
            }
        }
    }
}

/// Shot / impact loudness: a bit quieter overall, and it rolls off with how
/// far Steve stands from the sound's position (1.0 right next to it, ~0.5 at
/// 14 units, quiet floor 0.25).
fn shot_volume(player: Vec3, pos: Vec3, vol: f32) -> f32 {
    vol * 0.8 * ((1.0 + pos.distance(player) / 14.0).recip()).max(0.25)
}

/// Towers reload, play their windup draw, and release a shot once the weapon
/// is aimed: projectiles leave from the muzzle along the aimed path.
#[allow(clippy::too_many_arguments)]
fn tower_shooting(
    mut commands: Commands,
    time: Res<Time>,
    cube: Res<CubeMesh>,
    p_sprites: Res<crate::fx::ParticleSprites>,
    p_quad: Res<crate::fx::ParticleQuad>,
    mats: Res<BlockMats>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut towers: Query<(&mut Tower, &TowerRig, Has<Upgrading>)>,
    mut barrels: Query<(&GlobalTransform, &TowerBarrel, &mut Recoil)>,
    mut mobs: Query<(Entity, &mut Mob, &GlobalTransform, &MobVelocity), Without<Dying>>,
    player: Query<&Transform, With<Player>>,
    laser_mesh: Res<LaserMesh>,
    mut laser_mats: ResMut<Assets<LaserMaterial>>,
    lib: Res<crate::audio::SoundLibrary>,
) {
    use crate::fx::{FxLook, fx_material};
    // loudness anchor: shots fade with how far Steve is from the tower
    let pp = player.single().map(|t: &Transform| t.translation).unwrap_or_default();
    let dt = time.delta_secs();
    for (mut tower, rig, upgrading) in towers.iter_mut() {
        // while Steve is upgrading the tower it cannot shoot
        if upgrading {
            tower.charge = 0.0;
            continue;
        }
        tower.cooldown.tick(time.delta());
        let target = tower.target.and_then(|t| mobs.get(t).ok().map(|(_, m, tf, v)| (t, m.kind, tf.translation(), v.0)));
        let Some((target, target_kind, target_pos, target_vel)) = target else {
            // no target: ease the windup draw back down
            tower.charge = (tower.charge - 4.0 * dt).max(0.0);
            continue;
        };
        if !tower.cooldown.is_finished() {
            continue;
        }
        // windup draw: the per-kind animation plays out and the shot
        // releases at its peak — but only once the weapon is on target
        let windup = windup_time(tower.kind);
        if tower.charge < windup {
            tower.charge = (tower.charge + dt).min(windup);
            continue;
        }
        if !tower.on_target {
            continue;
        }
        let Ok((weapon_gtf, mount, mut recoil)) = barrels.get_mut(rig.barrel) else {
            continue;
        };
        tower.charge = 0.0;
        tower.cooldown.reset();
        recoil.kick = 1.0;
        let (_, _, _, damage, splash) = tower.kind.scaled(tower.level);
        let muzzle = weapon_gtf.transform_point(mount.muzzle);
        let aim_h = crate::mobs::aim_height(target_kind);

        if tower.kind == TowerKind::EnderCrystal {
            // chain lightning: instant zap from the crystal to the target,
            // then jumping to the nearest un-hit mob near the last one
            // (60% / 36% damage); each link is a laser
            let purple = Vec3::new(0.75, 0.35, 1.0);
            let mut hit: Vec<Entity> = vec![target];
            let mut link_to = target_pos;
            let mut prev = muzzle;
            let mut mult = 1.0f32;
            for n in 0..3 {
                if n > 0 {
                    let next = mobs
                        .iter()
                        .filter(|(e, _, tf, _)| !hit.contains(e) && flat_dist(tf.translation(), link_to) <= 3.0)
                        .min_by(|a, b| {
                            flat_dist(a.2.translation(), link_to).total_cmp(&flat_dist(b.2.translation(), link_to))
                        })
                        .map(|(e, _, tf, _)| (e, tf.translation()));
                    let Some((e, pos)) = next else {
                        break;
                    };
                    hit.push(e);
                    link_to = pos;
                }
                let e = hit[n];
                let Ok((_, mut mob, _, _)) = mobs.get_mut(e) else {
                    break;
                };
                let aim = link_to + Vec3::Y * crate::mobs::aim_height(mob.kind);
                mob.hp -= damage * mult;
                spawn_laser(&mut commands, prev, aim, purple, &laser_mesh, &mut laser_mats, &cube, &mut materials);
                crate::fx::flash(&mut commands, aim, Color::srgb(0.9, 0.5, 1.0), &cube, &mut materials);
                // magic burst sprite where the zap lands
                crate::fx::sprite_fx(
                    &mut commands,
                    &p_quad,
                    &mut materials,
                    p_sprites.magic[rand::rng().random_range(0..3)].clone(),
                    aim,
                    0.7,
                    0.3,
                    Vec3::Y * 0.3,
                    0.9,
                    Color::srgba(0.85, 0.55, 1.0, 0.95),
                    2.5,
                );
                if n == 0 {
                    crate::fx::light_flash(&mut commands, aim, Color::srgb(0.75, 0.4, 1.0), 12000.0, 7.0, 0.18);
                }
                prev = aim;
                mult *= 0.6;
            }
            crate::fx::light_flash(&mut commands, muzzle, Color::srgb(0.75, 0.4, 1.0), 15000.0, 9.0, 0.2);
            // icy whoosh for the shot itself (laser_light pitched way down);
            // the thin laser_small overlay on top keeps the electric zap
            crate::audio::play_at(&mut commands, &lib.laser_light, muzzle, shot_volume(pp, muzzle, 0.85), 0.65);
            crate::audio::play_at(&mut commands, &lib.laser_small, muzzle + Vec3::Y * 0.3, shot_volume(pp, muzzle, 0.4), 1.2);
            continue;
        }

        let plan = plan_shot(tower.kind, muzzle, target_pos, target_vel, aim_h);
        if crate::debug_flag("aimlog") {
            info!(
                "aim {:?}: weapon {:.1}° off the launch line, lead {:.2}",
                tower.kind,
                weapon_gtf.back().angle_between(plan.launch_dir).to_degrees(),
                (plan.end - (target_pos + Vec3::Y * aim_h)).length(),
            );
        }

        // ---- muzzle effects ----
        crate::fx::flash(&mut commands, muzzle, Color::srgb(1.0, 0.9, 0.4), &cube, &mut materials);
        // muzzle light pop for the big guns (cheap shots skip it: every live
        // point light costs per-pixel lighting)
        match tower.kind {
            TowerKind::Cannon => {
                crate::fx::light_flash(&mut commands, muzzle, Color::srgb(1.0, 0.7, 0.3), 22000.0, 11.0, 0.12);
                // cannon shots belch a soft wisp of barrel smoke (sprites —
                // the old translucent smoke CUBES drifted up into the sky as
                // big dark boxes)
                crate::fx::smoke_sprites(
                    &mut commands,
                    &p_sprites,
                    &p_quad,
                    &mut materials,
                    muzzle - Vec3::Y * 0.2,
                    2,
                    0.35,
                    Color::srgba(0.55, 0.53, 0.5, 0.55),
                );
            }
            TowerKind::Blaze => {
                crate::fx::light_flash(&mut commands, muzzle, Color::srgb(1.0, 0.5, 0.12), 16000.0, 9.0, 0.12);
            }
            _ => {}
        }
        // muzzle flash: a soft Kenney muzzle sprite + a few sparks
        let (muzzle_i, muzzle_tint) = match tower.kind {
            TowerKind::Blaze => (0usize, Color::srgba(1.0, 0.6, 0.2, 0.95)),
            TowerKind::Cannon => (1, Color::srgba(1.0, 0.8, 0.35, 0.95)),
            TowerKind::SnowGolem => (2, Color::srgba(0.85, 0.93, 1.0, 0.9)),
            _ => (0, Color::srgba(1.0, 0.9, 0.55, 0.9)),
        };
        crate::fx::sprite_fx(
            &mut commands,
            &p_quad,
            &mut materials,
            p_sprites.muzzle[muzzle_i].clone(),
            muzzle,
            0.55,
            0.16,
            Vec3::ZERO,
            1.2,
            muzzle_tint,
            4.0,
        );
        crate::fx::poof(&mut commands, muzzle - Vec3::Y * 0.4, muzzle_tint.with_alpha(1.0), &cube, &mut materials, 3, 1.4, 0.1);
        // snow golem: rotate the crunchy footstep_snow takes so repeated
        // snowballs never sound identical
        if tower.kind == TowerKind::SnowGolem {
            crate::audio::play_variants(&mut commands, &lib.footstep_snow, Some(muzzle), shot_volume(pp, muzzle, 0.65), 1.1);
        } else {
            let (snd, spd) = match tower.kind {
                TowerKind::Cannon => (&lib.cannon_fire, 1.0), // deep thump
                TowerKind::Blaze => (&lib.laser_light, 0.85), // fire whoosh
                _ => (&lib.arrow_hit, 0.8),                   // bow twang
            };
            crate::audio::play_at(&mut commands, snd, muzzle, shot_volume(pp, muzzle, 0.5), spd);
        }

        // ---- the projectile ----
        let (style, scale, mat) = match tower.kind {
            // a real arrow: long thin shaft (+ tip and fletching below)
            TowerKind::Archer => (
                ProjStyle::Arrow,
                Vec3::new(0.06, 0.06, 0.52),
                fx_material(&mut materials, FxLook::solid(Color::srgb(0.72, 0.53, 0.28), 0.6), None),
            ),
            // packed snowball with a frosty glow
            TowerKind::SnowGolem => (
                ProjStyle::Snow,
                Vec3::splat(0.2),
                fx_material(&mut materials, FxLook::solid(Color::srgb(0.93, 0.97, 1.0), 0.9), None),
            ),
            // an actual TNT block, lobbed on a high arc
            TowerKind::Cannon => (ProjStyle::Tnt, Vec3::splat(0.3), mats.tnt.clone()),
            // roaring fireball — textured flame, breathes as it flies
            _ => (ProjStyle::Fire, Vec3::splat(0.26), mats.flame.clone()),
        };
        let mut proj_e = commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mat),
            Transform::from_translation(muzzle)
                .with_rotation(Quat::from_rotation_arc(Vec3::Z, plan.launch_dir))
                .with_scale(scale),
            Projectile {
                target,
                damage,
                splash,
                freeze: if style == ProjStyle::Snow { 1.6 } else { 0.0 },
                style,
                start: muzzle,
                end: plan.end,
                arc: plan.arc,
                t: 0.0,
                dur: plan.dur,
                tumble: 0.0,
                base_scale: scale,
                trail: 0.0,
            },
        ));
        // arrows get a visible head + fletching so flight direction reads
        if style == ProjStyle::Arrow {
            let head_mat = fx_material(&mut materials, FxLook::solid(Color::srgb(0.75, 0.75, 0.78), 0.2), None);
            let fletch_mat = fx_material(&mut materials, FxLook::solid(Color::srgb(0.92, 0.92, 0.88), 0.3), None);
            // NOTE: children inherit the shaft's scale (0.06, 0.06, 0.52),
            // so these are RELATIVE multipliers, not world sizes.
            proj_e.with_children(|c| {
                // stone tip
                c.spawn((
                    Mesh3d(cube.0.clone()),
                    MeshMaterial3d(head_mat),
                    Transform::from_xyz(0.0, 0.0, 0.6).with_scale(Vec3::new(1.8, 1.8, 0.3)),
                ));
                // crossed white fletching at the tail (plus-shape)
                c.spawn((
                    Mesh3d(cube.0.clone()),
                    MeshMaterial3d(fletch_mat.clone()),
                    Transform::from_xyz(0.0, 0.0, -0.42).with_scale(Vec3::new(3.0, 0.5, 0.3)),
                ));
                c.spawn((
                    Mesh3d(cube.0.clone()),
                    MeshMaterial3d(fletch_mat),
                    Transform::from_xyz(0.0, 0.0, -0.42).with_scale(Vec3::new(0.5, 3.0, 0.3)),
                ));
            });
        }
    }
}

/// Trail particles per second while a projectile flies (time-based, so the
/// trail looks the same — and costs the same — at 30, 60 or 120 fps).
const TRAIL_RATE: f32 = 30.0;

/// Fly projectiles along their arcs and resolve impacts.
#[allow(clippy::too_many_arguments)]
fn projectile_update(
    mut commands: Commands,
    time: Res<Time>,
    cube: Res<CubeMesh>,
    p_sprites: Res<crate::fx::ParticleSprites>,
    p_quad: Res<crate::fx::ParticleQuad>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut projectiles: Query<(Entity, &mut Transform, &mut Projectile), Without<Player>>,
    mut mobs: Query<(Entity, &mut Mob, &GlobalTransform, &MobVelocity, Has<Dying>)>,
    player: Query<&Transform, With<Player>>,
    lib: Res<crate::audio::SoundLibrary>,
) {
    let dt = time.delta_secs();
    // impact loudness fades with Steve's distance from the fight
    let pp = player.single().map(|t: &Transform| t.translation).unwrap_or_default();
    for (p_entity, mut p_tf, mut proj) in projectiles.iter_mut() {
        proj.t += dt;
        // re-aim at the living target (lead included) so a mob that turns a
        // corner mid-flight still gets hit — eased, so the path stays smooth
        let k = (10.0 * dt).min(1.0);
        if let Ok((_, mob, m_tf, vel, false)) = mobs.get(proj.target) {
            let remaining = (proj.dur - proj.t).max(0.0);
            let want = m_tf.translation() + vel.0 * remaining + Vec3::Y * crate::mobs::aim_height(mob.kind);
            proj.end = proj.end.lerp(want, k);
        } else {
            // target died mid-flight: the shot carries on into the ground
            // instead of bursting in mid-air where the mob used to be
            proj.end.y += (0.05 - proj.end.y) * k;
        }
        let u = (proj.t / proj.dur).min(1.0);
        p_tf.translation = proj.point(u);
        let heading = proj.heading(u).normalize_or(Vec3::Z);
        match proj.style {
            // arrows fly point-first along the true flight line
            ProjStyle::Arrow => p_tf.rotation = Quat::from_rotation_arc(Vec3::Z, heading),
            // TNT tumbles end-over-end around the axis across its flight
            ProjStyle::Tnt => {
                proj.tumble += 9.0 * dt;
                let flat = Vec3::new(heading.x, 0.0, heading.z).normalize_or(Vec3::Z);
                p_tf.rotation = Quat::from_rotation_arc(Vec3::Z, flat) * Quat::from_rotation_x(proj.tumble);
            }
            // snowballs / fireballs roll along their path
            ProjStyle::Snow | ProjStyle::Fire => {
                p_tf.rotation = Quat::from_rotation_arc(Vec3::Z, heading) * Quat::from_rotation_z(proj.t * 9.0);
            }
        }

        // glowing/smoky trail behind the projectile, tuned per style
        proj.trail += dt * TRAIL_RATE;
        let emit = proj.trail.floor().min(2.0) as u32;
        proj.trail -= proj.trail.floor();
        if proj.style == ProjStyle::Fire {
            // fireballs breathe (emissive pulse)
            let pulse = 1.0 + 0.18 * (proj.t * 18.0).sin();
            p_tf.scale = proj.base_scale * pulse;
        }
        let at = p_tf.translation - Vec3::Y * 0.4; // burst() lifts by 0.4
        for _ in 0..emit {
            match proj.style {
                ProjStyle::Fire => crate::fx::embers(&mut commands, at, &cube, &mut materials, 1),
                // sparking fuse trail behind the lobbed TNT block
                ProjStyle::Tnt => {
                    crate::fx::poof(&mut commands, at, Color::srgb(0.45, 0.42, 0.4), &cube, &mut materials, 1, 0.5, 0.12);
                    crate::fx::poof(&mut commands, at, Color::srgb(1.0, 0.8, 0.3), &cube, &mut materials, 1, 1.2, 0.08);
                }
                // frosty sparkle trail
                ProjStyle::Snow => {
                    crate::fx::poof(&mut commands, at, Color::srgb(0.75, 0.9, 1.0), &cube, &mut materials, 1, 0.6, 0.09);
                }
                ProjStyle::Arrow => {
                    crate::fx::poof(&mut commands, at, Color::srgb(1.0, 0.9, 0.5), &cube, &mut materials, 1, 0.4, 0.07);
                }
            }
        }
        if u < 1.0 {
            continue;
        }

        // ---- impact at the end of the path ----
        commands.entity(p_entity).despawn();
        let hit_pos = proj.end;
        let ground = hit_pos.with_y(0.0);
        let shot_dir = Vec3::new(heading.x, 0.0, heading.z).normalize_or_zero();
        let live_target = matches!(mobs.get(proj.target), Ok((.., false)));
        if crate::debug_flag("aimlog")
            && let Ok((_, mob, m_tf, _, false)) = mobs.get(proj.target)
        {
            let body = m_tf.translation() + Vec3::Y * crate::mobs::aim_height(mob.kind);
            info!("impact {:?}: {:.2} from the target's body center", proj.style, hit_pos.distance(body));
        }
        if live_target {
            if let Ok((_, mut mob, _, _, _)) = mobs.get_mut(proj.target) {
                mob.hp -= proj.damage;
            }
            // knockback: the mob visibly staggers away from the shot
            // a small stagger, scaled by weapon (playtest: the old ~0.3 units
            // per hit let rapid-fire archers hold mobs in place)
            let distance = match proj.style {
                ProjStyle::Arrow | ProjStyle::Snow => 0.03,
                ProjStyle::Fire => 0.06,
                ProjStyle::Tnt => 0.15,
            };
            commands.entity(proj.target).try_insert(Knockback {
                dir: shot_dir,
                distance,
                timer: Timer::from_seconds(0.18, TimerMode::Once),
            });
            // soft spark sprite at every hit (Kenney CC0)
            crate::fx::sprite_fx(
                &mut commands,
                &p_quad,
                &mut materials,
                p_sprites.spark[rand::rng().random_range(0..2)].clone(),
                hit_pos,
                0.32,
                0.22,
                Vec3::Y * 0.6,
                0.5,
                Color::srgba(1.0, 0.95, 0.75, 0.9),
                3.0,
            );
        }
        match proj.style {
            ProjStyle::Fire => {
                if live_target {
                    commands.entity(proj.target).try_insert(Burning {
                        dps: proj.damage * 0.5,
                        total: Timer::from_seconds(3.0, TimerMode::Once),
                        poof: Timer::from_seconds(0.5, TimerMode::Repeating),
                    });
                }
                // splash of blocky fire where it lands
                crate::fx::fire_column(&mut commands, ground, &cube, &mut materials, 4);
                crate::fx::light_flash(&mut commands, hit_pos, Color::srgb(1.0, 0.5, 0.1), 8000.0, 6.0, 0.2);
                crate::audio::play_at(&mut commands, &lib.explosion_crunch, hit_pos, shot_volume(pp, hit_pos, 0.5), rand::rng().random_range(0.95..1.1));
            }
            ProjStyle::Snow => {
                // chill: slows the mob and tints it icy blue (frozen_tint)
                if live_target {
                    commands
                        .entity(proj.target)
                        .try_insert(Frozen(Timer::from_seconds(proj.freeze, TimerMode::Once)));
                }
                crate::fx::poof(&mut commands, hit_pos - Vec3::Y * 0.4, Color::srgb(0.75, 0.9, 1.0), &cube, &mut materials, 5, 1.4, 0.14);
                // frost ring spreading over the ground
                crate::fx::ground_ring(&mut commands, ground, Color::srgb(0.6, 0.85, 1.0), 1.8, 0.35, &mut meshes, &mut materials);
                crate::audio::play_at(&mut commands, &lib.shield_hit, hit_pos, shot_volume(pp, hit_pos, 0.5), rand::rng().random_range(1.0..1.15));
            }
            ProjStyle::Tnt => {
                crate::audio::play_at(&mut commands, &lib.explosion_crunch, hit_pos, shot_volume(pp, hit_pos, 0.5), rand::rng().random_range(0.9..1.05));
            }
            ProjStyle::Arrow => {
                // small wooden splinter pop
                crate::fx::burst(
                    &mut commands,
                    hit_pos - Vec3::Y * 0.4,
                    Color::srgb(0.72, 0.53, 0.28),
                    &cube,
                    &mut materials,
                    crate::fx::Burst {
                        count: 3,
                        speed: 2.0,
                        size: 0.07,
                        life: (0.2, 0.4),
                        ..default()
                    },
                );
                if live_target {
                    crate::audio::play_at(&mut commands, &lib.hit_light, hit_pos, shot_volume(pp, hit_pos, 0.5), rand::rng().random_range(0.95..1.1));
                }
            }
        }
        if proj.splash > 0.0 {
            // splash hits everything near the impact point (even if the
            // target died mid-flight, the TNT still goes off where it lands)
            for (other, mut other_mob, other_tf, _, dying) in mobs.iter_mut() {
                if other != proj.target && !dying && flat_dist(other_tf.translation(), ground) <= proj.splash {
                    other_mob.hp -= proj.damage * 0.6;
                }
            }
            // the visible boom: compact blast (playtest: full-size smoke
            // covered the whole screen) — fireball + ring + a little smoke
            crate::fx::explosion(&mut commands, ground, &cube, &mut materials, &mut meshes, &p_sprites, &p_quad, 0.6);
            crate::audio::play_at(&mut commands, &lib.explosion, hit_pos, shot_volume(pp, hit_pos, 0.7), rand::rng().random_range(0.9..1.1));
        }
    }
}

/// Idle flair: blaze rods orbit the blaze, the ender crystal spins & bobs in
/// its counter-spinning glass frame, crystal shards orbit, brazier/crystal
/// lights flicker, the TNT fuse sparkles.
#[allow(clippy::type_complexity)]
fn tower_flair(
    time: Res<Time>,
    mut flames: Query<(&OrbitFlame, &mut Transform), (Without<CrystalCore>, Without<OrbitShard>, Without<FuseSpark>, Without<CrystalFrame>)>,
    mut crystals: Query<&mut Transform, (With<CrystalCore>, Without<OrbitFlame>, Without<OrbitShard>, Without<FuseSpark>, Without<CrystalFrame>)>,
    mut frames: Query<&mut Transform, (With<CrystalFrame>, Without<CrystalCore>, Without<OrbitFlame>, Without<OrbitShard>, Without<FuseSpark>)>,
    mut shards: Query<(&OrbitShard, &mut Transform), (Without<OrbitFlame>, Without<CrystalCore>, Without<FuseSpark>, Without<CrystalFrame>)>,
    mut blaze_lights: Query<&mut PointLight, With<BlazeLight>>,
    mut crystal_lights: Query<&mut PointLight, (With<CrystalLight>, Without<BlazeLight>)>,
    mut sparks: Query<&mut Transform, (With<FuseSpark>, Without<OrbitFlame>, Without<CrystalCore>, Without<OrbitShard>, Without<CrystalFrame>)>,
) {
    let t = time.elapsed_secs();
    // blaze rods circle the blaze at its height, bobbing out of phase
    for (flame, mut tf) in flames.iter_mut() {
        let a = t * 2.4 + flame.phase;
        tf.translation = Vec3::new(
            a.cos() * 0.4,
            0.42 + 0.1 * (t * 3.1 + flame.phase).sin(),
            a.sin() * 0.4,
        );
        tf.rotation = Quat::from_rotation_y(-a);
    }
    let bob = 0.07 * (t * 2.1).sin();
    for mut tf in crystals.iter_mut() {
        tf.rotation = Quat::from_rotation_y(t * 1.7) * Quat::from_rotation_z(0.6) * Quat::from_rotation_x(0.6);
        tf.translation.y = bob;
    }
    for mut tf in frames.iter_mut() {
        tf.rotation = Quat::from_rotation_y(-t * 1.1) * Quat::from_rotation_x(0.6) * Quat::from_rotation_z(0.6);
        tf.translation.y = bob;
    }
    // orbiting crystal shards (counter-rotating ring)
    for (shard, mut tf) in shards.iter_mut() {
        let a = -t * 1.3 + shard.phase;
        tf.translation = Vec3::new(a.cos() * 0.4, 0.14 * (t * 1.7 + shard.phase).sin(), a.sin() * 0.4);
        tf.rotation = Quat::from_rotation_y(a * 2.0);
        tf.scale = Vec3::splat(0.08 + 0.03 * (t * 5.0 + shard.phase).sin());
    }
    // brazier light flickers like real fire
    for mut light in blaze_lights.iter_mut() {
        let flick = 0.8 + 0.2 * (t * 11.0).sin() * (t * 5.3).sin();
        light.intensity = 900.0 * flick;
    }
    // crystal aura pulses gently
    for mut light in crystal_lights.iter_mut() {
        light.intensity = 700.0 * (0.85 + 0.15 * (t * 2.6).sin());
    }
    // TNT fuse spark strobes
    for mut tf in sparks.iter_mut() {
        tf.scale = Vec3::splat(0.06 + 0.04 * (t * 13.0).sin().abs());
    }
}

/// Tower root scale: spawn pop-in bounce × per-level growth. One system owns
/// the root `Transform::scale` so the two never fight.
fn tower_scale(
    time: Res<Time>,
    mut towers: Query<(&Tower, &mut Transform, Option<&mut BuildPop>)>,
) {
    for (tower, mut tf, pop) in towers.iter_mut() {
        let mut s = 1.0 + 0.09 * (tower.level - 1) as f32;
        if let Some(mut p) = pop {
            p.0.tick(time.delta());
            s *= crate::mobs::pop_scale(p.0.fraction());
        }
        tf.scale = Vec3::splat(s);
    }
}

/// Spring tower weapons back from recoil after firing: the weapon kicks back
/// along its own barrel axis (whatever way it's aimed) and dips slightly.
fn tower_recoil(
    time: Res<Time>,
    towers: Query<(&Tower, &TowerRig)>,
    mut weapons: Query<(&mut Transform, &mut Recoil, &TowerBarrel)>,
) {
    for (tower, rig) in towers.iter() {
        let Ok((mut tf, mut recoil, mount)) = weapons.get_mut(rig.barrel) else {
            continue;
        };
        // per-kind kick strength: cannons punch, a bow just snaps back
        let (amp, dip) = match tower.kind {
            TowerKind::Cannon => (0.22, 0.06),
            TowerKind::Archer => (0.08, 0.02),
            TowerKind::Blaze => (0.1, 0.03),
            _ => (0.12, 0.04),
        };
        if recoil.kick > 0.0 {
            recoil.kick = (recoil.kick - 6.0 * time.delta_secs()).max(0.0);
        }
        tf.translation = mount.rest + tf.rotation * Vec3::new(0.0, 0.0, -amp * recoil.kick)
            - Vec3::Y * dip * recoil.kick;
    }
}

/// Play the per-kind windup draw driven by the owning tower's `charge`
/// (builds while a target is in range, eases back when not). The shot
/// releases when this animation peaks, so what you SEE is when it shoots.
fn tower_windup(
    time: Res<Time>,
    towers: Query<&Tower>,
    mut parts: Query<(&WindupPart, &mut Transform)>,
) {
    let k = (14.0 * time.delta_secs()).min(1.0);
    for (part, mut tf) in parts.iter_mut() {
        let Ok(tower) = towers.get(part.tower) else {
            continue; // build-ghost parts have no Tower
        };
        let p = (tower.charge / windup_time(tower.kind)).clamp(0.0, 1.0);
        let e = p * p * (3.0 - 2.0 * p); // smoothstep
        match part.part {
            WindupKind::Bow => {
                // string pulls back, limbs flex wider
                tf.translation = tf.translation.lerp(BOW_REST + Vec3::new(0.0, 0.0, -0.12 * e), k);
                tf.scale.x = tf.scale.x.lerp(0.62 + 0.1 * e, k);
            }
            WindupKind::Barrel => {
                tf.translation = tf.translation.lerp(CANNON_TUBE_REST + Vec3::new(0.0, 0.0, -0.08 * e), k);
            }
            WindupKind::Charge => {
                tf.scale = tf.scale.lerp(Vec3::splat(0.3 * (1.0 + 0.15 * e)), k);
                tf.translation = tf.translation.lerp(CHARGE_REST + Vec3::Y * 0.04 * e, k);
            }
            WindupKind::Snowball => {
                tf.translation = tf.translation.lerp(SNOWBALL_REST + Vec3::new(0.0, 0.0, -0.12 * e), k);
                tf.scale = tf.scale.lerp(Vec3::splat(0.14 * (1.0 + 0.35 * e)), k);
            }
            WindupKind::Core => {
                tf.scale = tf.scale.lerp(Vec3::splat(BLAZE_CORE_SIZE * (1.0 + 0.5 * e)), k);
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
        tf.translation.y = BADGE_Y + 0.22 * (badge.level - 2) as f32 + phase.sin() * 0.04;
    }
}

/// Scorched towers (creeper blast) smoke and spark until Steve repairs them.
fn tower_burning(
    mut commands: Commands,
    time: Res<Time>,
    cube: Res<CubeMesh>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut burning: Query<(Entity, &Transform, &mut TowerBurning, &mut Tower)>,
) {
    for (entity, tf, mut burn, mut tower) in burning.iter_mut() {
        burn.0.tick(time.delta());
        if rand::rng().random_bool(0.35) {
            crate::fx::embers(&mut commands, tf.translation + Vec3::Y * 1.0, &cube, &mut materials, 1);
        }
        if burn.0.is_finished() {
            // fire dies down on its own, but the tower stays damaged
            commands.entity(entity).remove::<TowerBurning>();
        }
        let _ = &mut tower;
    }
}

pub struct TowerPlugin;

impl Plugin for TowerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<LaserMaterial>::default())
            .init_resource::<SelectedTower>()
            .init_resource::<SelectedTowerEntity>()
            .init_resource::<PanelAction>()
            .init_resource::<GhostTower>()
            .init_resource::<PendingBuild>()
            .add_systems(Startup, setup_ghost)
            // click → pending → build must run in that order
            .add_systems(
                Update,
                (build_click, place_towers)
                    .chain()
                    .run_if(in_state(crate::menu::GameState::InGame)),
            )
            // (split into groups — Bevy tuples cap at 16 systems)
            .add_systems(
                Update,
                (
                    ghost_rebuild,
                    ghost_preview,
                    tower_selection,
                    upgrade_tower_simple,
                    controller_build,
                    tower_panel_actions,
                    laser_fade,
                )
                    .run_if(in_state(crate::menu::GameState::InGame)),
            )
            // target → aim → fire → fly: one consistent target per tower
            // per frame, so the turret looks at exactly what it shoots
            .add_systems(
                Update,
                (tower_targeting, tower_aim, tower_shooting, projectile_update)
                    .chain()
                    .after(crate::mobs::MobMotion)
                    .run_if(in_state(crate::menu::GameState::InGame))
                    .run_if(|game: Res<Game>| !game.game_over),
            )
            .add_systems(
                Update,
                (
                    tower_recoil,
                    tower_windup,
                    badge_bob,
                    tower_flair,
                    tower_scale,
                    upgrade_progress,
                    tower_burning,
                )
                    .run_if(in_state(crate::menu::GameState::InGame)),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn projectile(start: Vec3, plan: &ShotPlan) -> Projectile {
        Projectile {
            target: Entity::PLACEHOLDER,
            damage: 0.0,
            splash: 0.0,
            freeze: 0.0,
            style: ProjStyle::Arrow,
            start,
            end: plan.end,
            arc: plan.arc,
            t: 0.0,
            dur: plan.dur,
            tumble: 0.0,
            base_scale: Vec3::ONE,
            trail: 0.0,
        }
    }

    /// World-space muzzle height of a tower at rest (turret + weapon mount +
    /// muzzle offset), scaled by the per-level root growth.
    fn muzzle_height(kind: TowerKind, level: u32) -> f32 {
        let (rest, muzzle) = weapon_mount(kind);
        (turret_height(kind) + rest.y + muzzle.y) * (1.0 + 0.09 * (level - 1) as f32)
    }

    #[test]
    fn flight_path_starts_at_muzzle_and_ends_on_target() {
        for kind in TowerKind::all() {
            let from = Vec3::new(0.0, muzzle_height(kind, 1), 0.0);
            let plan = plan_shot(kind, from, Vec3::new(4.0, 0.0, 2.0), Vec3::ZERO, 0.8);
            let p = projectile(from, &plan);
            assert!(p.point(0.0).distance(from) < 1e-4, "{kind:?} start");
            assert!(p.point(1.0).distance(plan.end) < 1e-4, "{kind:?} end");
            // the weapon is aimed along the path's initial tangent
            assert!(p.heading(0.0).normalize().angle_between(plan.launch_dir) < 1e-3, "{kind:?} tangent");
        }
    }

    #[test]
    fn lead_lands_on_a_moving_target() {
        let from = Vec3::new(0.0, 2.5, 0.0);
        let feet = Vec3::new(5.0, 0.0, -1.0);
        let vel = Vec3::new(0.0, 0.0, 2.2); // a fast spider walking past
        for kind in [TowerKind::Archer, TowerKind::SnowGolem, TowerKind::Cannon, TowerKind::Blaze] {
            let plan = plan_shot(kind, from, feet, vel, 0.8);
            let target_at_impact = feet + vel * plan.dur + Vec3::Y * 0.8;
            // fixed-point lead: within a few centimeters of the real intercept
            assert!(plan.end.distance(target_at_impact) < 0.05, "{kind:?} misses by {}", plan.end.distance(target_at_impact));
        }
    }

    #[test]
    fn weapons_can_pitch_onto_mobs_right_next_to_the_tower() {
        for kind in TowerKind::all() {
            if kind == TowerKind::EnderCrystal {
                continue; // instant beam, the core never tilts
            }
            let (lo, hi) = pitch_limits(kind);
            for level in 1..=3 {
                let from = Vec3::new(0.0, muzzle_height(kind, level), 0.0);
                let (_, range, _, _, _) = kind.scaled(level);
                // from the adjacent road edge (0.6) out to max range, aiming
                // at anything from a slimelet to a boss's chest
                let mut d = 0.6;
                while d <= range {
                    for aim_h in [0.17, 0.8, 1.9] {
                        let plan = plan_shot(kind, from, Vec3::new(d, 0.0, 0.0), Vec3::ZERO, aim_h);
                        let dir = plan.launch_dir;
                        let pitch = (-dir.y).atan2(Vec2::new(dir.x, dir.z).length());
                        assert!(
                            (lo..=hi).contains(&pitch),
                            "{kind:?} L{level}: target at {d:.1}/{aim_h} needs pitch {pitch:.2}, limits {lo}..{hi}"
                        );
                    }
                    d += 0.2;
                }
            }
        }
    }
}
