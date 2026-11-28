use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageSampler};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::prelude::*;
use rand::RngExt;

/// A tiny 16x16 pixel canvas for building pixel-art textures.
pub struct Pixels {
    pub data: Vec<u8>,
    pub size: u32,
}

impl Pixels {
    pub fn new(size: u32) -> Self {
        Self {
            data: vec![0; (size * size * 4) as usize],
            size,
        }
    }

    pub fn set(&mut self, x: u32, y: u32, c: [u8; 4]) {
        let s = self.size;
        if x < s && y < s {
            let i = ((y * s + x) * 4) as usize;
            self.data[i..i + 4].copy_from_slice(&c);
        }
    }

    /// Fill the whole canvas with a base color plus per-pixel brightness noise.
    pub fn noise_fill(&mut self, base: [u8; 4], variance: u8) {
        let mut rng = rand::rng();
        for y in 0..self.size {
            for x in 0..self.size {
                let d = rng.random_range(-(variance as i16)..=variance as i16);
                let mut c = base;
                c[0] = (c[0] as i16 + d).clamp(0, 255) as u8;
                c[1] = (c[1] as i16 + d).clamp(0, 255) as u8;
                c[2] = (c[2] as i16 + d).clamp(0, 255) as u8;
                self.set(x, y, c);
            }
        }
    }

