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

## 4b. ✅ DONE (2026-11-28): Visual/FX overhaul batch #3 (owner playtest feedback)
- **Cinematic explosions** (`fx.rs`): fireball sphere + expanding additive
  shockwave ring + buoyant smoke column (billows & fades) + spinning dirt
  debris + `LightFlash` point-light pop + `ShakeFx` screen shake (gentle —
  playtest said the old shake read as "shutter"). Particles now have spin /
  per-particle gravity / drag; `embers()` for fire DoT.
- **Dynamic lights**: muzzle light flash per tower shot, ender-crystal zap
  flashes + purple aura light, blaze brazier flickering light, upgrade flash,
  explosion flashes. Torch flames now use the flame texture (were TNT-red).
- **Mob polish**: pixel-art face plates (flipped V for the +Z cube face),
  white hit-flash on damage, dying shrink-and-sink animation, spawn pop-in,
  enderman blink = poof + light flash + re-pop, boss crown, health bars.
- **Tower polish**: richer multi-part models (archer crenellations+crossbow,
  snow icicles, TNT fuse spark, blaze brazier rim, crystal orbit shards),
  build pop-in bounce, per-level root scale growth, recoil/muzzle kept.
- **World/sky**: real base fortress (stone-brick platform, flame-capped
  corner pillars, waving banner), flowers + swaying grass tufts, animated
  water WGSL shader (world-space scrolling waves, fresnel, sun glint),
  fireflies at night, sky shader sunset glow band + twinkling stars +
  shooting stars. **Bugfix:** day/night advanced per-frame, not per-second.
- **Ghost build preview** now spawns the full tower model at 50% opacity
  (green/red by validity) instead of a single square (`GhostTower` resource,
  `ghost_rebuild` + `ghost_preview`; `spawn_tower` takes a ghost material).
- **UX fixes**: building a tower releases the selection; arrow projectiles
  align +Z with the 3D flight direction and have a head tip; Upgrade/Sell
  panel flicker fixed (it carried `HudVisible`, which fought
  `tower_panel_update` every frame — now excluded); **startup sound pileup
  fixed** (`menu_on_enter` never set `MusicTrack`, spawning a menu loop every
  frame); start emeralds 150→200; low-HP heartbeat; camera runs in
  PostUpdate (no 1-frame follow lag); **dynamic resolution**
  (`set_scale_factor_override`, 0.6–1.0 by measured FPS) so maximizing the
  window no longer goes choppy.
- Build note for this machine: coreaudio-sys bindgen needs
  `COREAUDIO_SDK_PATH=$(xcrun --show-sdk-path)` and
  `BINDGEN_EXTRA_CLANG_ARGS="--target=aarch64-apple-macosx14.0 -isysroot $SDK -F$SDK/System/Library/Frameworks"`.
  `Bevy 0.18 StandardMaterial` has NO `depth_write` field (removed).
- Verified: `cargo build --release` zero warnings; headless run
  (`MYCRAFT_AUTO_PLAY` + `MYCRAFT_SHOT_DIR` + `MYCRAFT_DEMO_TOWERS`) ~60 FPS,
  no panics/shader errors; screenshots visually checked.

## 4c. ✅ DONE (2026-11-28): Creeper/tower-damage & hearts batch #4
- **Creepers wreck towers**: their base explosion now damages towers within
  3.2 tiles (-60 HP, sets `TowerBurning` = embers), destroying them at 0 HP.
  Steve repairs via the panel **Repair [E] / 25 em** button — only when
  standing in reach. Panel shows `⚠ hp/max` when damaged.
- **Upgrades are cast, not instant**: clicking a tower to upgrade starts a
  2.5 s `Upgrading` cast (sparks while building, panel shows "UPGRADING…");
  **the tower cannot shoot while casting**. Max level 3 unchanged.
- **TNT blast compact**: `fx::explosion(..., scale)` — TNT impacts use 0.6
  (small smoke puffs, playtest: full-size smoke covered the screen), creeper
  base blast 1.35.
- **Wave composition**: max 1 real (green, exploding) creeper per wave from
  wave 4, 2 from wave 8 — no more creeper spam; the rest are zombies etc.
- **Endermen hover** (y≈0.42 + bob) instead of walking, and blink to a
  *random* waypoint 1–3 ahead with a randomized 2.5–5 s delay; position snaps.
- **HP hearts**: green bar replaced by 3 red hearts above each mob
  (full/half/empty = 6 half-heart segments, `HeartMats` + `heart_billboard`
  so they always face the camera).
- **All mobs +30% HP** (zombie 39, skeleton 26, creeper 33, spider 29,
  enderman 78, boss 286).
- Gotcha: Bevy 0.18 renamed `Parent` → `ChildOf` (`.parent()`).

