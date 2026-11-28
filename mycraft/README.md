# 🏰 Mycraft Defense

A Minecraft-style tower defense game built with **Rust + Bevy** — you play as a
little Steve character who runs around the map building towers to stop the
monster waves.

## Run it

```sh
cargo run --release
```

## Controls

| Input | Action |
|---|---|
| **WASD** | Run around as Steve |
| **Space** | Jump |
| **Right-drag** | Rotate / tilt the camera |
| **Scroll** | Zoom |
| **1–5** | Select Archer / Snow Golem / TNT / Blaze / Ender Crystal |
| **Left-click** | Build the selected tower on a nearby tile (green ghost = OK) |
| **Right-click a tower** | Upgrade it (up to level 3: more damage, range, speed) |
| **Esc** | Deselect tower |
| **R** | Restart after game over |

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

The world has a full day/night cycle (4 minutes per day). At night the sun sets,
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
The world is a 40×40 map with **two gravel attack lanes** that converge on your base.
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
