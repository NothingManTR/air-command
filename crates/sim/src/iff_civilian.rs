use crate::{EscalationTracker, SimEvent, TrackEntity, TrackIdentification};
use air_command_data::{Faction, GameData, RoeLevel, UnitRole};

/// Performs 1-click IFF interrogation on a detected track.
/// - Valid civilian squawk -> `ConfirmedCivilian` (Green)
/// - Hostile / dark transponder -> `Suspect` (Amber) or `ConfirmedHostile` if inside restricted zone/missile
pub fn interrogate_track(
    data: &GameData,
    track: &mut TrackEntity,
    events: &mut Vec<SimEvent>,
) -> bool {
    if !track.alive || !track.detected_by_player {
        return false;
    }
    if track.iff_interrogated {
        return false;
    }
    track.iff_interrogated = true;

    let Some(def) = data.units.get(&track.unit_id) else {
        return false;
    };

    if def.faction == Faction::Civilian && track.squawk_valid {
        track.identification = TrackIdentification::ConfirmedCivilian;
    } else if def.role == UnitRole::CruiseMissile {
        track.identification = TrackIdentification::ConfirmedHostile;
    } else {
        // Dark probe / SEAD / non-squawking aircraft becomes Suspect (requires VID or ROE escalation)
        if track.identification == TrackIdentification::Unknown {
            track.identification = TrackIdentification::Suspect;
        }
    }

    events.push(SimEvent::IffResult {
        track_id: track.id,
        callsign: track.callsign.clone(),
        identification: track.identification,
    });
    true
}

/// Checks if a position is west of the Baltic ADIZ/Territorial eastern approach (x >= 205 km)
/// or inside mainland Latvia/Lithuania airspace. Used for territorial vs. international ROE/escalation checks.
pub fn is_inside_territorial_airspace(pos: [f32; 2]) -> bool {
    // Territorial coast/12nm ADIZ in our 500x500 km Baltic Shield projection sits around x >= 225 km
    // and south of Finland (y <= 460 km).
    pos[0] >= 225.0 && pos[1] <= 460.0
}

/// Applies Blue-on-White penalty if a civilian airliner is destroyed.
pub fn handle_civilian_casualty(
    data: &GameData,
    escalation: &mut EscalationTracker,
    current_roe: &mut RoeLevel,
    callsign: &str,
    sim_time_s: f32,
    events: &mut Vec<SimEvent>,
) {
    escalation.apply_delta(
        data,
        data.escalation_rules.deltas.civilian_casualty,
        format!("BLUE-ON-WHITE: Civilian airliner {} shot down!", callsign),
        sim_time_s,
        events,
    );
    // Political sanction: clamp ROE down to HoldVidRequired
    *current_roe = RoeLevel::HoldVidRequired;
    events.push(SimEvent::PoliticalSanction {
        reason: format!(
            "Civilian aircraft {} lost — ROE restricted to HOLD / VID REQUIRED",
            callsign
        ),
    });
}
