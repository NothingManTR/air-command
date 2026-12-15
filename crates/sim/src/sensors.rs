use crate::dem_los::has_line_of_sight;
use crate::kinematics::dist;
use crate::{PlayerUnitEntity, SimEvent, TrackEntity, TrackIdentification};
use air_command_data::{AltBand, EmconMode, GameData, UnitRole};

/// Computes whether a friendly sensor is currently emitting RF energy.
pub fn is_unit_emitting(unit: &PlayerUnitEntity, sim_time_s: f32) -> bool {
    if !unit.alive {
        return false;
    }
    match unit.emcon {
        EmconMode::Active => true,
        EmconMode::Dark => false,
        EmconMode::AutoBlink => {
            // If unit has active missile in flight or recently fired, illuminate; otherwise blink 4s on / 8s off
            if unit.active_missiles > 0 || unit.illuminating_until_s > sim_time_s {
                true
            } else {
                let phase = (sim_time_s + (unit.id as f32) * 2.3) % 12.0;
                phase < 4.0
            }
        }
    }
}

/// Effective sensor range for a target considering altitude band, RCS, and terrain LOS.
pub fn can_sensor_detect_track(
    data: &GameData,
    unit: &PlayerUnitEntity,
    track: &TrackEntity,
    sim_time_s: f32,
) -> bool {
    if !unit.alive || !track.alive {
        return false;
    }
    let Some(unit_def) = data.units.get(&unit.unit_id) else {
        return false;
    };
    let Some(sensor_id) = &unit_def.sensor_id else {
        return false;
    };
    let Some(sensor_def) = data.sensors.get(sensor_id) else {
        return false;
    };
    let Some(track_def) = data.units.get(&track.unit_id) else {
        return false;
    };

    if !sensor_def.is_passive && !is_unit_emitting(unit, sim_time_s) {
        return false;
    }

    let band_range = match track.alt_band {
        AltBand::Low => sensor_def.low_band_range_km,
        AltBand::Med => sensor_def.med_band_range_km,
        AltBand::High => sensor_def.high_band_range_km,
    };
    let rcs_mod = track_def.rcs.powf(0.25).clamp(0.55, 1.45);
    let eff_range_km = (band_range * rcs_mod).min(sensor_def.max_range_km * 1.15);

    let d = dist(unit.pos, track.pos);
    if d > eff_range_km {
        return false;
    }

    has_line_of_sight(&data.theater.dem, unit.pos, 18.0, track.pos, track.alt_band)
}

/// Runs datalinked sensor fusion across all player units.
/// Updates `detected_by_player`, `last_seen_s`, and auto-flags hostile acts.
pub fn update_sensors(
    data: &GameData,
    units: &mut [PlayerUnitEntity],
    tracks: &mut [TrackEntity],
    sim_time_s: f32,
    events: &mut Vec<SimEvent>,
) {
    for unit in units.iter_mut() {
        unit.currently_emitting = is_unit_emitting(unit, sim_time_s);
    }

    for track in tracks.iter_mut() {
        if !track.alive {
            continue;
        }
        let was_detected = track.detected_by_player;
        let mut seen_now = false;
        let mut closest_d = f32::MAX;

        for unit in units.iter() {
            if can_sensor_detect_track(data, unit, track, sim_time_s) {
                seen_now = true;
                let d = dist(unit.pos, track.pos);
                if d < closest_d {
                    closest_d = d;
                }
            }
        }

        if seen_now {
            track.detected_by_player = true;
            track.last_seen_s = sim_time_s;

            // Cruise missiles & SEAD firing or fast low penetrators inside 65km resolve quickly
            if let Some(def) = data.units.get(&track.unit_id) {
                if !was_detected {
                    events.push(SimEvent::TrackDetected {
                        track_id: track.id,
                        callsign: track.callsign.clone(),
                    });
                }
                if def.role == UnitRole::CruiseMissile && closest_d < 50.0 {
                    track.identification = TrackIdentification::ConfirmedHostile;
                }
            }
        } else if track.detected_by_player && (sim_time_s - track.last_seen_s) > 12.0 {
            // Track goes stale if unseen for > 12s
            track.detected_by_player = false;
        }
    }
}
