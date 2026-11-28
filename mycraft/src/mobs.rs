use crate::resources::*;
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::prelude::*;
use rand::RngExt;

/// Spawns cube children into a mob's body.
struct Builder<'a, 'b> {
    commands: &'a mut ChildSpawnerCommands<'b>,
    cube: &'a CubeMesh,
}

impl Builder<'_, '_> {
    fn cube(&mut self, mat: &Handle<StandardMaterial>, pos: Vec3, scale: Vec3) {
        self.commands.spawn((
            Mesh3d(self.cube.0.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(pos).with_scale(scale),
        ));
    }

    /// Limb pivot: rotates at `pivot` (for the walk cycle), mesh hangs below it.
    fn limb(
        &mut self,
        mat: &Handle<StandardMaterial>,
        pivot: Vec3,
        length: f32,
        thickness: f32,
        limb: Limb,
    ) {
        self.commands
            .spawn((
                Transform::from_translation(pivot),
                Visibility::default(),
                limb,
            ))
            .with_children(|c| {
                c.spawn((
                    Mesh3d(self.cube.0.clone()),
                    MeshMaterial3d(mat.clone()),
                    Transform::from_xyz(0.0, -length / 2.0, 0.0)
                        .with_scale(Vec3::new(thickness, length, thickness)),
                ));
            });
    }
}

fn mk_mat(
    materials: &mut Assets<StandardMaterial>,
    c: Color,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: c,
        ..default()
    })
}

