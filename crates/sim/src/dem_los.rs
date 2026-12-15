use air_command_data::{AltBand, DemGrid};

/// Effective Earth radius with 4/3 atmospheric radar refraction (km).
const EFFECTIVE_EARTH_RADIUS_KM: f32 = 8_495.0;

#[inline]
pub fn sample_dem_m(dem: &DemGrid, x_km: f32, y_km: f32) -> f32 {
    if dem.cols == 0 || dem.rows == 0 || dem.cell_km <= 0.0 {
        return 0.0;
    }
    let col = ((x_km / dem.cell_km).floor() as isize).clamp(0, dem.cols as isize - 1) as usize;
    let row = ((y_km / dem.cell_km).floor() as isize).clamp(0, dem.rows as isize - 1) as usize;
    dem.heights_m[row * dem.cols + col] as f32
}

/// Computes the radar horizon distance (km) between sensor and target using 4/3-Earth refraction.
pub fn radar_horizon_km(sensor_alt_m: f32, target_alt_m: f32) -> f32 {
    let h1_km = (sensor_alt_m.max(15.0)) / 1000.0;
    let h2_km = (target_alt_m.max(15.0)) / 1000.0;
    (2.0 * EFFECTIVE_EARTH_RADIUS_KM * h1_km).sqrt()
        + (2.0 * EFFECTIVE_EARTH_RADIUS_KM * h2_km).sqrt()
}

/// Checks if line-of-sight exists from sensor to target over the 1 km DEM grid + 4/3-Earth curvature.
pub fn has_line_of_sight(
    dem: &DemGrid,
    sensor_pos: [f32; 2],
    sensor_ground_offset_m: f32,
    target_pos: [f32; 2],
    target_band: AltBand,
) -> bool {
    let dx = target_pos[0] - sensor_pos[0];
    let dy = target_pos[1] - sensor_pos[1];
    let dist_km = (dx * dx + dy * dy).sqrt();
    if dist_km < 1.0 {
        return true;
    }

    let sensor_terrain_m = sample_dem_m(dem, sensor_pos[0], sensor_pos[1]);
    let sensor_msl_m = sensor_terrain_m + sensor_ground_offset_m;

    let target_terrain_m = sample_dem_m(dem, target_pos[0], target_pos[1]);
    let target_msl_m = match target_band {
        AltBand::Low => target_terrain_m + AltBand::Low.nominal_meters(),
        AltBand::Med | AltBand::High => AltBand::Med
            .nominal_meters()
            .max(target_terrain_m + 300.0)
            .max(target_band.nominal_meters()),
    };

    // First check pure 4/3-Earth horizon limit
    let horizon = radar_horizon_km(sensor_msl_m, target_msl_m);
    if dist_km > horizon {
        return false;
    }

    // Raymarch across DEM cells (~1.5 km step) to check terrain ridge occlusion
    let step_km = (dem.cell_km * 1.5).max(1.0);
    let steps = (dist_km / step_km).ceil() as usize;
    if steps <= 2 {
        return true;
    }

    for i in 1..steps {
        let t = i as f32 / steps as f32;
        let px = sensor_pos[0] + dx * t;
        let py = sensor_pos[1] + dy * t;
        let d1 = dist_km * t;
        let d2 = dist_km * (1.0 - t);

        // Straight chord elevation minus Earth curvature bulge relative to chord
        // Bulge height at intermediate point = (d1 * d2) / (2 * R_eff) in km
        let curvature_bulge_m = ((d1 * d2) / (2.0 * EFFECTIVE_EARTH_RADIUS_KM)) * 1000.0;
        let ray_msl_m = sensor_msl_m + (target_msl_m - sensor_msl_m) * t - curvature_bulge_m;
        let terrain_m = sample_dem_m(dem, px, py);

        if terrain_m > ray_msl_m {
            return false;
        }
    }

    true
}