## 4d. ✅ DONE (2026-11-28): Juice batch #5 (projectiles, impacts, deaths)
- **Projectiles**: real arrow model (shaft + stone tip + crossed fletching,
  slight arc, `from_rotation_arc` alignment), fireballs use the flame texture
  and *breathe* (emissive pulse via `Projectile::base_scale`) + ember trail,
  TNT blocks leave a sparking fuse trail, snowballs a frost sparkle trail.
- **Impacts per style**: fireball → blocky fire splash + light flash + burn;
  snowball → frost `ground_ring` spreading on the ground; arrow → wooden
  splinter burst; TNT → compact explosion (unchanged).
- **Explosions** now also spawn a Minecraft-style **fire column** (hot cubes
  shooting up) and a **scorch decal** — a charred dark circle on the ground
  that fades over 6 s. `ground_ring()` is reusable for spell-style rings.
- **Tower fire feel**: cannon kicks much harder (per-kind recoil amplitude),
  cannon shots belch barrel smoke wisp; muzzle light flashes per kind.
- **Mob juice**: hit **knockback** — mobs visibly stagger away from the shot
  (`Knockback`, applied in mob_movement); deaths shatter into chunky
  body-colored blocks + accent "head" chunks + embers.
- Bugfix: `fx::burst` panicked on `speed ≤ 0.4` (empty rand range).

## 4e. ✅ DONE (2026-11-28): WebAssembly port (browser build)
- One codebase, two targets: `cargo run --release` (desktop) and
  `trunk build --release` → `dist/` (browser, WebGPU w/ WebGL2 fallback).
  Verified in headless Chrome: menu AND full gameplay render (HUD, fortress,
  shadows, torches, hearts, minimap all confirmed via screenshots).
- **Wasm-only plumbing**: `getrandom` 0.4 needs `features = ["wasm_js"]`
  behind `cfg(target_family = "wasm")` (rand→getrandom chain fails otherwise);
  `web-sys Location` for URL params.
- **Desktop-only code is cfg-gated**: SDL gamepad env injection,
  screenshot-to-disk, dynamic resolution (canvas owns its size in the
  browser), SSAO (WebGL2 can't compile the pass — Settings default + camera
  insert are both gated).
- **Asset path** switches from absolute `{CARGO_MANIFEST_DIR}/assets` (desktop)
  to relative `assets` (served over HTTP by the browser).
- **Automated-check hooks unified** via `want_flag()` in main.rs:
  `?play=1&demo=1` URL params on web, `MYCRAFT_AUTO_PLAY` /
  `MYCRAFT_DEMO_TOWERS` env vars on desktop.
- Tooling: `brew install trunk wasm-bindgen` (0.22.2 / 0.2.130 work with
  Bevy 0.18). `dist/` + `.trunk-lock` are gitignored.
- **Browser audio** ✅ (was the open item): rodio/cpal has no wasm output —
  added `src/audio_web.rs`, a tiny Web Audio shim via `wasm_bindgen::inline_js`:
  one-shots + looping music are fetched from `assets/<handle path>`, decoded
  once, cached; volume/pitch baked in Rust as before. `spawn_oneshot` and
  `start_music` route through it behind `cfg(wasm)`; AudioContext unlocks on
  the first user gesture (document pointerdown/keydown listeners).
  Spatial panning is currently approximated as plain volume on web.
- **Fullscreen canvas**: `fit_canvas_to_parent: true` +
  `prevent_default_event_handling: true` on the Window.
- **Custom cursor is desktop-only**: browsers can't load custom image cursors
  (the pointer vanished); the web keeps the OS cursor.
- **Right-drag orbit**: uses raw `MouseMotion` deltas + **Pointer Lock**
  (`CursorOptions.grab_mode = Locked` on `CursorOptions`, not `Window`) while
  the right button is held, so the cursor can't leave the browser window
  mid-drag. Desktop behavior unchanged.

## 4f. ✅ DONE (2026-11-29): terrain, maximin spawns, perf, animation batch
- **Terrain edge**: every border tile gets a dirt layer + rough stone taper
  (varying depth per tile) — a proper floating-island cross-section instead
  of a flat slab edge. The horizon slab moved down under the cliffs.
- **Grass variation**: three procedurally-tinted grass materials assigned per
  tile by a position hash — big natural-patch look, still 3 batches.
- **Maximin entrances** (playtest): spawn points are now COMPUTED — greedy
  maximin over all boundary points so base + entrances (2, sometimes 3) are
  as far apart as possible from each other. Verified: base (5,31) → spawns
  (40,2) & (40,36), all pairwise ≥ 34 tiles.