    pub fn fill_rect(&mut self, x0: u32, y0: u32, w: u32, h: u32, c: [u8; 4]) {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                self.set(x, y, c);
            }
        }
    }

    pub fn to_image(self) -> Image {
        let s = self.size;
        let mut image = Image::new(
            Extent3d {
                width: s,
                height: s,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            self.data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        image.sampler = ImageSampler::nearest(); // crisp Minecraft pixels
        image
    }
}

/// The iconic Minecraft face: dark eyes and mouth on the creeper green.
fn creeper_face(p: &mut Pixels, size: u32) {
    p.noise_fill([32, 180, 60, 255], 18);
    let u = size / 8; // one "pixel" of the face
    let d = [20, 20, 20, 255];
    // eyes
    p.fill_rect(u, u * 2, u * 2, u * 2, d);
    p.fill_rect(u * 5, u * 2, u * 2, u * 2, d);
    // mouth
    p.fill_rect(u * 3, u * 4, u * 2, u * 3, d);
    p.fill_rect(u * 2, u * 5, u, u * 2, d);
    p.fill_rect(u * 5, u * 5, u, u * 2, d);
}

fn zombie_face(p: &mut Pixels, size: u32) {
    p.noise_fill([70, 150, 80, 255], 16);
    let u = size / 8;
    let d = [15, 15, 15, 255];
    p.fill_rect(u * 2, u * 3, u, u, d);
    p.fill_rect(u * 5, u * 3, u, u, d);
    p.fill_rect(u * 3, u * 5, u * 2, u, d);
}

fn skeleton_face(p: &mut Pixels, size: u32) {
    p.noise_fill([210, 210, 200, 255], 14);
    let u = size / 8;
    let d = [25, 25, 25, 255];
    p.fill_rect(u * 2, u * 3, u, u, d);
    p.fill_rect(u * 5, u * 3, u, u, d);
    p.fill_rect(u * 3, u * 5, u * 2, u, d);
    // nose holes
    p.set(3 * u + 1, 4 * u + 2, d);
    p.set(5 * u - 1, 4 * u + 2, d);
}

fn enderman_face(p: &mut Pixels, size: u32) {
    p.noise_fill([12, 12, 18, 255], 6);
    let u = size / 8;
    // glowing magenta slit eyes
    let m = [225, 60, 240, 255];
    p.fill_rect(u, u * 3, u * 2, u / 2 + 1, m);
    p.fill_rect(u * 5, u * 3, u * 2, u / 2 + 1, m);
}

fn tnt_side(p: &mut Pixels, size: u32) {
    p.noise_fill([190, 40, 30, 255], 16);
    let u = size / 8;
    // white band with dark "TNT" marks
    p.fill_rect(0, u * 3, size, u * 2, [235, 235, 225, 255]);
    let d = [40, 40, 40, 255];
    // T N T pixel letters
    p.fill_rect(u, u * 3 + 1, u, u, d); // T top
    p.fill_rect(u + u / 2, u * 3 + 1, u / 2, u * 4 / 3, d);
    p.fill_rect(u * 3 + u / 2, u * 3 + 1, u, u * 4 / 3, d); // N
    p.fill_rect(u * 6, u * 3 + 1, u, u, d); // T top
    p.fill_rect(u * 6 + u / 2, u * 3 + 1, u / 2, u * 4 / 3, d);
    // top and bottom fuse lines
    p.fill_rect(0, 0, size, u, [90, 90, 90, 255]);
    p.fill_rect(0, size - u, size, u, [70, 70, 70, 255]);
}

fn log_side(p: &mut Pixels, size: u32) {
    p.noise_fill([104, 78, 47, 255], 10);
    let mut rng = rand::rng();
    // vertical bark grooves
    for x in [1u32, 4, 7, 10, 13] {
        for y in 0..size {
            if rng.random_bool(0.75) {
                let c = [78u8, 58, 35, 255];
                p.set(x, y, c);
                if rng.random_bool(0.3) {
                    p.set(x + 1, y, c);
                }
            }
        }
    }
}

fn log_top(p: &mut Pixels, size: u32) {
    p.noise_fill([160, 128, 82, 255], 8);
    let c = [110u8, 85, 50, 255];
    let mid = size / 2;
    // concentric rings
    for r in [2u32, 4, 6] {
        for a in 0..64 {
            let ang = a as f32 / 64.0 * std::f32::consts::TAU;
            let x = (mid as f32 + r as f32 * ang.cos()) as u32;
            let y = (mid as f32 + r as f32 * ang.sin()) as u32;
            p.set(x, y, c);
        }
    }
}

fn cobblestone(p: &mut Pixels, size: u32) {
    p.noise_fill([120, 120, 122, 255], 12);
    let mut rng = rand::rng();
    // rounded stone cells with dark gaps
    let cells = [(0, 0, 7, 7), (8, 0, 7, 4), (8, 5, 7, 6), (0, 8, 5, 7), (6, 12, 9, 3), (6, 8, 3, 3)];
    for (cx, cy, w, h) in cells {
        for y in cy..cy + h {
            for x in cx..cx + w {
                if x >= size || y >= size {
                    continue;
                }
                let edge = x == cx || y == cy || x == cx + w - 1 || y == cy + h - 1;
                if edge {
                    p.set(x, y, [85, 85, 88, 255]);
                } else if rng.random_bool(0.12) {
                    p.set(x, y, [140, 140, 142, 255]);
                }
            }
        }
    }
}

fn leaves(p: &mut Pixels, size: u32) {
    let mut rng = rand::rng();
    for y in 0..size {
        for x in 0..size {
            let base = if rng.random_bool(0.5) {
                [42u8, 110, 40, 255]
            } else {
                [30u8, 85, 30, 255]
            };
            if rng.random_bool(0.06) {
                p.set(x, y, [18, 55, 20, 255]); // dark holes
            } else {
                p.set(x, y, base);
            }
        }
    }
}

fn planks(p: &mut Pixels, size: u32) {
    p.noise_fill([172, 136, 84, 255], 8);
    let d = [120u8, 92, 55, 255];
    let q = size / 4;
    for row in 0..4 {
        p.fill_rect(0, row * q, size, 1, d); // horizontal plank seams
        // vertical seams staggered per plank
        let vx = if row % 2 == 0 { q * 2 } else { q };
        p.fill_rect(vx, row * q, 1, q, d);
    }
}

fn emerald_icon(p: &mut Pixels) {
    let s = p.size;
    let mid = s / 2;
    let bright = [80u8, 220, 120, 255];
    let dark = [30u8, 150, 80, 255];
    let light = [190u8, 255, 210, 255];
    // diamond shape
    for y in 0..s {
        for x in 0..s {
            let dx = (x as i32 - mid as i32 + 1).abs();
            let dy = (y as i32 - mid as i32 + 1).abs();
            if dx + dy <= mid as i32 {
                let c = if dx + dy <= mid as i32 / 2 { light } else if x < mid { bright } else { dark };
                p.set(x, y, c);
            }
        }
    }
}

fn snowflake_icon(p: &mut Pixels) {
    let s = p.size;
    let c = [220u8, 240, 255, 255];
    let mid = s / 2;
    // cross + diagonals
    p.fill_rect(mid - 1, 1, 2, s - 2, c);
    p.fill_rect(1, mid - 1, s - 2, 2, c);
    for i in 2..s - 2 {
        p.set(i, i, c);
        p.set(s - 1 - i, i, c);
    }
}

fn bow_icon(p: &mut Pixels) {
    let s = p.size;
    let wood = [150u8, 105, 55, 255];
    let string = [230u8, 230, 230, 255];
    let arrow = [200u8, 170, 110, 255];
    // bow arc on the left
    for y in 2..s - 2 {
        let x = 2 + ((y as f32 - s as f32 / 2.0).powi(2) / 10.0) as u32;
        p.set(x.min(s - 1), y, wood);
        p.set((x + 1).min(s - 1), y, wood);
        p.set(s - 3, y, string); // string
    }
    // arrow
    p.fill_rect(5, s / 2 - 1, s - 9, 1, arrow);
    p.fill_rect(2, s / 2 - 1, 3, 2, [240, 240, 240, 255]);
}

fn crystal_icon(p: &mut Pixels) {
    let s = p.size;
    let mid = s / 2;
    for y in 0..s {
        for x in 0..s {
            let dx = (x as i32 - mid as i32 + 1).abs();
            let dy = (y as i32 - mid as i32 + 1).abs();
            if dx + dy <= mid as i32 {
                let glow = if dx + dy <= mid as i32 / 2 {
                    [240u8, 140, 255, 255]
                } else {
                    [140u8, 40, 200, 255]
                };
                p.set(x, y, glow);
            }
        }
    }
}

fn flame_icon(p: &mut Pixels) {
    let s = p.size;
    let mut rng = rand::rng();
    // teardrop-ish flame
    for y in 0..s {
        for x in 0..s {
            let cx = x as f32 - s as f32 / 2.0;
            let cy = (y as f32 - s as f32 * 0.6) / 1.4;
            let r = (cx * cx + cy * cy).sqrt();
            let wob = rng.random_range(0.0..2.5);
            if r + wob < s as f32 * 0.34 {
                let c = if y < s / 2 {
                    [255u8, 200, 60, 255] // yellow core up top
                } else if r < s as f32 * 0.2 {
                    [255u8, 160, 30, 255]
                } else {
                    [220u8, 80, 20, 255]
                };
                p.set(x, y, c);
            }
        }
    }
}

fn flame_texture(p: &mut Pixels, size: u32) {
    let mut rng = rand::rng();
    for y in 0..size {
        for x in 0..size {
            let cx = x as f32 - size as f32 / 2.0;
            let cy = (y as f32 - size as f32 * 0.62) / 1.3;
            let r = (cx * cx + cy * cy).sqrt() + rng.random_range(0.0..1.2);
            if r < size as f32 * 0.36 {
                let c = if r < size as f32 * 0.13 {
                    [255u8, 245, 180, 255] // white-hot center
                } else if r < size as f32 * 0.24 {
                    [255u8, 200, 60, 255] // yellow
                } else {
                    [230u8, 100, 20, 255] // orange rim
                };
                p.set(x, y, c);
            }
        }
    }
}

fn water_texture(p: &mut Pixels, size: u32) {
    let mut rng = rand::rng();
    for y in 0..size {
        for x in 0..size {
            let wave = ((x as f32 * 0.8 + y as f32 * 0.5).sin() * 0.5
                + (y as f32 * 1.3).sin() * 0.5)
                .clamp(0.0, 1.0);
            let base = 120.0 + wave * 40.0;
            let sparkle = if rng.random_bool(0.04) { 50u16 } else { 0 };
            p.set(
                x,
                y,
                [
                    (base * 0.35) as u8,
                    (base * 0.6) as u8,
                    (base as u16 + sparkle).min(255) as u8,
                    255,
                ],
            );
        }
    }
}

fn heart_icon(p: &mut Pixels) {
    let s = p.size;
    let red = [220u8, 40, 40, 255];
    let light = [255u8, 120, 120, 255];
    let q = s / 4;
    // two humps + V body, chunky pixel heart
    p.fill_rect(q / 2, q, q * 3 / 2, q * 3 / 2, red);
    p.fill_rect(q * 5 / 2, q, q * 3 / 2, q * 3 / 2, red);
    p.fill_rect(q / 2, q * 5 / 2, q * 3, q, red);
    p.fill_rect(q, q * 7 / 2, q * 2, q / 2, red);
    p.fill_rect(q * 3 / 2, q + q / 2, q / 2, q / 2, light);
}

// ---------- asset handles ----------

#[derive(Resource, Clone)]
#[allow(dead_code)]
pub struct Textures {
    // block textures
    pub grass_top: Handle<Image>,
    pub grass_side: Handle<Image>,
    pub dirt: Handle<Image>,
    pub gravel: Handle<Image>,
    pub cobble: Handle<Image>,
    pub stone: Handle<Image>,
    pub log: Handle<Image>,
    pub log_top: Handle<Image>,
    pub leaves: Handle<Image>,
    pub planks: Handle<Image>,
    pub tnt: Handle<Image>,
    pub snow: Handle<Image>,
    pub sand: Handle<Image>,
    // mob faces
    pub creeper_face: Handle<Image>,
    pub zombie_face: Handle<Image>,
    pub skeleton_face: Handle<Image>,
    pub enderman_face: Handle<Image>,
    // UI icons
    pub emerald_icon: Handle<Image>,
    pub snowflake_icon: Handle<Image>,
    pub bow_icon: Handle<Image>,
    pub crystal_icon: Handle<Image>,
    pub flame_icon: Handle<Image>,
    pub heart_icon: Handle<Image>,
    pub flame_tex: Handle<Image>,
    pub water_tex: Handle<Image>,
    pub cursor_icon: Handle<Image>,
}

// ---------- textured materials ----------

#[derive(Resource, Clone)]
#[allow(dead_code)]
pub struct BlockMats {
    pub grass: Handle<StandardMaterial>,
    pub grass_side: Handle<StandardMaterial>,
    pub dirt: Handle<StandardMaterial>,
    pub gravel: Handle<StandardMaterial>,
    pub cobble: Handle<StandardMaterial>,
    pub stone: Handle<StandardMaterial>,
    pub log: Handle<StandardMaterial>,
    pub leaves: Handle<StandardMaterial>,
    pub planks: Handle<StandardMaterial>,
    pub tnt: Handle<StandardMaterial>,
    pub snow: Handle<StandardMaterial>,
    pub flame: Handle<StandardMaterial>,
    pub water: Handle<StandardMaterial>,
    pub sand: Handle<StandardMaterial>,
    pub door: Handle<StandardMaterial>,
}

fn tex_mat(tex: &Handle<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: Some(tex.clone()),
        ..default()
    }
}

