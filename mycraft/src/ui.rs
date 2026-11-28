use crate::resources::*;
use crate::textures::Textures;
use crate::towers::{PanelAction, PanelRequest, SelectedTower, SelectedTowerEntity, TowerKind};
use crate::sky::TimeOfDay;
use crate::waves::WaveState;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;

const PANEL: Color = Color::srgba(0.05, 0.08, 0.14, 0.75);
pub(crate) const TEXT: Color = Color::srgb(0.92, 0.95, 1.0);
pub(crate) const ACCENT: Color = Color::srgb(0.45, 0.95, 0.65);
pub(crate) const TEXT_DIM: Color = Color::srgb(0.65, 0.72, 0.8);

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

/// Gameplay HUD root node — hidden while the main menu is showing.
#[derive(Component)]
struct HudVisible;

// ---------- settings screen ----------

/// Root node of the settings overlay; `SettingsOpen` resource toggles it.
#[derive(Component)]
struct SettingsPanel;

/// A clickable row button in the settings screen. The action lives in the
/// button's click observer (captured per button); this marker keeps the
/// component tree queryable.
#[derive(Component)]
struct SettingsButton(#[allow(dead_code)] SettingsAction);

#[derive(Clone, Copy, PartialEq)]
enum SettingsAction {
    SensitivityDown,
    SensitivityUp,
    ZoomDown,
    ZoomUp,
    InvertY,
    Ssao,
    Shadows,
    MasterDown,
    MasterUp,
    MusicDown,
    MusicUp,
    SfxDown,
    SfxUp,
    Close,
}

/// Current value text for one settings row (sensitivity %, on/off, volume).
#[derive(Component)]
struct SettingsValue(SettingsAction);

/// Whether the settings overlay is showing. Input is shared: gameplay keys are
/// ignored while open.
#[derive(Resource, Default, PartialEq)]
struct SettingsOpen(bool);

/// Public mirror of `SettingsOpen` for other modules — gameplay systems
/// (tower building, upgrades) check this to ignore clicks under the overlay.
#[derive(Resource, Default, Clone, Copy)]
pub struct UiBlocked(pub bool);

fn sync_ui_blocked(open: Res<SettingsOpen>, mut blocked: ResMut<UiBlocked>) {
    if open.is_changed() {
        blocked.0 = open.0;
    }
}

/// Graphics toggles applied to the camera / lights when `Settings` changes.
fn apply_graphics_settings(
    settings: Res<crate::resources::Settings>,
    mut commands: Commands,
    camera: Query<Entity, With<Camera3d>>,
    mut lights: Query<&mut DirectionalLight>,
) {
    if !settings.is_changed() {
        return;
    }
    if let Ok(cam) = camera.single() {
        if settings.ssao {
            commands
                .entity(cam)
                .insert(bevy::pbr::ScreenSpaceAmbientOcclusion::default());
        } else {
            commands
                .entity(cam)
                .remove::<bevy::pbr::ScreenSpaceAmbientOcclusion>();
        }
    }
    for mut light in lights.iter_mut() {
        light.shadows_enabled = settings.shadows;
    }
}

/// Custom pixel-art crosshair cursor, replacing the OS arrow. Also hides the
/// cursor while the camera is orbiting (right-drag), where a pointer makes no
/// sense — restoring it on release.
///
/// Note: `CursorIcon` is *not* a required component on the window entity
/// (only `CursorOptions` is), so the icon must be inserted by hand — the
/// joined query alone never matched and both features silently no-op'd.
fn update_cursor(
    mut windows: Query<
        (Entity, &mut bevy::window::CursorOptions, Option<&mut bevy::window::CursorIcon>),
        With<bevy::window::PrimaryWindow>,
    >,
    mouse: Res<ButtonInput<MouseButton>>,
    textures: Option<Res<Textures>>,
    mut set_icon: Local<bool>,
    mut commands: Commands,
) {
    let Ok((entity, mut cursor, icon)) = windows.single_mut() else {
        return;
    };
    // hide the OS pointer while orbiting; bring it back for UI interaction
    cursor.visible = !mouse.pressed(MouseButton::Right);

    // install the crosshair once textures exist
    if let Some(tex) = textures.as_ref() {
        if !*set_icon {
            let custom = bevy::window::CursorIcon::Custom(bevy::window::CustomCursor::Image(
                bevy::window::CustomCursorImage {
                    handle: tex.cursor_icon.clone(),
                    hotspot: (8, 8), // 16x16 art, centered tip
                    ..default()
                },
            ));
            match icon {
                Some(mut icon) => *icon = custom,
                None => {
                    commands.entity(entity).insert(custom);
                }
            }
            *set_icon = true;
        }
    }
}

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
    bp: Res<crate::world::MapBlueprint>,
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
    // roads (lane centerlines)
    for lane in bp.lanes.iter() {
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
    for (ci, cj) in bp.ponds.iter().copied() {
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

pub(crate) fn text_node(txt: String, size: f32, color: Color) -> impl Bundle {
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
            HudVisible,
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
            HudVisible,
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
            HudVisible,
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
            HudVisible,
        ))
        .with_children(|p| {
            for line in [
                "WASD move · Space jump",
                "Right-drag look · Scroll zoom",
                "1-5 pick tower · Click to build",
                "Right-click a tower to upgrade",
                "P settings · Esc deselect",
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
            HudVisible,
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
            HudVisible,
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

    // ---- damage vignette: red border flash on base hits ----
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        // base_color alpha is driven every frame in `update_hud`
        BackgroundColor(Color::srgba(0.85, 0.05, 0.05, 0.0)),
        DamageVignette,
        Pickable::IGNORE,
    ));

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

    setup_settings_panel(commands);
}

/// One settings row: `[–] label value [+]`. The label button carries the row's
/// identity; `+`/`–` carry the concrete increment/decrement actions.
fn settings_row(parent: &mut ChildSpawnerCommands, action: SettingsAction, label: &str) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(10.0),
            ..default()
        })
        .with_children(|row| {
            for (a, glyph, w) in [
                (dec_action(action), "–", 0.0),
                (action, label, 170.0),
                (inc_action(action), "+", 0.0),
            ] {
                let is_label = a == action;
                let mut btn = row.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(if is_label { 8.0 } else { 12.0 }), Val::Px(4.0)),
                        min_width: Val::Px(w),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.15, 0.2, 0.32, 0.95)),
                    SettingsButton(a),
                ));
                btn.with_children(|b| {
                    b.spawn(text_node(
                        glyph.to_string(),
                        if is_label { 14.0 } else { 18.0 },
                        if is_label { TEXT } else { ACCENT },
                    ));
                });
                // each button observes clicks with its own action value
                btn.observe(
                    move |_: On<Pointer<Click>>,
                          mut settings: ResMut<crate::resources::Settings>,
                          mut audio: ResMut<crate::audio::AudioSettings>,
                          mut open: ResMut<SettingsOpen>,
                          mut commands: Commands,
                          lib: Res<crate::audio::SoundLibrary>| {
                        apply_settings_action(&mut settings, &mut audio, &mut open, a);
                        crate::audio::play(&mut commands, &lib.ui_click, 0.5, 1.0);
                    },
                );
            }
            // live value readout
            row.spawn((text_node(String::new(), 14.0, ACCENT), SettingsValue(action)));
        });
}

