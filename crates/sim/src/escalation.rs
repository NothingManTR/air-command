use crate::SimEvent;
use air_command_data::{EscalationTierDef, GameData, RoeLevel};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EscalationLogEntry {
    pub time_s: f32,
    pub delta: i32,
    pub new_tension: i32,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EscalationTracker {
    pub tension: i32,
    pub current_tier: u8,
    pub civilian_incidents: u32,
    pub cross_border_fires: u32,
    pub deterrence_turnbacks: u32,
    pub log: Vec<EscalationLogEntry>,
}

impl EscalationTracker {
    pub fn new(data: &GameData) -> Self {
        let tension = data.scenario.initial_tension.clamp(0, 100);
        let current_tier = tier_for_tension(data, tension).level;
        Self {
            tension,
            current_tier,
            civilian_incidents: 0,
            cross_border_fires: 0,
            deterrence_turnbacks: 0,
            log: Vec::new(),
        }
    }

    pub fn current_tier_def<'a>(&self, data: &'a GameData) -> &'a EscalationTierDef {
        tier_for_tension(data, self.tension)
    }

    pub fn max_allowed_roe(&self, data: &GameData) -> RoeLevel {
        self.current_tier_def(data).max_allowed_roe
    }

    pub fn apply_delta(
        &mut self,
        data: &GameData,
        delta: i32,
        reason: impl Into<String>,
        sim_time_s: f32,
        events: &mut Vec<SimEvent>,
    ) {
        let reason = reason.into();
        let old_tier = self.current_tier;
        self.tension = (self.tension + delta).clamp(0, 100);
        let new_tier_def = tier_for_tension(data, self.tension);
        self.current_tier = new_tier_def.level;

        self.log.push(EscalationLogEntry {
            time_s: sim_time_s,
            delta,
            new_tension: self.tension,
            reason: reason.clone(),
        });

        events.push(SimEvent::EscalationChanged {
            delta,
            tension: self.tension,
            tier: self.current_tier,
            tier_name: new_tier_def.name.clone(),
            reason,
        });

        if self.current_tier != old_tier {
            events.push(SimEvent::EscalationTierShift {
                old_tier,
                new_tier: self.current_tier,
                tier_name: new_tier_def.name.clone(),
            });
        }
    }
}

pub fn tier_for_tension(data: &GameData, tension: i32) -> &EscalationTierDef {
    let t = tension.clamp(0, 100);
    data.escalation_rules
        .tiers
        .iter()
        .find(|tier| t >= tier.min_tension && t <= tier.max_tension)
        .unwrap_or(&data.escalation_rules.tiers[0])
}
