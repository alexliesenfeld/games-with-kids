use bevy::math::Affine2;
use crate::resources::*;
use crate::textures::BlockMats;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use std::collections::HashSet;

pub const GRID: i32 = 40;

/// Procedurally generated map layout: lane waypoints (tile coords), the base
/// tile, road tile sets and pond centers. Regenerated with a fresh seed every
/// time a new game starts (Menu → PLAY), so each level is a different map.
///
/// Generation approach (chosen after surveying common tower-defense mapgen):
/// axis-aligned random-walk lanes — pick the base in a random corner quadrant,
/// pick two distinct spawn edges, then march toward the base in 2–4 straight
/// legs with randomized turn points. This is the "biased drunkard's walk"
/// family: it guarantees a connected path by construction, keeps the road
/// rasterizer (`road_tiles`, axis-aligned segments) happy, and produces
/// readable, buildable maps — unlike wave-function collapse, which is
/// overkill for a two-lane map and much harder to keep playable.
#[derive(Resource, Clone)]
pub struct MapBlueprint {
    pub seed: u64,
    /// waypoint tiles per lane; `[0]` is the off-map spawn edge
    pub lanes: Vec<Vec<(i32, i32)>>,
    pub base: (i32, i32),
    /// pre-rasterized 2-wide road tiles per lane
    pub roads: Vec<HashSet<(i32, i32)>>,
    /// pond centers (water/shore wobble is applied at build time)
    pub ponds: Vec<(i32, i32)>,
}

/// One lane: walk in from the spawn edge, then 1–2 randomized L-turns toward
/// the base, finishing with an axis-aligned final approach.
fn gen_lane(rng: &mut StdRng, edge: u8, base: (i32, i32)) -> Vec<(i32, i32)> {
    let m = 5; // keep spawns away from map corners
    let along = rng.random_range(m..GRID - m);
    let start = match edge {
        0 => (along, -1),   // north edge
        1 => (along, GRID), // south edge
        2 => (-1, along),   // west edge
        _ => (GRID, along), // east edge
    };
    let mut wps = vec![start];

    // first leg: straight into the map, perpendicular to the spawn edge
    let inward = match edge {
        0 => (0, 1),
        1 => (0, -1),
        2 => (1, 0),
        _ => (-1, 0),
    };
    let enter = rng.random_range(6..13);
    let mut cur = (start.0 + inward.0 * enter, start.1 + inward.1 * enter);
    wps.push(cur);

    // 1–2 intermediate turns, each moving along one axis toward the base
    for _ in 0..rng.random_range(1..=2) {
        let (di, dj) = (base.0 - cur.0, base.1 - cur.1);
        if di.abs() <= 3 && dj.abs() <= 3 {
            break;
        }
        let along_i = if di.abs() == dj.abs() {
            rng.random_bool(0.5)
        } else {
            di.abs() > dj.abs()
        };
        let frac = rng.random_range(0.35..0.8);
        if along_i && di.abs() > 3 {
            cur.0 += (di as f32 * frac).round() as i32;
        } else if dj.abs() > 3 {
            cur.1 += (dj as f32 * frac).round() as i32;
        } else if di.abs() > 3 {
            cur.0 += (di as f32 * frac).round() as i32;
        }
        wps.push(cur);
    }

    // final approach stays axis-aligned so the road rasterizer stays clean
    let (di, dj) = (base.0 - cur.0, base.1 - cur.1);
    if di != 0 && dj != 0 {
        wps.push(if rng.random_bool(0.5) {
            (base.0, cur.1)
        } else {
            (cur.0, base.1)
        });
    }
    wps.push(base);
    wps.dedup();
    wps
}

impl MapBlueprint {
    pub fn generate(seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);

        // base in a random corner quadrant, a few tiles off the edges
        let base = match rng.random_range(0..4) {
            0 => (rng.random_range(GRID - 10..GRID - 3), rng.random_range(GRID - 10..GRID - 3)),
            1 => (rng.random_range(3..10), rng.random_range(GRID - 10..GRID - 3)),
            2 => (rng.random_range(GRID - 10..GRID - 3), rng.random_range(3..10)),
            _ => (rng.random_range(3..10), rng.random_range(3..10)),
        };