- **Perf**: the shadow pass was rendering ~2,000 entities every frame — ground
  tiles, water, cliffs, flowers, tufts, fireflies and ALL fx particles now
  `NotShadowCaster` (they never casted meaningful shadows anyway). FPS is a
  locked 60 with waves running; camera-turn dips should be gone (they were
  shadow-pass re-render spikes).
- **Animations**: walking mobs get a per-mob squash-bounce step rhythm
  (except hovering endermen); tower placement spawns a dust ring + soil
  puffs (mouse + controller).
- Refactor: `place_towers` split into `build_click` (raycast + tower-panel
  select) → `PendingBuild` resource → `place_towers` (build + fx) — the old
  one grew past Bevy's 16-system-param limit; TowerPlugin system lists are
  now grouped to stay under the 16-system tuple cap.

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

## 4g. Feedback batch #7 — controls / camera snappiness / performance
- `camera.rs`: `RightClick` resource + detector — right-CLICK (<8px movement) upgrades towers, right-DRAG orbits; drag can no longer accidentally trigger upgrades. Arrow keys (←/→) rotate camera (Q/E dropped: E is the panel REPAIR hotkey). Follow smoothing 8→12/s, zoom ease 12→18/s, drag sensitivity 0.003 rad/px.
- `player.rs`: facing eased via slerp 14/s (no snapping).
- `ui.rs`: minimap redraw throttled to 5 Hz (was every frame).
- Both targets build 0 errors/0 warnings; desktop auto-play + web headless Chrome verified, no panics.

### 4g (fortgesetzt) — UI-Perf & Bedienung
- `ui.rs`: alle UI-Systeme schreiben Text/BackgroundColor/Visibility nur noch bei inhaltlicher Änderung (davor trieb jeder Frame Bevys Change-Detection an → unnötiges UI-Relayout; auf wasm spürbar). Betrifft update_hud, tower_panel_update, settings_panel_update, Damage-Vignette.
- Tower-Buttons zeigen jetzt ihre Hotkey-Ziffer: "[1] Archer" usw. — matcht die 1-5 Tasten.
- Controls-Hint um "←/→ rotate camera" ergänzt.
- Verifiziert: Desktop+WASM 0 errors/0 warnings, Headless-Chrome-Screenshot rendert.

## 4h. Feedback batch #8 — water flicker, minimap gone, FPS
- **Minimap verschunden**: `setup_minimap` (Startup, UiPlugin) hing das Bild per `commands.queue`-Closure an den `MinimapBase`-Node — Race gegen `setup_ui` (Startup, main.rs): lief es zuerst, war der Node noch nicht da, das Bild wurde NIE angehängt. Fix: `update_minimap` hängt das Bild selbst-heilend an, wenn `node.image != minimap.0`. Per Pixel-Analyse des Screenshots verifiziert (Minimap-Palette sichtbar: Grasgrün/Roads-Grau/Wasser-Blau).
- **Wasser-Flackern**: alte ponds = Würfel pro Tile (Wasser + Sand-Bett). Wasser-BLEND-Material (kein Depth-Write) + koplanare Seitenflächen zwischen Wasser- und Bett-Würfeln + Translucent-Sortier-Flips = Flackern. Fix: EIN flacher Quad-Mesh pro Gewässer (nur Oberseiten, y=-0.55) + EIN gemergter Sand-Bett-Mesh (y=-0.75). Bob-Animation unverändert (ein Entity, `WaterTile`).
- **FPS (der große Fix)**: Boden war ~1 600 Würfel-Entities (= 1 600 Draw Calls), Klippenrand nochmal ~240. Jetzt: `merged_cubes()`/`merged_quads()`-Helper bauen EINEN Mesh pro Material — Boden 6 Meshes (gravel/dirt/sand/grass×3), Klippen 2 (dirt+stone), Wasser 2. Per-Tile-Texturvariation bleibt (Gruppierung vor Merge). ~1 850 → ~10 Draw Calls.
- Verifiziert: Desktop-Auto-Play-Screenshots ohne Panics, Minimap-Palette per Pixel-Check, WASM-Build + Headless-Chrome ok.

### 4i. Pfeil-Ausrichtung (Arrow-Tower)
- Pfeile fliegen auf einem Bogen (arc=0.35) — der Arc-Zweig rotierte aber nur um die X-Achse (Pitch), ohne Yaw Richtung Ziel: die Spitze zeigte in eine feste Weltrichtung. Fix: echte 3D-Flugrichtung (horizontale Richtung + vertikale Arc-Geschwindigkeit) → `Quat::from_rotation_arc(Vec3::Z, vel)`. Pfeil steigt beim Abschuss und neigt sich zum Ziel hin. TNT-Tumble unverändert.

