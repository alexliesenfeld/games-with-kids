use crate::fx::{FxLook, fx_material};
use crate::resources::*;
use crate::textures::{HeartMats, Textures};
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::prelude::*;
use rand::RngExt;

/// One Minecraft "pixel" in world units. Every humanoid (Steve included) is
/// built from Minecraft's real pixel proportions — a Steve-sized mob is
/// 32 px = ~1.4 units tall (12 px legs, 12 px body, 8 px head) — so the
/// figures read right next to each other and next to the (taller) towers.
pub const PX: f32 = 0.044;

/// Humanoid body plan in pixels.
struct Plan {
    leg: f32,
    limb: f32,
    body_w: f32,
    body_h: f32,
    body_d: f32,
    head: f32,
    arm: f32,
}

impl Plan {
    const STEVE: Plan = Plan { leg: 12.0, limb: 4.0, body_w: 8.0, body_h: 12.0, body_d: 4.0, head: 8.0, arm: 12.0 };
    /// skeletons: same frame, bony 2 px limbs
    const SKELETON: Plan = Plan { limb: 2.0, ..Plan::STEVE };
    /// endermen: 30 px stick limbs
    const ENDERMAN: Plan = Plan { leg: 30.0, limb: 2.0, arm: 30.0, ..Plan::STEVE };
    /// witches: a wider robe body
    const WITCH: Plan = Plan { body_d: 6.0, ..Plan::STEVE };

    fn height(&self) -> f32 {
        (self.leg + self.body_h + self.head) * PX
    }
}

fn plan_of(kind: MobKind) -> Option<Plan> {
    match kind {
        MobKind::Zombie | MobKind::BossZombie => Some(Plan::STEVE),
        MobKind::Skeleton | MobKind::WitherSkeleton => Some(Plan::SKELETON),
        MobKind::Enderman => Some(Plan::ENDERMAN),
        MobKind::Witch => Some(Plan::WITCH),
        _ => None,
    }
}

/// Endermen hover this high above the ground (they glide, legs dangling).
pub const ENDER_HOVER: f32 = 0.3;

/// Creeper: 6 px legs on four feet, 12 px body, 8 px head (26 px total).
const CREEPER_LEG: f32 = 6.0;

/// Unscaled model height (feet to top of head) per kind.
fn model_height(kind: MobKind) -> f32 {
    match kind {
        MobKind::Creeper => (CREEPER_LEG + 12.0 + 8.0) * PX,
        MobKind::Spider => 0.62,
        MobKind::Slime | MobKind::Slimelet => SLIME_SIZE,
        _ => plan_of(kind).map(|p| p.height()).unwrap_or(1.4),
    }
}

/// Height above a mob's feet that projectiles aim at: the middle of its body
/// (world units, kind scale included).
pub fn aim_height(kind: MobKind) -> f32 {
    let base = match kind {
        MobKind::Spider => 0.38,
        MobKind::Slime | MobKind::Slimelet => SLIME_SIZE * 0.5,
        MobKind::Creeper => (CREEPER_LEG + 6.0) * PX,
        _ => {
            let pl = plan_of(kind).unwrap_or(Plan::STEVE);
            let hover = if kind == MobKind::Enderman { ENDER_HOVER } else { 0.0 };
            hover + (pl.leg + pl.body_h * 0.5) * PX
        }
    };
    base * kind.stats().4
}

/// Slime cube edge (before kind scale).
const SLIME_SIZE: f32 = 0.6;

/// Spawns cube children into a mob's body, recording which ones wear the
/// body/head "skin" (those swap materials to flash, freeze and strobe).
struct Builder<'a, 'b> {
    commands: &'a mut ChildSpawnerCommands<'b>,
    cube: &'a CubeMesh,
    body: Vec<Entity>,
    head: Vec<Entity>,
}

impl Builder<'_, '_> {
    fn cube(&mut self, mat: &Handle<StandardMaterial>, pos: Vec3, scale: Vec3) -> Entity {
        self.commands
            .spawn((
                Mesh3d(self.cube.0.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(pos).with_scale(scale),
            ))
            .id()
    }

    /// Limb pivot: rotates at `pivot` (for the walk cycle), mesh hangs below
    /// it. `held` is an item in the hand (material, offset from the hand,
    /// size) that swings with the arm.
    fn limb(
        &mut self,
        mat: &Handle<StandardMaterial>,
        pivot: Vec3,
        length: f32,
        thickness: f32,
        limb: Limb,
        held: Option<(&Handle<StandardMaterial>, Vec3, Vec3)>,
    ) -> Entity {
        let mut mesh = Entity::PLACEHOLDER;
        self.commands
            .spawn((
                Transform::from_translation(pivot),
                Visibility::default(),
                limb,
            ))
            .with_children(|c| {
                mesh = c
                    .spawn((
                        Mesh3d(self.cube.0.clone()),
                        MeshMaterial3d(mat.clone()),
                        Transform::from_xyz(0.0, -length / 2.0, 0.0)
                            .with_scale(Vec3::new(thickness, length, thickness)),
                    ))
                    .id();
                if let Some((m, off, size)) = held {
                    c.spawn((
                        Mesh3d(self.cube.0.clone()),
                        MeshMaterial3d(m.clone()),
                        Transform::from_translation(Vec3::new(0.0, -length, 0.0) + off).with_scale(size),
                    ));
                }
            });
        mesh
    }
}

/// Spider legs swing forward/back around Y (instead of the X swing of
/// arms and legs).
#[derive(Component)]
pub struct YawSwing;

/// A mob's body/head skin look: base color, frozen tint, hit-flash glow and
/// the creeper fuse strobe — all quantized, so every mob of a kind in the
/// same state shares ONE pooled material (and the renderer batches them).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct SkinState {
    frozen: bool,
    /// hit flash, 0 (off) ..= FLASH_STEPS
    flash: u8,
    /// creeper fuse strobe, 0 (off) ..= FUSE_STEPS
    fuse: u8,
}

const FLASH_STEPS: u8 = 3;
const FUSE_STEPS: u8 = 5;

