# Mycraft Defense — Handoff Document

**Date:** 2026-11-28
**Project:** `~/Code/games-with-kids/mycraft` — a Minecraft-style tower defense in Rust + Bevy
**Goal stated by owner:** A *near-AAA-quality, sellable* game. Explicitly NOT simple solutions:
real audio libraries, real graphics, real shader work.

---

## 1. What the game is today (fully working, runs clean)

A 3D voxel tower defense on a 40×40 map with **two gravel lanes** converging on a base.
You play **Steve** (third-person, WASD + jump), run around, and build/upgrade towers.
6 monster types march the lanes in waves. Full day/night cycle with torch lighting.

**Stack:** Rust 1.90, Bevy 0.18.1 (important — 0.18 API differs a lot from tutorials),
rand 0.10 (uses `RngExt` trait, not `Rng`). Compiles with **zero warnings**.

```sh
cd ~/Code/games-with-kids/mycraft && cargo run --release
```

### Module map (4,306 lines total)

| File | Purpose |
|---|---|
| `main.rs` | Plugins, camera, bloom, Xbox controller SDL mapping injection, asset path fix |
| `resources.rs` | Game state, MobKind stats, all component markers (Limb, Frozen, Burning, LaneId…) |
| `world.rs` | 40×40 terrain, 2 lanes (`LANES` const), ponds, huts, boulders, trees, base fortress |
| `textures.rs` | Procedural 16×16 pixel-art textures + UI icons (gravel, cobble, TNT, faces, emerald…) |
| `mobs.rs` | Articulated mob models, limb animation, lane-following, burning, enderman teleport |
| `towers.rs` | 5 towers × 3 levels, build ghost, laser material, upgrade/sell panel logic, controller |
| `waves.rs` | Wave scheduling, difficulty scaling, lane alternation, game over/restart |
| `player.rs` | Steve model, movement, jump, camera-relative limb animation, `deadzone()` |
| `camera.rs` | Third-person follow cam, right-drag orbit, wheel zoom |
| `sky.rs` | Day/night (90 s cycle), sun/moon light, fog, torches w/ flickering point lights |
| `fx.rs` | Cube particle system (poof/flash), gravity, fade |
| `audio.rs` | ✅ **Real CC0 samples** — SoundLibrary, channel faders, spatial 3D, variants |
| `ui.rs` | HUD, build menu w/ icons, tower panel, **minimap**, game over, controls hint |

### Assets
- `assets/shaders/sky.wgsl` — sky dome: gradient, sun disc, moon, stars, FBM clouds,
  mountain ridges. **Must use `@group(3)`** (Bevy 0.18 material bind group = 3, not 2!)
  and `#import bevy_pbr::forward_io::VertexOutput`.
- `assets/shaders/laser.wgsl` — cylindrical laser glow, flowing stripes, additive.

### Hard-won gotchas (do not re-learn these)
1. **Bevy 0.18 material bind group is `@group(3)`** — using `@group(2)` panics wgpu.
2. **Assets resolve relative to the binary** → `AssetPlugin.file_path` is set to
   `{CARGO_MANIFEST_DIR}/assets` in `main.rs`. Shader edits show up without rebuild.
3. **`Vec2::extend(0.0)` puts z into y** — this caused the "mobs walk straight line" bug.
   Lane waypoints must use `Vec3::new(x, 0.0, z)`.
4. **`Timer::finished()` → `is_finished()`** in 0.18.
5. **rand 0.10**: `random_range`/`random_bool` live in `RngExt`, import `rand::RngExt`.
6. **Query conflicts (B0001)**: ghost/ring/player/tower queries need explicit
   `Without<T>` disjoints.
7. **Startup races**: systems needing `CubeMesh`/`BlockMats` must be chained after
   `setup_shared_meshes` in main.rs (`.chain()`), not separate `Startup`.
8. **Xbox controller on macOS**: gilrs' bundled DB lacks UUID `…220b000022050000`.
   `main.rs` injects an SDL mapping via `SDL_GAMECONTROLLERCONFIG` before plugins load.
9. **StandardMaterial roughness field** is `perceptual_roughness` in 0.18.
10. **Debug feature**: `cargo run --features debug_lanes` prints mob lane/waypoint/pos
    every 2 s — invaluable for pathfinding bugs.

---

## 2. Feature status vs. owner requests