## 4j. Goal: 5 Verbesserungszyklen (Tower-Animationen, FX, Mobs, Welt, Skybox)
**Zyklus 1 — Tower-Animationen (Windup-System):**
- `Tower.charge`-Feld: baut sich auf, wenn Cooldown fertig + Ziel in Reichweite; Schuss feuert erst am Ende der per-kind Windup-Zeit (`windup_time()` in towers.rs). Die Animation bestimmt also SICHTBAR, wann geschossen wird.
- `tower_windup`-System animiert die Teile (Marker BowFlex/CannonBarrel/CannonChargeBlock/SnowMuzzle/BlazeCore): Bogen zieht sich zurück, Kanonenlauf richtet auf + TNT schwillt, Schneekugel zieht in den Mund, Blazekern wächst. Ohne Charge lerpen die Teile in die Ruhepose zurück. tower_aim trackt während des Windups 24/s statt 12/s.

**Zyklus 2 — FX (Kenney Particle Pack, CC0):**
- 19 Sprites nach `assets/particles/` (Quelle: github.com/Calinou/kenney-particle-pack, kenney.nl CC0).
- `ParticleSprites`/`ParticleQuad` Resources, `SpriteFx`-Billboard-System (kamera-ausgerichtet, wächst, driftet, fade-out, Emissive-Decay), `sprite_fx()`-Helper, `smoke_sprites()`.
- explosion(): Feuer-Sprites + weiche Sprite-Smoke-Säule statt Würfel-Smoke; tower_shooting: Muzzle-Sprites pro Turmtyp + Magic-Sprites an jeden Chain-Lightning-Treffer; projectile_update: Spark-Sprite bei jedem Treffer.

**Zyklus 3 — 4 neue Mob-Typen (mit Mechaniken):**
- Slime (Wave 3+): transparente Jelly-Würfel, hopft mit Squash&Stretch, teilt sich beim Tod in 2 Slimelets (erben PathIdx).
- Slimelet: klein, schnell, wenig HP.
- WitherSkeleton (Wave 5+): schwarz, Stein-Schwert, 85 HP tanky.
- Witch (Wave 6+, 1/Welle): Heilaura alle 3.5s heilt Mobs im Umkreis 3.2 um 22% max HP (witch_aura + heal_apply Systeme, Magic-Sprite-Effekte) — Prioritätsziel!

**Zyklus 4 — Reichere Welt:** Pilz-Cluster (rot/weiß, 2cm-Abstand gegen Z-Fighting), moosige Baumstümpfe, 1-2 Steinruinen mit gebogenem Bogen, Seerosen auf den Teichen, Schilf am Ufer.

**Zyklus 5 — Skybox:** voxelierte Blockwolken (quantisiertes fbm-Sampling, 2-stufige Deckkraft, Minecraft-Look), Milchstraßen-Band nachts, Mond mit Krater-Dimmung.

Verifikation: Desktop + WASM 0 errors/0 warnings; Auto-Play-Läufe ohne Panics/Asset-Fehler; Headless-Chrome rendert (Partikel-Sprites 200er-Status via /assets/particles/).

### 4k. Feuerrate + Fullscreen-Perf
- **Feuerrate**: Die Windup-Animation verlängerte jeden Schusszyklus (Archer 0.55s → 0.83s effektiv = halbierte Kadenz!). Fix: `TowerKind::stats()` zieht jetzt `windup_time(kind)` vom Cooldown ab — effektive Kadenz wie vor dem Windup-System.
- **Fullscreen-FPS**: Sky-Shader war der teuerste Fullscreen-Pass (bis 24 vnoise/Pixel). fbm 4→3 Oktaven, neuer fbm2 (2 Oktaven) für Wolken-Schicht 2/Milchstraße, Mondkrater einzelnes vnoise, Berge nur bei dir.y < 0.3 berechnet. ~halber Pixel-Shader-Aufwand.
- **FPS-Counter** im HUD (oben rechts, rollierendes 0.5s-Mittel, schreibt nur bei Änderung) — harte Zahlen für weitere Perf-Arbeit. Bevy 0.18 hat KEIN render_scale für Window-Targets (Camera.viewport croppt nur) — wenn fullscreen weiter zu langsam: nächste Hebel sind Bloom abschaltbar machen oder Custom-Upscale-Target.
- Verifiziert: Desktop+WASM 0 errors/0 warnings, Auto-Play ohne Panics (WGSL-Fehler würden beim Pipeline-Bau crashen — none).

### 4l. Archer-RoF + Retina-FPS (DPR-Fix)
- **Archer**: Basiszyklus 0.55s → 0.34s (~2.9 Schüsse/s), Windup 0.28s → 0.12s (snappy Bogenzug). Effektiver Cooldown via stats(): 0.34-0.12=0.22.
- **DPR-Fix (der eigentliche 40-FPS-Breaker)**: `WindowResolution::with_scale_factor_override(1.0)` — Retina-Displays (DPR 2) liessen den Canvas mit 4× Pixelzahl rendern; fullscreen auf M1 Max = 7M+ Pixel. Jetzt: CSS-Pixel-Auflösung, Canvas per CSS `image-rendering: pixelated` gestreckt (passt zum Voxel-Look, bleibt scharf statt blurry).
- Beide Targets 0 errors/0 warnings, Auto-Play ohne Panics.

