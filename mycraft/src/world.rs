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
/// an axis-aligned random-walk lane — pick the base in a random corner
/// quadrant, the spawn point on the map edge farthest from it, then march
/// toward the base in 2–4 straight legs with randomized turn points. This is the "biased drunkard's walk"
/// family: it guarantees a connected path by construction, keeps the road
/// rasterizer (`road_tiles`, axis-aligned segments) happy, and produces
/// readable, buildable maps — unlike wave-function collapse, which is
/// overkill for a one-lane map and much harder to keep playable.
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
/// `along` pins WHERE on the edge the entrance sits (chosen by the caller so
/// spawns land in the corner farthest from the base).
fn gen_lane(rng: &mut StdRng, edge: u8, along: i32, base: (i32, i32)) -> Vec<(i32, i32)> {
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

        // ---- the entrance: ONE road (playtest), starting at the boundary
        // point farthest from the base, so it crosses the whole map ----
        let cand_bpt = |edge: u8, along: i32| -> (i32, i32) {
            match edge {
                0 => (along, -1),   // north
                1 => (along, GRID), // south
                2 => (-1, along),   // west
                _ => (GRID, along), // east
            }
        };
        let dist2 = |a: (i32, i32), b: (i32, i32)| -> f32 {
            let (dx, dy) = ((a.0 - b.0) as f32, (a.1 - b.1) as f32);
            dx * dx + dy * dy
        };
        let mut candidates: Vec<(u8, i32)> = Vec::new();
        let mut along = 2;
        while along < GRID - 2 {
            for e in 0..4u8 {
                candidates.push((e, along));
            }
            along += 2;
        }
        let (e1_edge, e1_along) = *candidates
            .iter()
            .max_by(|a, b| {
                dist2(cand_bpt(a.0, a.1), base)
                    .partial_cmp(&dist2(cand_bpt(b.0, b.1), base))
                    .unwrap()
            })
            .unwrap();
        let lanes: Vec<Vec<(i32, i32)>> = vec![gen_lane(&mut rng, e1_edge, e1_along, base)];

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

/// The tile whose square contains `p`. Tile centers sit at `tile_to_world`,
/// so a tile spans ±0.5 around its center — round, don't floor (flooring
/// picked the neighbor tile whenever the cursor was on a tile's left/top half).
pub fn world_to_tile(p: Vec2) -> (i32, i32) {
    let off = (GRID - 1) as f32 / 2.0;
    ((p.x + off).round() as i32, (p.y + off).round() as i32)
}

pub fn in_bounds(t: (i32, i32)) -> bool {
    t.0 >= 0 && t.0 < GRID && t.1 >= 0 && t.1 < GRID
}

// ---------- merged static meshes (the big FPS fix) ----------
//
// The map used to spawn one cube entity per ground tile (~1 700 entities for
// the ground alone, plus cliffs) — each entity is its own draw call, and draw
// submission dominated frame time, especially in the browser. Merging all
// static geometry per material into ONE mesh cuts that to a handful of draw
// calls while keeping per-tile texture variation (tiles are grouped by
// material before merging).

/// Unit-cube face templates: 4 corners per face, CCW from outside.
const CUBE_FACES: [[[f32; 3]; 4]; 6] = [
    [[0.5, -0.5, -0.5], [0.5, 0.5, -0.5], [0.5, 0.5, 0.5], [0.5, -0.5, 0.5]], // +X
    [[-0.5, -0.5, 0.5], [-0.5, 0.5, 0.5], [-0.5, 0.5, -0.5], [-0.5, -0.5, -0.5]], // -X
    [[-0.5, 0.5, -0.5], [-0.5, 0.5, 0.5], [0.5, 0.5, 0.5], [0.5, 0.5, -0.5]], // +Y
    [[-0.5, -0.5, 0.5], [-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, -0.5, 0.5]], // -Y
    [[-0.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.5, 0.5, 0.5], [-0.5, 0.5, 0.5]], // +Z
    [[0.5, -0.5, -0.5], [-0.5, -0.5, -0.5], [-0.5, 0.5, -0.5], [0.5, 0.5, -0.5]], // -Z
];
const CUBE_NORMALS: [[f32; 3]; 6] = [
    [1.0, 0.0, 0.0],
    [-1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, -1.0, 0.0],
    [0.0, 0.0, 1.0],
    [0.0, 0.0, -1.0],
];
const FACE_UVS: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

fn new_mesh() -> Mesh {
    Mesh::new(
        bevy::mesh::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::default(),
    )
}

/// One full cube per entry (absolute center + scale), all in a single mesh.
pub(crate) fn merged_cubes(entries: &[(Vec3, Vec3)]) -> Mesh {
    let boxes: Vec<Transform> = entries
        .iter()
        .map(|(c, s)| Transform::from_translation(*c).with_scale(*s))
        .collect();
    merged_boxes(&boxes)
}

/// One unit cube per transform (translation, rotation, scale), all in a
/// single mesh — for static scatter that used to be one entity per cube.
pub(crate) fn merged_boxes(boxes: &[Transform]) -> Mesh {
    let n = boxes.len();
    let mut pos: Vec<[f32; 3]> = Vec::with_capacity(n * 24);
    let mut nrm: Vec<[f32; 3]> = Vec::with_capacity(n * 24);
    let mut uv: Vec<[f32; 2]> = Vec::with_capacity(n * 24);
    let mut idx: Vec<u32> = Vec::with_capacity(n * 36);
    for tf in boxes {
        for f in 0..6 {
            let base = pos.len() as u32;
            let normal = (tf.rotation * Vec3::from(CUBE_NORMALS[f])).to_array();
            for k in 0..4 {
                pos.push(tf.transform_point(Vec3::from(CUBE_FACES[f][k])).to_array());
                nrm.push(normal);
                uv.push(FACE_UVS[k]);
            }
            idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    let mut m = new_mesh();
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    m.insert_indices(bevy::mesh::Indices::U32(idx));
    m
}

/// One flat top-facing quad per tile at local y = 0 — the pond water surface
/// and its sandy bed. No side or bottom faces: the coplanar side faces of the
/// old stacked water/bed cubes were the z-fighting "water flicker", and one
/// translucent mesh can't flip draw order against itself either.
fn merged_quads(tiles: &[(i32, i32)]) -> Mesh {
    let mut pos: Vec<[f32; 3]> = Vec::with_capacity(tiles.len() * 4);
    let mut nrm: Vec<[f32; 3]> = Vec::with_capacity(tiles.len() * 4);
    let mut uv: Vec<[f32; 2]> = Vec::with_capacity(tiles.len() * 4);
    let mut idx: Vec<u32> = Vec::with_capacity(tiles.len() * 6);
    for &(i, j) in tiles {
        let p = tile_to_world(i, j);
        let (x, z) = (p.x, p.y);
        let base = pos.len() as u32;
        pos.extend_from_slice(&[
            [x - 0.5, 0.0, z - 0.5],
            [x - 0.5, 0.0, z + 0.5],
            [x + 0.5, 0.0, z + 0.5],
            [x + 0.5, 0.0, z - 0.5],
        ]);
        nrm.extend_from_slice(&[[0.0, 1.0, 0.0]; 4]);
        uv.extend_from_slice(&FACE_UVS);
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let mut m = new_mesh();
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    m.insert_indices(bevy::mesh::Indices::U32(idx));
    m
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
    textures: Res<crate::textures::Textures>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    bp: Res<MapBlueprint>,
    old_pieces: Query<Entity, With<MapPiece>>,
) {
    // clear the previous map (no-op on the first build)
    for e in old_pieces.iter() {
        commands.entity(e).despawn();
    }

    // ---- Minecraft-style structure blocks ----
    // Structures (castle, houses, ruins, trees, rocks…) are collected as
    // (material, center, size) block entries and merged into ONE mesh per
    // material at the end of build_map — full creative detail with no
    // per-cube draw-call cost.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum SB {
        Cobble,
        StoneBricks,
        Planks,
        Log,
        Leaves,
        Door,
        Stone,
        Glass,
        Iron,
        Pumpkin,
        Stem,
        Cap,
    }
    let mut blocks: Vec<(SB, Vec3, Vec3)> = Vec::new();

    let roads = &bp.roads;
    let base_tile = bp.base;
    let mut blocked: HashSet<(i32, i32)> = roads.iter().flat_map(|r| r.iter().copied()).collect();
    blocked.insert(base_tile);

    let mut rng = rand::rng();

    // ---- horizon ground: a huge slab far below the island's cliff edge.
    // The island now has a proper dirt/stone cross-section at its border
    // (see the cliff pass below), so this lowland slab only fills the far
    // distance; fog washes it into the horizon color seamlessly.
    commands.spawn((
        Mesh3d(meshes.add(bevy::math::primitives::Cuboid::new(1600.0, 1.0, 1600.0))),
        MeshMaterial3d(mats.grass_b.clone()),
        Transform::from_xyz(0.0, -5.1, 0.0), // top at -4.6, clear under the cliffs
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

    // ---- organic dirt patches: 2–4 blobs of bare earth in the grass ----
    let mut dirt_patches: HashSet<(i32, i32)> = HashSet::new();
    for _ in 0..3 + rng.random_range(0..2) {
        let ci = rng.random_range(3..GRID - 3);
        let cj = rng.random_range(3..GRID - 3);
        let r = rng.random_range(1.5..2.6);
        for i in (ci - 3)..=(ci + 3) {
            for j in (cj - 3)..=(cj + 3) {
                let t = (i, j);
                if !in_bounds(t) || roads.iter().any(|rr| rr.contains(&t)) {
                    continue;
                }
                let d = (((i - ci) * (i - ci) + (j - cj) * (j - cj)) as f32).sqrt();
                let wob = rng.random_range(-0.5..0.5);
                if d + wob < r && !water.contains(&t) && !shore.contains(&t) {
                    dirt_patches.insert(t);
                }
            }
        }
    }

    // Ground: grass everywhere (three tone variants assigned per tile for
    // natural variation), gravel on roads, sand on shores, water on ponds.
    // None of the flat ground ever casts a meaningful shadow — pulling it out
    // of the shadow pass is the single biggest perf win in the game.
    // ---- ground tiles → merged per-material meshes ----
    // One flat mesh per material variant instead of ~1 600 cube entities.
    // Group index → material: 0 gravel, 1 dirt, 2 sand shore, 3 grass,
    // 4 grass_b, 5 grass_c.
    let mut water_tiles: Vec<(i32, i32)> = Vec::new();
    let mut ground: Vec<Vec<(Vec3, Vec3)>> = (0..6).map(|_| Vec::new()).collect();
    for i in 0..GRID {
        for j in 0..GRID {
            let t = (i, j);
            let p = tile_to_world(i, j);
            if water.contains(&t) {
                water_tiles.push(t);
                continue;
            }
            // per-tile material pick, stable per map position (no flicker)
            let group = if roads.iter().any(|r| r.contains(&t)) {
                0
            } else if dirt_patches.contains(&t) {
                1
            } else if shore.contains(&t) {
                2
            } else {
                match (i * 7 + j * 13 + (i * j).rem_euclid(5)) % 7 {
                    0..=1 => 4,
                    2..=3 => 5,
                    _ => 3,
                }
            };
            ground[group].push((Vec3::new(p.x, -0.5, p.y), Vec3::ONE));
        }
    }
    for (gi, entries) in ground.into_iter().enumerate() {
        if entries.is_empty() {
            continue;
        }
        let handle = match gi {
            0 => mats.gravel.clone(),
            1 => mats.dirt.clone(),
            2 => mats.sand.clone(),
            3 => mats.grass.clone(),
            4 => mats.grass_b.clone(),
            _ => mats.grass_c.clone(),
        };
        commands.spawn((
            Mesh3d(meshes.add(merged_cubes(&entries))),
            MeshMaterial3d(handle),
            NotShadowCaster,
            MapPiece,
        ));
    }

    // ---- pond water: ONE flat translucent surface + ONE sandy bed ----
    // (the old per-tile cubes z-fought at their coplanar side faces and
    // flickered with translucent sort order against the bed below)
    if !water_tiles.is_empty() {
        commands.spawn((
            Mesh3d(meshes.add(merged_quads(&water_tiles))),
            MeshMaterial3d(mats.water.clone()),
            Transform::from_xyz(0.0, -0.55, 0.0),
            NotShadowCaster,
            MapPiece,
            WaterTile,
        ));
        // sandy pond bed under the water — visible through the
        // translucent surface, and fills any seam the bobbing opens
        commands.spawn((
            Mesh3d(meshes.add(merged_quads(&water_tiles))),
            MeshMaterial3d(mats.sand.clone()),
            Transform::from_xyz(0.0, -0.75, 0.0),
            NotShadowCaster,
            MapPiece,
        ));
    }

    // ---- island edge: a dirt/stone cliff cross-section on every border tile
    // (the Minecraft floating-island look), merged into two meshes. The dirt
    // layer's TOP is flush with the ground tiles' bottom face (y = -1) — no
    // overlap with the ground, so no z-fighting; heights vary per tile so the
    // rim reads as rough rock.
    let mut rim_dirt: Vec<(Vec3, Vec3)> = Vec::new();
    let mut rim_stone: Vec<(Vec3, Vec3)> = Vec::new();
    for k in 0..GRID {
        let rim = |i: i32, j: i32, rim_dirt: &mut Vec<(Vec3, Vec3)>, rim_stone: &mut Vec<(Vec3, Vec3)>| {
            let p = tile_to_world(i, j);
            let h1 = 0.9 + ((i * 31 + j * 17).rem_euclid(100)) as f32 * 0.007; // 0.9..1.6
            let h2 = 0.7 + ((i * 13 + j * 7).rem_euclid(100)) as f32 * 0.006; // 0.7..1.3
            let taper = 0.72 + h1 * 0.15;
            // dirt layer: top pokes 2cm INTO the ground tile (top exactly at
            // y=-1 would be coplanar with the ground's bottom face
            // → z-fighting at the rim)
            rim_dirt.push((
                Vec3::new(p.x, -0.98 - h1 / 2.0, p.y),
                Vec3::new(1.0, h1, 1.0),
            ));
            // rough stone taper below
            rim_stone.push((
                Vec3::new(p.x, -0.98 - h1 - h2 / 2.0, p.y),
                Vec3::new(taper, h2, taper),
            ));
        };
        rim(0, k, &mut rim_dirt, &mut rim_stone);
        rim(GRID - 1, k, &mut rim_dirt, &mut rim_stone);
        rim(k, 0, &mut rim_dirt, &mut rim_stone);
        rim(k, GRID - 1, &mut rim_dirt, &mut rim_stone);
    }
    commands.spawn((
        Mesh3d(meshes.add(merged_cubes(&rim_dirt))),
        MeshMaterial3d(mats.dirt.clone()),
        NotShadowCaster,
        MapPiece,
    ));
    commands.spawn((
        Mesh3d(meshes.add(merged_cubes(&rim_stone))),
        MeshMaterial3d(mats.stone.clone()),
        NotShadowCaster,
        MapPiece,
    ));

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
        // blocky Minecraft boulder: 1-2 stacked stone cubes, half-buried
        let s1 = rng.random_range(0.7..1.2);
        blocks.push((SB::Stone, Vec3::new(p.x, s1 * 0.25, p.y), Vec3::new(s1, s1 * 0.6, s1)));
        if rng.random_bool(0.5) {
            let s2 = s1 * rng.random_range(0.5..0.7);
            blocks.push((
                SB::Stone,
                Vec3::new(p.x + rng.random_range(-0.2..0.2), s1 * 0.55 + s2 * 0.2, p.y + rng.random_range(-0.2..0.2)),
                Vec3::new(s2, s2 * 0.7, s2),
            ));
        }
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
    for (hi, hj) in hut_spots.clone() {
        let p = tile_to_world(hi, hj);
        // Minecraft cottage: plank walls with log corner posts, glass
        // windows, a door, a stepped plank roof and a cobble chimney
        let c = Vec3::new(p.x + 0.5, 0.0, p.y + 0.5); // house center (2x2 tiles)
        // log corner posts (2.2 high)
        for (sx, sz) in [(-0.9, -0.9), (0.9, -0.9), (-0.9, 0.9), (0.9, 0.9)] {
            blocks.push((SB::Log, Vec3::new(c.x + sx, 1.1, c.z + sz), Vec3::new(0.28, 2.2, 0.28)));
        }
        // plank walls: a 3×2 grid of plank blocks per side that fills the
        // whole span between the corner posts (the old bands left see-through
        // gaps between blocks and between the two rows)
        let seg = 1.52 / 3.0;
        for y in [0.55f32, 1.65] {
            for t in -1..=1 {
                let o = t as f32 * seg;
                blocks.push((SB::Planks, Vec3::new(c.x + o, y, c.z - 0.9), Vec3::new(seg, 1.1, 0.2)));
                blocks.push((SB::Planks, Vec3::new(c.x + o, y, c.z + 0.9), Vec3::new(seg, 1.1, 0.2)));
                blocks.push((SB::Planks, Vec3::new(c.x - 0.9, y, c.z + o), Vec3::new(0.2, 1.1, seg)));
                blocks.push((SB::Planks, Vec3::new(c.x + 0.9, y, c.z + o), Vec3::new(0.2, 1.1, seg)));
            }
        }
        // glass windows (glowing — cozy at night), set into the wall face
        blocks.push((SB::Glass, Vec3::new(c.x, 1.0, c.z - 0.99), Vec3::new(0.45, 0.6, 0.04)));
        blocks.push((SB::Glass, Vec3::new(c.x - 0.99, 1.0, c.z), Vec3::new(0.04, 0.6, 0.45)));
        // front door (taller than Steve, ~1.4)
        blocks.push((SB::Door, Vec3::new(c.x + 0.99, 0.85, c.z), Vec3::new(0.04, 1.7, 0.62)));
        // stepped plank roof (Minecraft stairs look)
        blocks.push((SB::Planks, Vec3::new(c.x, 2.35, c.z), Vec3::new(2.3, 0.24, 2.3)));
        blocks.push((SB::Planks, Vec3::new(c.x, 2.6, c.z), Vec3::new(1.8, 0.24, 1.8)));
        blocks.push((SB::Planks, Vec3::new(c.x, 2.85, c.z), Vec3::new(1.3, 0.24, 1.3)));
        blocks.push((SB::Planks, Vec3::new(c.x, 3.1, c.z), Vec3::new(0.8, 0.24, 0.8)));
        // cobble chimney + cap
        blocks.push((SB::Cobble, Vec3::new(c.x + 0.7, 2.9, c.z - 0.7), Vec3::new(0.35, 1.6, 0.35)));
        blocks.push((SB::Cobble, Vec3::new(c.x + 0.7, 3.75, c.z - 0.7), Vec3::new(0.5, 0.14, 0.5)));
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
        // Minecraft oak: 2-high log trunk + chunky stepped leaf canopy
        let tall = rng.random_bool(0.5);
        blocks.push((SB::Log, Vec3::new(p.x, 0.85, p.y), Vec3::new(0.35, 1.7, 0.35)));
        if tall {
            blocks.push((SB::Leaves, Vec3::new(p.x, 2.0, p.y), Vec3::new(1.9, 0.55, 1.9)));
            blocks.push((SB::Leaves, Vec3::new(p.x, 2.55, p.y), Vec3::new(1.45, 0.5, 1.45)));
            blocks.push((SB::Leaves, Vec3::new(p.x, 3.0, p.y), Vec3::new(0.8, 0.45, 0.8)));
        } else {
            blocks.push((SB::Leaves, Vec3::new(p.x, 1.9, p.y), Vec3::new(1.7, 0.6, 1.7)));
            blocks.push((SB::Leaves, Vec3::new(p.x, 2.4, p.y), Vec3::new(1.05, 0.55, 1.05)));
        }
        blocked.insert(t);
        placed += 1;
    }

    // The base: a proper Minecraft stone-brick castle — 5×5 walled
    // courtyard, four crenellated corner towers, a gatehouse with iron
    // portcullis, and a crenellated keep flying the red banner.
    let b = tile_to_world(base_tile.0, base_tile.1);
    // courtyard platform (keeps the `Base` marker: minimap + targeting)
    commands.spawn((
        Mesh3d(cube.0.clone()),
        MeshMaterial3d(mats.stone_bricks.clone()),
        Transform::from_xyz(b.x, 0.09, b.y).with_scale(Vec3::new(5.0, 0.2, 5.0)),
        Base,
        MapPiece,
    ));
    let top = 0.19;
    // corner towers (1x1 shaft, 4 high, crenellated top)
    for (dx, dz) in [(-2.0, -2.0), (2.0, -2.0), (-2.0, 2.0), (2.0, 2.0)] {
        let tx = b.x + dx;
        let tz = b.y + dz;
        blocks.push((SB::StoneBricks, Vec3::new(tx, top + 2.0, tz), Vec3::new(1.0, 4.0, 1.0)));
        // crenellations: four merlons on the rim
        for (mx, mz) in [(-0.32, -0.32), (0.32, -0.32), (-0.32, 0.32), (0.32, 0.32)] {
            blocks.push((
                SB::StoneBricks,
                Vec3::new(tx + mx, top + 4.3, tz + mz),
                Vec3::new(0.32, 0.6, 0.32),
            ));
        }
        // arrow slit on the outward face
        blocks.push((SB::Iron, Vec3::new(tx + dx * 0.51, top + 2.6, tz), Vec3::new(0.06, 0.7, 0.14)));
        blocks.push((SB::Iron, Vec3::new(tx, top + 2.6, tz + dz * 0.51), Vec3::new(0.14, 0.7, 0.06)));
    }
    // curtain walls between the towers (2 high + merlons); +x side = gatehouse
    let wall_ring: [(f32, f32); 8] = [
        (-1.0, -2.0),
        (0.0, -2.0),
        (1.0, -2.0),
        (-1.0, 2.0),
        (0.0, 2.0),
        (1.0, 2.0),
        (-2.0, -1.0),
        (-2.0, 1.0),
    ];
    for (dx, dz) in wall_ring {
        let at = Vec3::new(b.x + dx, 0.0, b.y + dz);
        blocks.push((SB::StoneBricks, at.with_y(top + 1.0), Vec3::new(1.0, 2.0, 1.0)));
        // alternating merlons along the top
        blocks.push((SB::StoneBricks, at.with_y(top + 2.25), Vec3::new(0.4, 0.5, 0.4)));
    }
    // gatehouse on the +x side: two thick pillars + lintel + portcullis
    for sz in [-1.0f32, 1.0] {
        blocks.push((
            SB::Cobble,
            Vec3::new(b.x + 2.0, top + 1.5, b.y + sz),
            Vec3::new(1.1, 3.0, 1.0),
        ));
    }
    blocks.push((SB::Cobble, Vec3::new(b.x + 2.0, top + 3.3, b.y), Vec3::new(1.1, 0.6, 1.2)));
    // iron portcullis bars closing the gate
    for k in -2..=2 {
        blocks.push((
            SB::Iron,
            Vec3::new(b.x + 2.0, top + 1.4, b.y + k as f32 * 0.22),
            Vec3::new(0.12, 2.6, 0.08),
        ));
    }
    blocks.push((SB::Iron, Vec3::new(b.x + 2.0, top + 2.6, b.y), Vec3::new(0.12, 0.12, 1.05)));
    // the keep: 1x1 stone-brick tower with crenellations + flag pole
    blocks.push((SB::StoneBricks, Vec3::new(b.x, top + 1.6, b.y), Vec3::new(1.2, 3.2, 1.2)));
    for (mx, mz) in [(-0.42, -0.42), (0.42, -0.42), (-0.42, 0.42), (0.42, 0.42)] {
        blocks.push((SB::StoneBricks, Vec3::new(b.x + mx, top + 3.4, b.y + mz), Vec3::new(0.34, 0.55, 0.34)));
    }
    // keep windows glow at night
    blocks.push((SB::Glass, Vec3::new(b.x, top + 1.4, b.y + 0.62), Vec3::new(0.5, 0.6, 0.06)));
    blocks.push((SB::Glass, Vec3::new(b.x, top + 2.2, b.y + 0.62), Vec3::new(0.5, 0.6, 0.06)));
    // banner pole + waving red banner (animated in animate_decor)
    commands.spawn((
        Mesh3d(cube.0.clone()),
        MeshMaterial3d(mats.log.clone()),
        Transform::from_xyz(b.x, top + 4.3, b.y).with_scale(Vec3::new(0.09, 1.8, 0.09)),
        MapPiece,
    ));
    commands.spawn((
        Mesh3d(cube.0.clone()),
        MeshMaterial3d(mats.tnt.clone()),
        Transform::from_xyz(b.x, top + 5.1, b.y - 0.32).with_scale(Vec3::new(0.05, 0.75, 0.55)),
        BannerWave {
            phase: rng.random_range(0.0..std::f32::consts::TAU),
        },
        MapPiece,
    ));

    // Static scatter (flower stems/heads, pebbles, lily pads, reeds) is
    // collected here and merged into one mesh per material at the end — it
    // used to be ~300 separate entities.
    let mut scatter: Vec<(Handle<StandardMaterial>, Transform)> = Vec::new();

    // ---- flowers & grass tufts: cheap, pretty world dressing ----
    let flower_mats = [
        tex_mat_local(&mut materials, &textures.flower_red),
        tex_mat_local(&mut materials, &textures.flower_yellow),
        tex_mat_local(&mut materials, &textures.flower_blue),
    ];
    let stem_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.5, 0.18),
        ..default()
    });
    let tuft_mat = materials.add(StandardMaterial {
        base_color_texture: Some(textures.grass_tuft.clone()),
        alpha_mode: AlphaMode::Mask(0.5),
        cull_mode: None,
        ..default()
    });
    let mut rng2 = rand::rng();
    let mut flowers = 0;
    let mut tufts = 0;
    for _ in 0..1400 {
        if flowers >= 90 && tufts >= 130 {
            break;
        }
        let i = rng2.random_range(1..GRID - 1);
        let j = rng2.random_range(1..GRID - 1);
        let t = (i, j);
        if blocked.contains(&t) || water.contains(&t) || shore.contains(&t) {
            continue;
        }
        let p = tile_to_world(i, j);
        let ox = rng2.random_range(-0.3..0.3);
        let oz = rng2.random_range(-0.3..0.3);
        if flowers < 70 && rng2.random_bool(0.35) {
            let fm = &flower_mats[rng2.random_range(0..3)];
            // stem + flowered head
            scatter.push((
                stem_mat.clone(),
                Transform::from_xyz(p.x + ox, 0.11, p.y + oz).with_scale(Vec3::new(0.05, 0.24, 0.05)),
            ));
            scatter.push((
                fm.clone(),
                Transform::from_xyz(p.x + ox, 0.3, p.y + oz).with_scale(Vec3::splat(0.17)),
            ));
            flowers += 1;
        } else if tufts < 90 {
            // two crossed tuft planes sway in the wind (animate_decor)
            for rot in [0.0, std::f32::consts::FRAC_PI_2] {
                commands.spawn((
                    Mesh3d(cube.0.clone()),
                    MeshMaterial3d(tuft_mat.clone()),
                    Transform::from_xyz(p.x + ox, 0.1, p.y + oz)
                        .with_rotation(Quat::from_rotation_y(rot))
                        .with_scale(Vec3::new(0.3, 0.22, 0.04)),
                    NotShadowCaster,
                    GrassTuft,
                    MapPiece,
                ));
            }
            tufts += 1;
        }
    }

    // ---- pebbles: tiny gray stones scattered over the grass ----
    let mut placed_stones = 0;
    for _ in 0..300 {
        if placed_stones >= 60 {
            break;
        }
        let i = rng.random_range(1..GRID - 1);
        let j = rng.random_range(1..GRID - 1);
        let t = (i, j);
        if blocked.contains(&t) || water.contains(&t) || shore.contains(&t) {
            continue;
        }
        let p = tile_to_world(i, j);
        let s = rng.random_range(0.07..0.16);
        scatter.push((
            mats.stone.clone(),
            Transform::from_xyz(
                p.x + rng.random_range(-0.35..0.35),
                s * 0.35 - 0.01,
                p.y + rng.random_range(-0.35..0.35),
            )
            .with_rotation(Quat::from_rotation_y(rng.random_range(0.0..std::f32::consts::TAU)))
            .with_scale(Vec3::new(s, s * 0.7, s)),
        ));
        placed_stones += 1;
    }

    // ---- richer world dressing: mushrooms, fallen logs, ruins, lily pads,
    // cattails (each map rolls its own scatter) ----
    let lily_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.22, 0.55, 0.25),
        ..default()
    });
    let reed_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.3, 0.55, 0.2),
        ..default()
    });
    let reed_tip = materials.add(StandardMaterial {
        base_color: Color::srgb(0.42, 0.28, 0.14),
        ..default()
    });

    // mushrooms: blocky red-cap Minecraft mushrooms with white dots
    let mut shrooms = 0;
    for _ in 0..400 {
        if shrooms >= 26 {
            break;
        }
        let i = rng.random_range(1..GRID - 1);
        let j = rng.random_range(1..GRID - 1);
        let t = (i, j);
        if blocked.contains(&t) || water.contains(&t) || shore.contains(&t) {
            continue;
        }
        let p = tile_to_world(i, j);
        for _ in 0..rng.random_range(1..4) {
            let ox = rng.random_range(-0.35..0.35);
            let oz = rng.random_range(-0.35..0.35);
            let m = rng.random_range(0.6..1.0);
            let (x, z) = (p.x + ox, p.y + oz);
            // stem (bottom 1cm off the ground: no z-fight with the tile top)
            blocks.push((SB::Stem, Vec3::new(x, 0.1 * m + 0.01, z), Vec3::new(0.08 * m, 0.2 * m, 0.08 * m)));
            // red cap
            blocks.push((SB::Cap, Vec3::new(x, 0.27 * m + 0.01, z), Vec3::new(0.24 * m, 0.12 * m, 0.24 * m)));
        }
        shrooms += 1;
    }

    // fallen logs: horizontal log cubes with a mossy leaf patch
    let mut logs = 0;
    for _ in 0..200 {
        if logs >= 3 {
            break;
        }
        let i = rng.random_range(2..GRID - 3);
        let j = rng.random_range(2..GRID - 3);
        let t = (i, j);
        let near_base = (i - base_tile.0).abs() + (j - base_tile.1).abs() < 5;
        if blocked.contains(&t) || water.contains(&t) || shore.contains(&t) || near_base {
            continue;
        }
        let p = tile_to_world(i, j);
        // 2cm above ground: a face exactly at y=0 z-fights the tile
        blocks.push((SB::Log, Vec3::new(p.x, 0.18, p.y), Vec3::new(0.5, 0.32, 1.7)));
        blocks.push((SB::Leaves, Vec3::new(p.x, 0.37, p.y + rng.random_range(-0.4..0.4)), Vec3::new(0.3, 0.06, 0.45)));
        blocked.insert(t);
        logs += 1;
    }

    // ruins: broken blocky watchtower stumps with jagged tops
    let mut ruins = 0;
    for _ in 0..150 {
        if ruins >= 2 {
            break;
        }
        let i = rng.random_range(3..GRID - 4);
        let j = rng.random_range(3..GRID - 4);
        let t = (i, j);
        let near_base = (i - base_tile.0).abs() + (j - base_tile.1).abs() < 7;
        if blocked.contains(&t) || water.contains(&t) || shore.contains(&t) || near_base {
            continue;
        }
        let p = tile_to_world(i, j);
        let h = rng.random_range(1.4..2.6);
        // stump with an uneven, jagged top edge
        blocks.push((SB::Cobble, Vec3::new(p.x, h / 2.0 + 0.02, p.y), Vec3::new(0.9, h, 0.9)));
        for (mx, mz, mh) in [(-0.25, -0.25, 0.45), (0.28, -0.2, 0.25), (-0.22, 0.3, 0.35), (0.3, 0.28, 0.5)] {
            blocks.push((SB::Cobble, Vec3::new(p.x + mx, h + mh / 2.0 + 0.02, p.y + mz), Vec3::new(0.35, mh, 0.35)));
        }
        // scattered fallen stones
        for k in 0..3 {
            let ang = k as f32 * 2.1;
            blocks.push((SB::Cobble, Vec3::new(p.x + ang.cos() * 0.9, 0.12, p.y + ang.sin() * 0.9), Vec3::splat(0.3)));
        }
        blocked.insert(t);
        ruins += 1;
    }

    // lily pads: flat green plates drifting on the ponds
    for (ci, cj) in bp.ponds.iter().copied() {
        for _ in 0..6 {
            let i = ci + rng.random_range(-2..3);
            let j = cj + rng.random_range(-2..3);
            let t = (i, j);
            if !water.contains(&t) {
                continue;
            }
            let p = tile_to_world(i, j);
            let s = rng.random_range(0.28..0.45);
            scatter.push((
                lily_mat.clone(),
                Transform::from_xyz(p.x + rng.random_range(-0.3..0.3), -0.5, p.y + rng.random_range(-0.3..0.3))
                    .with_rotation(Quat::from_rotation_y(rng.random_range(0.0..std::f32::consts::TAU)))
                    .with_scale(Vec3::new(s, 0.04, s * 0.8)),
            ));
        }
    }

    // cattails: reeds standing in the sandy shore ring
    for (ci, cj) in bp.ponds.iter().copied() {
        for _ in 0..10 {
            let i = ci + rng.random_range(-3..4);
            let j = cj + rng.random_range(-3..4);
            let t = (i, j);
            if !shore.contains(&t) {
                continue;
            }
            let p = tile_to_world(i, j);
            let h = rng.random_range(0.5..0.8);
            // stalk + brown cattail head on top of it (the head used to sit
            // at the tile center while the stalk was offset — floating apart)
            let (x, z) = (p.x + rng.random_range(-0.35..0.35), p.y + rng.random_range(-0.35..0.35));
            scatter.push((
                reed_mat.clone(),
                Transform::from_xyz(x, h / 2.0 + 0.02, z).with_scale(Vec3::new(0.05, h, 0.05)),
            ));
            scatter.push((
                reed_tip.clone(),
                Transform::from_xyz(x, h + 0.1, z).with_scale(Vec3::new(0.07, 0.16, 0.07)),
            ));
        }
    }

    // ---- merge the static scatter: one mesh per material ----
    let mut groups: Vec<(Handle<StandardMaterial>, Vec<Transform>)> = Vec::new();
    for (mat, tf) in scatter {
        match groups.iter_mut().find(|(m, _)| *m == mat) {
            Some((_, boxes)) => boxes.push(tf),
            None => groups.push((mat, vec![tf])),
        }
    }
    for (mat, boxes) in groups {
        commands.spawn((
            Mesh3d(meshes.add(merged_boxes(&boxes))),
            MeshMaterial3d(mat),
            NotShadowCaster,
            MapPiece,
        ));
    }

    // pumpkin patch by the village: blocky Minecraft pumpkins (sized to
    // knee height next to Steve, not pebble-sized)
    if let Some(&(hi, hj)) = hut_spots.first() {
        let p = tile_to_world(hi + 2, hj + 2);
        for k in 0..4 {
            let m = rng.random_range(0.75..1.0);
            let x = p.x + (k % 2) as f32 * 0.9 + rng.random_range(-0.1..0.1);
            let z = p.y + (k / 2) as f32 * 0.9 + rng.random_range(-0.1..0.1);
            blocks.push((SB::Pumpkin, Vec3::new(x, 0.25 * m + 0.01, z), Vec3::new(0.55 * m, 0.5 * m, 0.55 * m)));
            blocks.push((SB::Stem, Vec3::new(x, 0.5 * m + 0.05, z), Vec3::new(0.07, 0.12, 0.07)));
        }
    }

    // ---- merge all structure blocks into one mesh per material ----
    let glass_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.65, 0.85, 0.95),
        emissive: LinearRgba::rgb(0.4, 0.55, 0.65) * 0.9,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let iron_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.28, 0.28, 0.3),
        ..default()
    });
    let pumpkin_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.85, 0.45, 0.1),
        ..default()
    });
    let stem_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.85, 0.82, 0.72),
        ..default()
    });
    let cap_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.78, 0.16, 0.14),
        ..default()
    });
    for m in [
        SB::Cobble,
        SB::StoneBricks,
        SB::Planks,
        SB::Log,
        SB::Leaves,
        SB::Door,
        SB::Stone,
        SB::Glass,
        SB::Iron,
        SB::Pumpkin,
        SB::Stem,
        SB::Cap,
    ] {
        let entries: Vec<(Vec3, Vec3)> = blocks
            .iter()
            .filter(|(b, _, _)| *b == m)
            .map(|(_, c, s)| (*c, *s))
            .collect();
        if entries.is_empty() {
            continue;
        }
        let handle = match m {
            SB::Cobble => mats.cobble.clone(),
            SB::StoneBricks => mats.stone_bricks.clone(),
            SB::Planks => mats.planks.clone(),
            SB::Log => mats.log.clone(),
            SB::Leaves => mats.leaves.clone(),
            SB::Door => mats.door.clone(),
            SB::Stone => mats.stone.clone(),
            SB::Glass => glass_mat.clone(),
            SB::Iron => iron_mat.clone(),
            SB::Pumpkin => pumpkin_mat.clone(),
            SB::Stem => stem_mat.clone(),
            SB::Cap => cap_mat.clone(),
        };
        commands.spawn((
            Mesh3d(meshes.add(merged_cubes(&entries))),
            MeshMaterial3d(handle),
            MapPiece,
        ));
    }

    commands.insert_resource(Blocked(blocked));
    commands.insert_resource(crate::resources::Waypoints(lanes(&bp)));
}