        // two spawn edges on OPPOSITE sides of the map (owner request): pick a
        // random edge, the second lane always spawns directly across from it —
        // mobs converge on the base from both ends, never from adjacent edges.
        // Edge numbering pairs opposites as (0,1)=north/south, (2,3)=west/east,
        // so XOR 1 flips to the opposite edge.
        let edge0 = rng.random_range(0..4);
        let edges = [edge0, edge0 ^ 1];
        let lanes: Vec<Vec<(i32, i32)>> = edges.iter().map(|&e| gen_lane(&mut rng, e, base)).collect();
        let roads: Vec<HashSet<(i32, i32)>> = lanes.iter().map(|l| road_tiles(l)).collect();

        // ponds: two holes, far from the base and clear of all roads
        let mut ponds = Vec::new();
        for _ in 0..60 {
            if ponds.len() >= 2 {
                break;
            }
            let c = (rng.random_range(5..GRID - 5), rng.random_range(5..GRID - 5));
            if (c.0 - base.0).abs() + (c.1 - base.1).abs() < 10 {
                continue;
            }
            let clear = roads.iter().all(|r| {
                !r.iter().any(|(i, j)| (i - c.0).abs() <= 3 && (j - c.1).abs() <= 3)
            });
            if clear {
                ponds.push(c);
            }
        }

        MapBlueprint { seed, lanes, base, roads, ponds }
    }
}

/// Draw the 2-tile-wide gravel road for one lane.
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

/// Marker for everything `build_map` spawns — despawned before regenerating
/// the map for a new game.
#[derive(Component)]
pub struct MapPiece;

/// Fresh random seed + blueprint at startup.
pub fn init_blueprint(mut commands: Commands) {
    let seed = rand::rng().random();
    commands.insert_resource(MapBlueprint::generate(seed));
}

