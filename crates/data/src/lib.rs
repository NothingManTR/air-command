use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DataError {
    #[error("IO error reading {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("JSON parse error in {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("Validation error: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Faction {
    Friendly,
    Hostile,
    Civilian,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitRole {
    LongRangeSam,
    Shorad,
    MobileRadar,
    CivilianAirliner,
    Drone,
    CruiseMissile,
    SeadStriker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NatoSymbolKind {
    AirDefenseLongRange,
    AirDefenseShortRange,
    RadarStation,
    CivilianFixedWing,
    HostileUnmanned,
    HostileMissile,
    HostileFighter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AltBand {
    Low,
    Med,
    High,
}

impl AltBand {
    pub fn nominal_meters(self) -> f32 {
        match self {
            AltBand::Low => 120.0,
            AltBand::Med => 3_500.0,
            AltBand::High => 10_500.0,
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            AltBand::Low => "L",
            AltBand::Med => "M",
            AltBand::High => "H",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EmconMode {
    Active,
    Dark,
    AutoBlink,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DoctrinePreset {
    HoldFire,
    ShootLookShoot,
    Salvo2,
    WeaponsFree,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RoeLevel {
    HoldVidRequired,
    WeaponsTight,
    WeaponsFree,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GuidanceType {
    ARH,
    SARH,
    IR,
    ARM,
    #[serde(rename = "INS_TERCOM")]
    InsTercom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensorDef {
    pub id: String,
    pub name: String,
    pub plain_label: String,
    pub max_range_km: f32,
    pub low_band_range_km: f32,
    pub med_band_range_km: f32,
    pub high_band_range_km: f32,
    pub rf_emit_power: f32,
    pub esm_detectable_km: f32,
    pub eccm_resistance: f32,
    pub is_passive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeaponDef {
    pub id: String,
    pub name: String,
    pub plain_label: String,
    pub min_range_km: f32,
    pub max_range_km: f32,
    pub speed_km_s: f32,
    pub burn_time_s: f32,
    pub max_flight_s: f32,
    pub pn_gain: f32,
    pub base_pk: f32,
    pub guidance: GuidanceType,
    pub reload_time_s: f32,
    pub low_alt_pk_mod: f32,
    pub med_alt_pk_mod: f32,
    pub high_alt_pk_mod: f32,
    pub requires_emitter_for_launch: bool,
    pub can_target_missiles: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitDef {
    pub id: String,
    pub name: String,
    pub short_code: String,
    pub plain_label: String,
    pub faction: Faction,
    pub role: UnitRole,
    pub nato_symbol: NatoSymbolKind,
    pub sensor_id: Option<String>,
    pub weapon_id: Option<String>,
    pub max_ammo: u32,
    pub speed_km_s: f32,
    pub rcs: f32,
    pub default_alt_band: AltBand,
    pub cost_value: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EscalationTierDef {
    pub level: u8,
    pub name: String,
    pub min_tension: i32,
    pub max_tension: i32,
    pub max_allowed_roe: RoeLevel,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EscalationDeltas {
    pub civilian_casualty: i32,
    pub cross_border_fire: i32,
    pub unverified_fire: i32,
    pub premature_weapons_free: i32,
    pub deterrence_turnback: i32,
    pub clean_intercept_no_civil_incident: i32,
    pub clean_mission_bonus: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EscalationRulesDef {
    pub initial_tension: i32,
    pub tiers: Vec<EscalationTierDef>,
    pub deltas: EscalationDeltas,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LandmassDef {
    pub name: String,
    pub polygon: Vec<[f32; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BorderDef {
    pub name: String,
    pub kind: String,
    pub points: Vec<[f32; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AirwayDef {
    pub id: String,
    pub name: String,
    pub width_km: f32,
    pub waypoints: Vec<[f32; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HvaDef {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub pos: [f32; 2],
    pub max_hp: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemGrid {
    pub cols: usize,
    pub rows: usize,
    pub cell_km: f32,
    pub heights_m: Vec<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TheaterDef {
    pub id: String,
    pub name: String,
    pub width_km: f32,
    pub height_km: f32,
    pub landmasses: Vec<LandmassDef>,
    pub borders: Vec<BorderDef>,
    pub airways: Vec<AirwayDef>,
    pub hvas: Vec<HvaDef>,
    pub dem: DemGrid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerUnitSpawn {
    pub instance_id: String,
    pub unit_id: String,
    pub callsign: String,
    pub pos: [f32; 2],
    pub emcon: EmconMode,
    pub doctrine: DoctrinePreset,
    pub ignore_drones: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CivilianFlightSpawn {
    pub spawn_time_s: f32,
    pub airway_id: String,
    pub callsign: String,
    pub reverse: bool,
    pub squawk_valid: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaveGroupDef {
    pub unit_id: String,
    pub count: u32,
    pub spawn_pos: [f32; 2],
    pub target_hva_id: String,
    pub alt_band: AltBand,
    pub spread_km: f32,
    pub turns_back_on_lock: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaveDef {
    pub id: String,
    pub name: String,
    pub trigger_time_s: f32,
    pub min_tension: i32,
    pub groups: Vec<WaveGroupDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioDef {
    pub id: String,
    pub title: String,
    pub theater_id: String,
    pub briefing: String,
    pub duration_s: f32,
    pub initial_tension: i32,
    pub initial_roe: RoeLevel,
    pub player_units: Vec<PlayerUnitSpawn>,
    pub civilian_schedule: Vec<CivilianFlightSpawn>,
    pub waves: Vec<WaveDef>,
}

#[derive(Debug, Clone)]
pub struct GameData {
    pub sensors: HashMap<String, SensorDef>,
    pub weapons: HashMap<String, WeaponDef>,
    pub units: HashMap<String, UnitDef>,
    pub escalation_rules: EscalationRulesDef,
    pub theater: TheaterDef,
    pub scenario: ScenarioDef,
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, DataError> {
    let raw = fs::read_to_string(path).map_err(|source| DataError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_str(&raw).map_err(|source| DataError::Json {
        path: path.to_path_buf(),
        source,
    })
}

pub fn load_game_data(assets_root: &Path, scenario_rel: &str) -> Result<GameData, DataError> {
    let sensors_vec: Vec<SensorDef> = read_json(&assets_root.join("data/sensors.json"))?;
    let weapons_vec: Vec<WeaponDef> = read_json(&assets_root.join("data/weapons.json"))?;
    let units_vec: Vec<UnitDef> = read_json(&assets_root.join("data/units.json"))?;
    let escalation_rules: EscalationRulesDef =
        read_json(&assets_root.join("data/escalation_rules.json"))?;
    let scenario: ScenarioDef = read_json(&assets_root.join("data").join(scenario_rel))?;
    let theater_path = assets_root
        .join("maps")
        .join(&scenario.theater_id)
        .join("theater.json");
    let theater: TheaterDef = read_json(&theater_path)?;

    let sensors = sensors_vec.into_iter().map(|s| (s.id.clone(), s)).collect();
    let weapons = weapons_vec.into_iter().map(|w| (w.id.clone(), w)).collect();
    let units = units_vec.into_iter().map(|u| (u.id.clone(), u)).collect();

    let data = GameData {
        sensors,
        weapons,
        units,
        escalation_rules,
        theater,
        scenario,
    };
    data.validate()?;
    Ok(data)
}

impl GameData {
    pub fn validate(&self) -> Result<(), DataError> {
        for unit in self.units.values() {
            if let Some(sid) = &unit.sensor_id {
                if !self.sensors.contains_key(sid) {
                    return Err(DataError::Validation(format!(
                        "Unit '{}' references unknown sensor '{}'",
                        unit.id, sid
                    )));
                }
            }
            if let Some(wid) = &unit.weapon_id {
                if !self.weapons.contains_key(wid) {
                    return Err(DataError::Validation(format!(
                        "Unit '{}' references unknown weapon '{}'",
                        unit.id, wid
                    )));
                }
            }
        }

        if self.theater.dem.heights_m.len() != self.theater.dem.cols * self.theater.dem.rows {
            return Err(DataError::Validation(format!(
                "DEM heights length {} != {} * {}",
                self.theater.dem.heights_m.len(),
                self.theater.dem.cols,
                self.theater.dem.rows
            )));
        }

        let airway_ids: HashSet<&str> = self.theater.airways.iter().map(|a| a.id.as_str()).collect();
        let hva_ids: HashSet<&str> = self.theater.hvas.iter().map(|h| h.id.as_str()).collect();

        for p in &self.scenario.player_units {
            if !self.units.contains_key(&p.unit_id) {
                return Err(DataError::Validation(format!(
                    "Scenario player unit '{}' references unknown unit '{}'",
                    p.instance_id, p.unit_id
                )));
            }
        }
        for c in &self.scenario.civilian_schedule {
            if !airway_ids.contains(c.airway_id.as_str()) {
                return Err(DataError::Validation(format!(
                    "Civilian flight '{}' references unknown airway '{}'",
                    c.callsign, c.airway_id
                )));
            }
        }
        for w in &self.scenario.waves {
            for g in &w.groups {
                if !self.units.contains_key(&g.unit_id) {
                    return Err(DataError::Validation(format!(
                        "Wave '{}' references unknown unit '{}'",
                        w.id, g.unit_id
                    )));
                }
                if !hva_ids.contains(g.target_hva_id.as_str()) {
                    return Err(DataError::Validation(format!(
                        "Wave '{}' references unknown HVA '{}'",
                        w.id, g.target_hva_id
                    )));
                }
            }
        }

        // Check escalation coverage 0..=100
        for t in 0..=100 {
            let covered = self
                .escalation_rules
                .tiers
                .iter()
                .any(|tier| t >= tier.min_tension && t <= tier.max_tension);
            if !covered {
                return Err(DataError::Validation(format!(
                    "Escalation tension {} is not covered by any tier",
                    t
                )));
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests;
