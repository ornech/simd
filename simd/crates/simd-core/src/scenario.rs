use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scenario {
    pub version: u32,
    pub meta: Meta,
    pub players: Vec<PlayerDef>,
    pub map: MapDef,
    pub initial_state: InitialState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Meta {
    pub name: String,
    pub tick_h: u32,
    pub turns: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerDef {
    pub id: String,
    pub roe: String,
    pub sensors: Vec<String>,
    pub start_budget: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapDef {
    pub regions: BTreeMap<String, RegionDef>,
    pub corridors: Vec<CorridorDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionDef {
    pub terrain: String,
    pub population_k: i64,
    pub industry_cap: f64,
    pub energy_cap: f64,
    pub logistics_hub: f64,
    pub stability: f64,
    pub legitimacy: f64
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorridorDef {
    pub from: String,
    pub to: String,
    pub r#type: String,
    pub capacity: i64,
    pub transit_h: i64,
    pub risk: f64,
    pub controllability: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitialState {
    pub influence: BTreeMap<String, BTreeMap<String, f64>>, // player -> node -> [0..1]
    pub units: BTreeMap<String, Vec<UnitPlacement>>,         // player -> units
    pub intel_quality: BTreeMap<String, f64>,                // player -> [0..1]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitPlacement {
    pub id: String,
    pub r#type: String,
    pub region: String,
    pub readiness: f64,
}

pub fn load_scenario(path: &str) -> Result<Scenario, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read scenario: {e}"))?;
    let sc: Scenario = serde_json::from_slice(&bytes).map_err(|e| format!("parse json: {e}"))?;
    Ok(sc)
}
