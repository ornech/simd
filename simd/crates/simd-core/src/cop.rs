use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cop {
    pub turn: u32,
    pub regions: BTreeMap<String, RegionCop>,
    pub corridors: BTreeMap<String, CorridorCop>,
    pub insight: InsightCop,
    pub turn_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InsightCop {
    pub intel_quality: String,       // low|medium|high
    pub prediction_quality: String,  // low|medium|high
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionCop {
    pub pol: String, // low|contested|dominant
    pub soc: String, // calm|fragile|explosive
    pub mil: String, // low|medium|high
    pub pol_trend: String, // down|flat|up
    pub soc_trend: String,
    pub mil_trend: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorridorCop {
    pub log: String,   // fluid|strained|critical
    pub access: String // open|partial|locked
}

pub fn bin_ternary(x: f64) -> &'static str {
    if x < 0.35 { "low" } else if x < 0.65 { "medium" } else { "high" }
}
pub fn bin_influence(x: f64) -> &'static str {
    if x < 0.35 { "low" } else if x < 0.65 { "contested" } else { "dominant" }
}
pub fn bin_stability(x: f64) -> &'static str {
    if x >= 0.7 { "calm" } else if x >= 0.4 { "fragile" } else { "explosive" }
}
pub fn bin_pressure(x: f64) -> &'static str {
    if x < 0.34 { "low" } else if x < 0.67 { "medium" } else { "high" }
}
pub fn bin_logistics(util: f64) -> &'static str {
    if util < 0.65 { "fluid" } else if util < 0.9 { "strained" } else { "critical" }
}

pub fn trend(prev: f64, now: f64) -> &'static str {
    let d = now - prev;
    if d > 0.02 { "up" } else if d < -0.02 { "down" } else { "flat" }
}
