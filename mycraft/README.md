# 🏰 Mycraft Defense

A Minecraft-style tower defense game built with **Rust + Bevy** — you play as a
little Steve character who runs around the map building towers to stop the
monster waves. Runs **natively on desktop and in the browser (WebAssembly)**.

## Run it

```sh
# desktop
cargo run --release

# browser (WebAssembly — builds into dist/)
trunk build --release
python3 -m http.server 8377 --directory dist   # then open http://127.0.0.1:8377
```

The browser build uses **WebGPU** where available and falls back to **WebGL2**
(SSAO auto-disables there). Automated-check hooks work on both: env vars on
desktop (`MYCRAFT_AUTO_PLAY=1 MYCRAFT_DEMO_TOWERS=1`, plus `MYCRAFT_SHOWCASE=1`
for a lineup of every tower and mob, `MYCRAFT_STRESS=1` for an FPS benchmark —
full list in HANDOFF.md §4o), URL params in the
browser (`?play=1&demo=1`).

> Note for this machine: native builds need
> `COREAUDIO_SDK_PATH=$(xcrun --show-sdk-path)` and
> `BINDGEN_EXTRA_CLANG_ARGS="--target=aarch64-apple-macosx14.0 -isysroot $SDK -F$SDK/System/Library/Frameworks"`
> (see HANDOFF.md §4b).

## Controls

| Input | Action |
|---|---|
| **WASD** (Q/E = A/D) | Run around as Steve |
| **Space** | Jump |
| **Right-drag** | Rotate / tilt the camera |
| **Scroll** | Zoom |
| **1–5** | Select Archer / Snow Golem / TNT / Blaze / Ender Crystal |
| **Left-click** | Build the selected tower on a nearby tile (green ghost = OK) |
| **Left-click a tower** | Open its panel (upgrade / sell / repair) |
| **Left-click the ground** | Walk there (when the click isn't a build/panel action) |
| **Right-click a tower** | Start an upgrade (2.5 s cast — the tower can't shoot while upgrading) |
| **R** | Repair a creeper-damaged tower (Steve must stand close, 25 emeralds) |
| **Esc** | Deselect tower |
| **F** | Toggle fullscreen (browser Fullscreen API / native window mode) |
| **R** | Restart after game over |
| **P** | Pause & settings — **New game [N]** restarts the run at any time |

### 🎮 Controller

| Input | Action |
|---|---|
| **Left stick** | Move Steve · **A** jump |
| **Right stick** | Rotate camera · **D-pad** zoom |
| **LB / RB** | Cycle tower selection |
| **RT** | Build on the tile Steve faces |
| **LT** | Upgrade the tower Steve faces |
| **B** | Deselect · **Start** restart |

### 🌙 Day & night

The world has a full day/night cycle (about 5½ minutes: 4 minutes of daylight,
1½ minutes of night). At night the sun sets,
stars come out, and **torches along the roads flicker to life** with warm point
lights and real-time shadows from the moon. The HUD clock shows the in-game time.
All sky rendering (gradient, sun disc, moon, twinkling stars) is a custom WGSL
shader on a sky dome (`assets/shaders/sky.wgsl`).

You can only build within arm's reach of where Steve is standing — run closer!

## How to play

- Monsters spawn in waves and follow the path to your base. Each one that reaches it costs you base health.
- Click a monster type in the bottom bar (or press **1/2/3**) to select a tower, then click a grass tile to build it.
- You earn **emeralds** for every kill and a bonus for clearing each wave. Spend them on more towers.
- Survive as long as you can. Boss zombie every 5th wave!

### Towers

| Tower | Cost | Effect |
|---|---|---|
| Archer Tower | 50 emeralds | Fast single-target arrows |
| Snow Golem | 75 emeralds | Slows all monsters in range |
| TNT Cannon | 120 emeralds | Slow, but heavy splash damage |
| Blaze Tower | 150 emeralds | Fireballs that set monsters on fire (damage over time) |
| Ender Crystal | 200 emeralds | Chain lightning zaps up to 3 monsters |

Every tower can be upgraded twice (right-click it) — each level adds ~40% damage,
more range and faster firing.

### Monsters

- 🧟 **Zombie** — slow and steady
- 💀 **Skeleton** — fast and fragile (wave 2+)
- 🕷️ **Spider** — very fast (wave 3+)
- 💥 **Creeper** — deals 4 damage if it reaches your base (wave 4+)
- 🟣 **Enderman** — tough and *teleports forward* every few seconds (wave 6+)
- 👹 **Boss Zombie** — huge health wall, every 5th wave

Press **R** after game over to restart.

## Code layout

```
The world is a 40×40 map with **one gravel attack road** winding from the far edge to your base.
All block textures are procedurally generated 16×16 pixel art (`src/textures.rs`) —
crisp Minecraft-style faces on every cube.

```
src/
  textures.rs   — procedural pixel-art textures + UI icons
  main.rs       — app setup, camera, lights
  resources.rs  — shared state, mob stats, component markers
  world.rs      — voxel terrain, path, decorations, base
  mobs.rs       — mob spawning, walking, health bars
  towers.rs     — tower placement, targeting, projectiles
  waves.rs      — wave scheduling and difficulty scaling
  ui.rs         — HUD, build menu, game over screen
```
