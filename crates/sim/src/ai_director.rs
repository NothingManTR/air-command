use crate::kinematics::{dist, normalize_or_zero};
use crate::{
    EntityId, EscalationTracker, MissileEntity, PlayerUnitEntity, SimEvent, TrackEntity,
    TrackIdentification,
};
use air_command_data::{Faction, GameData, UnitRole};

/// Spawns scheduled civilian flights along commercial ATS airways.
pub fn spawn_due_civilian_flights(
    data: &GameData,
    sim_time_s: f32,
    spawned_indices: &mut Vec<usize>,
    next_id: &mut EntityId,
    tracks: &mut Vec<TrackEntity>,
) {
    let Some(civ_def) = data.units.get("track_civilian_airliner") else {
        return;
    };

    for (idx, flight) in data.scenario.civilian_schedule.iter().enumerate() {
        if sim_time_s >= flight.spawn_time_s && !spawned_indices.contains(&idx) {
            spawned_indices.push(idx);
            let Some(airway) = data
                .theater
                .airways
                .iter()
                .find(|a| a.id == flight.airway_id)
            else {
                continue;
            };
            if airway.waypoints.len() < 2 {
                continue;
            }
            let mut wps = airway.waypoints.clone();
            if flight.reverse {
                wps.reverse();
            }
            let start = wps[0];
            let next = wps[1];
            let dir = normalize_or_zero([next[0] - start[0], next[1] - start[1]]);
            let id = *next_id;
            *next_id += 1;

            tracks.push(TrackEntity {
                id,
                unit_id: civ_def.id.clone(),
                callsign: flight.callsign.clone(),
                pos: start,
                prev_pos: start,
                vel: [dir[0] * civ_def.speed_km_s, dir[1] * civ_def.speed_km_s],
                speed_km_s: civ_def.speed_km_s,
                alt_band: civ_def.default_alt_band,
                waypoints: wps[1..].to_vec(),
                waypoint_idx: 0,
                target_hva_id: None,
                identification: TrackIdentification::Unknown,
                squawk_valid: flight.squawk_valid,
                iff_interrogated: false,
                detected_by_player: false,
                last_seen_s: -100.0,
                turns_back_on_lock: false,
                turned_back: false,
                arms_remaining: 0,
                arm_cooldown_s: 0.0,
                alive: true,
            });
        }
    }
}

/// Spawns enemy waves gated by trigger time and current Escalation tension.
pub fn spawn_due_waves(
    data: &GameData,
    sim_time_s: f32,
    tension: i32,
    triggered_waves: &mut Vec<String>,
    next_id: &mut EntityId,
    tracks: &mut Vec<TrackEntity>,
    events: &mut Vec<SimEvent>,
) {
    for wave in &data.scenario.waves {
        if triggered_waves.contains(&wave.id) {
            continue;
        }
        if sim_time_s >= wave.trigger_time_s && tension >= wave.min_tension {
            triggered_waves.push(wave.id.clone());
            events.push(SimEvent::WaveStarted {
                wave_id: wave.id.clone(),
                wave_name: wave.name.clone(),
            });

            for group in &wave.groups {
                let Some(unit_def) = data.units.get(&group.unit_id) else {
                    continue;
                };
                let Some(hva) = data
                    .theater
                    .hvas
                    .iter()
                    .find(|h| h.id == group.target_hva_id)
                else {
                    continue;
                };

                for i in 0..group.count {
                    let offset_y = ((i as f32) - (group.count as f32 - 1.0) * 0.5)
                        * (group.spread_km / (group.count.max(1) as f32));
                    let start = [group.spawn_pos[0], group.spawn_pos[1] + offset_y];
                    let dir = normalize_or_zero([hva.pos[0] - start[0], hva.pos[1] - start[1]]);
                    let id = *next_id;
                    *next_id += 1;

                    let callsign = format!("{}-{:02}", unit_def.short_code, id);
                    tracks.push(TrackEntity {
                        id,
                        unit_id: unit_def.id.clone(),
                        callsign,
                        pos: start,
                        prev_pos: start,
                        vel: [dir[0] * unit_def.speed_km_s, dir[1] * unit_def.speed_km_s],
                        speed_km_s: unit_def.speed_km_s,
                        alt_band: group.alt_band,
                        waypoints: vec![hva.pos],
                        waypoint_idx: 0,
                        target_hva_id: Some(hva.id.clone()),
                        identification: TrackIdentification::Unknown,
                        squawk_valid: false,
                        iff_interrogated: false,
                        detected_by_player: false,
                        last_seen_s: -100.0,
                        turns_back_on_lock: group.turns_back_on_lock,
                        turned_back: false,
                        arms_remaining: if unit_def.role == UnitRole::SeadStriker {
                            unit_def.max_ammo
                        } else {
                            0
                        },
                        arm_cooldown_s: 0.0,
                        alive: true,
                    });
                }
            }
        }
    }
}