fn skin_material(materials: &mut Assets<StandardMaterial>, color: Color, state: SkinState) -> Handle<StandardMaterial> {
    let color = if state.frozen {
        // icy blue chill while slowed
        let s = color.to_srgba();
        Color::srgb(s.red * 0.45 + 0.25, s.green * 0.55 + 0.35, s.blue * 0.6 + 0.65)
    } else {
        color
    };
    // white-hot at the moment of a hit, fading over the flash (moderate: a mob
    // under focus fire shouldn't read as solid white)
    let flash = state.flash as f32 / FLASH_STEPS as f32 * 1.4;
    // creeper fuse: blend creeper green toward white
    let fuse = state.fuse as f32 / FUSE_STEPS as f32 * 0.85;
    let emissive = LinearRgba::WHITE * (flash + fuse * 0.8) + LinearRgba::new(0.1, 0.5, 0.2, 1.0) * fuse;
    fx_material(
        materials,
        FxLook {
            emissive,
            ..FxLook::solid(color, 0.0)
        },
        None,
    )
}

/// Back-out ease: 0 -> 1 with a little overshoot pop (spawn/build animations).
pub fn pop_scale(t: f32) -> f32 {
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    let u = t.clamp(0.0, 1.0) - 1.0;
    1.0 + c3 * u * u * u + c1 * u * u
}