fn tex_mat_local(
    materials: &mut Assets<StandardMaterial>,
    tex: &Handle<Image>,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color_texture: Some(tex.clone()),
        ..default()
    })
}

/// A water surface tile (all tiles bob in UNISON — per-tile phases made the
/// seams shimmer; the shader handles the visible motion).
#[derive(Component)]
pub struct WaterTile;

/// Bob the whole pond as one body + drive the shared water shader.
pub fn animate_water(
    time: Res<Time>,
    tod: Res<crate::sky::TimeOfDay>,
    mut tiles: Query<(&WaterTile, &mut Transform)>,
    mut water_mats: ResMut<Assets<crate::textures::WaterMaterial>>,
    water: Query<&MeshMaterial3d<crate::textures::WaterMaterial>, With<WaterTile>>,
) {
    let t = time.elapsed_secs();
    for (_tile, mut tf) in tiles.iter_mut() {
        // one shared swell: no per-tile phase → seams never move against
        // each other → no flicker
        tf.translation.y = -0.55 + (t * 1.2).sin() * 0.014;
    }
    if let Ok(first) = water.single() {
        if let Some(mat) = water_mats.get_mut(&first.0) {
            let sun_dir = tod.sun_dir();
            mat.params = Vec4::new(t, tod.day_factor(), 0.0, 0.0);
            mat.sun = Vec4::new(sun_dir.x, sun_dir.y, sun_dir.z, 0.0);
        }
    }
}