/// Spawn one mob of `kind` at world position `pos` (feet at y = 0).
pub fn spawn_mob(
    commands: &mut Commands,
    kind: MobKind,
    lane: usize,
    pos: Vec3,
    cube: &CubeMesh,
    mut materials: &mut Assets<StandardMaterial>,
) {
    let (hp, speed, reward, damage, scale) = kind.stats();
    let (body_col, head_col) = kind.colors();
    let mut rng = rand::rng();


    let body_mat = mk_mat(&mut materials, body_col);
    let head_mat = mk_mat(&mut materials, head_col);
    let dark_mat = mk_mat(&mut materials, Color::srgb(0.05, 0.05, 0.05));
    let bar_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.2, 0.9, 0.2),
        emissive: LinearRgba::rgb(0.2, 0.9, 0.2),
        ..default()
    });

    // body proportions per kind
    let (leg_h, body_h, head_s, width, arms) = match kind {
        MobKind::Spider => (0.0, 0.35, 0.3, 0.55, false),
        MobKind::Enderman => (0.85, 0.7, 0.4, 0.22, true),
        MobKind::Creeper => (0.35, 0.9, 0.45, 0.45, false),
        MobKind::BossZombie => (0.65, 0.9, 0.55, 0.65, true),
        _ => (0.5, 0.7, 0.45, 0.42, true),
    };
    let arm_len = match kind {
        MobKind::Enderman => 0.75,
        _ => 0.6,
    } * scale;

    let head_y = leg_h + body_h + head_s / 2.0;
    let bar_y = leg_h + body_h + head_s + 0.35 * scale;

    let e = commands
        .spawn((Transform::from_xyz(pos.x, 0.0, pos.z), Visibility::default()))
        .with_children(|p| {
            let mut b = Builder { commands: p, cube };

            if kind == MobKind::Spider {
                // ---- spider: low flat body + 8 splayed legs ----
                b.cube(&body_mat, Vec3::new(0.0, body_h / 2.0, 0.0), Vec3::new(width * 1.3, body_h, width * 1.6));
                b.cube(&head_mat, Vec3::new(0.0, body_h / 2.0, width * 0.9), Vec3::new(width * 0.8, body_h * 0.7, width * 0.6));
                for side in [-1.0, 1.0] {
                    for (i, zoff) in [-0.35, -0.12, 0.12, 0.35].into_iter().enumerate() {
                        b.commands
                            .spawn((
                                Transform::from_xyz(side * width * 0.55, body_h, zoff * width * scale),
                                Visibility::default(),
                                Limb {
                                    phase: (i % 2) as f32 * std::f32::consts::PI,
                                    amp: 0.25,
                                    base_x: 0.0,
                                    base_z: side * -0.9,
                                },
                            ))
                            .with_children(|c| {
                                // leg: horizontal segment + foot
                                c.spawn((
                                    Mesh3d(cube.0.clone()),
                                    MeshMaterial3d(body_mat.clone()),
                                    Transform::from_xyz(side * 0.25, -0.12, 0.0)
                                        .with_scale(Vec3::new(0.55, 0.1, 0.1)),
                                ));
                                c.spawn((
                                    Mesh3d(cube.0.clone()),
                                    MeshMaterial3d(body_mat.clone()),
                                    Transform::from_xyz(side * 0.42, -0.22, 0.0)
                                        .with_scale(Vec3::new(0.25, 0.28, 0.08)),
                                ));
                            });
                    }
                }
                // red eye cluster on the front head block
                let red = mk_mat(&mut materials, Color::srgb(0.9, 0.1, 0.1));
                for (x, ey) in [(-0.06, 0.02), (0.06, 0.02), (-0.10, -0.03), (0.10, -0.03)] {
                    b.commands.spawn((
                        Mesh3d(cube.0.clone()),
                        MeshMaterial3d(red.clone()),
                        Transform::from_xyz(x, body_h / 2.0 + ey, width * 1.22)
                            .with_scale(Vec3::splat(0.05)),
                    ));
                }
            } else {
                // ---- humanoid: legs, arms, head ----
                // two legs on hip pivots
                for (i, side) in [-1.0, 1.0].into_iter().enumerate() {
                    b.limb(
                        &body_mat,
                        Vec3::new(side * width * 0.28, leg_h, 0.0),
                        leg_h,
                        width * 0.75,
                        Limb {
                            phase: i as f32 * std::f32::consts::PI,
                            amp: 0.55,
                            base_x: 0.0,
                            base_z: 0.0,
                        },
                    );
                }
                // body block (creepers get a FuseBody twin instead, for strobing)
                if kind != MobKind::Creeper {
                    b.cube(&body_mat, Vec3::new(0.0, leg_h + body_h / 2.0, 0.0), Vec3::new(width * 1.15, body_h, width * 0.7));
                }
                if kind == MobKind::Creeper {
                    b.commands.spawn((
                        Mesh3d(cube.0.clone()),
                        MeshMaterial3d(body_mat.clone()),
                        Transform::from_xyz(0.0, leg_h + body_h / 2.0, 0.0)
                            .with_scale(Vec3::new(width * 1.15, body_h, width * 0.7)),
                        FuseBody,
                    ));
                }

                // arms on shoulder pivots
                if arms {
                    let zombie_pose = matches!(kind, MobKind::Zombie | MobKind::BossZombie);
                    for (i, side) in [-1.0, 1.0].into_iter().enumerate() {
                        b.limb(
                            &body_mat,
                            Vec3::new(side * width * 0.75, leg_h + body_h - 0.06, 0.0),
                            arm_len,
                            width * 0.6,
                            Limb {
                                phase: i as f32 * std::f32::consts::PI,
                                amp: if zombie_pose { 0.12 } else { 0.45 },
                                base_x: if zombie_pose { -1.35 } else { 0.0 },
                                base_z: 0.0,
                            },
                        );
                    }
                    // skeleton carries a little bow
                    if kind == MobKind::Skeleton {
                        b.cube(&dark_mat, Vec3::new(width * 0.75, leg_h + body_h - 0.06 - arm_len, -0.12), Vec3::new(0.08, 0.5, 0.08));
                    }
                }

                // head with glowing eyes for the enderman, dark eyes otherwise
                let eye_mat = if kind == MobKind::Enderman {
                    materials.add(StandardMaterial {
                        base_color: Color::srgb(0.85, 0.2, 0.95),
                        emissive: LinearRgba::rgb(0.85, 0.2, 0.95) * 3.0,
                        ..default()
                    })
                } else {
                    dark_mat.clone()
                };
                b.cube(&head_mat, Vec3::new(0.0, head_y, 0.0), Vec3::splat(head_s));
                let (eye_w, eye_h) = if kind == MobKind::Enderman {
                    (head_s * 0.32, head_s * 0.1)
                } else {
                    (head_s * 0.22, head_s * 0.22)
                };
                for side in [-1.0, 1.0] {
                    b.cube(&eye_mat, Vec3::new(side * head_s * 0.22, head_y + head_s * 0.08, head_s / 2.0 + 0.02), Vec3::new(eye_w, eye_h, 0.04));
                }
                // creeper's iconic frown
                if kind == MobKind::Creeper {
                    b.cube(&dark_mat, Vec3::new(0.0, head_y - head_s * 0.18, head_s / 2.0 + 0.02), Vec3::new(head_s * 0.2, head_s * 0.3, 0.04));
                }

                // boss gets shoulder armor
                if kind == MobKind::BossZombie {
                    let armor = mk_mat(&mut materials, Color::srgb(0.2, 0.2, 0.24));
                    for side in [-1.0, 1.0] {
                        b.cube(&armor, Vec3::new(side * width * 0.85, leg_h + body_h, 0.0), Vec3::new(0.35, 0.2, 0.5));
                    }
                }
            }

            // health bar
            b.commands.spawn((
                Mesh3d(cube.0.clone()),
                MeshMaterial3d(bar_mat),
                Transform::from_xyz(0.0, bar_y, 0.0).with_scale(Vec3::new(0.8 * scale, 0.09, 0.09)),
                HealthBar,
            ));
        })
        .insert(Mob {
            kind,
            hp,
            max_hp: hp,
            speed,
            reward,
            damage,
        })
        .insert(MobMats {
            body: body_mat,
            head: head_mat,
            body_col,
            head_col,
            tinted: false,
        })
        .insert(PathIdx(1))
        .insert(LaneId(lane))
        .insert(LaneOffset(rng.random_range(-0.32..0.32)))
        .insert(WalkSeed(rng.random_range(0.0..std::f32::consts::TAU)))
        .id();

    // Endermen get their signature blink.
    if kind == MobKind::Enderman {
        commands.entity(e).insert(Teleport(Timer::from_seconds(
            4.5,
            TimerMode::Repeating,
        )));
    }
}