/// Spawn one mob of `kind` at world position `pos` (feet at y = 0).
#[allow(clippy::too_many_arguments)]
pub fn spawn_mob(
    commands: &mut Commands,
    kind: MobKind,
    lane: usize,
    pos: Vec3,
    wave: u32,
    cube: &CubeMesh,
    textures: &Textures,
    hearts: &HeartMats,
    materials: &mut Assets<StandardMaterial>,
) -> Entity {
    let (hp, speed, reward, damage, scale) = kind.stats();
    // every wave the mobs get a little stronger: +5% hp per wave
    // (wave 1 is the base stats)
    let hp = hp * (1.0 + 0.05 * wave.saturating_sub(1) as f32);
    let (body_col, head_col) = kind.colors();
    let mut rng = rand::rng();

    let body_mat = skin_material(materials, body_col, SkinState::default());
    let head_mat = skin_material(materials, head_col, SkinState::default());
    // decorative parts never change color: shared pooled materials
    let solid = |materials: &mut Assets<StandardMaterial>, c: Color, glow: f32| {
        fx_material(materials, FxLook::solid(c, glow), None)
    };
    let dark_mat = solid(materials, Color::srgb(0.05, 0.05, 0.05), 0.0);
    // pixel-art face plate for the front of the head (Minecraft-style faces)
    let face_tex = match kind {
        MobKind::Creeper => Some(&textures.creeper_face),
        MobKind::Zombie | MobKind::BossZombie => Some(&textures.zombie_face),
        MobKind::Skeleton | MobKind::WitherSkeleton => Some(&textures.skeleton_face),
        MobKind::Enderman => Some(&textures.enderman_face),
        _ => None,
    };
    // the wither skeleton wears the skull face, charred dark
    let face_tint = if kind == MobKind::WitherSkeleton { Color::srgb(0.32, 0.3, 0.3) } else { Color::WHITE };
    let face_mat = face_tex.map(|t| fx_material(materials, FxLook::solid(face_tint, 0.0), Some(t)));

    let top = model_height(kind);
    // hearts keep the same on-screen size on every mob: they live inside the
    // mob's scaled root, so divide the kind scale back out
    let heart_size = 0.17 / scale;
    let heart_y = top + 0.28 / scale + if kind == MobKind::Enderman { ENDER_HOVER } else { 0.0 };

    let mut body_parts = Vec::new();
    let mut head_parts = Vec::new();
    let e = commands
        .spawn((
            Transform::from_xyz(pos.x, 0.0, pos.z),
            // valid on the spawn frame too (towers read GlobalTransform; the
            // default IDENTITY would put a brand-new mob at the map center)
            GlobalTransform::from_xyz(pos.x, 0.0, pos.z),
            Visibility::default(),
        ))
        .with_children(|p| {
            let mut b = Builder {
                commands: p,
                cube,
                body: Vec::new(),
                head: Vec::new(),
            };

            if matches!(kind, MobKind::Slime | MobKind::Slimelet) {
                // ---- slime: translucent jelly cube with a brighter core ----
                let jelly = fx_material(
                    materials,
                    FxLook {
                        color: body_col.with_alpha(0.72),
                        emissive: LinearRgba::from(body_col) * 0.06,
                        blend: crate::fx::FxBlend::Blend,
                        unlit: false,
                    },
                    None,
                );
                let s = SLIME_SIZE;
                b.cube(&jelly, Vec3::new(0.0, s / 2.0, 0.0), Vec3::splat(s));
                // inner core: solid, brighter
                let core = b.cube(&head_mat, Vec3::new(0.0, s / 2.0, 0.0), Vec3::splat(s * 0.55));
                b.head.push(core);
                // eyes + mouth on the front face
                for side in [-1.0, 1.0] {
                    b.cube(&dark_mat, Vec3::new(side * s * 0.18, s * 0.62, s / 2.0 + 0.01), Vec3::new(s * 0.14, s * 0.14, 0.03));
                }
                b.cube(&dark_mat, Vec3::new(0.0, s * 0.38, s / 2.0 + 0.01), Vec3::new(s * 0.22, s * 0.1, 0.03));
            } else if kind == MobKind::Spider {
                // ---- spider: raised abdomen + head, 8 long legs arching down
                // to the ground on both sides ----
                let body_y = 0.38;
                let abdomen = b.cube(&body_mat, Vec3::new(0.0, body_y + 0.02, -0.12), Vec3::new(0.52, 0.4, 0.56));
                b.body.push(abdomen);
                let head = b.cube(&head_mat, Vec3::new(0.0, body_y, 0.3), Vec3::new(0.36, 0.32, 0.3));
                b.head.push(head);
                for side in [-1.0f32, 1.0] {
                    for (i, z) in [-0.27f32, -0.09, 0.09, 0.27].into_iter().enumerate() {
                        let mut leg = Entity::PLACEHOLDER;
                        b.commands
                            .spawn((
                                Transform::from_xyz(side * 0.2, body_y, z),
                                Visibility::default(),
                                Limb {
                                    phase: (i % 2) as f32 * std::f32::consts::PI,
                                    amp: 0.3,
                                    base_x: 0.0,
                                    // tilt down-and-out so the feet touch the ground
                                    base_z: side * -0.55,
                                },
                                YawSwing,
                            ))
                            .with_children(|c| {
                                leg = c
                                    .spawn((
                                        Mesh3d(cube.0.clone()),
                                        MeshMaterial3d(body_mat.clone()),
                                        Transform::from_xyz(side * 0.33, 0.0, 0.0)
                                            .with_scale(Vec3::new(0.66, 0.07, 0.07)),
                                    ))
                                    .id();
                            });
                        b.body.push(leg);
                    }
                }
                // red eye cluster on the front of the head
                let red = solid(materials, Color::srgb(0.9, 0.1, 0.1), 0.8);
                for (x, ey) in [(-0.07, 0.04), (0.07, 0.04), (-0.11, -0.03), (0.11, -0.03)] {
                    b.cube(&red, Vec3::new(x, body_y + ey, 0.46), Vec3::splat(0.05));
                }
            } else if kind == MobKind::Creeper {
                // ---- creeper: four stubby legs, tall body, no arms ----
                let leg = CREEPER_LEG * PX;
                let limb = 4.0 * PX;
                for (i, (sx, sz)) in [(-1.0, 1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].into_iter().enumerate() {
                    let foot = b.limb(
                        &body_mat,
                        Vec3::new(sx * 2.0 * PX, leg, sz * 2.0 * PX + sz * 0.005),
                        leg,
                        limb,
                        Limb {
                            phase: if i == 0 || i == 3 { 0.0 } else { std::f32::consts::PI },
                            amp: 0.45,
                            base_x: 0.0,
                            base_z: 0.0,
                        },
                        None,
                    );
                    b.body.push(foot);
                }
                // the body (it strobes white when the fuse is lit)
                let body = b.cube(&body_mat, Vec3::new(0.0, leg + 6.0 * PX, 0.0), Vec3::new(8.0 * PX, 12.0 * PX, 4.0 * PX));
                b.body.push(body);
                let head_y = leg + 12.0 * PX + 4.0 * PX;
                let head = b.cube(&head_mat, Vec3::new(0.0, head_y, 0.0), Vec3::splat(8.0 * PX));
                b.head.push(head);
                if let Some(fm) = &face_mat {
                    b.cube(fm, Vec3::new(0.0, head_y, 4.0 * PX + 0.006), Vec3::new(7.9 * PX, 7.9 * PX, 0.01));
                }
            } else {
                // ---- humanoid (zombie, skeleton, enderman, witch…) ----
                let pl = plan_of(kind).unwrap_or(Plan::STEVE);
                let (leg, limb, head) = (pl.leg * PX, pl.limb * PX, pl.head * PX);
                let (bw, bh, bd) = (pl.body_w * PX, pl.body_h * PX, pl.body_d * PX);
                let hover = if kind == MobKind::Enderman { ENDER_HOVER } else { 0.0 };
                let hip = hover + leg;
                let shoulder = hip + bh - PX;
                let head_y = hip + bh + head / 2.0;
                // legs on hip pivots, side by side under the body
                for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                    let leg = b.limb(
                        &body_mat,
                        Vec3::new(side * (bw / 4.0), hip, 0.0),
                        leg,
                        limb,
                        Limb {
                            phase: i as f32 * std::f32::consts::PI,
                            amp: if kind == MobKind::Enderman { 0.25 } else { 0.55 },
                            base_x: 0.0,
                            base_z: 0.0,
                        },
                        None,
                    );
                    b.body.push(leg);
                }
                let torso = b.cube(&body_mat, Vec3::new(0.0, hip + bh / 2.0, 0.0), Vec3::new(bw, bh, bd));
                b.body.push(torso);
                // arms on shoulder pivots, just outside the body
                let zombie_pose = matches!(kind, MobKind::Zombie | MobKind::BossZombie);
                let held_mat = match kind {
                    MobKind::Witch => Some(solid(materials, Color::srgb(0.8, 0.4, 1.0), 2.0)),
                    MobKind::Skeleton => Some(solid(materials, Color::srgb(0.42, 0.3, 0.16), 0.0)),
                    MobKind::WitherSkeleton => Some(solid(materials, Color::srgb(0.45, 0.45, 0.48), 0.0)),
                    _ => None,
                };
                for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                    // the right hand (+x) holds the item: skeleton bow,
                    // wither sword, witch wand
                    let held = match (kind, side > 0.0, &held_mat) {
                        (MobKind::Skeleton, true, Some(m)) => Some((m, Vec3::new(0.0, 0.0, 0.06), Vec3::new(0.04, 0.5, 0.04))),
                        (MobKind::WitherSkeleton, true, Some(m)) => Some((m, Vec3::new(0.0, -0.2, 0.0), Vec3::new(0.05, 0.6, 0.05))),
                        (MobKind::Witch, true, Some(m)) => Some((m, Vec3::new(0.0, -0.05, 0.0), Vec3::splat(0.08))),
                        _ => None,
                    };
                    let arm = b.limb(
                        &body_mat,
                        Vec3::new(side * (bw / 2.0 + limb / 2.0), shoulder, 0.0),
                        pl.arm * PX,
                        limb,
                        Limb {
                            phase: i as f32 * std::f32::consts::PI,
                            amp: if zombie_pose { 0.12 } else { 0.45 },
                            base_x: if zombie_pose { -1.35 } else { 0.0 },
                            base_z: 0.0,
                        },
                        held,
                    );
                    b.body.push(arm);
                }

                // head + pixel-art face plate (or simple dark eyes)
                let skull = b.cube(&head_mat, Vec3::new(0.0, head_y, 0.0), Vec3::splat(head));
                b.head.push(skull);
                match &face_mat {
                    Some(fm) => {
                        b.cube(fm, Vec3::new(0.0, head_y, head / 2.0 + 0.006), Vec3::new(head * 0.98, head * 0.98, 0.01));
                    }
                    None => {
                        for side in [-1.0, 1.0] {
                            b.cube(&dark_mat, Vec3::new(side * head * 0.22, head_y + head * 0.08, head / 2.0 + 0.006), Vec3::new(head * 0.22, head * 0.22, 0.01));
                        }
                    }
                }

                // witch: brim + stepped pointy hat
                if kind == MobKind::Witch {
                    let hat = solid(materials, Color::srgb(0.18, 0.10, 0.30), 0.0);
                    let h0 = head_y + head / 2.0;
                    b.cube(&hat, Vec3::new(0.0, h0 + 0.025, 0.0), Vec3::new(head * 1.25, 0.05, head * 1.25));
                    b.cube(&hat, Vec3::new(0.0, h0 + 0.12, 0.0), Vec3::new(head * 0.7, 0.14, head * 0.7));
                    b.cube(&hat, Vec3::new(0.0, h0 + 0.25, 0.0), Vec3::new(head * 0.38, 0.13, head * 0.38));
                }
                // boss: shoulder armor + a golden crown
                if kind == MobKind::BossZombie {
                    let armor = solid(materials, Color::srgb(0.2, 0.2, 0.24), 0.0);
                    for side in [-1.0, 1.0] {
                        b.cube(&armor, Vec3::new(side * (bw / 2.0 + limb / 2.0), shoulder + 0.03, 0.0), Vec3::new(limb * 1.3, 0.1, limb * 1.3));
                    }
                    let gold = solid(materials, Color::srgb(1.0, 0.8, 0.2), 1.5);
                    let h0 = head_y + head / 2.0;
                    b.cube(&gold, Vec3::new(0.0, h0 + 0.025, 0.0), Vec3::new(head * 1.02, 0.05, head * 1.02));
                    for (cx, cz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                        b.cube(&gold, Vec3::new(cx * head * 0.4, h0 + 0.08, cz * head * 0.4), Vec3::new(0.05, 0.08, 0.05));
                    }
                }
            }

            // 3 red hearts above the head — full/half/empty as HP drops
            // (playtest: the green bar is gone, hearts read much better)
            for i in 0..3u32 {
                b.commands.spawn((
                    Mesh3d(cube.0.clone()),
                    MeshMaterial3d(hearts.full.clone()),
                    Transform::from_xyz((i as f32 - 1.0) * heart_size * 1.2, heart_y, 0.0)
                        .with_scale(Vec3::new(heart_size, heart_size, heart_size * 0.05)),
                    Heart { index: i },
                    bevy::light::NotShadowCaster,
                ));
            }
            body_parts = std::mem::take(&mut b.body);
            head_parts = std::mem::take(&mut b.head);
        })
        .insert((
            Mob {
                kind,
                hp,
                max_hp: hp,
                speed,
                reward,
                damage,
            },
            MobMats {
                body_col,
                head_col,
                body_parts,
                head_parts,
                state: SkinState::default(),
            },
            LastHp(hp),
            PathIdx(1),
            LaneId(lane),
            LaneOffset(rng.random_range(-0.32..0.32)),
            WalkSeed(rng.random_range(0.0..std::f32::consts::TAU)),
            MobVelocity::default(),
            PathProgress(f32::MAX),
            // pop-in animation
            SpawnPop(Timer::from_seconds(0.35, TimerMode::Once)),
        ))
        .id();

    // spawn poof so arrivals read clearly
    crate::fx::poof(commands, pos, head_col, cube, materials, 6, 1.8, 0.16);

    // Endermen blink periodically — walking the lane in between, blinking
    // every few seconds, so they alternate teleport / running.
    if kind == MobKind::Enderman {
        commands.entity(e).insert(Teleport {
            timer: Timer::from_seconds(4.5, TimerMode::Once),
        });
    }

    e
}

