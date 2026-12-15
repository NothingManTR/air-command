use crate::{GameSimResource, OverlayToggles};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

#[derive(Component)]
pub struct DemMapSprite;

/// Builds a 500x500 dark-NATO topographic raster from the baked 1 km DEM grid.
pub fn spawn_dem_map_sprite(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    sim_res: Res<GameSimResource>,
) {
    let theater = &sim_res.engine.data.theater;
    let dem = &theater.dem;
    let w = dem.cols as u32;
    let h = dem.rows as u32;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);

    // Image rows in Bevy go top-to-bottom, while DEM row 0 is y=0 (bottom/south)
    for img_y in 0..h {
        let dem_row = (h - 1 - img_y) as usize;
        for col in 0..w as usize {
            let elev = dem.heights_m[dem_row * dem.cols + col];
            if elev == 0 {
                // Baltic sea: deep C2 radar navy
                rgba.extend_from_slice(&[9, 17, 29, 255]);
            } else {
                // Dark NATO land with subtle topo elevation shading (1..340m)
                let t = ((elev as f32) / 320.0).clamp(0.0, 1.0);
                let r = (22.0 + t * 28.0) as u8;
                let g = (31.0 + t * 34.0) as u8;
                let b = (36.0 + t * 26.0) as u8;
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
    }

    let image = Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    let handle = images.add(image);

    commands.spawn((
        DemMapSprite,
        Sprite {
            image: handle,
            custom_size: Some(Vec2::new(theater.width_km, theater.height_km)),
            ..default()
        },
        Transform::from_xyz(theater.width_km * 0.5, theater.height_km * 0.5, 0.0),
    ));
}

/// Draws crisp vector coastlines, 12nm ADIZ/International borders, commercial ATS airways, and HVAs.
pub fn draw_theater_vectors(
    mut gizmos: Gizmos,
    sim_res: Res<GameSimResource>,
    overlays: Res<OverlayToggles>,
) {
    let theater = &sim_res.engine.data.theater;

    // Subtle 50 km tactical reference grid
    let grid_col = Color::srgba(0.22, 0.34, 0.44, 0.16);
    for step in (0..=500).step_by(50) {
        let s = step as f32;
        gizmos.line_2d(Vec2::new(s, 0.0), Vec2::new(s, theater.height_km), grid_col);
        gizmos.line_2d(Vec2::new(0.0, s), Vec2::new(theater.width_km, s), grid_col);
    }

    // Coastlines
    let coast_col = Color::srgba(0.40, 0.62, 0.75, 0.55);
    for lm in &theater.landmasses {
        if lm.polygon.len() < 2 {
            continue;
        }
        for i in 0..lm.polygon.len() {
            let a = lm.polygon[i];
            let b = lm.polygon[(i + 1) % lm.polygon.len()];
            gizmos.line_2d(Vec2::new(a[0], a[1]), Vec2::new(b[0], b[1]), coast_col);
        }
    }

    // Borders & ADIZ
    if overlays.show_borders_and_airways {
        for border in &theater.borders {
            let col = if border.kind == "ADIZ" {
                Color::srgba(0.95, 0.72, 0.25, 0.55)
            } else {
                Color::srgba(0.90, 0.30, 0.30, 0.60)
            };
            for pair in border.points.windows(2) {
                gizmos.line_2d(
                    Vec2::new(pair[0][0], pair[0][1]),
                    Vec2::new(pair[1][0], pair[1][1]),
                    col,
                );
            }
        }

        // Commercial ATS airways
        let awy_col = Color::srgba(0.25, 0.85, 0.45, 0.35);
        for awy in &theater.airways {
            for pair in awy.waypoints.windows(2) {
                gizmos.line_2d(
                    Vec2::new(pair[0][0], pair[0][1]),
                    Vec2::new(pair[1][0], pair[1][1]),
                    awy_col,
                );
            }
        }
    }

    // Defended HVAs
    for hva in &sim_res.engine.world.hvas {
        let p = Vec2::new(hva.pos[0], hva.pos[1]);
        let ratio = (hva.hp / hva.max_hp).clamp(0.0, 1.0);
        let col = if ratio > 0.65 {
            Color::srgb(0.25, 0.78, 0.98)
        } else if ratio > 0.3 {
            Color::srgb(0.95, 0.72, 0.20)
        } else {
            Color::srgb(0.95, 0.25, 0.25)
        };
        gizmos.rect_2d(Isometry2d::from_translation(p), Vec2::splat(7.5), col);
        gizmos.circle_2d(Isometry2d::from_translation(p), 5.2, col.with_alpha(0.35));
    }
}
