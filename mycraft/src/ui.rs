use crate::resources::*;
use crate::textures::Textures;
use crate::towers::{PanelAction, PanelRequest, SelectedTower, SelectedTowerEntity, TowerKind};
use crate::sky::TimeOfDay;
use crate::waves::WaveState;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;

const PANEL: Color = Color::srgba(0.05, 0.08, 0.14, 0.75);
const TEXT: Color = Color::srgb(0.92, 0.95, 1.0);
const ACCENT: Color = Color::srgb(0.45, 0.95, 0.65);

#[derive(Component, Clone, Copy, PartialEq)]
enum HudText {
    Emeralds,
    Wave,
    Hp,
    Announce,
    Clock,
}

#[derive(Component)]
struct TowerButton(TowerKind);
#[derive(Component)]
struct GameOverPanel;

#[derive(Component)]
struct TowerPanel;
#[derive(Component)]
struct PanelNameText;
#[derive(Component)]
struct PanelStatsText;
#[derive(Component)]
struct UpgradeButton;
#[derive(Component)]
struct SellButton;
#[derive(Component)]
struct MinimapBase;

fn icon_node(tex: &Handle<Image>, px: f32) -> impl Bundle {
    (
        ImageNode::new(tex.clone()),
        Node {
            width: Val::Px(px),
            height: Val::Px(px),
            ..default()
        },
    )
}

/// The live minimap image handle, created at startup.
#[derive(Resource)]
struct MinimapImage(Handle<Image>);

fn setup_minimap(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
) {
    let mut img = Image::new_fill(
        bevy::render::render_resource::Extent3d {
            width: crate::world::GRID as u32,
            height: crate::world::GRID as u32,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        &[46, 96, 46, 255], // grass green
        TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::default(),
    );
    img.sampler = bevy::image::ImageSampler::nearest();
    let handle = images.add(img);
    commands.insert_resource(MinimapImage(handle.clone()));
    // attach to the already-spawned MinimapBase node
    commands.queue(move |world: &mut World| {
        let mut q = world.query::<(&mut ImageNode, &MinimapBase)>();
        for (mut node, _marker) in q.iter_mut(world) {
            node.image = handle.clone();
        }
    });
}

fn update_minimap(
    minimap: Res<MinimapImage>,
    mut images: ResMut<Assets<Image>>,
    roads: Query<&Transform, With<Base>>,
    mobs: Query<(&Transform, &Mob)>,
    towers: Query<&Transform, (With<Tower>, Without<Base>)>,
    player: Single<&Transform, (With<crate::player::Player>, Without<Tower>, Without<Base>)>,
) {
    let Some(img) = images.get_mut(&minimap.0) else {
        return;
    };
    let Some(data) = img.data.as_mut() else {
        return;
    };
    let g = crate::world::GRID as usize;
    let px = |data: &mut [u8], i: i32, j: i32, c: [u8; 4]| {
        if i >= 0 && i < g as i32 && j >= 0 && j < g as i32 {
            let idx = ((j as usize) * g + (i as usize)) * 4;
            data[idx..idx + 4].copy_from_slice(&c);
        }
    };
    // base terrain
    for j in 0..g {
        for i in 0..g {
            px(data, i as i32, j as i32, [46, 96, 46, 255]);
        }
    }
    // roads
    for lane in crate::world::LANES.iter() {
        let mut tiles = std::collections::HashSet::new();
        for w in lane.windows(2) {
            let (a, b) = (w[0], w[1]);
            let di = (b.0 - a.0).signum();
            let dj = (b.1 - a.1).signum();
            let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs());
            for s in 0..=steps {
                tiles.insert((a.0 + di * s, a.1 + dj * s));
            }
        }
        for (i, j) in tiles {
            px(data, i, j, [130, 125, 118, 255]);
        }
    }
    // ponds
    for (ci, cj) in [(33i32, 8i32), (16, 36)] {
        for di in -3..=3 {
            for dj in -3..=3 {
                if di * di + dj * dj <= 5 {
                    px(data, ci + di, cj + dj, [70, 120, 190, 255]);
                }
            }
        }
    }
    // base
    if let Some(tf) = roads.iter().next() {
        let off = (crate::world::GRID as f32 - 1.0) / 2.0;
        let i = (tf.translation.x + off) as i32;
        let j = (tf.translation.z + off) as i32;
        for di in -1..=1 {
            for dj in -1..=1 {
                px(data, i + di, j + dj, [200, 60, 50, 255]);
            }
        }
    }
    // towers (gold)
    let off = (crate::world::GRID as f32 - 1.0) / 2.0;
    for tf in towers.iter() {
        let i = (tf.translation.x + off) as i32;
        let j = (tf.translation.z + off) as i32;
        px(data, i, j, [230, 190, 60, 255]);
        px(data, i + 1, j, [230, 190, 60, 255]);
        px(data, i, j + 1, [230, 190, 60, 255]);
    }
    // mobs (red)
    for (tf, _mob) in mobs.iter() {
        let i = (tf.translation.x + off) as i32;
        let j = (tf.translation.z + off) as i32;
        px(data, i, j, [235, 60, 60, 255]);
    }
    // player (white)
    let ptf = player.into_inner();
    let i = (ptf.translation.x + off) as i32;
    let j = (ptf.translation.z + off) as i32;
    px(data, i, j, [255, 255, 255, 255]);
    px(data, i + 1, j, [255, 255, 255, 255]);
    px(data, i, j + 1, [255, 255, 255, 255]);
    px(data, i + 1, j + 1, [255, 255, 255, 255]);
}