/// HP at the last hit-flash check — only real hits (not burn ticks) flash.
#[derive(Component)]
pub struct LastHp(pub f32);

/// The mob systems that move mobs; tower aiming runs after them so it sees
/// this frame's positions and velocities.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct MobMotion;

/// March the mobs along the lane; damage the base when they arrive.
#[allow(clippy::too_many_arguments)]
fn mob_movement(
    mut commands: Commands,
    time: Res<Time>,
    waypoints: Res<Waypoints>,
    cube: Res<CubeMesh>,
    p_sprites: Res<crate::fx::ParticleSprites>,
    p_quad: Res<crate::fx::ParticleQuad>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    lib: Res<crate::audio::SoundLibrary>,
    mut game: ResMut<Game>,
    mut rig: ResMut<CameraRig>,
    mut towers: Query<(Entity, &Transform, &mut Tower), Without<Mob>>,
    mut mobs: Query<(
        Entity,
        &mut Transform,
        &Mob,
        &LaneId,
        &mut PathIdx,
        &LaneOffset,
        Option<&mut Frozen>,
        Option<&mut Knockback>,
        (&mut MobVelocity, &mut PathProgress),
    ), Without<Dying>>,
    mut lane_rest: Local<Vec<Vec<f32>>>,
) {
    if game.game_over {
        return;
    }
    // remaining path length from each waypoint to the base, per lane
    // (recomputed only when the map changes)
    if waypoints.is_changed() || lane_rest.len() != waypoints.0.len() {
        *lane_rest = waypoints
            .0
            .iter()
            .map(|lane| {
                let mut rest = vec![0.0; lane.len()];
                for i in (0..lane.len().saturating_sub(1)).rev() {
                    rest[i] = rest[i + 1] + lane[i].distance(lane[i + 1]);
                }
                rest
            })
            .collect();
    }
    #[cfg(feature = "debug_lanes")]
    {
        if time.elapsed_secs() % 2.0 < time.delta_secs() {
            for (_e, tf, m, lane, idx, _, _, _, _) in mobs.iter() {
                info!("mob {:?} lane {} wp{} at ({:.1},{:.1})",
                    std::mem::discriminant(&std::option::Option::Some(m.kind)), lane.0, idx.0,
                    tf.translation.x, tf.translation.z);
            }
        }
    }
    for (entity, mut tf, mob, lane, mut idx, offset, frozen, knockback, (mut vel, mut progress)) in mobs.iter_mut() {
        // killed this frame (mob_death marks it Dying): no reaching the base
        if mob.hp <= 0.0 {
            continue;
        }
        let mut speed = mob.speed;
        if let Some(mut f) = frozen {
            if f.0.tick(time.delta()).is_finished() {
                commands.entity(entity).remove::<Frozen>();
            } else {
                speed *= 0.45;
            }
        }

        let lane_wp = &waypoints.0[lane.0 % waypoints.0.len()];
        let wp_i = idx.0.min(lane_wp.len() - 1);
        let target = lane_wp[wp_i];
        let flat_target = Vec2::new(target.x, target.z);
        let flat_pos = Vec2::new(tf.translation.x, tf.translation.z);
        let dist = flat_target.distance(flat_pos);
        progress.0 = dist + lane_rest[lane.0 % lane_rest.len()][wp_i];

        if dist < 0.45 {
            if idx.0 >= lane_wp.len() - 1 {
                // reached the base
                game.base_hp -= mob.damage;
                game.vignette = 1.0;
                rig.add_shake(0.14);
                crate::audio::play_at(&mut commands, &lib.base_hit, tf.translation, 0.7, 1.0);
                if mob.kind == MobKind::Creeper {
                    // BOOM on your doorstep: full cinematic explosion
                    crate::fx::explosion(&mut commands, tf.translation, &cube, &mut materials, &mut meshes, &p_sprites, &p_quad, 1.35);
                    rig.add_shake(0.45);
                    crate::audio::play_at(
                        &mut commands,
                        &lib.explosion_big,
                        tf.translation,
                        0.9,
                        0.9,
                    );
                    // the blast also wrecks nearby towers: damage + set them
                    // on fire; Steve has to walk over and repair them
                    for (t_entity, t_tf, mut tower) in towers.iter_mut() {
                        let d = t_tf.translation.distance(tf.translation);
                        // (hp ≤ 0: already blown up by another creeper this
                        // frame — its despawn is queued, don't touch it)
                        if d > 3.2 || tower.hp <= 0.0 {
                            continue;
                        }
                        tower.hp -= 60.0;
                        commands.entity(t_entity).try_insert(TowerBurning(Timer::from_seconds(5.0, TimerMode::Once)));
                        crate::fx::embers(&mut commands, t_tf.translation + Vec3::Y, &cube, &mut materials, 6);
                        if tower.hp <= 0.0 {
                            // tower destroyed in the blast
                            crate::fx::explosion(&mut commands, t_tf.translation, &cube, &mut materials, &mut meshes, &p_sprites, &p_quad, 0.9);
                            crate::audio::play_at(&mut commands, &lib.explosion, t_tf.translation, 0.7, 0.9);
                            commands.entity(t_entity).despawn();
                        } else {
                            crate::audio::play_at(&mut commands, &lib.base_hit, t_tf.translation, 0.5, 1.2);
                        }
                    }
                }
                commands.entity(entity).despawn();
                continue;
            }
            idx.0 += 1;
            continue;
        }

        // walk with a personal lateral offset (spiders weave side to side)
        let dir = (flat_target - flat_pos).normalize();
        let perp = Vec2::new(-dir.y, dir.x);
        let mut lateral = offset.0;
        if mob.kind == MobKind::Spider {
            lateral += (time.elapsed_secs() * 3.0 + offset.0 * 10.0).sin() * 0.35;
        }
        let aim = flat_target + perp * lateral;
        let step_dir = (aim - flat_pos).normalize_or_zero();

        tf.translation.x += step_dir.x * speed * time.delta_secs();
        tf.translation.z += step_dir.y * speed * time.delta_secs();
        vel.0 = Vec3::new(step_dir.x, 0.0, step_dir.y) * speed;
        // face the direction of travel (a mob held still keeps its facing)
        if speed > 0.0 {
            let angle = step_dir.y.atan2(step_dir.x);
            tf.rotation = Quat::from_rotation_y(-angle + std::f32::consts::FRAC_PI_2);
        }
        tf.translation.y = (time.elapsed_secs() * 6.0 * speed).sin() * 0.03;

        // knockback: stagger from the last hit (decays over ~0.2 s)
        if let Some(mut kb) = knockback {
            kb.timer.tick(time.delta());
            let f = kb.timer.fraction_remaining(); // 1 -> 0
            // linear ease-out: speed 2·d/T·f integrates to exactly `distance`
            let speed = 2.0 * kb.distance / kb.timer.duration().as_secs_f32();
            tf.translation += kb.dir * speed * f * time.delta_secs();
            if kb.timer.is_finished() {
                commands.entity(entity).remove::<Knockback>();
            }
        }
    }
}