| Requested | Status |
|---|---|
| Roads followed by mobs | ✅ fixed & verified (debug_lanes trace) |
| Skybox / rich background | ✅ clouds + mountains shader (owner: "too simple" → improved once already) |
| Day/night + torches | ✅ 90 s cycle, flickering torch point lights |
| Shadows | ✅ sun/moon directional shadows |
| Shader FX on projectiles | ✅ bloom, fire trails, smoke, laser beams |
| Controller support | ✅ mapping fixed; full controls wired (move/build/upgrade/sell/restart) |
| Sell/replace towers + UI | ✅ click tower → panel, U/X keys, Y on gamepad, 70% refund |
| Ender Crystal lasers | ✅ animated WGSL laser shader |
| Minimap | ✅ live bottom-right |
| Bigger map, better towers | ✅ 40×40, 2 lanes, 5 towers × 3 levels |
| **Real (non-synth) audio** | ✅ **DONE 2026-11-28** — CC0 Kenney packs + spatial engine (§3) |
| Main menu / pause / settings | ✅ settings+pause screen (P / Select); full menu flow ⏳ |
| Post-processing beyond bloom | ✅ TonyMcMapface tonemapping, FXAA, SSAO (togglable) |
| Tower animations | ✅ recoil, muzzle flash, fuse strobe, level badges |

---

## 3. ⚠️ WORK IN PROGRESS — exactly where we stopped

### 3a. ✅ DONE (2026-11-28): Audio packs integrated into the repo
- `assets/sounds/` — 30 semantic one-shots (`ui_click.ogg`, `cannon_fire.ogg`,
  `jingle_wave_start.ogg`, …) + `assets/sounds/source_packs/` with 55 raw
  variants (footsteps snow/grass ×5, all jingles). License file:
  `assets/sounds/LICENSE-KENNEY-CC0.txt` (CC0 — safe to sell).
- `Cargo.toml`: bevy features now `["wav", "vorbis"]` — Kenney .ogg loads natively,
  no ffmpeg conversion needed.