### 4m. Minecraft-Style-Strukturen (Rückbau der Kenney-Low-Poly-Modelle)
- Playtest-Feedback: Kenney Castle-/Town-/Nature-Kit-GLBs (Low-Poly, Flat-Shaded) passten NICHT zum Pixel-Stil. Es gibt KEIN direkt ladbares CC0-Voxel-Baukasten-glTF (Kenney Voxel Pack blockt Downloads, kein Mirror).
- Stattdessen: Struktur-Block-Builder in `build_map` — Strukturen werden als `(SB-Material, Center, Size)`-Blockliste gesammelt und am Ende via `merged_cubes()` zu EINEM Mesh pro Material gemerged (Cobble/StoneBricks/Planks/Log/Leaves/Door/Stone/Glass/Iron/Pumpkin/Stem/Cap). Volle Detailtiefe ohne Draw-Call-Kosten.
- **Burg (Basis)**: 5×5 Burgberg: 4 Eck-Türme (4 hoch, Zinnen, Schießscharten), Ringmauer 2 hoch mit Zinnen, Torhaus mit Eisen-Portcullis-Gitter, Keep mit Zinnen + leuchtenden Fenstern + Fahnenmast mit wehender Fahne.
- **Häuser**: Plankenwände mit Log-Eckpfosten, Glasfenster (emissiv), Tür, gestuftes Planken-Dach, Cobble-Schornstein.
- Bäume (2-stufige Canopy), Felsen (1-2 gestapelte Steine), Pilze (Stiel+roter Hut), Fallstämme, Ruinen (gebrochene Türme mit zackigem Top + verstreute Steine), Kürbisfeld beim Dorf.
- Kenney-GLBs + assets/models/ entfernt. Beide Targets 0 errors/0 warnings, Auto-Play ohne Panics.

### 4n. Lanes=2 + Browser-Perf (Messungen statt Rätseln)
- **Lanes**: dritte Spawn-Berechnung entfernt — jetzt garantiert max. 2 Eingänge (Log verifiziert: alle Maps zeigen 2 spawns).
- **FPS-Instrumentierung**: fps_counter loggt jetzt `perf: X fps (Y ms)` alle 0.5s in die Konsole (INFO). `MYCRAFT_WINDOW=2560x1600` überschreibt die Fenstergröße für native Perf-Tests.
- **Messung Native (Metal, M1 Max, 2560×1600)**: stabile 60 FPS (VSync-locked) — die Szene selbst ist NICHT das Problem; es ist wasm/WebGL2-spezifisch.
- **Messung Canvas-DPR**: Headless-Chrome mit --force-device-scale-factor=2 → canvas.width=2560. **ERKENNTNIS: winit's Web-Backend ignoriert scale_factor_override KOMPLETT (auch zur Startup-Zeit)** — der "DPR-Fix" war ein No-Op. Auf Web ist der Canvas IMMER css × dpr; im Vollbild-Retina ≈ 7,7M Pixel. Runtime-Override-Versuche ebenfalls wirkungslos (system.rs: request_inner_size greift bei fit_canvas_to_parent nicht).
- **Fix diesmal real**: **Bloom auf wasm deaktiviert** (~15 Fullscreen-Passes weg, der teuerste Post-Stack auf WebGL2; native behält Bloom). Sky-Shader war schon halbiert (4i/4k). FPS-Counter im HUD + Log geben jetzt harte Zahlen.
- **Nächster Hebel falls nötig** (richtige Lösung für Render-Scale auf Web): Szene in ein 0.75×-HDR-Image rendern (RenderTarget::Image) + zweiten Fullscreen-Kamera-Pass der es hochskaliert — komplett ohne winit, UI bleibt voll aufgelöst. Umriss in §5.
- Verifiziert: Desktop ~70 fps (1280×800, VSync offen), 2 Lanes in Log, 0 Panics, beide Targets 0 warnings.

## 4o. Batch #9 (2026-11-29) — FPS, proportions, tower aiming/shooting (owner: "lots of bugs, fix it")

### Root causes found (all fixed)
- **Towers barely fired.** `Tower.cooldown` was a *Repeating* timer and the windup
  only advanced while `is_finished()` — which for Repeating timers is true for the
  ONE frame it wraps. So `charge` grew by one frame's dt per reload cycle: an archer
  shot every ~1.8 s instead of 0.34 s, the TNT cannon roughly once a minute — and
  twice as slow on a 120 Hz display. Reload is now `TimerMode::Once` (stays ready).
  ⚠️ Effective tower DPS is back to the designed numbers → balance may need a pass.