/// Mutate resources for one settings action. Shared by buttons and the
/// gamepad settings navigation.
fn apply_settings_action(
    settings: &mut crate::resources::Settings,
    audio: &mut crate::audio::AudioSettings,
    open: &mut SettingsOpen,
    action: SettingsAction,
) {
    use crate::resources::Settings as S;
    match action {
        SettingsAction::SensitivityUp => {
            settings.mouse_sensitivity = S::adjust_sensitivity(settings.mouse_sensitivity, 1)
        }
        SettingsAction::SensitivityDown => {
            settings.mouse_sensitivity = S::adjust_sensitivity(settings.mouse_sensitivity, -1)
        }
        SettingsAction::ZoomUp => {
            settings.zoom_sensitivity = S::adjust_sensitivity(settings.zoom_sensitivity, 1)
        }
        SettingsAction::ZoomDown => {
            settings.zoom_sensitivity = S::adjust_sensitivity(settings.zoom_sensitivity, -1)
        }
        SettingsAction::InvertY => settings.invert_y = !settings.invert_y,
        SettingsAction::Ssao => settings.ssao = !settings.ssao,
        SettingsAction::Shadows => settings.shadows = !settings.shadows,
        SettingsAction::MasterUp => audio.master = S::adjust(audio.master, 1),
        SettingsAction::MasterDown => audio.master = S::adjust(audio.master, -1),
        SettingsAction::MusicUp => audio.music = S::adjust(audio.music, 1),
        SettingsAction::MusicDown => audio.music = S::adjust(audio.music, -1),
        SettingsAction::SfxUp => audio.sfx = S::adjust(audio.sfx, 1),
        SettingsAction::SfxDown => audio.sfx = S::adjust(audio.sfx, -1),
        SettingsAction::Close => open.0 = false,
    }
}