/// Regenerate the blueprint with a new seed (called on entering a new game).
pub fn regen_blueprint(mut bp: ResMut<MapBlueprint>) {
    let seed = rand::rng().random();
    *bp = MapBlueprint::generate(seed);
    let starts: Vec<String> = bp
        .lanes
        .iter()
        .map(|l| {
            l.first()
                .map(|t| format!("({},{})", t.0, t.1))
                .unwrap_or_default()
        })
        .collect();
    bevy::log::info!(
        "new map: seed={} base=({},{}) spawns={}",
        bp.seed,
        bp.base.0,
        bp.base.1,
        starts.join(" ")
    );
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

/// Waypoint world positions per lane, from the blueprint.
pub fn lanes(bp: &MapBlueprint) -> Vec<Vec<Vec3>> {
    bp.lanes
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

/// Build (or rebuild) the whole terrain from the current [`MapBlueprint`].
/// Runs at Startup and again on every new game (Menu → PLAY) after despawning
/// the previous map's pieces — a fresh map per level.
pub fn build_map(
    mut commands: Commands,
    cube: Res<CubeMesh>,
    mats: Res<BlockMats>,
    mut meshes: ResMut<Assets<Mesh>>,
    bp: Res<MapBlueprint>,
    old_pieces: Query<Entity, With<MapPiece>>,
) {
    // clear the previous map (no-op on the first build)
    for e in old_pieces.iter() {
        commands.entity(e).despawn();
    }

    let roads = &bp.roads;
    let base_tile = bp.base;
    let mut blocked: HashSet<(i32, i32)> = roads.iter().flat_map(|r| r.iter().copied()).collect();
    blocked.insert(base_tile);

    let mut rng = rand::rng();

    // ---- horizon ground: a huge slab under and far beyond the playable grid.
    // Without it, the world "ends" at tile 40 and the sky dome's darkened
    // below-horizon gradient shows as a grey band between the island edge and
    // the sky. Fog washes this slab into the horizon color seamlessly.
    commands.spawn((
        Mesh3d(meshes.add(bevy::math::primitives::Cuboid::new(1600.0, 1.0, 1600.0))),
        MeshMaterial3d(mats.grass.clone()),
        Transform::from_xyz(0.0, -0.55, 0.0), // top face at y=-0.05, just under the tiles
        NotShadowCaster,
        MapPiece,
    ));

    // ---- ponds from the blueprint, with sandy shores ----
    let mut water: HashSet<(i32, i32)> = HashSet::new();
    let mut shore: HashSet<(i32, i32)> = HashSet::new();
    for (ci, cj) in bp.ponds.iter().copied() {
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
                MapPiece,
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
            MapPiece,
        ));
        blocked.insert(t);
    }

    // ---- huts: little plank cabins with cobble roofs, scattered around the
    // base on free 2x2 ground (a small village each map) ----
    let mut hut_spots: Vec<(i32, i32)> = Vec::new();
    for _ in 0..80 {
        if hut_spots.len() >= 3 {
            break;
        }
        let hi = rng.random_range(2..GRID - 3);
        let hj = rng.random_range(2..GRID - 3);
        // near-ish the base but not on top of it, not on a road/water
        let near_base = (hi - base_tile.0).abs() + (hj - base_tile.1).abs() < 16;
        if !near_base || (hi - base_tile.0).abs() + (hj - base_tile.1).abs() < 5 {
            continue;
        }
        let mut free = true;
        for di in 0..=1 {
            for dj in 0..=1 {
                let t = (hi + di, hj + dj);
                if !in_bounds(t)
                    || blocked.contains(&t)
                    || water.contains(&t)
                    || shore.contains(&t)
                {
                    free = false;
                }
            }
        }
        // keep some spacing between huts
        if hut_spots.iter().any(|(a, b)| (a - hi).abs() + (b - hj).abs() < 6) {
            free = false;
        }
        if free {
            hut_spots.push((hi, hj));
        }
    }
    for (hi, hj) in hut_spots {
        let p = tile_to_world(hi, hj);
        // walls
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mats.planks.clone()),
            Transform::from_xyz(p.x, 0.55, p.y).with_scale(Vec3::new(1.5, 1.1, 1.5)),
            Decoration,
            MapPiece,
        ));
        // roof
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mats.cobble.clone()),
            Transform::from_xyz(p.x, 1.25, p.y).with_scale(Vec3::new(1.7, 0.35, 1.7)),
            Decoration,
            MapPiece,
        ));
        // door
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mats.door.clone()),
            Transform::from_xyz(p.x, 0.4, p.y + 0.76).with_scale(Vec3::new(0.45, 0.8, 0.08)),
            Decoration,
            MapPiece,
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
            MapPiece,
        ));
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mats.log.clone()),
            Transform::from_xyz(p.x, 1.5, p.y).with_scale(Vec3::new(0.35, 0.6, 0.35)),
            Decoration,
            MapPiece,
        ));
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mats.leaves.clone()),
            Transform::from_xyz(p.x, 2.2, p.y).with_scale(Vec3::splat(1.6)),
            Decoration,
            MapPiece,
        ));
        commands.spawn((
            Mesh3d(cube.0.clone()),
            MeshMaterial3d(mats.leaves.clone()),
            Transform::from_xyz(p.x, 3.0, p.y).with_scale(Vec3::splat(0.9)),
            Decoration,
            MapPiece,
        ));
        blocked.insert(t);
        placed += 1;
    }

    // The base: a cobblestone fortress at the lane exit.
    let b = tile_to_world(base_tile.0, base_tile.1);
    commands.spawn((
        Mesh3d(cube.0.clone()),
        MeshMaterial3d(mats.cobble.clone()),
        Transform::from_xyz(b.x, 0.5, b.y),
        Base,
        MapPiece,
    ));
    commands.spawn((
        Mesh3d(cube.0.clone()),
        MeshMaterial3d(mats.planks.clone()),
        Transform::from_xyz(b.x, 1.15, b.y).with_scale(Vec3::new(1.1, 0.3, 1.1)),
        Base,
        MapPiece,
    ));
    // red banner flag on a pole
    commands.spawn((
        Mesh3d(cube.0.clone()),
        MeshMaterial3d(mats.tnt.clone()),
        Transform::from_xyz(b.x + 0.35, 2.45, b.y).with_scale(Vec3::new(0.6, 0.45, 0.06)),
        MapPiece,
    ));

    commands.insert_resource(Blocked(blocked));
    commands.insert_resource(crate::resources::Waypoints(lanes(&bp)));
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