/// Owns mob root scale every frame: kind scale × spawn pop × creeper fuse
/// swell × dying shrink. (Keeps the three animations from fighting over
/// `Transform::scale`.)
fn mob_scale(
    time: Res<Time>,
    waypoints: Res<Waypoints>,
    mut mobs: Query<(
        &Mob,
        &mut Transform,
        &WalkSeed,
        Option<&mut SpawnPop>,
        Option<&mut Dying>,
        Option<&PathIdx>,
        Option<&LaneId>,
    )>,
) {
    let t = time.elapsed_secs();
    for (mob, mut tf, seed, pop, dying, idx, lane) in mobs.iter_mut() {
        let mut s = mob.kind.stats().4; // per-kind visual scale
        if let Some(mut pop) = pop {
            pop.0.tick(time.delta());
            s *= pop_scale(pop.0.fraction());
        }
        // walking squash-bounce: subtle step rhythm per mob (not for
        // hovering endermen)
        if mob.kind != MobKind::Enderman {
            let bounce = (t * 10.0 + seed.0 * 3.0).sin();
            tf.scale = Vec3::new(
                s * (1.0 - bounce * 0.035),
                s * (1.0 + bounce * 0.05),
                s * (1.0 - bounce * 0.035),
            );
        }
        // slimes HOP: strong squash-and-stretch + a real vertical bounce
        if matches!(mob.kind, MobKind::Slime | MobKind::Slimelet) {
            let hop = (t * 4.4 + seed.0).sin().max(0.0); // one hop per cycle
            let squash = (t * 4.4 + seed.0).cos().abs();
            tf.translation.y = hop * 0.28 * s;
            tf.scale = Vec3::new(
                s * (1.0 + squash * 0.18),
                s * (1.0 - squash * 0.22),
                s * (1.0 + squash * 0.18),
            );
        }
        // creeper fuse swell near the base
        if mob.kind == MobKind::Creeper {
            if let (Some(idx), Some(lane)) = (idx, lane) {
                let lane_len = waypoints.0[lane.0 % waypoints.0.len()].len();
                if idx.0 >= lane_len.saturating_sub(2) {
                    let pulse = 1.0 + (t * 14.0).sin().abs() * 0.15;
                    tf.scale = Vec3::splat(s * pulse);
                }
            }
        }
        // dying: shrink + sink into the ground
        if let Some(mut d) = dying {
            d.0.tick(time.delta());
            let f = d.0.fraction(); // 0 -> 1
            s *= (1.0 - f).max(0.02);
            tf.translation.y = -f * 0.7;
            tf.scale = Vec3::splat(s);
        }
    }
}