pub fn build_block_mats(
    mut commands: Commands,
    textures: Res<Textures>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let m = BlockMats {
        grass: materials.add(tex_mat(&textures.grass_top)),
        grass_side: materials.add(tex_mat(&textures.grass_side)),
        dirt: materials.add(tex_mat(&textures.dirt)),
        gravel: materials.add(tex_mat(&textures.gravel)),
        cobble: materials.add(tex_mat(&textures.cobble)),
        stone: materials.add(tex_mat(&textures.stone)),
        log: materials.add(tex_mat(&textures.log)),
        leaves: materials.add(tex_mat(&textures.leaves)),
        planks: materials.add(tex_mat(&textures.planks)),
        tnt: materials.add(tex_mat(&textures.tnt)),
        snow: materials.add(tex_mat(&textures.snow)),
        flame: materials.add(StandardMaterial {
            base_color_texture: Some(textures.flame_tex.clone()),
            emissive_texture: Some(textures.flame_tex.clone()),
            emissive: LinearRgba::rgb(3.0, 1.6, 0.5),
            ..default()
        }),
        sand: materials.add(tex_mat(&textures.sand)),
        door: materials.add(StandardMaterial {
            base_color: Color::srgb(0.35, 0.22, 0.12),
            ..default()
        }),
        water: materials.add(StandardMaterial {
            base_color_texture: Some(textures.water_tex.clone()),
            base_color: Color::srgba(0.5, 0.75, 1.0, 0.75),
            alpha_mode: AlphaMode::Blend,
            metallic: 0.4,
            perceptual_roughness: 0.15,
            ..default()
        }),
    };
    commands.insert_resource(m);
}