- `/tmp/kenney_audio` no longer needed (it's in the repo); can be deleted.

### 3b. ✅ DONE (2026-11-28): Audio architecture — `src/audio.rs` rebuilt
- **`SoundLibrary`** resource: ~35 logical handles incl. variant arrays
  (`footstep_snow[5]`, `footstep_grass[5]`, `laser_variants[3]`).
- **`AudioSettings`** resource: master/music/sfx/ui faders. ⚠️ Bevy 0.18 has NO
  channel API (removed in 0.17) — mixing works by baking the channel multiplier
  into each one-shot's volume at spawn (`spawn_oneshot`), derived from the
  asset's file stem (`channel_of()`), and re-scaling long-lived sinks
  (`apply_channel_volumes` for `MusicTag`). Settings screen just mutates
  `AudioSettings`; one-shots pick up new values immediately.
- **Spatial audio**: `play_at(commands, handle, pos, vol, speed)` — spawns the
  one-shot with `PlaybackSettings::with_spatial(true)` + a `Transform`; the
  camera carries `SpatialListener::new(0.4)` (main.rs). Volume/pan follow the
  camera. `play()` = non-spatial (UI/jingles/stingers).
- **Randomization**: `play_variants()` picks a random take + ±6% pitch, -10..0%
  volume jitter. `spawn_oneshot` derives per-sound base mix from `base_volume()`.
- **Trigger map (wired)**: archer→arrow_hit twang, cannon→cannon_fire,
  blaze→laser_light, crystal→laser_heavy+laser_small layered, impacts→hit_light
  (spatial), burn→explosion_crunch, splash→explosion, creeper boom→explosion_big,
  base hit→base_hit, mob death→coins, spawn→mob_spawn, enderman→teleport in+out,
  snowgolem freeze→shield_hit, build→build_place (spatial), upgrade→powerup,
  sell→tower_sell+sell_refund layered, can't-afford→ui_error,
  select→pick_tower, wave start→jingle_wave_start (music ch), wave clear→
  jingle_victory, game over→game_over+jingle_defeat, restart→ui_confirm,
  menu buttons→ui_click/ui_rollover, Steve walking→footstep variants
  (snow/grass by tile, timed 0.34 s, grounded only).
- Compile: **zero warnings**. Verified: game runs clean, no asset-load errors.
- ⏳ Still open (music strategy §3b.4): no looping ambient track in the packs —
  jingles only. Options unchanged: (a) crossfade jingle playlists,
  (b) license a CC0 loop pack (verify license), (c) commission. **Owner decides.**
- ⏳ `AudioSettings` UI (sliders) comes with the settings screen below.

### 3c. Also queued (owner: "improve it more", professional bar) — partially done 2026-11-28
- ✅ **DONE — tower animations**: head recoil kick on every shot
  (`Recoil` component, `tower_recoil` spring-back), muzzle spark burst +
  flash at the barrel per kind, creeper fuse **white emissive strobe**
  (`fuse_strobe`, ramps 6→14 Hz as it nears the base) on top of the scale
  pulse, golden **level badges** bobbing above upgraded towers
  (`LevelBadge`, `badge_bob`).
- ✅ **DONE — rendering**: camera now runs `Tonemapping::TonyMcMapface`
  (filmic), `Msaa::Off` + `Fxaa`, `ScreenSpaceAmbientOcclusion` (default
  quality) alongside existing Bloom. Graphics toggles live-apply via
  `apply_graphics_settings` (SSAO insert/remove, `shadows_enabled` per light).
- ✅ **DONE — settings screen** (P key / gamepad Select): camera speed
  (0.2–2.5×), invert look Y, SSAO on/off, shadows on/off, master/music/sfx
  volume — all applied live. While open it blocks gameplay input
  (`UiBlocked` resource checked by build/upgrade/panel systems).
- ✅ **DONE — custom cursor**: 16×16 emerald crosshair `CursorIcon::Custom`
  (generated in textures.rs), OS cursor hidden while right-drag orbiting.
### 3c. Feedback batch #2 (2026-11-28, owner playtest) — DONE & committed
- ✅ **Audio stutter at startup** (owner heard heavy chopping): all OGG → PCM
  WAV. Vorbis decoded per-sample inside rodio's realtime callback; PCM is a
  memcpy. `cc465f2`.
- ✅ **No SFX from towers/walking/placement** (owner report): root cause was
  *spatial gain* — rodio attenuates 1/d² on scaled units, so a tower 15 units
  from the camera played at ~1/225 volume. Fixed with
  `DefaultSpatialScale(SpatialScale::new(0.12))` in AudioPlugin. `cc465f2`.
- ✅ **Menu → game flow**: gameplay systems (mobs/towers/waves/player) gated
  with `run_if(in_state(GameState::InGame))`; HUD roots carry `HudVisible`
  and are hidden in the menu; map rebuilds on entering InGame. `cc465f2`.
- ✅ **Choppy mouse look / way too sensitive**: input accumulates into
  `target_yaw/target_pitch`; rendered values chase them (k≈14/s). Rad/px
  halved (0.003/0.0026); default sensitivity 1.0 → 0.5. `c53d6e9`.
- ✅ **Zoom too sensitive / not fluid**: same target pattern
  (`target_dist`, eased); wheel step 0.14 → 0.07×zoom_sensitivity (default
  0.6); new "Zoom speed" settings row. `c53d6e9`.
- ✅ **Cursor visible during right-drag orbit**: `CursorIcon` is NOT a
  required component on the window entity (only `CursorOptions` is) — the
  old joined query never matched, so crosshair + hide-on-orbit silently
  no-op'd. Icon now inserted via `commands` when missing. `c53d6e9`.
- ✅ **Skybox gap** (grey band between world plane and sky): 1600² grass
  slab at y=-0.55 under/beyond the island (fog blends it into horizon) +
  softer below-horizon gradient in `sky.wgsl`. `c53d6e9`.
- ✅ **Procedural maps** (owner: "shouldn't be the same map over and over"):
  `MapBlueprint::generate(seed)` — base in a random corner, two distinct
  spawn edges, 2–4-leg random-walk lanes (axis-aligned, so `road_tiles`
  rasterizes cleanly), ponds placed clear of roads, huts scattered near the
  base, torches/minimap/waypoints all derive from the blueprint. Rebuild on
  every PLAY via `MapPiece` despawn + `build_map`. Chose biased random walk
  over WFC: guaranteed connectivity by construction, readable maps.
  Seed+base logged each regen. `c53d6e9`.

### 3d. Still queued (professional bar)
- Better sky (clouds exist; consider horizon glow band matching fog).
- Water shader upgrade (currently uv-scroll + bob).
- More music tracks (75 MB bundle at /tmp/music-loop-bundle.zip, CC0).
- Balance pass past wave 8; enderman teleport fairness (§4).

## 4. Known minor issues / polish backlog
- Torch flames use flame texture ✅ but point-light shadows are off (perf).
- Minimap draws towers/mobs each frame by overwriting pixels — fine at 40×40.
- Enderman teleport is `idx + 2` capped to lane end — could skip *through* towers unfairly.
- No sound on: enderman teleport, upgrade via panel (has sound), mob despawn at base (non-creeper).
- `SelectedTowerEntity` panel: clicking empty ground after selecting a tower leaves
  panel open until Esc — maybe auto-close.
- Waves scale linearly; late-game balance untested past ~wave 8.

## 5. Suggested next session order
1. ~~Copy audio packs~~ ✅ done · ~~swap audio.rs~~ ✅ done · ~~vorbis~~ ✅ done
2. **Menu/pause/settings flow** (settings writes `AudioSettings` faders — the
   mixing plumbing is already live).
3. **Rendering**: SSAO, TAA/FXAA, filmic tonemapping (`Tonemapping` on camera),
   maybe DoF in menus. Bevy 0.18: `bevy::post_process::*`.
4. Music strategy decision (§3b) — looping ambient track source.
5. **Tower animations** (owner emphasis): recoil on fire, rotating heads already
   exist — add muzzle flash sprites, projectile arcs already exist, creeper
   fuse glow, enderman arm-swing on teleport.
6. Playtest balance, fix the backlog in §4.