/// Runs AI behavior for hostile tracks:
/// - Grey-zone probes that `turns_back_on_lock` turn around if painted by an emitting radar within 95 km (De-escalation!).
/// - SEAD strikers detect active emitting player radars and fire Kh-31P ARMs, flipping to ConfirmedHostile!
#[allow(clippy::too_many_arguments)]
pub fn step_hostile_ai(
    data: &GameData,
    units: &[PlayerUnitEntity],
    tracks: &mut [TrackEntity],
    missiles: &mut Vec<MissileEntity>,
    escalation: &mut EscalationTracker,
    next_id: &mut EntityId,
    sim_time_s: f32,
    dt_s: f32,
    events: &mut Vec<SimEvent>,
) {
    for track in tracks.iter_mut() {
        if !track.alive {
            continue;
        }
        let Some(def) = data.units.get(&track.unit_id) else {
            continue;
        };
        if def.faction != Faction::Hostile {
            continue;
        }

        // Probe deterrence turnback when painted by an active friendly radar
        if track.turns_back_on_lock && !track.turned_back {
            let painted = units
                .iter()
                .any(|u| u.alive && u.currently_emitting && dist(u.pos, track.pos) < 95.0);
            if painted && track.pos[0] < 232.0 {
                track.turned_back = true;
                let retreat = [50.0, track.pos[1]];
                track.waypoints = vec![retreat];
                track.waypoint_idx = 0;
                escalation.deterrence_turnbacks += 1;
                escalation.apply_delta(
                    data,
                    data.escalation_rules.deltas.deterrence_turnback,
                    format!("Deterrence: Probe {} turned back by radar lock", track.callsign),
                    sim_time_s,
                    events,
                );
            }
        }

        // Remove tracks that flew off map bounds cleanly
        if track.pos[0] < -20.0
            || track.pos[0] > data.theater.width_km + 20.0
            || track.pos[1] < -20.0
            || track.pos[1] > data.theater.height_km + 20.0
        {
            track.alive = false;
            continue;
        }

        // SEAD striker launches ARMs at any active emitting friendly radar within 105 km
        if def.role == UnitRole::SeadStriker && track.arms_remaining > 0 {
            track.arm_cooldown_s = (track.arm_cooldown_s - dt_s).max(0.0);
            if track.arm_cooldown_s <= 0.0 {
                let target_radar = units
                    .iter()
                    .filter(|u| u.alive && u.currently_emitting)
                    .map(|u| (u, dist(track.pos, u.pos)))
                    .filter(|(_, d)| *d <= 105.0)
                    .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

                if let Some((radar_unit, _)) = target_radar {
                    if let Some(arm_wpn) = data.weapons.get("wpn_kh31_arm") {
                        track.arms_remaining -= 1;
                        track.arm_cooldown_s = 14.0;
                        track.identification = TrackIdentification::ConfirmedHostile;

                        let dir = normalize_or_zero([
                            radar_unit.pos[0] - track.pos[0],
                            radar_unit.pos[1] - track.pos[1],
                        ]);
                        let mid = *next_id;
                        *next_id += 1;

                        missiles.push(MissileEntity {
                            id: mid,
                            weapon_id: arm_wpn.id.clone(),
                            faction: Faction::Hostile,
                            shooter_id: track.id,
                            target_track_id: None,
                            target_player_id: Some(radar_unit.id),
                            target_hva_id: None,
                            pos: track.pos,
                            prev_pos: track.pos,
                            vel: [dir[0] * arm_wpn.speed_km_s, dir[1] * arm_wpn.speed_km_s],
                            flight_time_s: 0.0,
                            pk_at_launch: arm_wpn.base_pk,
                            alive: true,
                        });

                        events.push(SimEvent::ArmInbound {
                            missile_id: mid,
                            target_callsign: radar_unit.callsign.clone(),
                        });

                        // Striker turns away after expending all ARMs
                        if track.arms_remaining == 0 {
                            track.waypoints = vec![[40.0, track.pos[1]]];
                            track.waypoint_idx = 0;
                        }
                    }
                }
            }
        }
    }
}
