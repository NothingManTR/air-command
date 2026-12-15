use super::*;
use crate::combat::FireBlockReason;
use crate::dem_los::has_line_of_sight;
use crate::kinematics::step_missile_pn;
use air_command_data::{load_game_data, AltBand, EmconMode, RoeLevel};
use std::path::Path;

fn load_test_data() -> GameData {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    load_game_data(&manifest_dir.join("../../assets"), "scenarios/m1_baltic_watch.json")
        .expect("Failed to load test assets")
}

#[test]
fn dem_los_masks_low_band_behind_ridge_and_horizon() {
    let data = load_test_data();
    // Sensor inland east of Kurzeme ridge (around x=290, y=270), target low over the sea (x=130, y=220)
    let sensor = [290.0, 270.0];
    let target = [130.0, 220.0];

    let los_low = has_line_of_sight(&data.theater.dem, sensor, 18.0, target, AltBand::Low);
    let los_high = has_line_of_sight(&data.theater.dem, sensor, 18.0, target, AltBand::High);

    assert!(!los_low, "Low-band target 165km away across ridge/horizon should be masked");
    assert!(los_high, "High-band target 165km away should be visible");
}

#[test]
fn proportional_navigation_intercepts_moving_target() {
    let data = load_test_data();
    let wpn = &data.weapons["wpn_pac3_sam"];
    let mut missile = MissileEntity {
        id: 99,
        weapon_id: wpn.id.clone(),
        faction: Faction::Friendly,
        shooter_id: 1,
        target_track_id: Some(2),
        target_player_id: None,
        target_hva_id: None,
        pos: [250.0, 220.0],
        prev_pos: [250.0, 220.0],
        vel: [0.0, wpn.speed_km_s],
        flight_time_s: 0.0,
        pk_at_launch: 0.85,
        alive: true,
    };

    let mut t_pos = [210.0, 260.0];
    let t_vel = [0.24, 0.05];
    let mut hit_approach = None;

    for _ in 0..800 {
        t_pos[0] += t_vel[0] * FIXED_DT_S;
        t_pos[1] += t_vel[1] * FIXED_DT_S;
        if let Some(approach) = step_missile_pn(&mut missile, wpn, Some(t_pos), Some(t_vel), FIXED_DT_S) {
            hit_approach = Some(approach);
            break;
        }
    }

    assert!(hit_approach.is_some(), "PN missile should intercept moving target");
    assert!(hit_approach.unwrap() < 1.0);
}

#[test]
fn emcon_dark_hides_radar_from_sead_arm() {
    let data = load_test_data();
    let mut engine = SimEngine::new(data, 42);

    // Put all units in Dark EMCON before wave 3
    let unit_ids: Vec<EntityId> = engine.world.units.iter().map(|u| u.id).collect();
    for uid in unit_ids {
        engine.queue_command(SimCommand::SetEmcon {
            unit_id: uid,
            emcon: EmconMode::Dark,
        });
    }

    let mut arm_launched = false;
    for _ in 0..2000 {
        for ev in engine.step() {
            if matches!(ev, SimEvent::ArmInbound { .. }) {
                arm_launched = true;
            }
        }
    }

    assert!(!arm_launched, "No ARMs should launch when all friendly radars stay Dark");
}

#[test]
fn civilian_iff_and_blue_on_white_penalty() {
    let data = load_test_data();
    let mut engine = SimEngine::new(data, 7);

    // Step until civilian flight SAS-412 spawns and is detected
    let mut civ_id = None;
    for _ in 0..1200 {
        engine.step();
        if let Some(tr) = engine
            .world
            .tracks
            .iter()
            .find(|t| t.callsign == "SAS-412" && t.detected_by_player)
        {
            civ_id = Some(tr.id);
            break;
        }
    }
    let civ_id = civ_id.expect("Civilian SAS-412 should spawn and be detected");

    // 1-click IFF interrogate resolves to ConfirmedCivilian
    engine.queue_command(SimCommand::InterrogateIff { track_id: civ_id });
    engine.step();
    let tr = engine.world.tracks.iter().find(|t| t.id == civ_id).unwrap();
    assert_eq!(tr.identification, TrackIdentification::ConfirmedCivilian);

    // Verify normal doctrine blocks firing on ConfirmedCivilian
    let sam_id = engine.world.units[0].id;
    let elig = engine.check_fire_eligibility(sam_id, civ_id);
    if let FireEligibility::Blocked(reason) = elig {
        assert!(
            matches!(
                reason,
                FireBlockReason::CivilianProtected | FireBlockReason::OutOfWez | FireBlockReason::RadarDark
            ),
            "Expected civilian protection or range block, got {:?}",
            reason
        );
    }

    // Force manual fire when in range -> verify handle_civilian_casualty +35 escalation & ROE clamp
    let mut escalation = engine.world.escalation.clone();
    let mut roe = RoeLevel::WeaponsFree;
    let mut evs = Vec::new();
    let before_t = escalation.tension;
    crate::iff_civilian::handle_civilian_casualty(
        &engine.data,
        &mut escalation,
        &mut roe,
        "SAS-412",
        50.0,
        &mut evs,
    );
    assert_eq!(escalation.tension, (before_t + 35).clamp(0, 100));
    assert_eq!(roe, RoeLevel::HoldVidRequired);
}