/// March the mobs along the lane; damage the base when they arrive.
#[allow(clippy::too_many_arguments)]
fn mob_movement(
    mut commands: Commands,
    time: Res<Time>,
    waypoints: Res<Waypoints>,
    cube: Res<CubeMesh>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    lib: Res<crate::audio::SoundLibrary>,
    mut game: ResMut<Game>,
    mut rig: ResMut<CameraRig>,
    mut mobs: Query<(
        Entity,
        &mut Transform,
        &Mob,
        &LaneId,
        &mut PathIdx,
        &LaneOffset,
        Option<&mut Frozen>,
    )>,
) {
    if game.game_over {
        return;
    }
    #[cfg(feature = "debug_lanes")]
    {
        if time.elapsed_secs() % 2.0 < time.delta_secs() {
            for (e, tf, m, lane, idx, _, _) in mobs.iter() {
                info!("mob {:?} lane {} wp{} at ({:.1},{:.1})",
                    std::mem::discriminant(&std::option::Option::Some(m.kind)), lane.0, idx.0,
                    tf.translation.x, tf.translation.z);
            }
        }
    }
    for (entity, mut tf, mob, lane, mut idx, offset, frozen) in mobs.iter_mut() {
        let mut speed = mob.speed;
        if let Some(mut f) = frozen {
            if f.0.tick(time.delta()).is_finished() {
                commands.entity(entity).remove::<Frozen>();
            } else {
                speed *= 0.45;
            }
        }

        let lane_wp = &waypoints.0[lane.0 % waypoints.0.len()];
        let target = lane_wp[idx.0.min(lane_wp.len() - 1)];
        let flat_target = Vec2::new(target.x, target.z);
        let flat_pos = Vec2::new(tf.translation.x, tf.translation.z);
        let dist = flat_target.distance(flat_pos);

        // creeper fuse is lit: swell + strobe white (the classic pre-boom look)
        if mob.kind == MobKind::Creeper && idx.0 >= lane_wp.len() - 2 {
            let pulse = 1.0 + (time.elapsed_secs() * 14.0).sin().abs() * 0.15;
            tf.scale = Vec3::splat(pulse);
        }

        if dist < 0.45 {
            if idx.0 >= lane_wp.len() - 1 {
                // reached the base
                game.base_hp -= mob.damage;
                game.vignette = 1.0;
                rig.add_shake(0.25);
                crate::audio::play_at(&mut commands, &lib.base_hit, tf.translation, 0.7, 1.0);
                if mob.kind == MobKind::Creeper {
                    // boom! big shake: it's an explosion on your doorstep
                    rig.add_shake(0.9);
                    crate::fx::poof(
                        &mut commands,
                        tf.translation,
                        Color::srgb(0.95, 0.85, 0.3),
                        &cube,
                        &mut materials,
                        14,
                        3.0,
                        0.3,
                    );
                    crate::audio::play_at(
                        &mut commands,
                        &lib.explosion_big,
                        tf.translation,
                        0.9,
                        0.9,
                    );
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
        // face the direction of travel
        let angle = step_dir.y.atan2(step_dir.x);
        tf.rotation = Quat::from_rotation_y(-angle + std::f32::consts::FRAC_PI_2);
        tf.translation.y = (time.elapsed_secs() * 6.0 * speed).sin() * 0.03;
    }
}

/// The mob's own body/head materials + their original colors, so a frozen mob
/// can be tinted icy blue and restored afterwards (materials are per-mob).
#[derive(Component)]
pub struct MobMats {
    pub body: Handle<StandardMaterial>,
    pub head: Handle<StandardMaterial>,
    pub body_col: Color,
    pub head_col: Color,
    /// whether we're currently tinted (avoids rewriting materials every frame)
    pub tinted: bool,
}

/// Animate limbs: swing legs and arms with each mob's walk cycle.
fn limb_animation(
    time: Res<Time>,
    mobs: Query<(&Mob, &WalkSeed, &Children, Option<&Frozen>)>,
    mut limbs: Query<(&Limb, &mut Transform)>,
) {
    for (_mob, seed, children, frozen) in mobs.iter() {
        let speed_factor = if frozen.is_some() { 0.4 } else { 1.0 };
        let phase = time.elapsed_secs() * 7.0 * speed_factor + seed.0;
        for child in children.iter() {
            if let Ok((limb, mut tf)) = limbs.get_mut(child) {
                let swing = (phase + limb.phase).sin() * limb.amp;
                tf.rotation = Quat::from_rotation_x(limb.base_x + swing)
                    * Quat::from_rotation_z(limb.base_z);
            }
        }
    }
}

/// Endermen blink two waypoints forward in a burst of purple.
fn enderman_teleport(
    mut commands: Commands,
    time: Res<Time>,
    waypoints: Res<Waypoints>,
    cube: Res<CubeMesh>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    lib: Res<crate::audio::SoundLibrary>,
    mut mobs: Query<(&Mob, &LaneId, &Transform, &mut PathIdx, &mut Teleport)>,
) {
    for (mob, lane, tf, mut idx, mut tp) in mobs.iter_mut() {
        if mob.kind != MobKind::Enderman {
            continue;
        }
        if tp.0.tick(time.delta()).just_finished() {
            let purple = Color::srgb(0.6, 0.2, 0.85);
            crate::fx::poof(&mut commands, tf.translation, purple, &cube, &mut materials, 8, 2.0, 0.2);
            crate::audio::play_at(&mut commands, &lib.enderman_teleport, tf.translation, 0.6, 1.0);
            let lane_len = waypoints.0[lane.0 % waypoints.0.len()].len();
            idx.0 = (idx.0 + 2).min(lane_len - 1);
            if let Some(wp) = waypoints.0[lane.0 % waypoints.0.len()].get(idx.0) {
                crate::fx::poof(&mut commands, *wp, purple, &cube, &mut materials, 8, 2.0, 0.2);
                crate::audio::play_at(&mut commands, &lib.enderman_teleport, *wp, 0.6, 1.15);
            }
        }
    }
}

/// Remove dead mobs, pay out emeralds, and leave a poof of blocks behind.
fn mob_death(
    mut commands: Commands,
    mut game: ResMut<Game>,
    cube: Res<CubeMesh>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    lib: Res<crate::audio::SoundLibrary>,
    mobs: Query<(Entity, &Mob, &Transform), Changed<Mob>>,
) {
    for (entity, mob, tf) in mobs.iter() {
        if mob.hp <= 0.0 && !game.game_over {
            game.emeralds += mob.reward;
            let (c, _) = mob.kind.colors();
            crate::fx::poof(&mut commands, tf.translation, c, &cube, &mut materials, 7, 2.2, 0.22);
            // reward jingle: coin take, spatial so it comes from the mob
            crate::audio::play_at(
                &mut commands,
                &lib.coins,
                tf.translation,
                0.5,
                rand::rng().random_range(0.95..1.15),
            );
            commands.entity(entity).despawn();
        }
    }
}

/// Keep health bars in sync with mob hp.
fn health_bars(
    mobs: Query<(&Children, &Mob), Changed<Mob>>,
    mut bars: Query<&mut Transform, With<HealthBar>>,
) {
    for (children, mob) in mobs.iter() {
        let frac = (mob.hp / mob.max_hp).clamp(0.05, 1.0);
        for child in children.iter() {
            if let Ok(mut tf) = bars.get_mut(child) {
                tf.scale.x = 0.8 * frac;
                tf.translation.x = -(0.8 - 0.8 * frac) / 2.0;
            }
        }
    }
}

/// Creeper fuse strobe: bodies flash white, faster as the closest lit creeper
/// nears the base. All creepers strobe in sync (global clock), which reads as
/// a swarm alarm rather than flicker noise. Bodies share the creeper material,
/// so we drive the single material instead of per-entity lookups.
fn fuse_strobe(
    time: Res<Time>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    creepers: Query<(&PathIdx, &LaneId), With<Mob>>,
    waypoints: Res<Waypoints>,
    bodies: Query<&MeshMaterial3d<StandardMaterial>, With<FuseBody>>,
) {
    // urgency = max over lit creepers of how close to the lane end (0..2)
    let mut urgency = 0.0f32;
    for (idx, lane) in creepers.iter() {
        let lane_len = waypoints.0[lane.0 % waypoints.0.len()].len();
        let last = lane_len.saturating_sub(1);
        if idx.0 >= last.saturating_sub(1) {
            urgency = urgency.max((idx.0 as f32 - (last - 1) as f32).max(0.0));
        }
    }
    // rest state when no fuse is lit
    let target = if urgency == 0.0 {
        None
    } else {
        // strobe frequency ramps 6 -> 14 Hz with urgency
        let freq = 6.0 + urgency * 4.0;
        let strobe = ((time.elapsed_secs() * freq).sin() * 0.5 + 0.5).powi(2);
        Some(strobe)
    };
    for mat_handle in bodies.iter() {
        if let Some(mat) = materials.get_mut(&mat_handle.0) {
            match target {
                Some(strobe) => {
                    let flash = strobe * 0.85;
                    // creeper green is (0.1, 0.5, 0.2)-ish; blend toward white
                    mat.emissive = LinearRgba::new(0.1, 0.5, 0.2, 1.0) * flash
                        + LinearRgba::WHITE * flash * 0.8;
                }
                None => mat.emissive = LinearRgba::BLACK,
            }
        }
    }
}

/// Icy-blue tint on frozen mobs: lerps their body/head materials toward frost
/// blue for exactly as long as they're slowed (`Frozen`), then restores the
/// original colors.
fn frozen_tint(
    mut mobs: Query<(&Frozen, &mut MobMats)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (_frozen, mut mats) in mobs.iter_mut() {
        if mats.tinted {
            continue;
        }
        mats.tinted = true;
        let chill = |c: Color| {
            let s = c.to_srgba();
            Color::srgb(
                s.red * 0.45 + 0.25,
                s.green * 0.55 + 0.35,
                s.blue * 0.6 + 0.65,
            )
        };
        if let Some(m) = materials.get_mut(&mats.body) {
            m.base_color = chill(mats.body_col);
        }
        if let Some(m) = materials.get_mut(&mats.head) {
            m.base_color = chill(mats.head_col);
        }
    }
}

/// Restore untinted mob materials once their freeze expires.
fn frozen_untint(
    mut mobs: Query<&mut MobMats, Without<Frozen>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for mut mats in mobs.iter_mut() {
        if !mats.tinted {
            continue;
        }
        mats.tinted = false;
        if let Some(m) = materials.get_mut(&mats.body) {
            m.base_color = mats.body_col;
        }
        if let Some(m) = materials.get_mut(&mats.head) {
            m.base_color = mats.head_col;
        }
    }
}

/// Blaze fireballs set mobs on fire: damage over time + flame particles.
fn burn_damage(
    mut commands: Commands,
    time: Res<Time>,
    cube: Res<CubeMesh>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    lib: Res<crate::audio::SoundLibrary>,
    mut mobs: Query<(Entity, &mut Mob, &Transform, &mut Burning)>,
) {
    for (entity, mut mob, tf, mut burning) in mobs.iter_mut() {
        burning.total.tick(time.delta());
        burning.poof.tick(time.delta());
        mob.hp -= burning.dps * time.delta_secs();
        if burning.poof.just_finished() {
            crate::fx::poof(
                &mut commands,
                tf.translation,
                Color::srgb(1.0, 0.55, 0.15),
                &cube,
                &mut materials,
                2,
                1.0,
                0.14,
            );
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
        app.add_systems(
            Update,
            (
                mob_movement,
                limb_animation,
                enderman_teleport,
                burn_damage,
                mob_death,
                health_bars,
                fuse_strobe,
                frozen_tint,
                frozen_untint,
            )
                .run_if(in_state(crate::menu::GameState::InGame)),
        );
    }
}