- **Shots left from BEHIND the tower.** `GlobalTransform::forward()` is −Z but every
  barrel points +Z; muzzle flashes and projectiles spawned on the wrong side.
- **The whole tower building tilted** to aim (the entire keep was the aim pivot, and
  pitch was computed from ground level, so heads tipped UP at mobs below them).
- **The day/night sky never ran.** `sky_update` queried `Single<&mut SkyMaterial>`
  (a component nobody has) → Bevy silently skipped it every frame: sun, fog, ambient
  and sky colors were frozen. Also the sun angle was 90° off the HUD clock (noon at
  06:00) and the "sunset" factor was inverted (pink horizon at midday).
- **No fog at all (most of the time).** `setup_fog` (SkyPlugin Startup) found the
  camera with a `Single`, racing the camera spawn in main's Startup chain; when it
  lost, Bevy silently skipped it → the lowland beyond the island showed as a flat
  lime-green plane. Fog is now spawned WITH the camera (`sky::camera_fog`), squared
  falloff (island crisp, distance dissolves into the horizon color).
  ⚠️ Lesson: a `Single` that doesn't match skips the system SILENTLY in 0.18.
- **~10 % of the main thread** went into a macOS window-server round trip:
  `update_cursor` assigned `CursorOptions.visible` every frame → bevy_winit
  re-applied cursor grab each frame (found with `sample <pid>`).
- **Particles:** each particle `materials.add()`-ed its own material and rewrote it
  every frame; projectile trails emitted per *frame* (more at higher FPS).
- **Tile picking off by half a tile:** `world_to_tile` floored instead of rounding.
- Smaller: banner animated its *thickness* (puffed into a 0.6 block), hut walls had
  see-through gaps, hearts were upside down on a black square, hearts double-scaled
  on big mobs, hit flash ramped up instead of flashing, burn ticks rewrote mob
  materials every frame, level badges weren't parented (orphaned after selling),
  `camera_follow` ran after transform propagation (1-frame camera lag).

- Found by an independent review pass (all fixed): weapon pitch limit (0.8 rad)
  was too shallow for mobs right next to a tower, while `on_target` compared
  against the clamped direction (shots left at a different angle than the bow);
  the death "sink" ran backwards (mob dropped 0.7 then rose); two creepers in one
  frame could `insert` onto a tower already queued for despawn (Bevy 0.18 default
  error handler PANICS on that) → `try_insert` for inserts on mobs/towers that can
  die the same frame, and the tower chain stops during game over; `fuse_strobe`
  strobed creepers when ANY mob neared the base; a freshly spawned mob read as
  standing at the map center for one frame (default `GlobalTransform`); burn ticks
  accumulated into hit flashes; sky animation clock snapped back at midnight;
  fireflies glowed at spawn size all through the first day; the window `Camera2d`
  had 4× MSAA at full resolution; shots at a target that died mid-flight burst in
  mid-air (now they carry on into the ground).

### What changed
- **Turret rig** (`towers.rs`): static body → `TowerHead` (yaw only) → `TowerBarrel`
  (pitch, `muzzle` offset in weapon space) + `TowerRig {head, barrel}` on the root.
  Pipeline chained after `mobs::MobMotion`: `tower_targeting` (sticky target,
  priority = furthest along the lane via `PathProgress`, skips `Dying`) →
  `tower_aim` (lead via `MobVelocity`, aims along the arc's launch tangent, sets
  `on_target`) → `tower_shooting` (fires only when aimed; crystal chains to the
  nearest mob near the *previous* hit) → `projectile_update`.
- **Projectiles** fly time-parametrized arcs (`Projectile::point/heading`), re-aimed
  toward the live target (eased), arrows point along the true tangent, TNT tumbles
  across its flight axis; if the target dies mid-flight the shot still lands (TNT
  still explodes). `MYCRAFT_AIM_LOG=1` logs release angle + impact error:
  measured ≤1.2° off the launch line, ≤0.01 from the body center.
- **Tower models** ~2.4–3.1 tall (were ~1.6 — shorter than the zombies): archer
  watchtower + swivel crossbow, snow golem (pumpkin head nods to aim) on an ice
  pillar, wheeled iron cannon on a stone-brick bunker, blaze with orbiting rods on
  an obsidian brazier, End-crystal on an obsidian pillar. Windup parts carry
  `WindupPart {tower, part}` (no hierarchy walks).