fn text_node(txt: String, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(txt),
        TextFont {
            font_size: size,
            ..default()
        },
        TextColor(color),
    )
}

pub fn setup_ui(mut commands: Commands, textures: Res<Textures>) {
    // ---- HUD top-left ----
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(12.0),
                left: Val::Px(12.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                padding: UiRect::all(Val::Px(10.0)),
                border_radius: BorderRadius::all(Val::Px(10.0)),
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .with_children(|p| {
            let tex = &*textures;
            // emerald icon + count
            p.spawn((Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(6.0),
                align_items: AlignItems::Center,
                ..default()
            },))
            .with_children(|row| {
                row.spawn(icon_node(&tex.emerald_icon, 22.0));
                row.spawn((text_node(String::new(), 20.0, ACCENT), HudText::Emeralds));
            });
            p.spawn((text_node(String::new(), 16.0, TEXT), HudText::Wave));
            p.spawn((text_node(String::new(), 14.0, Color::srgb(0.75, 0.8, 0.9)), HudText::Clock));
            // heart icon + hp
            p.spawn((Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(6.0),
                align_items: AlignItems::Center,
                ..default()
            },))
            .with_children(|row| {
                row.spawn(icon_node(&tex.heart_icon, 18.0));
                row.spawn((text_node(String::new(), 16.0, TEXT), HudText::Hp));
            });
        });

    // ---- wave announcement, top-center ----
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(14.0),
                left: Val::Percent(28.0),
                right: Val::Percent(28.0),
                justify_content: JustifyContent::Center,
                padding: UiRect::all(Val::Px(8.0)),
                border_radius: BorderRadius::all(Val::Px(10.0)),
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .with_children(|p| {
            p.spawn((text_node(String::new(), 17.0, TEXT), HudText::Announce));
        });

    // ---- build menu, bottom bar ----
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(12.0),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                justify_content: JustifyContent::Center,
                column_gap: Val::Px(10.0),
                ..default()
            },
        ))
        .with_children(|bar| {
            for kind in TowerKind::all() {
                let cost = kind.stats().0;
                let icon: Handle<Image> = match kind {
                    TowerKind::Archer => textures.bow_icon.clone(),
                    TowerKind::SnowGolem => textures.snowflake_icon.clone(),
                    TowerKind::Cannon => textures.tnt.clone(),
                    TowerKind::Blaze => textures.flame_icon.clone(),
                    TowerKind::EnderCrystal => textures.crystal_icon.clone(),
                };
                bar.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.2, 0.3, 0.45, 0.9)),
                    TowerButton(kind),
                ))
                .with_children(|b| {
                    b.spawn(icon_node(&icon, 30.0));
                    b.spawn(text_node(kind.name().to_string(), 14.0, TEXT));
                    b.spawn(text_node(format!("{} emeralds", cost), 12.0, ACCENT));
                })
                .observe(
                    move |_: On<Pointer<Click>>, mut selected: ResMut<SelectedTower>,
                          mut commands: Commands, lib: Res<crate::audio::SoundLibrary>| {
                        selected.0 = Some(kind);
                        crate::audio::play(&mut commands, &lib.ui_click, 0.6, 1.0);
                    },
                )
                .observe(
                    |_: On<Pointer<Over>>, mut commands: Commands,
                     lib: Res<crate::audio::SoundLibrary>| {
                        crate::audio::play(&mut commands, &lib.ui_rollover, 0.4, 1.2);
                    },
                );
            }
        });

    // ---- controls hint, top-right ----
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(12.0),
                right: Val::Px(12.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(1.0),
                padding: UiRect::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .with_children(|p| {
            for line in [
                "WASD move · Space jump",
                "Right-drag look · Scroll zoom",
                "1-5 pick tower · Click to build",
                "Right-click a tower to upgrade",
                "Esc deselect",
            ] {
                p.spawn(text_node(line.to_string(), 12.0, TEXT));
            }
        });

    // ---- tower panel (upgrade / sell), bottom-left ----
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(90.0),
                left: Val::Px(12.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                padding: UiRect::all(Val::Px(10.0)),
                ..default()
            },
            BackgroundColor(PANEL),
            Visibility::Hidden,
            TowerPanel,
        ))
        .with_children(|p| {
            p.spawn((text_node(String::new(), 16.0, TEXT), PanelNameText));
            p.spawn((text_node(String::new(), 13.0, ACCENT), PanelStatsText));
            p.spawn((Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(6.0),
                margin: UiRect::top(Val::Px(4.0)),
                ..default()
            },))
            .with_children(|row| {
                row.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.2, 0.5, 0.3, 0.9)),
                    UpgradeButton,
                ))
                .with_children(|b| {
                    b.spawn(text_node("Upgrade [U]".to_string(), 13.0, TEXT));
                })
                .observe(
                    |_: On<Pointer<Click>>, mut action: ResMut<PanelAction>,
                     mut commands: Commands, lib: Res<crate::audio::SoundLibrary>| {
                        action.0 = Some(PanelRequest::Upgrade);
                        crate::audio::play(&mut commands, &lib.ui_click, 0.6, 1.05);
                    },
                );
                row.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.55, 0.3, 0.2, 0.9)),
                    SellButton,
                ))
                .with_children(|b| {
                    b.spawn(text_node("Sell 70% [X]".to_string(), 13.0, TEXT));
                })
                .observe(
                    |_: On<Pointer<Click>>, mut action: ResMut<PanelAction>,
                     mut commands: Commands, lib: Res<crate::audio::SoundLibrary>| {
                        action.0 = Some(PanelRequest::Sell);
                        crate::audio::play(&mut commands, &lib.ui_click, 0.6, 0.95);
                    },
                );
            });
        });

    // ---- minimap, bottom-right ----
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(12.0),
                right: Val::Px(12.0),
                padding: UiRect::all(Val::Px(4.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .with_children(|p| {
            p.spawn((
                ImageNode::default(),
                Node {
                    width: Val::Px(120.0),
                    height: Val::Px(120.0),
                    ..default()
                },
                MinimapBase,
            ));
        });

    // ---- game over overlay ----
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(10.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.3, 0.0, 0.0, 0.55)),
            Visibility::Hidden,
            GameOverPanel,
        ))
        .with_children(|p| {
            p.spawn(text_node(
                "THE BASE HAS FALLEN".to_string(),
                42.0,
                Color::srgb(1.0, 0.4, 0.4),
            ));
            p.spawn(text_node("Press R to try again".to_string(), 20.0, TEXT));
        });
}