pub fn build_textures(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
) {
    fn mk(images: &mut Assets<Image>, f: fn(&mut Pixels, u32)) -> Handle<Image> {
        let mut p = Pixels::new(16);
        f(&mut p, 16);
        images.add(p.to_image())
    }
    fn icon(images: &mut Assets<Image>, f: fn(&mut Pixels)) -> Handle<Image> {
        let mut p = Pixels::new(16);
        f(&mut p);
        images.add(p.to_image())
    }

    let t = Textures {
        grass_top: mk(&mut images, |p, _s| p.noise_fill([98, 160, 70, 255], 14)),
        grass_side: {
            let mut p = Pixels::new(16);
            p.noise_fill([134, 96, 67, 255], 12);
            p.fill_rect(0, 0, 16, 4, [98, 160, 70, 255]);
            // jagged grass edge
            for x in 0..16 {
                let drop = (x * 7 % 3) + 1;
                p.fill_rect(x, 4, 1, drop as u32, [98, 160, 70, 255]);
            }
            images.add(p.to_image())
        },
        dirt: mk(&mut images, |p, _s| p.noise_fill([134, 96, 67, 255], 14)),
        gravel: mk(&mut images, |p, s| {
            let mut rng = rand::rng();
            for y in 0..s {
                for x in 0..s {
                    let c = match rng.random_range(0..4) {
                        0 => [150u8, 145, 140, 255],
                        1 => [120u8, 115, 112, 255],
                        2 => [168u8, 162, 155, 255],
                        _ => [105u8, 100, 96, 255],
                    };
                    p.set(x, y, c);
                }
            }
        }),
        cobble: mk(&mut images, cobblestone),
        stone: mk(&mut images, |p, _s| p.noise_fill([128, 128, 130, 255], 10)),
        log: mk(&mut images, log_side),
        log_top: mk(&mut images, log_top),
        leaves: mk(&mut images, leaves),
        planks: mk(&mut images, planks),
        tnt: mk(&mut images, tnt_side),
        snow: mk(&mut images, |p, _s| p.noise_fill([238, 242, 248, 255], 6)),
        sand: mk(&mut images, |p, _s| p.noise_fill([219, 206, 160, 255], 8)),
        creeper_face: mk(&mut images, creeper_face),
        zombie_face: mk(&mut images, zombie_face),
        skeleton_face: mk(&mut images, skeleton_face),
        enderman_face: mk(&mut images, enderman_face),
        emerald_icon: icon(&mut images, emerald_icon),
        snowflake_icon: icon(&mut images, snowflake_icon),
        bow_icon: icon(&mut images, bow_icon),
        crystal_icon: icon(&mut images, crystal_icon),
        flame_icon: icon(&mut images, flame_icon),
        heart_icon: icon(&mut images, heart_icon),
        flame_tex: mk(&mut images, flame_texture),
        water_tex: mk(&mut images, water_texture),
        cursor_icon: {
            // 16×16 crosshair: emerald ring + dot, black outline so it reads
            // on any background. Hotspot is the exact center (8,8).
            let mut p = Pixels::new(16);
            let ring = [45u8, 220, 130, 255];
            let dark = [10u8, 20, 14, 255];
            let dot = [180u8, 255, 210, 255];
            // circle (r=5 around center 8,8) with 1px black outline
            for y in 0..16u32 {
                for x in 0..16u32 {
                    let dx = x as f32 - 7.5;
                    let dy = y as f32 - 7.5;
                    let d = (dx * dx + dy * dy).sqrt();
                    if (4.2..=5.4).contains(&d) {
                        p.set(x, y, dark);
                    }
                }
            }
            for y in 0..16u32 {
                for x in 0..16u32 {
                    let dx = x as f32 - 7.5;
                    let dy = y as f32 - 7.5;
                    let d = (dx * dx + dy * dy).sqrt();
                    if d >= 4.4 && d <= 5.2 {
                        p.set(x, y, ring);
                    }
                }
            }
            // crosshair ticks at 12/3/6/9 o'clock, extending outward
            for (x, y) in [(7u32, 0), (8, 0), (7, 16), (8, 16), (0, 7), (0, 8), (16, 7), (16, 8)] {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                if (dx * dx + dy * dy).sqrt() >= 6.0 {
                    p.set(x, y, dark);
                }
            }
            for (x, y) in [(7u32, 1), (8, 1), (7, 14), (8, 14), (1, 7), (1, 8), (14, 7), (14, 8)] {
                p.set(x, y, ring);
            }
            // center dot
            p.set(7, 7, dot);
            p.set(8, 7, dot);
            p.set(7, 8, dot);
            p.set(8, 8, dot);
            images.add(p.to_image())
        },
    };
    commands.insert_resource(t);
}