- **Mobs + Steve** use real Minecraft pixel proportions: `mobs::PX = 0.044`,
  Steve/zombie 32 px ≈ 1.4 tall; skeletons 2 px limbs; endermen 30 px limbs;
  creepers 4 legs; spiders raised with arching legs (`YawSwing`). Held items swing
  with the arm. `mobs::aim_height(kind)` = body center (projectiles aim there).
- **FX pool** (`fx.rs`): `fx_material(look, tex)` = UUID-keyed shared materials;
  fades swap between 12 pre-quantized steps instead of mutating; `MAX_PARTICLES`
  (700 / 350 web) and `MAX_FLASH_LIGHTS` (12 / 6); cube smoke replaced by sprites.
- **Render scale** (`render_scale.rs`): the 3D camera renders into an image capped
  at 3.7 MPx (2.0 web), shown by a `Camera2d` + full-window `ImageNode`; dynamic
  step-down when FPS < 48 for 2 s. Removed `with_scale_factor_override(1.0)` (it
  never reduced 3D cost — it only shrank the HUD to half size on Retina/4K).
- Torch point lights are hidden by day; cheap shots (arrow/snow) no longer spawn
  muzzle point lights.

### New debug switches (desktop env / web URL param where noted)
`MYCRAFT_SHOWCASE` (`?showcase`): all towers + all mobs lined up next to Steve,
frozen, camera pinned (decor hidden) · `MYCRAFT_CAM=yaw,pitch,dist[,x,z]` ·
`MYCRAFT_STRESS` (`?stress`): 25 towers, infinite money · `MYCRAFT_AIM_LOG` ·
`MYCRAFT_SHOT_TIMES=10.5,10.6,…` (burst screenshots) · `MYCRAFT_TIME=0..1` (time of
day) · `MYCRAFT_NO_VSYNC` · `MYCRAFT_RENDER_MPX=<n>` · `MYCRAFT_SSAO=0` ·
`MYCRAFT_SHADOWS=0` · `MYCRAFT_GPU_DIAG` (Bevy render diagnostics; GPU timestamps
are NOT available on Metal) · `MYCRAFT_FPS_LOG` now also logs particle/material/
light counts.

### Tests
`cargo test --release towers::tests` (no window/audio needed): flight paths start
at the muzzle and end on the aim point with the weapon on the launch tangent; the
lead lands within 5 cm of a moving target; every tower/level can pitch onto mobs
from the adjacent road edge (0.6) to max range (this caught the cannon needing
84° at point-blank range).

### Gotcha: startup hang right after the `AdapterInfo` log line
That is NOT game code — `sample <pid>` shows the main thread inside
`bevy_audio::AudioOutput::default → rodio → cpal → AudioOutputUnitStart`, with
CoreAudio's HAL retrying `_StartIO` in a usleep loop: the macOS output device
won't start (seen 2026-11-29 under heavy machine load, after many test runs).
It recovers once the audio device does.

### Measurements
- Before (start of session, 4096×2240 window, full-res 3D): ~70 fps quiet, 55–60
  with waves. After the cursor fix, the 25-tower stress scene held 120 fps
  (p10 118) at 2560×1600 on the 120 Hz display. Later runs were throttled by
  heavy unrelated machine load (load average 36–52) and are not comparable.
- Browser build compiles (0 warnings); the in-browser runtime check is still open.

## 4p. Batch #10 (2026-11-29) — FPS optimizations (owner: "do them regardless of a missing baseline")
No clean FPS baseline was possible (machine under unrelated heavy load; the same
scene swung between 60 and 4 fps with the game process idle), so progress is
tracked with load-independent counts from `MYCRAFT_FPS_LOG` (visible meshes,
mesh+material batches, materials, lights).
- **Shadows**: sun cascades 4 → 2, max distance 150 → 60 (`sky::setup_sky`).
  Every caster used to be rendered 4× per frame, mostly for fog/empty lowland.
- **SSAO** High → Medium (`render_scale::ssao()`, used by camera + settings).
- **Mob skins pooled**: per-mob body/head materials are gone. `MobMats` lists
  the body/head part entities; `mob_skin` swaps them between pooled materials for
  the quantized state (frozen tint × 3 hit-flash steps × 5 fuse steps), so all
  mobs of a kind in the same state batch. `hit_flash_update` only ticks timers;
  `fuse_strobe` writes a `FuseStrobe` level; frozen_tint/untint and `FuseBody`
  removed. Slime jelly is pooled too.
- **Merged tower bodies**: static blocks go through `Parts::fixed` and are merged
  into one mesh per material, cached by (kind, ghost, group) via `fx::fx_mesh`
  and shared by every tower of that kind. Only turret/weapon parts stay
  separate entities. `spawn_tower` now takes `&mut Assets<Mesh>`.
