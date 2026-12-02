//! Render scale: the 3D scene renders into an offscreen image whose pixel
//! count is capped, and a full-window UI image upscales it to the screen.
//!
//! Why: on a 4K/Retina display the window is ~9 million pixels, and every
//! one of them pays for PBR lighting, shadows, fog, SSAO, bloom and FXAA —
//! the game was GPU-bound on fill rate (≈70 fps on an M1 Max, worse in the
//! browser). The voxel look survives upscaling well, and the HUD still
//! renders at full resolution on top. Works the same on desktop and web
//! (winit's web backend ignores scale-factor overrides, so this is the only
//! lever that controls the browser canvas cost too).

use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::image::ToExtents;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::window::PrimaryWindow;

/// Max pixels rendered by the 3D camera per Settings → Resolution
/// (Low / Medium / High). High ≈ 2560×1440 on desktop, ≈ 1920×1040 on web.
const PIXEL_BUDGETS: [f32; 3] = if cfg!(target_family = "wasm") {
    [0.9e6, 1.4e6, 2.0e6]
} else {
    [1.5e6, 2.5e6, 3.7e6]
};
/// Never drop below this fraction of the window resolution.
const MIN_SCALE: f32 = 0.35;

/// The offscreen image the 3D camera renders into, plus the FPS-driven
/// dynamic factor applied on top of the pixel budget.
#[derive(Resource)]
pub struct SceneTarget {
    pub image: Handle<Image>,
    /// 1.0 = full budget; drops when the frame rate can't keep up
    dynamic: f32,
    /// seconds before the dynamic factor may step back up again
    hold: f32,
}

/// The full-window UI image showing the upscaled scene.
#[derive(Component)]
struct SceneView;

/// Create the scene image, the window camera that presents it (and draws the
/// UI), and the full-window image node. Runs before the 3D camera spawns.
pub fn setup_scene_target(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let mut image = Image::new_target_texture(16, 16, TextureFormat::bevy_default(), None);
    // GPU-only contents: no CPU pixel buffer to reallocate/upload on resize,
    // and no copying the old frame over on resize (needs COPY_SRC usage —
    // the next frame redraws it anyway)
    image.data = None;
    image.copy_on_resize = false;
    image.sampler = bevy::image::ImageSampler::linear();
    let handle = images.add(image);
    commands.insert_resource(SceneTarget {
        image: handle.clone(),
        dynamic: 1.0,
        // ignore startup/loading hitches
        hold: 8.0,
    });
    // the only camera on the window: presents the scene image + all UI
    // (no MSAA: it only draws one image + the UI — a 4× MSAA target at
    // full window resolution would cost more than it renders)
    commands.spawn((Camera2d, Camera { order: 1, ..default() }, Msaa::Off));
    commands.spawn((
        ImageNode::new(handle),
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        GlobalZIndex(i32::MIN),
        bevy::picking::Pickable::IGNORE,
        SceneView,
    ));
}

/// Screen-space ambient occlusion as the game uses it: Medium quality — the
/// default (High) samples more slices per pixel for a difference that is
/// hard to see on blocky voxel geometry.
pub fn ssao() -> bevy::pbr::ScreenSpaceAmbientOcclusion {
    bevy::pbr::ScreenSpaceAmbientOcclusion {
        quality_level: bevy::pbr::ScreenSpaceAmbientOcclusionQualityLevel::Medium,
        ..default()
    }
}

/// The render target for the 3D camera.
pub fn scene_render_target(target: &SceneTarget) -> RenderTarget {
    RenderTarget::Image(ImageRenderTarget {
        handle: target.image.clone(),
        scale_factor: 1.0,
    })
}

/// Keep the scene image sized to (window × scale), and keep the 3D camera's
/// logical size equal to the window's, so cursor picking (`viewport_to_world`
/// with window cursor coordinates) works unchanged.
fn sync_scene_target(
    time: Res<Time>,
    settings: Res<crate::resources::Settings>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut target: ResMut<SceneTarget>,
    mut images: ResMut<Assets<Image>>,
    mut cameras: Query<&mut RenderTarget, With<Camera3d>>,
    mut frames: Local<u32>,
    mut acc: Local<f32>,
) {
    // dynamic factor: step down when FPS sags, creep back up when it's
    // healthy (with a hold after each drop so it doesn't oscillate)
    *frames += 1;
    *acc += time.delta_secs();
    target.hold = (target.hold - time.delta_secs()).max(0.0);
    if *acc >= 2.0 {
        let fps = *frames as f32 / *acc;
        *frames = 0;
        *acc = 0.0;
        if fps < 48.0 && target.dynamic > 0.5 && target.hold == 0.0 {
            target.dynamic = (target.dynamic - 0.1).max(0.5);
            target.hold = 15.0;
            info!("render scale: {fps:.0} fps → dynamic factor {:.2}", target.dynamic);
        } else if fps > 57.0 && target.dynamic < 1.0 && target.hold == 0.0 {
            target.dynamic = (target.dynamic + 0.05).min(1.0);
        }
    }

    let phys = Vec2::new(window.physical_width() as f32, window.physical_height() as f32).max(Vec2::ONE);
    // MYCRAFT_RENDER_MPX=<megapixels> overrides the budget (perf A/B runs)
    let pixel_budget = std::env::var("MYCRAFT_RENDER_MPX")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .map_or(PIXEL_BUDGETS[settings.resolution.min(2) as usize], |m| m * 1.0e6);
    let budget = (pixel_budget / (phys.x * phys.y)).sqrt().min(1.0);
    let scale = (budget * target.dynamic).clamp(MIN_SCALE.min(budget), 1.0);
    let size = (phys * scale).round().as_uvec2().max(UVec2::ONE);
    if images
        .get(&target.image)
        .is_some_and(|img| img.size() != size)
        && let Some(img) = images.get_mut(&target.image)
    {
        img.resize(size.to_extents());
        info!("render scale: {}×{} for a {}×{} window", size.x, size.y, phys.x, phys.y);
    }
    // image pixels per window logical pixel
    let scale_factor = size.x as f32 / window.width().max(1.0);
    for mut rt in cameras.iter_mut() {
        if let RenderTarget::Image(it) = &*rt
            && (it.scale_factor - scale_factor).abs() > 1e-4
            && let RenderTarget::Image(it) = &mut *rt
        {
            it.scale_factor = scale_factor;
        }
    }
}

pub struct RenderScalePlugin;

impl Plugin for RenderScalePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, sync_scene_target);
    }
}