/// A mob's skin: base colors, the part entities wearing the body/head
/// materials, and the skin state they currently show (see `mob_skin`).
#[derive(Component)]
pub struct MobMats {
    pub body_col: Color,
    pub head_col: Color,
    pub body_parts: Vec<Entity>,
    pub head_parts: Vec<Entity>,
    pub state: SkinState,
}

/// Animate limbs: swing legs and arms with each mob's walk cycle.
fn limb_animation(
    time: Res<Time>,
    mobs: Query<(&Mob, &WalkSeed, &Children, Option<&Frozen>), Without<Dying>>,
    mut limbs: Query<(&Limb, &mut Transform, Has<YawSwing>)>,
) {
    for (mob, seed, children, frozen) in mobs.iter() {
        let speed_factor = if frozen.is_some() { 0.4 } else { 1.0 };
        // stride frequency scales with walk speed, so feet don't skate
        let cadence = 3.0 + 3.5 * mob.speed;
        let phase = time.elapsed_secs() * cadence * speed_factor + seed.0;
        for child in children.iter() {
            if let Ok((limb, mut tf, yaw_swing)) = limbs.get_mut(child) {
                let swing = (phase + limb.phase).sin() * limb.amp;
                tf.rotation = if yaw_swing {
                    Quat::from_rotation_y(swing) * Quat::from_rotation_z(limb.base_z)
                } else {
                    Quat::from_rotation_x(limb.base_x + swing) * Quat::from_rotation_z(limb.base_z)
                };
            }
        }
    }
}

/// Endermen blink forward a few tiles in a burst of purple light, alternating
/// tempo between blinking and walking.
fn enderman_teleport(
    mut commands: Commands,
    time: Res<Time>,
    waypoints: Res<Waypoints>,
    cube: Res<CubeMesh>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    lib: Res<crate::audio::SoundLibrary>,
    game: Res<Game>,
    mut mobs: Query<(Entity, &Mob, &LaneId, &mut Transform, &mut PathIdx, &mut Teleport), Without<Dying>>,
) {
    for (entity, mob, lane, mut tf, mut idx, mut tp) in mobs.iter_mut() {
        if mob.kind != MobKind::Enderman {
            continue;
        }
        if tp.timer.tick(time.delta()).just_finished() {
            let purple = Color::srgb(0.6, 0.2, 0.85);
            crate::fx::poof(&mut commands, tf.translation, purple, &cube, &mut materials, 10, 2.4, 0.22);
            crate::fx::light_flash(&mut commands, tf.translation + Vec3::Y * 0.8, Color::srgb(0.7, 0.3, 1.0), 9000.0, 7.0, 0.25);
            crate::audio::play_at(&mut commands, &lib.enderman_teleport, tf.translation, 0.6, 1.0);
            let lane_wp = &waypoints.0[lane.0 % waypoints.0.len()];
            let lane_len = lane_wp.len();
            // blink forward along the lane's own road tiles by a FIXED small
            // distance (~1/3 of a waypoint hop), and randomize the next blink
            // delay so the teleports feel erratic, not clockwork.
            // every wave, the blink distance grows by 1%
            let hop_tiles = 3.5 * (1.0 + 0.01 * game.wave.saturating_sub(1) as f32);
            let mut remaining = hop_tiles;
            let mut wp_i = idx.0.min(lane_len - 1);
            let mut pos = Vec2::new(tf.translation.x, tf.translation.z);
            loop {
                if wp_i >= lane_len {
                    break;
                }
                let target = Vec2::new(lane_wp[wp_i].x, lane_wp[wp_i].z);
                let d = target.distance(pos);
                if d <= remaining {
                    // pass this waypoint, head for the next
                    remaining -= d;
                    pos = target;
                    wp_i += 1;
                    continue;
                }
                pos += (target - pos).normalize() * remaining;
                break;
            }
            idx.0 = wp_i.min(lane_len - 1);
            let landing = Vec3::new(pos.x, 0.0, pos.y);
            // blink again every few seconds — the enderman alternates
            // teleport / running / teleport / running
            tp.timer = Timer::from_seconds(rand::rng().random_range(2.5..5.0), TimerMode::Once);
            crate::fx::poof(&mut commands, landing, purple, &cube, &mut materials, 10, 2.4, 0.22);
            crate::fx::light_flash(&mut commands, landing + Vec3::Y * 0.8, Color::srgb(0.7, 0.3, 1.0), 9000.0, 7.0, 0.25);
            crate::audio::play_at(&mut commands, &lib.enderman_teleport, landing, 0.6, 1.15);
            // the blink actually moves the mob to the new spot (it hovers)
            tf.translation.x = pos.x;
            tf.translation.z = pos.y;
            tf.translation.y = 0.0;
            // blink re-pop: the mob "re-materializes"
            commands
                .entity(entity)
                .try_insert(SpawnPop(Timer::from_seconds(0.22, TimerMode::Once)));
        }
    }
}

