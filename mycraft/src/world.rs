use bevy::math::Affine2;
use crate::resources::*;
use crate::textures::BlockMats;
use bevy::prelude::*;
use rand::RngExt;
use std::collections::HashSet;

pub const GRID: i32 = 40;

/// Two attack lanes converging on the base. Off-map start points let mobs walk in.
pub const LANES: [&[(i32, i32)]; 2] = [
    // north lane: west edge → across → down → east to the base
    &[(-1, 6), (12, 6), (12, 30), (38, 30)],
    // south lane: south edge → up → across → joins the final stretch
    &[(6, 40), (6, 22), (26, 22), (26, 30), (38, 30)],
];

pub const BASE_TILE: (i32, i32) = (38, 30);

pub fn tile_to_world(i: i32, j: i32) -> Vec2 {
    let off = (GRID - 1) as f32 / 2.0;
    Vec2::new(i as f32 - off, j as f32 - off)
}

pub fn world_to_tile(p: Vec2) -> (i32, i32) {
    let off = (GRID - 1) as f32 / 2.0;
    ((p.x + off).floor() as i32, (p.y + off).floor() as i32)
}

pub fn in_bounds(t: (i32, i32)) -> bool {
    t.0 >= 0 && t.0 < GRID && t.1 >= 0 && t.1 < GRID
}

/// Draw the 2-tile-wide gravel road for one lane.
fn road_tiles(lane: &[(i32, i32)]) -> HashSet<(i32, i32)> {
    let mut tiles = HashSet::new();
    for w in lane.windows(2) {
        let (a, b) = (w[0], w[1]);
        let di = (b.0 - a.0).signum();
        let dj = (b.1 - a.1).signum();
        let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs());
        for s in 0..=steps {
            let t = (a.0 + di * s, a.1 + dj * s);
            let perp = if di != 0 { (0, 1) } else { (1, 0) };
            for off in [0, 1] {
                let t2 = (t.0 + perp.0 * off, t.1 + perp.1 * off);
                if in_bounds(t2) {
                    tiles.insert(t2);
                }
            }
        }
    }
    tiles
}

/// Waypoint world positions per lane.
pub fn lanes() -> Vec<Vec<Vec3>> {
    LANES
        .iter()
        .map(|lane| {
            lane.iter()
                .map(|(i, j)| {
                    let p = tile_to_world(*i, *j);
                    Vec3::new(p.x, 0.0, p.y) // BUGFIX: extend() put z into the y slot!
                })
                .collect()
        })
        .collect()
}

/// The road tile sets (for torch placement etc).
pub fn road_tile_sets() -> Vec<HashSet<(i32, i32)>> {
    LANES.iter().map(|l| road_tiles(l)).collect()
}