fn update_hud(
    game: Res<Game>,
    wave_state: Res<WaveState>,
    tod: Res<TimeOfDay>,
    selected: Res<SelectedTower>,
    mut texts: Query<(&HudText, &mut Text)>,
    mut buttons: Query<(&TowerButton, &mut BackgroundColor)>,
) {
    for (kind, mut text) in texts.iter_mut() {
        text.0 = match kind {
            HudText::Emeralds => format!("{} emeralds", game.emeralds),
            HudText::Wave => format!("Wave {}", game.wave),
            HudText::Hp => format!("Base: {}/{}", game.base_hp.max(0), game.max_base_hp),
            HudText::Clock => {
                let icon = if tod.is_night() { "🌙" } else { "☀️" };
                format!("{} Day {} · {}", icon, tod.day, tod.clock_string())
            }
            HudText::Announce => {
                if game.game_over {
                    "Game over — press R to restart".to_string()
                } else {
                    wave_state.announce.clone()
                }
            }
        };
    }
    for (btn, mut bg) in buttons.iter_mut() {
        let is_selected = selected.0 == Some(btn.0);
        let affordable = game.emeralds >= btn.0.stats().0;
        *bg = if is_selected {
            BackgroundColor(Color::srgba(0.35, 0.6, 0.35, 0.95))
        } else if affordable {
            BackgroundColor(Color::srgba(0.2, 0.3, 0.45, 0.9))
        } else {
            BackgroundColor(Color::srgba(0.25, 0.2, 0.2, 0.9))
        };
    }
}