/// Mark dead mobs: pay out, burst, and start the dying shrink animation.
/// Witches pulse a healing aura: every few seconds nearby mobs regain some
/// HP, with a purple swirl sprite — kill the witch first!
fn witch_aura(
    mut commands: Commands,
    time: Res<Time>,
    p_sprites: Res<crate::fx::ParticleSprites>,
    p_quad: Res<crate::fx::ParticleQuad>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mobs: Query<(Entity, &Mob, &Transform), Without<Dying>>,
) {
    const PULSE: f32 = 3.5;
    // fire once per pulse window (works for any number of witches)
    let t = time.elapsed_secs();
    let in_window = t % PULSE < time.delta_secs();
    if !in_window {
        return;
    }
    let witches: Vec<(Entity, Vec3)> = mobs
        .iter()
        .filter(|(_, m, _)| m.kind == MobKind::Witch)
        .map(|(e, _, tf)| (e, tf.translation))
        .collect();
    if witches.is_empty() {
        return;
    }
    for (_, wt) in &witches {
        // aura swirl at the witch herself
        crate::fx::sprite_fx(
            &mut commands,
            &p_quad,
            &mut materials,
            p_sprites.magic[1].clone(),
            *wt + Vec3::Y * 0.9,
            0.8,
            0.5,
            Vec3::Y * 0.4,
            0.6,
            Color::srgba(0.8, 0.45, 1.0, 0.8),
            1.6,
        );
    }
    for (entity, mob, tf) in mobs.iter() {
        if mob.kind == MobKind::Witch || mob.hp >= mob.max_hp {
            continue;
        }
        if witches.iter().any(|(_, wt)| wt.distance(tf.translation) <= 3.2) {
            let heal = mob.max_hp * 0.22;
            commands.entity(entity).try_insert(Healed {
                amount: heal,
                at: tf.translation,
            });
        }
    }
}

/// One-shot heal marker applied by `heal_apply` (keeps the query borrow clean).
#[derive(Component)]
struct Healed {
    amount: f32,
    at: Vec3,
}

fn heal_apply(
    mut commands: Commands,
    p_sprites: Res<crate::fx::ParticleSprites>,
    p_quad: Res<crate::fx::ParticleQuad>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut mobs: Query<(Entity, &mut Mob, &Healed), Without<Dying>>,
) {
    for (entity, mut mob, healed) in mobs.iter_mut() {
        mob.hp = (mob.hp + healed.amount).min(mob.max_hp);
        // green-gold sparkle at the healed mob
        crate::fx::sprite_fx(
            &mut commands,
            &p_quad,
            &mut materials,
            p_sprites.magic[0].clone(),
            healed.at + Vec3::Y * 0.8,
            0.45,
            0.4,
            Vec3::Y * 0.5,
            0.4,
            Color::srgba(0.5, 1.0, 0.6, 0.85),
            1.8,
        );
        commands.entity(entity).remove::<Healed>();
    }
}

fn mob_death(
    mut commands: Commands,
    mut game: ResMut<Game>,
    cube: Res<CubeMesh>,
    textures: Res<crate::textures::Textures>,
    hearts: Res<crate::textures::HeartMats>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    lib: Res<crate::audio::SoundLibrary>,
    mobs: Query<(Entity, &Mob, &Transform, &LaneId, &PathIdx), (Changed<Mob>, Without<Dying>)>,
) {
    for (entity, mob, tf, lane, idx) in mobs.iter() {
        if mob.hp <= 0.0 && !game.game_over {
            // big slimes split into two fast little ones
            if mob.kind == MobKind::Slime {
                for side in [-1.0, 1.0] {
                    let child = spawn_mob(
                        &mut commands,
                        MobKind::Slimelet,
                        lane.0,
                        tf.translation + Vec3::new(side * 0.35, 0.0, side * 0.2),
                        game.wave,
                        &cube,
                        &textures,
                        &hearts,
                        &mut materials,
                    );
                    // slimelets continue where the parent died,
                    // not back at the spawn gate
                    commands.entity(child).insert(PathIdx(idx.0));
                }
            }
            game.emeralds += mob.reward;
            // score: tougher mobs are worth more — their full max hp in points
            game.score += mob.max_hp as u32;
            let (c, head_col) = mob.kind.colors();
            // chunky shatter: body-colored blocks tumbling away
            crate::fx::burst(
                &mut commands,
                tf.translation,
                c,
                &cube,
                &mut materials,
                crate::fx::Burst {
                    count: 12,
                    speed: 3.6,
                    size: 0.24,
                    up: 1.0,
                    life: (0.35, 0.7),
                    spin: 8.0,
                    emissive: 0.3,
                    ..default()
                },
            );
            // a couple of "head" chunks in the accent color + embers
            crate::fx::burst(
                &mut commands,
                tf.translation,
                head_col,
                &cube,
                &mut materials,
                crate::fx::Burst {
                    count: 4,
                    speed: 4.0,
                    size: 0.18,
                    life: (0.3, 0.55),
                    spin: 9.0,
                    ..default()
                },
            );
            crate::fx::embers(&mut commands, tf.translation, &cube, &mut materials, 4);
            // reward jingle: coin take, spatial so it comes from the mob
            crate::audio::play_at(
                &mut commands,
                &lib.coins,
                tf.translation,
                0.5,
                rand::rng().random_range(0.95..1.15),
            );
            // dying animation instead of instant despawn
            commands.entity(entity).try_insert(Dying(Timer::from_seconds(0.4, TimerMode::Once)));
        }
    }
}

/// Despawn mobs whose dying animation finished.
fn dying_cleanup(mut commands: Commands, mut mobs: Query<(Entity, &Dying), With<Mob>>) {
    for (e, d) in mobs.iter_mut() {
        if d.0.is_finished() {
            commands.entity(e).despawn();
        }
    }
}

/// Insert a HitFlash when a mob takes a real hit. Burn damage ticks every
/// frame — that used to restart the flash (and rewrite the mob's materials)
/// every single frame, so only drops of a real hit's size count.
fn hit_flash_trigger(
    mut commands: Commands,
    mut mobs: Query<(Entity, &Mob, &mut LastHp), Changed<Mob>>,
) {
    for (e, mob, mut last) in mobs.iter_mut() {
        if last.0 - mob.hp >= 1.5 && mob.hp > 0.0 {
            commands.entity(e).try_insert(HitFlash(Timer::from_seconds(0.1, TimerMode::Once)));
        }
        // always track: small burn ticks never add up into a "hit"
        last.0 = mob.hp;
    }
}

/// Run down hit flashes (the glow itself is drawn by `mob_skin`).
fn hit_flash_update(
    mut commands: Commands,
    time: Res<Time>,
    mut flashes: Query<(Entity, &mut HitFlash)>,
) {
    for (e, mut flash) in flashes.iter_mut() {
        if flash.0.tick(time.delta()).is_finished() {
            commands.entity(e).remove::<HitFlash>();
        }
    }
}