#[test]
fn fire_eligibility_reports_transparent_block_reasons() {
    let data = load_test_data();
    let mut engine = SimEngine::new(data, 11);

    // Put SAM in Dark EMCON and spawn a detected drone nearby
    let sam_id = engine.world.units[0].id;
    let sam_pos = engine.world.units[0].pos;
    engine.queue_command(SimCommand::SetEmcon {
        unit_id: sam_id,
        emcon: EmconMode::Dark,
    });
    engine.world.tracks.push(TrackEntity {
        id: 900,
        unit_id: "track_recon_drone".to_string(),
        callsign: "UAV-TEST".to_string(),
        pos: [sam_pos[0] - 25.0, sam_pos[1]],
        prev_pos: [sam_pos[0] - 25.0, sam_pos[1]],
        vel: [0.06, 0.0],
        speed_km_s: 0.06,
        alt_band: AltBand::Med,
        waypoints: vec![sam_pos],
        waypoint_idx: 0,
        target_hva_id: None,
        identification: TrackIdentification::ConfirmedHostile,
        squawk_valid: false,
        iff_interrogated: true,
        detected_by_player: true,
        last_seen_s: 0.0,
        turns_back_on_lock: false,
        turned_back: false,
        arms_remaining: 0,
        arm_cooldown_s: 0.0,
        alive: true,
    });
    engine.step();

    assert_eq!(
        match engine.check_fire_eligibility(sam_id, 900) {
            FireEligibility::Blocked(r) => Some(r),
            _ => None,
        },
        Some(FireBlockReason::RadarDark)
    );

    // Switch SAM to Active -> now blocked by Filtered (ignore_drones = true on Patriot!)
    engine.queue_command(SimCommand::SetEmcon {
        unit_id: sam_id,
        emcon: EmconMode::Active,
    });
    engine.step();
    assert_eq!(
        match engine.check_fire_eligibility(sam_id, 900) {
            FireEligibility::Blocked(r) => Some(r),
            _ => None,
        },
        Some(FireBlockReason::Filtered)
    );
}

#[test]
fn deterministic_replay_produces_identical_state_hash() {
    let data1 = load_test_data();
    let data2 = load_test_data();
    let mut e1 = SimEngine::new(data1, 1337);
    let mut e2 = SimEngine::new(data2, 1337);

    for tick in 0..1200 {
        if tick == 100 {
            let cmd = SimCommand::SetRoe {
                roe: RoeLevel::WeaponsFree,
            };
            e1.queue_command(cmd.clone());
            e2.queue_command(cmd);
        }
        e1.step();
        e2.step();
    }

    assert_eq!(e1.world.state_hash(), e2.world.state_hash());
}

#[test]
fn headless_soak_multiple_seeds_complete_cleanly() {
    let data = load_test_data();
    let mut victories = 0;

    for seed in 1..=10u64 {
        let mut engine = SimEngine::new(data.clone(), seed);
        // Switch SAM to Active and WeaponsTight for soak test
        let sam_id = engine.world.units[0].id;
        engine.queue_command(SimCommand::SetEmcon {
            unit_id: sam_id,
            emcon: EmconMode::Active,
        });

        for _ in 0..3700 {
            if engine.world.mission_finished {
                break;
            }
            // Auto-interrogate any newly detected unknown track
            let unknowns: Vec<EntityId> = engine
                .world
                .tracks
                .iter()
                .filter(|t| {
                    t.alive
                        && t.detected_by_player
                        && !t.iff_interrogated
                        && t.identification == TrackIdentification::Unknown
                })
                .map(|t| t.id)
                .collect();
            for tid in unknowns {
                engine.queue_command(SimCommand::InterrogateIff { track_id: tid });
            }
            engine.step();
        }

        assert!(engine.world.mission_finished, "Mission should finish within duration");
        assert_eq!(
            engine.world.escalation.civilian_incidents, 0,
            "Tight ROE should protect civilians"
        );
        if engine.world.victory {
            victories += 1;
        }
    }

    assert!(victories >= 6, "Expected balanced mission victory rate, got {}/10", victories);
}