fn tower_panel_update(
    game: Res<Game>,
    selected: Res<SelectedTowerEntity>,
    action: Res<PanelAction>,
    mut towers: Query<(&Tower, &Transform)>,
    mut panel: Single<&mut Visibility, (With<TowerPanel>, Without<GameOverPanel>)>,
    mut name: Single<&mut Text, (With<PanelNameText>, Without<PanelStatsText>)>,
    mut stats: Single<&mut Text, (With<PanelStatsText>, Without<PanelNameText>)>,
    mut up_btn: Query<&mut BackgroundColor, (With<UpgradeButton>, Without<SellButton>)>,
) {
    let _ = action;

    match selected.0 {
        Some(e) => {
            if let Ok((tower, _tf)) = towers.get_mut(e) {
                **panel = Visibility::Visible;
                name.0 = format!("{} — Level {}", tower.kind.name(), tower.level);
                if tower.level >= 3 {
                    stats.0 = "MAX level".to_string();
                } else {
                    let cost = tower.kind.upgrade_cost(tower.level + 1);
                    stats.0 = format!(
                        "DMG {:.0} → {:.0} · upg {} em",
                        tower.kind.scaled(tower.level).3,
                        tower.kind.scaled(tower.level + 1).3,
                        cost
                    );
                }
                let can = tower.level < 3 && game.emeralds >= tower.kind.upgrade_cost(tower.level + 1);
                for mut bg in up_btn.iter_mut() {
                    *bg = if can {
                        BackgroundColor(Color::srgba(0.2, 0.5, 0.3, 0.9))
                    } else {
                        BackgroundColor(Color::srgba(0.3, 0.3, 0.3, 0.9))
                    };
                }
            } else {
                **panel = Visibility::Hidden;
            }
        }
        None => **panel = Visibility::Hidden,
    }
}

fn game_over_overlay(game: Res<Game>, mut panel: Single<&mut Visibility, With<GameOverPanel>>) {
    **panel = if game.game_over {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
}

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_minimap)
            .add_systems(Update, (update_hud, game_over_overlay, tower_panel_update, update_minimap));
    }
}