pub fn setup_terrain(
    mut commands: Commands,
    cube: Res<CubeMesh>,
    mats: Res<BlockMats>,
) {
    let roads: Vec<HashSet<(i32, i32)>> = LANES.iter().map(|l| road_tiles(l)).collect();
    let mut blocked: HashSet<(i32, i32)> = roads.iter().flat_map(|r| r.iter().copied()).collect();
    blocked.insert(BASE_TILE);

    let mut rng = rand::rng();

    // ---- ponds: two water holes with sandy shores ----
    let pond_centers = [(33i32, 8i32), (16, 36)];
    let mut water: HashSet<(i32, i32)> = HashSet::new();
    let mut shore: HashSet<(i32, i32)> = HashSet::new();
    for (ci, cj) in pond_centers {
        for i in (ci - 4)..=(ci + 4) {
            for j in (cj - 4)..=(cj + 4) {
                let t = (i, j);
                if !in_bounds(t) || roads.iter().any(|r| r.contains(&t)) {
                    continue;
                }
                let d = (((i - ci) * (i - ci) + (j - cj) * (j - cj)) as f32).sqrt();
                let wob = rng.random_range(-0.7..0.7);
                if d < 2.2 + wob {
                    water.insert(t);
                    blocked.insert(t);
                } else if d < 3.4 + wob {
                    shore.insert(t);
                }
            }
        }
    }

    // Ground: grass everywhere, gravel on roads, sand on shores, water on ponds.
    for i in 0..GRID {
        for j in 0..GRID {
            let t = (i, j);
            let (m, y) = if roads.iter().any(|r| r.contains(&t)) {
                (&mats.gravel, -0.5)
            } else if water.contains(&t) {
                (&mats.water, -0.35) // water sits slightly high, translucent
            } else if shore.contains(&t) {
                (&mats.sand, -0.5)
            } else {
                (&mats.grass, -0.5)
            };
            let p = tile_to_world(i, j);
            let mut e = commands.spawn((
                Mesh3d(cube.0.clone()),
                MeshMaterial3d(m.clone()),
                Transform::from_xyz(p.x, y, p.y),
            ));
            // water tiles bob gently on their own phase (sea swell)
            if water.contains(&t) {
                e.insert(WaterTile {
                    phase: (i as f32 * 0.9 + j as f32 * 1.3) % std::f32::consts::TAU,
                });
            }
        }
    }

    // ---- boulders: big stone cubes half-buried ----
    for _ in 0..60 {
        let i = rng.random_range(2..GRID - 2);
        let j = rng.random_range(2..GRID - 2);
        let t = (i, j);
        if blocked.contains(&t) || shore.contains(&t) {
            continue;
        }
        // keep some distance from roads so towers still fit nearby
        let mut near_road = false;
        for di in -1..=1 {
            for dj in -1..=1 {
                if roads.iter().any(|r| r.contains(&(i + di, j + dj))) {
                    near_road = true;
                }
            }
        }
        if near_road {
            continue;
        }
        let p = tile_to_world(i, j);
        let s = rng.random_range(0.5..0.9);
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mats.stone.clone()),
            Transform::from_xyz(p.x + rng.random_range(-0.2..0.2), s * 0.3, p.y + rng.random_range(-0.2..0.2))
                .with_scale(Vec3::new(s, s * 0.8, s)),
            Decoration,
        ));
        blocked.insert(t);
    }

    // ---- huts: little plank cabins with cobble roofs (2-3 near the base) ----
    let hut_spots = [(31, 36), (2, 24), (34, 2)];
    for (hi, hj) in hut_spots {
        if !in_bounds((hi, hj)) {
            continue;
        }
        let p = tile_to_world(hi, hj);
        // walls
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mats.planks.clone()),
            Transform::from_xyz(p.x, 0.55, p.y).with_scale(Vec3::new(1.5, 1.1, 1.5)),
            Decoration,
        ));
        // roof
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mats.cobble.clone()),
            Transform::from_xyz(p.x, 1.25, p.y).with_scale(Vec3::new(1.7, 0.35, 1.7)),
            Decoration,
        ));
        // door
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mats.door.clone()),
            Transform::from_xyz(p.x, 0.4, p.y + 0.76).with_scale(Vec3::new(0.45, 0.8, 0.08)),
            Decoration,
        ));
        blocked.insert((hi, hj));
        blocked.insert((hi + 1, hj));
        blocked.insert((hi, hj + 1));
        blocked.insert((hi + 1, hj + 1));
    }

    // Trees: trunk (log) + canopy (leaves), kept to the map edges so the
    // middle stays open for building.
    let mut placed = 0;
    for _ in 0..600 {
        if placed >= 45 {
            break;
        }
        let i = rng.random_range(0..GRID);
        let j = rng.random_range(0..GRID);
        let t = (i, j);
        let near_edge = i < 5 || j < 5 || i >= GRID - 5 || j >= GRID - 5;
        let interior_ok = rng.random_bool(0.12);
        if (!near_edge && !interior_ok) || blocked.contains(&t) {
            continue;
        }
        // no trees hugging the road
        let mut near_road = false;
        for di in -1..=1 {
            for dj in -1..=1 {
                if roads.iter().any(|r| r.contains(&(i + di, j + dj))) {
                    near_road = true;
                }
            }
        }
        if near_road {
            continue;
        }
        let p = tile_to_world(i, j);
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mats.log.clone()),
            Transform::from_xyz(p.x, 0.6, p.y).with_scale(Vec3::new(0.4, 1.2, 0.4)),
            Decoration,
        ));
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mats.log.clone()),
            Transform::from_xyz(p.x, 1.5, p.y).with_scale(Vec3::new(0.35, 0.6, 0.35)),
            Decoration,
        ));
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mats.leaves.clone()),
            Transform::from_xyz(p.x, 2.2, p.y).with_scale(Vec3::splat(1.6)),
            Decoration,
        ));
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mats.leaves.clone()),
            Transform::from_xyz(p.x, 3.0, p.y).with_scale(Vec3::splat(0.9)),
            Decoration,
        ));
        blocked.insert(t);
        placed += 1;
    }

    // The base: a cobblestone fortress at the lane exit.
    let b = tile_to_world(BASE_TILE.0, BASE_TILE.1);
    commands.spawn((
        Mesh3d(cube.0.clone()),
        MeshMaterial3d(mats.cobble.clone()),
        Transform::from_xyz(b.x, 0.5, b.y),
        Base,
    ));
    commands.spawn((
        Mesh3d(cube.0.clone()),
        MeshMaterial3d(mats.planks.clone()),
        Transform::from_xyz(b.x, 1.15, b.y).with_scale(Vec3::new(1.1, 0.3, 1.1)),
        Base,
    ));
    // red banner flag on a pole
    commands.spawn((
        Mesh3d(cube.0.clone()),
        MeshMaterial3d(mats.tnt.clone()),
        Transform::from_xyz(b.x + 0.35, 2.45, b.y).with_scale(Vec3::new(0.6, 0.45, 0.06)),
    ));

    commands.insert_resource(Blocked(blocked));
}

/// A water surface tile that bobs on the pond swell (`animate_water`).
#[derive(Component)]
pub struct WaterTile {
    /// per-tile phase so the swell travels across the pond
    pub phase: f32,
}

/// Bob water tiles + scroll the shared water texture for a flowing look.
pub fn animate_water(
    time: Res<Time>,
    mut tiles: Query<(&WaterTile, &mut Transform)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    water: Query<&MeshMaterial3d<StandardMaterial>, With<WaterTile>>,
) {
    let t = time.elapsed_secs();
    for (tile, mut tf) in tiles.iter_mut() {
        tf.translation.y = -0.35 + (t * 1.4 + tile.phase).sin() * 0.045;
    }
    // scroll UVs on the shared water material (diagonal drift, wraps at 1.0)
    if let Ok(first) = water.single() {
        if let Some(mat) = materials.get_mut(&first.0) {
            mat.uv_transform = Affine2::from_translation(Vec2::new(
                (t * 0.03) % 1.0,
                (t * 0.018) % 1.0,
            ));
        }
    }
}
