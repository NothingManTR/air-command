use crate::dem_los::has_line_of_sight;
use crate::iff_civilian::{handle_civilian_casualty, is_inside_territorial_airspace};
use crate::kinematics::{dist, normalize_or_zero};
use crate::{
    EntityId, EscalationTracker, HvaState, MissileEntity, PlayerUnitEntity, SimEvent, TrackEntity,
    TrackIdentification,
};
use air_command_data::{
    AltBand, DoctrinePreset, EmconMode, Faction, GameData, GuidanceType, RoeLevel, UnitRole,
    WeaponDef,
};
use rand::Rng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PkFactor {
    pub label: String,
    pub multiplier: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PkBreakdown {
    pub final_pk: f32,
    pub factors: Vec<PkFactor>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FireBlockReason {
    NoWeapon,
    NoAmmo,
    Reloading,
    DoctrineHold,
    RadarDark,
    NotDetected,
    OutOfWez,
    TerrainMasked,
    Filtered,
    RoeRestricted,
    VidRequired,
    CivilianProtected,
    AlreadyEngagedSls,
}

impl FireBlockReason {
    pub fn badge_text(self) -> &'static str {
        match self {
            FireBlockReason::NoWeapon => "NO WEAPON",
            FireBlockReason::NoAmmo => "NO AMMO",
            FireBlockReason::Reloading => "RELOADING",
            FireBlockReason::DoctrineHold => "DOCTRINE: HOLD",
            FireBlockReason::RadarDark => "RADAR DARK",
            FireBlockReason::NotDetected => "NO TRACK",
            FireBlockReason::OutOfWez => "OUT OF WEZ",
            FireBlockReason::TerrainMasked => "TERRAIN MASKED",
            FireBlockReason::Filtered => "FILTERED (DRONE)",
            FireBlockReason::RoeRestricted => "ROE RESTRICTED",
            FireBlockReason::VidRequired => "ROE: VID REQUIRED",
            FireBlockReason::CivilianProtected => "CIVILIAN PROTECTED",
            FireBlockReason::AlreadyEngagedSls => "SLS IN FLIGHT",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FireEligibility {
    CanFire(PkBreakdown),
    Blocked(FireBlockReason),
}

pub fn compute_pk(
    unit: &PlayerUnitEntity,
    track: &TrackEntity,
    weapon: &WeaponDef,
    distance_km: f32,
) -> PkBreakdown {
    let mut factors = Vec::new();
    let base = weapon.base_pk;
    factors.push(PkFactor {
        label: "Base".to_string(),
        multiplier: base,
    });

    // Range decay past 65% of max WEZ
    let norm_r = ((distance_km - weapon.min_range_km)
        / (weapon.max_range_km - weapon.min_range_km).max(1.0))
    .clamp(0.0, 1.0);
    let range_mod = if norm_r < 0.65 {
        1.0
    } else {
        1.0 - (norm_r - 0.65) * 0.95
    };
    factors.push(PkFactor {
        label: if range_mod >= 0.95 {
            "Range OK"
        } else {
            "Long Range"
        }
        .to_string(),
        multiplier: range_mod,
    });

    // Altitude band modifier
    let alt_mod = match track.alt_band {
        AltBand::Low => weapon.low_alt_pk_mod,
        AltBand::Med => weapon.med_alt_pk_mod,
        AltBand::High => weapon.high_alt_pk_mod,
    };
    factors.push(PkFactor {
        label: format!("Alt ({})", track.alt_band.short_tag()),
        multiplier: alt_mod,
    });

    // Target speed / maneuverability penalty for fast cruise missiles
    let speed_mod = if track.speed_km_s > 0.28 { 0.90 } else { 1.0 };
    if speed_mod < 0.99 {
        factors.push(PkFactor {
            label: "High Speed".to_string(),
            multiplier: speed_mod,
        });
    }

    let _ = unit;
    let final_pk = (base * range_mod * alt_mod * speed_mod).clamp(0.05, 0.97);
    PkBreakdown { final_pk, factors }
}

pub fn evaluate_fire_eligibility(
    data: &GameData,
    unit: &PlayerUnitEntity,
    track: &TrackEntity,
    roe: RoeLevel,
    in_flight_on_track: usize,
    manual_override: bool,
) -> FireEligibility {
    if !unit.alive || !track.alive {
        return FireEligibility::Blocked(FireBlockReason::NotDetected);
    }
    let Some(unit_def) = data.units.get(&unit.unit_id) else {
        return FireEligibility::Blocked(FireBlockReason::NoWeapon);
    };
    let Some(weapon_id) = &unit_def.weapon_id else {
        return FireEligibility::Blocked(FireBlockReason::NoWeapon);
    };
    let Some(weapon) = data.weapons.get(weapon_id) else {
        return FireEligibility::Blocked(FireBlockReason::NoWeapon);
    };
    let Some(track_def) = data.units.get(&track.unit_id) else {
        return FireEligibility::Blocked(FireBlockReason::NotDetected);
    };

    if unit.ammo == 0 {
        return FireEligibility::Blocked(FireBlockReason::NoAmmo);
    }
    if unit.reload_timer_s > 0.0 {
        return FireEligibility::Blocked(FireBlockReason::Reloading);
    }
    if !manual_override && unit.doctrine == DoctrinePreset::HoldFire {
        return FireEligibility::Blocked(FireBlockReason::DoctrineHold);
    }
    if !track.detected_by_player {
        return FireEligibility::Blocked(FireBlockReason::NotDetected);
    }
    if weapon.requires_emitter_for_launch && unit.emcon == EmconMode::Dark {
        return FireEligibility::Blocked(FireBlockReason::RadarDark);
    }

    // Target filter check (ignore drones)
    if !manual_override && unit.ignore_drones && track_def.role == UnitRole::Drone {
        return FireEligibility::Blocked(FireBlockReason::Filtered);
    }

    // WEZ range check
    let d = dist(unit.pos, track.pos);
    if d < weapon.min_range_km || d > weapon.max_range_km {
        return FireEligibility::Blocked(FireBlockReason::OutOfWez);
    }

    // Terrain / Horizon LOS check
    if !has_line_of_sight(&data.theater.dem, unit.pos, 18.0, track.pos, track.alt_band) {
        return FireEligibility::Blocked(FireBlockReason::TerrainMasked);
    }

    // ROE & Identification check
    if track.identification == TrackIdentification::ConfirmedCivilian {
        if !manual_override {
            return FireEligibility::Blocked(FireBlockReason::CivilianProtected);
        }
    }
    if !manual_override {
        match roe {
            RoeLevel::HoldVidRequired => {
                if track.identification != TrackIdentification::ConfirmedHostile {
                    return FireEligibility::Blocked(FireBlockReason::VidRequired);
                }
                if !is_inside_territorial_airspace(track.pos) {
                    return FireEligibility::Blocked(FireBlockReason::RoeRestricted);
                }
            }
            RoeLevel::WeaponsTight => {
                if track.identification != TrackIdentification::ConfirmedHostile {
                    return FireEligibility::Blocked(FireBlockReason::RoeRestricted);
                }
            }
            RoeLevel::WeaponsFree => {
                // Can fire on Unknown/Suspect/Hostile, still protects ConfirmedCivilian above
            }
        }
    }

    // Doctrine salvo / Shoot-Look-Shoot limit
    if !manual_override {
        let max_in_flight = match unit.doctrine {
            DoctrinePreset::HoldFire => 0,
            DoctrinePreset::ShootLookShoot => 1,
            DoctrinePreset::Salvo2 | DoctrinePreset::WeaponsFree => 2,
        };
        if in_flight_on_track >= max_in_flight {
            return FireEligibility::Blocked(FireBlockReason::AlreadyEngagedSls);
        }
    }

    FireEligibility::CanFire(compute_pk(unit, track, weapon, d))
}

#[allow(clippy::too_many_arguments)]
pub fn launch_friendly_missile(
    data: &GameData,
    unit: &mut PlayerUnitEntity,
    track: &TrackEntity,
    pk: &PkBreakdown,
    next_id: &mut EntityId,
    missiles: &mut Vec<MissileEntity>,
    escalation: &mut EscalationTracker,
    sim_time_s: f32,
    events: &mut Vec<SimEvent>,
) -> bool {
    let Some(unit_def) = data.units.get(&unit.unit_id) else {
        return false;
    };
    let Some(weapon_id) = &unit_def.weapon_id else {
        return false;
    };
    let Some(weapon) = data.weapons.get(weapon_id) else {
        return false;
    };

    if unit.ammo == 0 {
        return false;
    }

    unit.ammo -= 1;
    unit.reload_timer_s = weapon.reload_time_s;
    unit.active_missiles += 1;
    if weapon.requires_emitter_for_launch {
        unit.illuminating_until_s = sim_time_s + 12.0;
    }

    let dir = normalize_or_zero([track.pos[0] - unit.pos[0], track.pos[1] - unit.pos[1]]);
    let id = *next_id;
    *next_id += 1;

    missiles.push(MissileEntity {
        id,
        weapon_id: weapon.id.clone(),
        faction: Faction::Friendly,
        shooter_id: unit.id,
        target_track_id: Some(track.id),
        target_player_id: None,
        target_hva_id: None,
        pos: unit.pos,
        prev_pos: unit.pos,
        vel: [dir[0] * weapon.speed_km_s, dir[1] * weapon.speed_km_s],
        flight_time_s: 0.0,
        pk_at_launch: pk.final_pk,
        alive: true,
    });

    events.push(SimEvent::MissileLaunched {
        missile_id: id,
        shooter_callsign: unit.callsign.clone(),
        target_callsign: track.callsign.clone(),
        pk: pk.final_pk,
    });

    // Check Escalation triggers for firing cross-border or on unverified tracks
    if !is_inside_territorial_airspace(track.pos) {
        escalation.cross_border_fires += 1;
        escalation.apply_delta(
            data,
            data.escalation_rules.deltas.cross_border_fire,
            format!("Fired across ADIZ/International border at {}", track.callsign),
            sim_time_s,
            events,
        );
    } else if track.identification == TrackIdentification::Unknown
        || track.identification == TrackIdentification::Suspect
    {
        escalation.apply_delta(
            data,
            data.escalation_rules.deltas.unverified_fire,
            format!("Fired on unverified track {}", track.callsign),
            sim_time_s,
            events,
        );
    }

    true
}

#[allow(clippy::too_many_arguments)]
pub fn step_missiles_and_impacts(
    data: &GameData,
    units: &mut [PlayerUnitEntity],
    tracks: &mut [TrackEntity],
    hvas: &mut [HvaState],
    missiles: &mut Vec<MissileEntity>,
    escalation: &mut EscalationTracker,
    current_roe: &mut RoeLevel,
    rng: &mut ChaCha8Rng,
    sim_time_s: f32,
    dt_s: f32,
    events: &mut Vec<SimEvent>,
) {
    // Track how many friendly missiles remain active per shooter
    for u in units.iter_mut() {
        u.active_missiles = 0;
    }

    let mut impacts: Vec<(usize, Option<f32>)> = Vec::new();

    for (idx, m) in missiles.iter_mut().enumerate() {
        if !m.alive {
            continue;
        }
        let Some(weapon) = data.weapons.get(&m.weapon_id) else {
            m.alive = false;
            continue;
        };

        if m.flight_time_s >= weapon.max_flight_s {
            m.alive = false;
            events.push(SimEvent::InterceptResult {
                missile_id: m.id,
                hit: false,
                target_callsign: "Target".to_string(),
            });
            continue;
        }

        let (t_pos, t_vel) = if let Some(tid) = m.target_track_id {
            if let Some(t) = tracks.iter().find(|t| t.id == tid && t.alive) {
                (Some(t.pos), Some(t.vel))
            } else {
                m.alive = false;
                continue;
            }
        } else if let Some(pid) = m.target_player_id {
            if let Some(p) = units.iter().find(|u| u.id == pid && u.alive) {
                // ARMs lose lock if target radar goes Dark!
                if weapon.guidance == GuidanceType::ARM && !p.currently_emitting {
                    (None, None)
                } else {
                    (Some(p.pos), Some([0.0, 0.0]))
                }
            } else {
                m.alive = false;
                continue;
            }
        } else {
            (None, None)
        };

        if let Some(approach) = crate::kinematics::step_missile_pn(m, weapon, t_pos, t_vel, dt_s) {
            impacts.push((idx, Some(approach)));
        }
    }

    for (idx, _) in impacts {
        let m = missiles[idx].clone();
        if !missiles[idx].alive {
            continue;
        }
        missiles[idx].alive = false;

        if let Some(tid) = m.target_track_id {
            if let Some(track) = tracks.iter_mut().find(|t| t.id == tid && t.alive) {
                let roll: f32 = rng.gen();
                let hit = roll <= m.pk_at_launch;
                events.push(SimEvent::InterceptResult {
                    missile_id: m.id,
                    hit,
                    target_callsign: track.callsign.clone(),
                });
                if hit {
                    track.alive = false;
                    let is_civilian = data
                        .units
                        .get(&track.unit_id)
                        .map(|d| d.faction == Faction::Civilian)
                        .unwrap_or(false);
                    if is_civilian {
                        escalation.civilian_incidents += 1;
                        handle_civilian_casualty(
                            data,
                            escalation,
                            current_roe,
                            &track.callsign,
                            sim_time_s,
                            events,
                        );
                    } else {
                        events.push(SimEvent::TrackDestroyed {
                            track_id: track.id,
                            callsign: track.callsign.clone(),
                        });
                    }
                }
            }
        } else if let Some(pid) = m.target_player_id {
            if let Some(unit) = units.iter_mut().find(|u| u.id == pid && u.alive) {
                let roll: f32 = rng.gen();
                // Dark radar causes ARM to spoof/miss most of the time
                let effective_pk = if !unit.currently_emitting {
                    0.08
                } else {
                    m.pk_at_launch
                };
                let hit = roll <= effective_pk;
                events.push(SimEvent::InterceptResult {
                    missile_id: m.id,
                    hit,
                    target_callsign: unit.callsign.clone(),
                });
                if hit {
                    unit.alive = false;
                    events.push(SimEvent::UnitDestroyed {
                        unit_id: unit.id,
                        callsign: unit.callsign.clone(),
                    });
                }
            }
        }
    }

    // Check enemy cruise missiles / drones hitting HVAs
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
        if let Some(hva_id) = &track.target_hva_id {
            if let Some(hva) = hvas.iter_mut().find(|h| &h.id == hva_id) {
                if dist(track.pos, hva.pos) <= 3.5 {
                    let dmg = match def.role {
                        UnitRole::CruiseMissile => 34.0,
                        UnitRole::Drone => 12.0,
                        _ => 0.0,
                    };
                    if dmg > 0.0 {
                        hva.hp = (hva.hp - dmg).max(0.0);
                        track.alive = false;
                        events.push(SimEvent::HvaDamaged {
                            hva_id: hva.id.clone(),
                            hva_name: hva.name.clone(),
                            damage: dmg,
                            remaining_hp: hva.hp,
                        });
                    }
                }
            }
        }
    }

    // Recompute active missile counts
    for m in missiles.iter() {
        if m.alive && m.faction == Faction::Friendly {
            if let Some(u) = units.iter_mut().find(|u| u.id == m.shooter_id) {
                u.active_missiles += 1;
            }
        }
    }

    missiles.retain(|m| m.alive);
}