/// The base banner waves in the wind.
#[derive(Component)]
pub struct BannerWave {
    pub phase: f32,
}

/// Wave the banner(s) and sway the grass tufts.
pub fn animate_decor(
    time: Res<Time>,
    mut banners: Query<(&BannerWave, &mut Transform)>,
    mut tufts: Query<&mut Transform, (With<GrassTuft>, Without<BannerWave>)>,
) {
    let t = time.elapsed_secs();
    for (banner, mut tf) in banners.iter_mut() {
        // flutter: skew the banner with a traveling sine wave
        tf.rotation = Quat::from_rotation_z((t * 3.2 + banner.phase).sin() * 0.16)
            * Quat::from_rotation_y((t * 1.3 + banner.phase).sin() * 0.1);
        // ripple the cloth's WIDTH (z); x is its thickness and must stay thin
        // (animating x used to puff the banner up into a 0.6-thick block)
        tf.scale.z = 0.55 + 0.04 * (t * 5.0 + banner.phase).sin();
    }
    for mut tf in tufts.iter_mut() {
        tf.rotation = Quat::from_rotation_z((t * 2.2 + tf.translation.x * 3.1).sin() * 0.08);
    }
}

/// Marker for grass tufts (they sway in animate_decor).
#[derive(Component)]
pub struct GrassTuft;