/// Hearts above a mob's head track its HP: 3 hearts = 6 half-hearts, so each
/// heart steps full → half → empty as damage comes in.
fn health_hearts(
    heart_mats: Res<HeartMats>,
    mobs: Query<(&Children, &Mob), Changed<Mob>>,
    mut hearts: Query<(&Heart, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    for (children, mob) in mobs.iter() {
        let frac = (mob.hp / mob.max_hp).clamp(0.0, 1.0);
        let segments = frac * 6.0; // 6 half-hearts across 3 hearts
        for child in children.iter() {
            if let Ok((heart, mut mat)) = hearts.get_mut(child) {
                let s = segments - heart.index as f32 * 2.0;
                let want = if s >= 1.99 {
                    &heart_mats.full
                } else if s >= 0.99 {
                    &heart_mats.half
                } else {
                    &heart_mats.empty
                };
                // burning mobs change HP every frame — only touch the
                // component when the heart actually changes
                if mat.0 != *want {
                    mat.0 = want.clone();
                }
            }
        }
    }
}

/// Hearts always face the camera so they stay readable from any angle.
fn heart_billboard(
    camera: Single<&GlobalTransform, With<Camera3d>>,
    parents: Query<&GlobalTransform, Without<Heart>>,
    mut hearts: Query<(&ChildOf, &mut Transform), With<Heart>>,
) {
    let fwd = camera.forward();
    // world rotation that points +Z toward the camera
    let world = Quat::from_rotation_y((-fwd.x).atan2(-fwd.z));
    for (parent, mut tf) in hearts.iter_mut() {
        if let Ok(ptf) = parents.get(parent.parent()) {
            tf.rotation = ptf.rotation().inverse() * world;
        }
    }
}

/// How hard lit creeper fuses strobe this frame (0 = no fuse lit). All
/// creepers strobe in sync (global clock), which reads as a swarm alarm
/// rather than flicker noise; it gets faster as the closest lit creeper nears
/// the base.
#[derive(Resource, Default)]
struct FuseStrobe(f32);

fn fuse_strobe(
    time: Res<Time>,
    creepers: Query<(&Mob, &PathIdx, &LaneId), Without<Dying>>,
    waypoints: Res<Waypoints>,
    mut strobe: ResMut<FuseStrobe>,
) {
    // urgency = max over lit creepers of how close to the lane end (0..2)
    let mut urgency = 0.0f32;
    for (_, idx, lane) in creepers.iter().filter(|(m, _, _)| m.kind == MobKind::Creeper) {
        let lane_len = waypoints.0[lane.0 % waypoints.0.len()].len();
        let last = lane_len.saturating_sub(1);
        if idx.0 >= last.saturating_sub(1) {
            urgency = urgency.max((idx.0 as f32 - (last - 1) as f32).max(0.0));
        }
    }
    strobe.0 = if urgency == 0.0 {
        0.0
    } else {
        // strobe frequency ramps 6 -> 14 Hz with urgency
        let freq = 6.0 + urgency * 4.0;
        ((time.elapsed_secs() * freq).sin() * 0.5 + 0.5).powi(2)
    };
}

/// Dress each mob's body/head parts in the pooled skin material for its
/// current state (frozen tint, hit flash, fuse strobe). Mobs in the same
/// state share materials, so the renderer batches them; parts only get a new
/// handle when the quantized state actually changes.
fn mob_skin(
    mut materials: ResMut<Assets<StandardMaterial>>,
    strobe: Res<FuseStrobe>,
    mut mobs: Query<(&Mob, &mut MobMats, Option<&HitFlash>, Has<Frozen>), Without<Dying>>,
    mut parts: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    for (mob, mut skin, flash, frozen) in mobs.iter_mut() {
        let state = SkinState {
            frozen,
            flash: flash.map_or(0, |f| (f.0.fraction_remaining() * FLASH_STEPS as f32).ceil() as u8),
            fuse: if mob.kind == MobKind::Creeper {
                (strobe.0 * FUSE_STEPS as f32).round() as u8
            } else {
                0
            },
        };
        if state == skin.state {
            continue;
        }
        skin.state = state;
        let body = skin_material(&mut materials, skin.body_col, state);
        let head = skin_material(&mut materials, skin.head_col, state);
        for (list, mat) in [(&skin.body_parts, body), (&skin.head_parts, head)] {
            for e in list {
                if let Ok(mut m) = parts.get_mut(*e) {
                    m.0 = mat.clone();
                }
            }
        }
    }
}

/// Blaze fireballs set mobs on fire: damage over time + ember particles.
fn burn_damage(
    mut commands: Commands,
    time: Res<Time>,
    cube: Res<CubeMesh>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    lib: Res<crate::audio::SoundLibrary>,
    mut mobs: Query<(Entity, &mut Mob, &Transform, &mut Burning), Without<Dying>>,
) {
    for (entity, mut mob, tf, mut burning) in mobs.iter_mut() {
        burning.total.tick(time.delta());
        burning.poof.tick(time.delta());
        mob.hp -= burning.dps * time.delta_secs();
        if burning.poof.just_finished() {
            crate::fx::embers(&mut commands, tf.translation + Vec3::Y * 0.4, &cube, &mut materials, 2);
            // crackle under the DoT so burning mobs sound hot
            crate::audio::play_at(&mut commands, &lib.mob_death, tf.translation, 0.25, rand::rng().random_range(0.9..1.2));
        }
        if burning.total.is_finished() {
            commands.entity(entity).remove::<Burning>();
        }
    }
}

pub struct MobPlugin;

impl Plugin for MobPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FuseStrobe>()
            .add_systems(
            Update,
            mob_movement
                .in_set(MobMotion)
                .run_if(in_state(crate::menu::GameState::InGame)),
        )
        .add_systems(
            Update,
            (
                mob_scale,
                limb_animation,
                enderman_teleport,
                burn_damage,
                mob_death,
                dying_cleanup,
                witch_aura,
                heal_apply,
                hit_flash_trigger,
                hit_flash_update,
                health_hearts,
                heart_billboard,
                (fuse_strobe, mob_skin).chain().after(hit_flash_update),
            )
                .run_if(in_state(crate::menu::GameState::InGame)),
        );
    }
}