- **Merged decor**: flower stems/heads, pebbles, lily pads, reeds →
  `world::merged_boxes` (cube merge with full transforms). Fixed on the way:
  cattail heads sat at the tile center instead of on their stalks.
- **Torches**: only every second road torch has a point light (range 8 → 10,
  brighter) — roughly half the per-pixel night lighting.
- **Settings → Resolution** Low/Medium/High (desktop 1.5/2.5/3.7 MPx, web
  0.9/1.4/2.0 MPx) on top of the dynamic step-down.
- `MYCRAFT_NO_AUDIO` (desktop test switch): skips the audio output device so
  test runs work while macOS CoreAudio is wedged (see 4o gotcha).
- Result in the 25-tower stress scene: visible mesh entities 924 → 544 (−41 %),
  StandardMaterials ~250 → ~200, lit road torches halved; mesh+material batches
  stay ~70 idle (merged tower meshes add unique meshes while removing entities) —
  the mob pooling pays off with big waves (before: +2 unique materials per mob).
  Aim checks unchanged (archer ≤0.5°, cannon/blaze 0.0°, impacts ≤0.01).

## 4q. Playtest fixes (2026-11-29, owner feedback while playing)
- **Right-drag orbit lets the cursor escape the window** (hidden but still
  moving; the next right-click landed outside the game). Desktop now also sets
  `CursorGrabMode::Locked` while the right button is held (only written on
  change). `right_click_detector` counts raw `MouseMotion` instead of cursor
  distance — with a locked cursor the position never changes, so every drag
  would have counted as a click (= tower upgrade). Web unchanged (pointer capture).
- **Steve's shoulders flickered** skin/shirt: the sleeve box shared the arm's
  top face and sat 3 mm off its sides → z-fighting. Sleeves and shoes are now
  1 cm shells around the limb (sleeve top raised).
- **Q/E = A/D** (strafe). Repair hotkey moved **E → R** (panel label, README).
- **Game started in build mode** (Archer pre-selected in `reset_on_menu_enter`)
  → now starts with nothing selected.
- **Dark band under the sky**: the dome darkened below the horizon, and the
  painted "mountains" were flat dark-green bands. Dome now keeps the horizon
  (= fog) color below the horizon; mountains are jagged ridged-noise ranges in
  hazy blue (aerial perspective), base fading into the haze, seamless around
  the circle (old `atan2` azimuth had a cut at ±180°).
- Prebuilt towers seen in a playtest were the `MYCRAFT_STRESS` benchmark mode,
  not the normal game (normal start: castle + 2 roads only).
- **Day/night too fast** (90 s per full cycle): now `TimeOfDay { day_len: 240,
  night_len: 90 }` — 4 min of daylight (06–18), 1½ min of night; `advance_time`
  runs each half of the clock at its own rate.
- **Mob HP ×4** vs. the original values (zombie 156, skeleton 104, creeper 132,
  spider 116, enderman 312, boss 1144, slime 184, slimelet 52, wither 340, witch
  240). Hearts are a fraction of max HP, so every mob still shows 3 hearts.
- **Towers ~half as tall**: the foundations were cut (plinth 0.2, short bodies;
  the snow golem stands on an ice plate). Turret/weapon parts unchanged. Totals
  ≈ archer 1.45, golem 1.6, cannon 1.3, blaze 1.6, crystal 1.8. Up-pitch limit
  raised to 1.3 rad (low towers look UP at big mobs beside them) — caught by
  `towers::tests`.
- **Knockback** was ~0.3 units per hit (archers at ~3 hits/s could hold a mob in
  place). Now `Knockback { distance }` per weapon: arrow/snowball 0.03, fireball
  0.06, TNT 0.15.
- **Restart any time**: pause screen (P / gamepad Select) has a **New game [N]**
  button (gamepad Start while paused). `menu::NewGameRequested` routes through
  the Menu state for one frame so the normal reset + map rebuild run; the reset
  now also restores morning (`TimeOfDay`) and Steve's spawn position. The
  game-over restart no longer pre-selects the Archer either.
- Fog a touch lighter: `ExponentialSquared` density 0.016 → 0.0135.
- **One road** instead of two (playtest): `MapBlueprint::generate` builds a single
  lane from the boundary point farthest from the base. Wave spawning, torches,
  minimap and the stress hook already iterate over the lane list.
- **Music rotates** (playtest: "melody must change every 1–2 minutes"):
  `audio::BATTLE_PLAYLIST` = battle_loop + 4 more CC0 Abstraction loops
  (what_a_view, mysterious_traveler, coral_reef, hope_of_rain — converted to
  44.1 kHz WAV, sample-exact so they still loop seamlessly). `music_director`
  crossfades to the next track every 60–120 s (random); it was registered twice
  (Menu tuple + global) and hard-cut tracks — now once, with `music_fade_out`.
