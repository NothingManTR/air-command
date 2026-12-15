pub mod ai_director;
pub mod combat;
pub mod dem_los;
pub mod escalation;
pub mod iff_civilian;
pub mod kinematics;
pub mod sensors;

use air_command_data::{
    AltBand, DoctrinePreset, EmconMode, Faction, GameData, RoeLevel,
};
use combat::{evaluate_fire_eligibility, launch_friendly_missile, step_missiles_and_impacts, FireEligibility};
use escalation::EscalationTracker;
use iff_civilian::interrogate_track;
use kinematics::step_track;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use sensors::update_sensors;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

pub type EntityId = u64;

pub const FIXED_DT_S: f32 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TrackIdentification {
    Unknown,
    Suspect,
    ConfirmedCivilian,
    ConfirmedHostile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerUnitEntity {
    pub id: EntityId,
    pub instance_id: String,
    pub unit_id: String,
    pub callsign: String,
    pub pos: [f32; 2],
    pub emcon: EmconMode,
    pub currently_emitting: bool,
    pub doctrine: DoctrinePreset,
    pub ignore_drones: bool,
    pub ammo: u32,
    pub max_ammo: u32,
    pub reload_timer_s: f32,
    pub active_missiles: u32,
    pub illuminating_until_s: f32,
    pub move_target: Option<[f32; 2]>,
    pub alive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackEntity {
    pub id: EntityId,
    pub unit_id: String,
    pub callsign: String,
    pub pos: [f32; 2],
    pub prev_pos: [f32; 2],
    pub vel: [f32; 2],
    pub speed_km_s: f32,
    pub alt_band: AltBand,
    pub waypoints: Vec<[f32; 2]>,
    pub waypoint_idx: usize,
    pub target_hva_id: Option<String>,
    pub identification: TrackIdentification,
    pub squawk_valid: bool,
    pub iff_interrogated: bool,
    pub detected_by_player: bool,
    pub last_seen_s: f32,
    pub turns_back_on_lock: bool,
    pub turned_back: bool,
    pub arms_remaining: u32,
    pub arm_cooldown_s: f32,
    pub alive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissileEntity {
    pub id: EntityId,
    pub weapon_id: String,
    pub faction: Faction,
    pub shooter_id: EntityId,
    pub target_track_id: Option<EntityId>,
    pub target_player_id: Option<EntityId>,
    pub target_hva_id: Option<String>,
    pub pos: [f32; 2],
    pub prev_pos: [f32; 2],
    pub vel: [f32; 2],
    pub flight_time_s: f32,
    pub pk_at_launch: f32,
    pub alive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HvaState {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub pos: [f32; 2],
    pub hp: f32,
    pub max_hp: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SimCommand {
    SetEmcon { unit_id: EntityId, emcon: EmconMode },
    SetDoctrine { unit_id: EntityId, doctrine: DoctrinePreset },
    SetTargetFilter { unit_id: EntityId, ignore_drones: bool },
    SetRoe { roe: RoeLevel },
    InterrogateIff { track_id: EntityId },
    ManualEngage { unit_id: EntityId, track_id: EntityId },
    RelocateUnit { unit_id: EntityId, dest: [f32; 2] },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SimEvent {
    WaveStarted { wave_id: String, wave_name: String },
    TrackDetected { track_id: EntityId, callsign: String },
    IffResult { track_id: EntityId, callsign: String, identification: TrackIdentification },
    MissileLaunched { missile_id: EntityId, shooter_callsign: String, target_callsign: String, pk: f32 },
    InterceptResult { missile_id: EntityId, hit: bool, target_callsign: String },
    ArmInbound { missile_id: EntityId, target_callsign: String },
    TrackDestroyed { track_id: EntityId, callsign: String },
    UnitDestroyed { unit_id: EntityId, callsign: String },
    HvaDamaged { hva_id: String, hva_name: String, damage: f32, remaining_hp: f32 },
    EscalationChanged { delta: i32, tension: i32, tier: u8, tier_name: String, reason: String },
    EscalationTierShift { old_tier: u8, new_tier: u8, tier_name: String },
    PoliticalSanction { reason: String },
    MissionCompleted { victory: bool },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldState {
    pub sim_time_s: f32,
    pub tick_count: u64,
    pub roe: RoeLevel,
    pub units: Vec<PlayerUnitEntity>,
    pub tracks: Vec<TrackEntity>,
    pub missiles: Vec<MissileEntity>,
    pub hvas: Vec<HvaState>,
    pub escalation: EscalationTracker,
    pub triggered_waves: Vec<String>,
    pub spawned_civilians: Vec<usize>,
    pub mission_finished: bool,
    pub victory: bool,
    pub next_id: EntityId,
}

impl WorldState {
    /// Produces a deterministic state hash for replay & soak verification.
    pub fn state_hash(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.tick_count.hash(&mut h);
        (self.roe as u8).hash(&mut h);
        self.escalation.tension.hash(&mut h);
        self.units.len().hash(&mut h);
        for u in &self.units {
            u.id.hash(&mut h);
            u.ammo.hash(&mut h);
            u.alive.hash(&mut h);
            u.pos[0].to_bits().hash(&mut h);
            u.pos[1].to_bits().hash(&mut h);
        }
        self.tracks.len().hash(&mut h);
        for t in &self.tracks {
            t.id.hash(&mut h);
            t.alive.hash(&mut h);
            (t.identification as u8).hash(&mut h);
            t.pos[0].to_bits().hash(&mut h);
            t.pos[1].to_bits().hash(&mut h);
        }
        for hva in &self.hvas {
            hva.hp.to_bits().hash(&mut h);
        }
        h.finish()
    }

    pub fn total_hva_integrity_pct(&self) -> f32 {
        let max_sum: f32 = self.hvas.iter().map(|h| h.max_hp).sum();
        if max_sum <= 0.0 {
            return 100.0;
        }
        let cur_sum: f32 = self.hvas.iter().map(|h| h.hp).sum();
        (cur_sum / max_sum) * 100.0
    }
}

pub struct SimEngine {
    pub data: GameData,
    pub world: WorldState,
    pub rng: ChaCha8Rng,
    pub pending_commands: Vec<SimCommand>,
    pub events_history: Vec<(f32, SimEvent)>,
}

impl SimEngine {
    pub fn new(data: GameData, seed: u64) -> Self {
        let mut next_id: EntityId = 1;
        let mut units = Vec::new();
        for p in &data.scenario.player_units {
            let udef = &data.units[&p.unit_id];
            let id = next_id;
            next_id += 1;
            units.push(PlayerUnitEntity {
                id,
                instance_id: p.instance_id.clone(),
                unit_id: p.unit_id.clone(),
                callsign: p.callsign.clone(),
                pos: p.pos,
                emcon: p.emcon,
                currently_emitting: p.emcon == EmconMode::Active,
                doctrine: p.doctrine,
                ignore_drones: p.ignore_drones,
                ammo: udef.max_ammo,
                max_ammo: udef.max_ammo,
                reload_timer_s: 0.0,
                active_missiles: 0,
                illuminating_until_s: -10.0,
                move_target: None,
                alive: true,
            });
        }

        let hvas = data
            .theater
            .hvas
            .iter()
            .map(|h| HvaState {
                id: h.id.clone(),
                name: h.name.clone(),
                kind: h.kind.clone(),
                pos: h.pos,
                hp: h.max_hp,
                max_hp: h.max_hp,
            })
            .collect();

        let escalation = EscalationTracker::new(&data);
        let roe = data.scenario.initial_roe;

        let world = WorldState {
            sim_time_s: 0.0,
            tick_count: 0,
            roe,
            units,
            tracks: Vec::new(),
            missiles: Vec::new(),
            hvas,
            escalation,
            triggered_waves: Vec::new(),
            spawned_civilians: Vec::new(),
            mission_finished: false,
            victory: false,
            next_id,
        };

        Self {
            data,
            world,
            rng: ChaCha8Rng::seed_from_u64(seed),
            pending_commands: Vec::new(),
            events_history: Vec::new(),
        }
    }

    pub fn queue_command(&mut self, cmd: SimCommand) {
        self.pending_commands.push(cmd);
    }

    /// Evaluates fire eligibility between a player unit and a track for UI hover tooltips.
    pub fn check_fire_eligibility(&self, unit_id: EntityId, track_id: EntityId) -> FireEligibility {
        let Some(unit) = self.world.units.iter().find(|u| u.id == unit_id) else {
            return FireEligibility::Blocked(combat::FireBlockReason::NotDetected);
        };
        let Some(track) = self.world.tracks.iter().find(|t| t.id == track_id) else {
            return FireEligibility::Blocked(combat::FireBlockReason::NotDetected);
        };
        let in_flight = self
            .world
            .missiles
            .iter()
            .filter(|m| m.alive && m.faction == Faction::Friendly && m.target_track_id == Some(track_id))
            .count();
        evaluate_fire_eligibility(&self.data, unit, track, self.world.roe, in_flight, false)
    }

    pub fn step(&mut self) -> Vec<SimEvent> {
        let mut events = Vec::new();
        if self.world.mission_finished {
            self.pending_commands.clear();
            return events;
        }

        // 1. Apply queued player commands
        let cmds = std::mem::take(&mut self.pending_commands);
        for cmd in cmds {
            self.apply_command(cmd, &mut events);
        }

        // 2. Advance clock
        self.world.tick_count += 1;
        self.world.sim_time_s = (self.world.tick_count as f32) * FIXED_DT_S;
        let t = self.world.sim_time_s;

        // 3. Spawn scheduled civilian traffic & AI Director waves
        ai_director::spawn_due_civilian_flights(
            &self.data,
            t,
            &mut self.world.spawned_civilians,
            &mut self.world.next_id,
            &mut self.world.tracks,
        );
        ai_director::spawn_due_waves(
            &self.data,
            t,
            self.world.escalation.tension,
            &mut self.world.triggered_waves,
            &mut self.world.next_id,
            &mut self.world.tracks,
            &mut events,
        );

        // 4. Move player relocating units & tick reloads
        for u in &mut self.world.units {
            if !u.alive {
                continue;
            }
            u.reload_timer_s = (u.reload_timer_s - FIXED_DT_S).max(0.0);
            if let Some(dest) = u.move_target {
                let speed = self.data.units[&u.unit_id].speed_km_s;
                let dx = dest[0] - u.pos[0];
                let dy = dest[1] - u.pos[1];
                let d = (dx * dx + dy * dy).sqrt();
                let step_d = speed * FIXED_DT_S;
                if d <= step_d.max(0.1) {
                    u.pos = dest;
                    u.move_target = None;
                } else {
                    u.pos[0] += (dx / d) * step_d;
                    u.pos[1] += (dy / d) * step_d;
                }
            }
        }

        // 5. Move airborne tracks
        for track in &mut self.world.tracks {
            step_track(track, FIXED_DT_S);
        }

        // 6. Sensor detection & track fusion
        update_sensors(
            &self.data,
            &mut self.world.units,
            &mut self.world.tracks,
            t,
            &mut events,
        );

        // 7. Hostile AI (deterrence turnbacks & SEAD ARM launches)
        ai_director::step_hostile_ai(
            &self.data,
            &self.world.units,
            &mut self.world.tracks,
            &mut self.world.missiles,
            &mut self.world.escalation,
            &mut self.world.next_id,
            t,
            FIXED_DT_S,
            &mut events,
        );

        // 8. Friendly automated engagement per doctrine/ROE
        let unit_count = self.world.units.len();
        for u_idx in 0..unit_count {
            if !self.world.units[u_idx].alive
                || self.world.units[u_idx].doctrine == DoctrinePreset::HoldFire
            {
                continue;
            }

            // Pick closest eligible track
            let mut best_target: Option<(usize, f32, combat::PkBreakdown)> = None;
            for (t_idx, track) in self.world.tracks.iter().enumerate() {
                let in_flight = self
                    .world
                    .missiles
                    .iter()
                    .filter(|m| {
                        m.alive
                            && m.faction == Faction::Friendly
                            && m.target_track_id == Some(track.id)
                    })
                    .count();
                if let FireEligibility::CanFire(pk) = evaluate_fire_eligibility(
                    &self.data,
                    &self.world.units[u_idx],
                    track,
                    self.world.roe,
                    in_flight,
                    false,
                ) {
                    let d = kinematics::dist(self.world.units[u_idx].pos, track.pos);
                    if best_target.as_ref().map(|b| d < b.1).unwrap_or(true) {
                        best_target = Some((t_idx, d, pk));
                    }
                }
            }

            if let Some((t_idx, _, pk)) = best_target {
                let track_snapshot = self.world.tracks[t_idx].clone();
                launch_friendly_missile(
                    &self.data,
                    &mut self.world.units[u_idx],
                    &track_snapshot,
                    &pk,
                    &mut self.world.next_id,
                    &mut self.world.missiles,
                    &mut self.world.escalation,
                    t,
                    &mut events,
                );
            }
        }

        // 9. Advance missiles & resolve hits/misses
        step_missiles_and_impacts(
            &self.data,
            &mut self.world.units,
            &mut self.world.tracks,
            &mut self.world.hvas,
            &mut self.world.missiles,
            &mut self.world.escalation,
            &mut self.world.roe,
            &mut self.rng,
            t,
            FIXED_DT_S,
            &mut events,
        );

        // Clean up destroyed / exited civilian tracks cleanly
        self.world.tracks.retain(|tr| {
            if !tr.alive {
                return false;
            }
            if tr.waypoints.get(tr.waypoint_idx).is_none()
                && tr.target_hva_id.is_none()
            {
                return false;
            }
            true
        });

        // 10. Check mission completion
        let all_hvas_destroyed = self.world.hvas.iter().all(|h| h.hp <= 0.0);
        if all_hvas_destroyed {
            self.world.mission_finished = true;
            self.world.victory = false;
            events.push(SimEvent::MissionCompleted { victory: false });
        } else if t >= self.data.scenario.duration_s {
            if self.world.escalation.civilian_incidents == 0 {
                self.world.escalation.apply_delta(
                    &self.data,
                    self.data.escalation_rules.deltas.clean_mission_bonus,
                    "Clean mission: zero civilian incidents",
                    t,
                    &mut events,
                );
            }
            self.world.mission_finished = true;
            self.world.victory = self.world.total_hva_integrity_pct() >= 50.0;
            events.push(SimEvent::MissionCompleted {
                victory: self.world.victory,
            });
        }

        for ev in &events {
            self.events_history.push((t, ev.clone()));
        }

        events
    }

    fn apply_command(&mut self, cmd: SimCommand, events: &mut Vec<SimEvent>) {
        let t = self.world.sim_time_s;
        match cmd {
            SimCommand::SetEmcon { unit_id, emcon } => {
                if let Some(u) = self.world.units.iter_mut().find(|u| u.id == unit_id) {
                    u.emcon = emcon;
                }
            }
            SimCommand::SetDoctrine { unit_id, doctrine } => {
                if let Some(u) = self.world.units.iter_mut().find(|u| u.id == unit_id) {
                    u.doctrine = doctrine;
                }
            }
            SimCommand::SetTargetFilter {
                unit_id,
                ignore_drones,
            } => {
                if let Some(u) = self.world.units.iter_mut().find(|u| u.id == unit_id) {
                    u.ignore_drones = ignore_drones;
                }
            }
            SimCommand::SetRoe { roe } => {
                let max_roe = self.world.escalation.max_allowed_roe(&self.data);
                if roe == RoeLevel::WeaponsFree && max_roe < RoeLevel::WeaponsFree {
                    self.world.escalation.apply_delta(
                        &self.data,
                        self.data.escalation_rules.deltas.premature_weapons_free,
                        "Premature WEAPONS FREE posture authorized",
                        t,
                        events,
                    );
                }
                self.world.roe = roe;
            }
            SimCommand::InterrogateIff { track_id } => {
                if let Some(tr) = self.world.tracks.iter_mut().find(|tr| tr.id == track_id) {
                    interrogate_track(&self.data, tr, events);
                }
            }
            SimCommand::ManualEngage { unit_id, track_id } => {
                let u_idx = self.world.units.iter().position(|u| u.id == unit_id);
                let t_idx = self.world.tracks.iter().position(|tr| tr.id == track_id);
                if let (Some(ui), Some(ti)) = (u_idx, t_idx) {
                    let in_flight = self
                        .world
                        .missiles
                        .iter()
                        .filter(|m| {
                            m.alive
                                && m.faction == Faction::Friendly
                                && m.target_track_id == Some(track_id)
                        })
                        .count();
                    if let FireEligibility::CanFire(pk) = evaluate_fire_eligibility(
                        &self.data,
                        &self.world.units[ui],
                        &self.world.tracks[ti],
                        self.world.roe,
                        in_flight,
                        true,
                    ) {
                        let track_snap = self.world.tracks[ti].clone();
                        launch_friendly_missile(
                            &self.data,
                            &mut self.world.units[ui],
                            &track_snap,
                            &pk,
                            &mut self.world.next_id,
                            &mut self.world.missiles,
                            &mut self.world.escalation,
                            t,
                            events,
                        );
                    }
                }
            }
            SimCommand::RelocateUnit { unit_id, dest } => {
                if let Some(u) = self.world.units.iter_mut().find(|u| u.id == unit_id) {
                    u.move_target = Some([
                        dest[0].clamp(5.0, self.data.theater.width_km - 5.0),
                        dest[1].clamp(5.0, self.data.theater.height_km - 5.0),
                    ]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