fn dec_action(a: SettingsAction) -> SettingsAction {
    match a {
        SettingsAction::SensitivityUp => SettingsAction::SensitivityDown,
        SettingsAction::ZoomUp => SettingsAction::ZoomDown,
        SettingsAction::MasterUp => SettingsAction::MasterDown,
        SettingsAction::MusicUp => SettingsAction::MusicDown,
        SettingsAction::SfxUp => SettingsAction::SfxDown,
        other => other,
    }
}

fn inc_action(a: SettingsAction) -> SettingsAction {
    match a {
        SettingsAction::SensitivityDown => SettingsAction::SensitivityUp,
        SettingsAction::ZoomDown => SettingsAction::ZoomUp,
        SettingsAction::MasterDown => SettingsAction::MasterUp,
        SettingsAction::MusicDown => SettingsAction::MusicUp,
        SettingsAction::SfxDown => SettingsAction::SfxUp,
        other => other,
    }
}

/// Build the settings overlay (hidden by default). Toggled with P / Start.
fn setup_settings_panel(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_direction: FlexDirection::Column,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.72)),
            Visibility::Hidden,
            SettingsPanel,
            // full-screen: blocks clicks to gameplay beneath it
            Pickable::default(),
        ))
        .with_children(|p| {
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                padding: UiRect::all(Val::Px(24.0)),
                border_radius: BorderRadius::all(Val::Px(14.0)),
                ..default()
            })
            .with_children(|card| {
                card.spawn(Node {
                    margin: UiRect::bottom(Val::Px(10.0)),
                    ..default()
                })
                .with_children(|h| {
                    h.spawn(text_node("SETTINGS".to_string(), 26.0, ACCENT));
                });
                settings_row(card, SettingsAction::SensitivityUp, "Camera speed");
                settings_row(card, SettingsAction::ZoomUp, "Zoom speed");
                settings_row(card, SettingsAction::InvertY, "Invert look Y");
                settings_row(card, SettingsAction::Ssao, "Ambient occlusion");
                settings_row(card, SettingsAction::Shadows, "Shadows");
                settings_row(card, SettingsAction::MasterUp, "Master volume");
                settings_row(card, SettingsAction::MusicUp, "Music volume");
                settings_row(card, SettingsAction::SfxUp, "SFX volume");
                card.spawn(Node {
                    margin: UiRect::top(Val::Px(14.0)),
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|foot| {
                    foot.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(22.0), Val::Px(8.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.2, 0.5, 0.35, 0.95)),
                        SettingsButton(SettingsAction::Close),
                    ))
                    .with_children(|b| {
                        b.spawn(text_node("Resume  [P]".to_string(), 15.0, TEXT));
                    })
                    .observe(
                        |_: On<Pointer<Click>>, mut open: ResMut<SettingsOpen>,
                         mut commands: Commands, lib: Res<crate::audio::SoundLibrary>| {
                            open.0 = false;
                            crate::audio::play(&mut commands, &lib.ui_confirm, 0.6, 1.0);
                        },
                    );
                });
            });
        });
}

/// Toggle settings with P (keyboard) / Start (gamepad). While open, gameplay
/// building input is suppressed in towers.rs via the same resource.
fn settings_toggle(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut open: ResMut<SettingsOpen>,
) {
    let pad_toggle = gamepads
        .iter()
        .any(|pad| pad.just_pressed(GamepadButton::Select));
    if keys.just_pressed(KeyCode::KeyP) || pad_toggle {
        open.0 = !open.0;
    }
}

/// Show/hide the panel and refresh every row's value text.
fn settings_panel_update(
    open: Res<SettingsOpen>,
    settings: Res<crate::resources::Settings>,
    audio: Res<crate::audio::AudioSettings>,
    mut panel: Single<&mut Visibility, (With<SettingsPanel>, Without<GameOverPanel>)>,
    mut values: Query<(&SettingsValue, &mut Text)>,
) {
    **panel = if open.0 {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    if !open.0 {
        return;
    }
    for (which, mut text) in values.iter_mut() {
        text.0 = match which.0 {
            SettingsAction::SensitivityUp | SettingsAction::SensitivityDown => {
                format!("{:.0}%", settings.mouse_sensitivity * 100.0)
            }
            SettingsAction::ZoomUp | SettingsAction::ZoomDown => {
                format!("{:.0}%", settings.zoom_sensitivity * 100.0)
            }
            SettingsAction::InvertY => bool_str(settings.invert_y),
            SettingsAction::Ssao => bool_str(settings.ssao),
            SettingsAction::Shadows => bool_str(settings.shadows),
            SettingsAction::MasterUp | SettingsAction::MasterDown => {
                volume_str(audio.master)
            }
            SettingsAction::MusicUp | SettingsAction::MusicDown => volume_str(audio.music),
            SettingsAction::SfxUp | SettingsAction::SfxDown => volume_str(audio.sfx),
            SettingsAction::Close => String::new(),
        };
    }
}

fn bool_str(b: bool) -> String {
    if b { "ON".into() } else { "OFF".into() }
}

fn volume_str(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}

fn update_hud(
    game: Res<Game>,
    wave_state: Res<WaveState>,
    tod: Res<TimeOfDay>,
    selected: Res<SelectedTower>,
    mut texts: Query<(&HudText, &mut Text)>,
    mut buttons: Query<(&TowerButton, &mut BackgroundColor)>,
    mut vignette: Query<
        &mut BackgroundColor,
        (With<DamageVignette>, Without<TowerButton>, Without<SettingsPanel>),
    >,
) {
    // damage vignette: flash on hit, exponential fade out
    if let Ok(mut bg) = vignette.single_mut() {
        let a = game.vignette * 0.45;
        bg.0.set_alpha(a);
    }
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

/// Decay the damage vignette; the HUD reads `game.vignette` for alpha.
fn vignette_decay(mut game: ResMut<Game>, time: Res<Time>) {
    if game.vignette > 0.0 {
        game.vignette = (game.vignette - 1.8 * time.delta_secs()).max(0.0);
    }
}

/// Hide gameplay HUD while the main menu is up; restore it in-game.
/// The game-over overlay additionally requires `game.game_over` (checked in
/// its own update), so we only flip the root visibilities here.
fn hud_visibility(
    state: Res<State<crate::menu::GameState>>,
    mut vis: Query<&mut Visibility, With<HudVisible>>,
) {
    let want = if matches!(state.get(), crate::menu::GameState::InGame) {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut v in vis.iter_mut() {
        if *v != want {
            *v = want;
        }
    }
}

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SettingsOpen>()
            .init_resource::<UiBlocked>()
            .init_resource::<crate::resources::Settings>()
            .add_systems(Startup, setup_minimap)
            .add_systems(
                Update,
                (
                    update_hud,
                    game_over_overlay,
                    tower_panel_update,
                    update_minimap,
                    settings_toggle,
                    settings_panel_update,
                    apply_graphics_settings,
                    update_cursor,
                    sync_ui_blocked,
                    vignette_decay,
                    hud_visibility,
                ),
            );
    }
}
