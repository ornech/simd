use crate::{cop, hash, orders::{Order, Means, Layer, Intensity}, scenario::Scenario};
use rand_chacha::ChaCha8Rng;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameState {
    pub turn: u32,
    pub seed: u64,
    pub scenario_name: String,

    pub influence: BTreeMap<String, BTreeMap<String, f64>>, // player -> node -> [0..1]
    pub stability: BTreeMap<String, f64>,                   // node -> [0..1]

    pub units_in_region: BTreeMap<String, BTreeSet<String>>, // node -> set(unit_id)
    pub corridor_used: BTreeMap<String, i64>,                // corridor_id -> used

    pub intel_quality: BTreeMap<String, f64>,               // player -> [0..1]

    // pour tendances (t-1)
    pub prev_influence: BTreeMap<String, BTreeMap<String, f64>>,
    pub prev_stability: BTreeMap<String, f64>,
    pub prev_pressure: BTreeMap<String, f64>,
}

#[derive(Debug, Clone)]
pub struct Engine {
    pub sc: Scenario,
    pub st: GameState,
    rng: ChaCha8Rng,
}

#[derive(Debug, thiserror::Error)]
pub enum SimError {
    #[error("unknown region: {0}")]
    UnknownRegion(String),
    #[error("invalid order turn: expected {expected}, got {got}")]
    TurnMismatch { expected: u32, got: u32 },
    #[error("invalid combo means/layer: {means:?}/{layer:?}")]
    InvalidCombo { means: Means, layer: Layer },
}

fn corridor_id(a: &str, b: &str) -> String {
    if a <= b { format!("{a}-{b}") } else { format!("{b}-{a}") }
}

fn clamp01(x: f64) -> f64 { if x < 0.0 { 0.0 } else if x > 1.0 { 1.0 } else { x } }

fn hash_player(pid: &str) -> u64 {
    let h = blake3::hash(pid.as_bytes());
    let mut b = [0u8; 8];
    b.copy_from_slice(&h.as_bytes()[0..8]);
    u64::from_le_bytes(b)
}

impl Engine {
    pub fn new(sc: Scenario, seed: u64) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);

        let mut stability = BTreeMap::new();
        for (nid, r) in sc.map.regions.iter() {
            stability.insert(nid.clone(), clamp01(r.stability));
        }

        let mut units_in_region: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (_pid, ups) in sc.initial_state.units.iter() {
            for u in ups {
                units_in_region.entry(u.region.clone()).or_default().insert(u.id.clone());
            }
        }

        let mut corridor_used = BTreeMap::new();
        for c in sc.map.corridors.iter() {
            corridor_used.insert(corridor_id(&c.from, &c.to), 0);
        }

        let influence = sc.initial_state.influence.clone();
        let intel_quality = sc.initial_state.intel_quality.clone();

        let _ = rng.gen::<u32>(); // consume deterministic

        let st = GameState {
            turn: 0,
            seed,
            scenario_name: sc.meta.name.clone(),
            influence: influence.clone(),
            stability: stability.clone(),
            units_in_region,
            corridor_used,
            intel_quality,
            prev_influence: influence,
            prev_stability: stability,
            prev_pressure: BTreeMap::new(),
        };

        Self { sc, st, rng }
    }

    fn is_valid_combo(means: &Means, layer: &Layer) -> bool {
        match (means, layer) {
            // FORCE : MIL/LOG/SOC/POL
            (Means::FORCE, Layer::MIL) => true,
            (Means::FORCE, Layer::LOG) => true,
            (Means::FORCE, Layer::SOC) => true,
            (Means::FORCE, Layer::POL) => true,

            // CYBER : LOG/MIL/INT
            (Means::CYBER, Layer::LOG) => true,
            (Means::CYBER, Layer::MIL) => true,
            (Means::CYBER, Layer::INT) => true,

            // INFO : SOC/POL/INT
            (Means::INFO, Layer::SOC) => true,
            (Means::INFO, Layer::POL) => true,
            (Means::INFO, Layer::INT) => true,

            // ECO : LOG/POL/SOC
            (Means::ECO, Layer::LOG) => true,
            (Means::ECO, Layer::POL) => true,
            (Means::ECO, Layer::SOC) => true,

            // INST : POL/LOG
            (Means::INST, Layer::POL) => true,
            (Means::INST, Layer::LOG) => true,

            _ => false,
        }
    }

    pub fn validate_order(&self, turn: u32, o: &Order) -> Result<(), SimError> {
        if turn != self.st.turn {
            return Err(SimError::TurnMismatch { expected: self.st.turn, got: turn });
        }
        match o {
            Order::ApplyMeans { region, means, layer, .. } => {
                if !self.sc.map.regions.contains_key(region) {
                    return Err(SimError::UnknownRegion(region.clone()));
                }
                if !Self::is_valid_combo(means, layer) {
                    return Err(SimError::InvalidCombo { means: means.clone(), layer: layer.clone() });
                }
            }
            Order::DeployForce { region, .. } => {
                if !self.sc.map.regions.contains_key(region) {
                    return Err(SimError::UnknownRegion(region.clone()));
                }
            }
        }
        Ok(())
    }

    fn intensity_scale(i: &Intensity) -> f64 {
        match i { Intensity::Low => 0.04, Intensity::Medium => 0.08, Intensity::High => 0.12 }
    }

    // Modèle A (diffusion décroissante) : l’influence/stabilité diffuse légèrement vers les voisins à chaque tour.
    fn diffuse(&mut self) {
        // voisinage via corridors
        let mut neigh: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for c in self.sc.map.corridors.iter() {
            neigh.entry(c.from.clone()).or_default().push(c.to.clone());
            neigh.entry(c.to.clone()).or_default().push(c.from.clone());
        }

        // diffusion stabilité (SOC proxy)
        let old = self.st.stability.clone();
        for (n, s) in old.iter() {
            let ns = neigh.get(n).cloned().unwrap_or_default();
            if ns.is_empty() { continue; }
            let mut acc = 0.0;
            for v in ns.iter() { acc += old.get(v).copied().unwrap_or(*s); }
            let avg = acc / (ns.len() as f64);
            // tirage léger vers la moyenne locale
            let blended = (0.92 * (*s)) + (0.08 * avg);
            self.st.stability.insert(n.clone(), clamp01(blended));
        }

        // diffusion influence : pour chaque joueur, influence locale tire légèrement vers moyenne des voisins
        let players: Vec<String> = self.st.influence.keys().cloned().collect();
        for pid in players {
            let oldp = self.st.influence.get(&pid).cloned().unwrap_or_default();
            let mut newp = oldp.clone();
            for node in self.sc.map.regions.keys() {
                let cur = oldp.get(node).copied().unwrap_or(0.0);
                let ns = neigh.get(node).cloned().unwrap_or_default();
                if ns.is_empty() { continue; }
                let mut acc = 0.0;
                for v in ns.iter() { acc += oldp.get(v).copied().unwrap_or(0.0); }
                let avg = acc / (ns.len() as f64);
                let blended = (0.90 * cur) + (0.10 * avg);
                newp.insert(node.clone(), clamp01(blended));
            }
            self.st.influence.insert(pid, newp);
        }
    }

    pub fn apply_orders(&mut self, player_id: &str, turn: u32, orders: &[Order]) -> Result<(), SimError> {
        for o in orders {
            self.validate_order(turn, o)?;
            match o {
                Order::ApplyMeans { region, means, layer, intensity } => {
                    let k = Self::intensity_scale(intensity);

                    match (means, layer) {
                        (Means::INFO, Layer::SOC) => {
                            let s = self.st.stability.get(region).copied().unwrap_or(0.6);
                            self.st.stability.insert(region.clone(), clamp01(s - k));
                        }
                        (Means::INFO, Layer::POL) => {
                            let pmap = self.st.influence.entry(player_id.to_string()).or_default();
                            let v = pmap.get(region).copied().unwrap_or(0.0);
                            pmap.insert(region.clone(), clamp01(v + k));
                        }
                        (Means::INFO, Layer::INT) => {
                            let q = self.st.intel_quality.get(player_id).copied().unwrap_or(0.5);
                            self.st.intel_quality.insert(player_id.to_string(), clamp01(q - k * 0.5));
                        }

                        (Means::CYBER, Layer::LOG) => {
                            for c in self.sc.map.corridors.iter() {
                                if c.from == *region || c.to == *region {
                                    let cid = corridor_id(&c.from, &c.to);
                                    let used = self.st.corridor_used.get(&cid).copied().unwrap_or(0);
                                    self.st.corridor_used.insert(cid, used + (k * 200.0) as i64);
                                }
                            }
                        }
                        (Means::CYBER, Layer::MIL) => {
                            let s = self.st.stability.get(region).copied().unwrap_or(0.6);
                            self.st.stability.insert(region.clone(), clamp01(s - k * 0.4));
                        }
                        (Means::CYBER, Layer::INT) => {
                            let q = self.st.intel_quality.get(player_id).copied().unwrap_or(0.5);
                            self.st.intel_quality.insert(player_id.to_string(), clamp01(q - k));
                        }

                        (Means::ECO, Layer::LOG) => {
                            for c in self.sc.map.corridors.iter() {
                                if c.from == *region || c.to == *region {
                                    let cid = corridor_id(&c.from, &c.to);
                                    let used = self.st.corridor_used.get(&cid).copied().unwrap_or(0);
                                    self.st.corridor_used.insert(cid, used + (k * 160.0) as i64);
                                }
                            }
                        }
                        (Means::ECO, Layer::POL) => {
                            let pmap = self.st.influence.entry(player_id.to_string()).or_default();
                            let v = pmap.get(region).copied().unwrap_or(0.0);
                            pmap.insert(region.clone(), clamp01(v + k * 0.6));
                        }
                        (Means::ECO, Layer::SOC) => {
                            let s = self.st.stability.get(region).copied().unwrap_or(0.6);
                            self.st.stability.insert(region.clone(), clamp01(s - k * 0.6));
                        }

                        (Means::INST, Layer::POL) => {
                            let pmap = self.st.influence.entry(player_id.to_string()).or_default();
                            let v = pmap.get(region).copied().unwrap_or(0.0);
                            pmap.insert(region.clone(), clamp01(v + k * 0.5));
                        }
                        (Means::INST, Layer::LOG) => {
                            for c in self.sc.map.corridors.iter() {
                                if c.from == *region || c.to == *region {
                                    let cid = corridor_id(&c.from, &c.to);
                                    let used = self.st.corridor_used.get(&cid).copied().unwrap_or(0);
                                    self.st.corridor_used.insert(cid, (used - (k * 120.0) as i64).max(0));
                                }
                            }
                        }

                        (Means::FORCE, Layer::MIL) => {
                            let uid = format!("{player_id}_FORCE_T{turn}_{region}");
                            self.st.units_in_region.entry(region.clone()).or_default().insert(uid);
                            let s = self.st.stability.get(region).copied().unwrap_or(0.6);
                            self.st.stability.insert(region.clone(), clamp01(s - k * 0.8));
                        }
                        (Means::FORCE, Layer::LOG) => {
                            for c in self.sc.map.corridors.iter() {
                                if c.from == *region || c.to == *region {
                                    let cid = corridor_id(&c.from, &c.to);
                                    let used = self.st.corridor_used.get(&cid).copied().unwrap_or(0);
                                    self.st.corridor_used.insert(cid, used + (k * 240.0) as i64);
                                }
                            }
                        }
                        (Means::FORCE, Layer::SOC) => {
                            let s = self.st.stability.get(region).copied().unwrap_or(0.6);
                            self.st.stability.insert(region.clone(), clamp01(s - k));
                        }
                        (Means::FORCE, Layer::POL) => {
                            let pmap = self.st.influence.entry(player_id.to_string()).or_default();
                            let v = pmap.get(region).copied().unwrap_or(0.0);
                            pmap.insert(region.clone(), clamp01(v + k * 0.3));
                        }

                        _ => {} // déjà filtré par validate_order
                    }
                }
                Order::DeployForce { region, unit } => {
                    let uid = format!("{player_id}_{unit}_T{turn}_{region}");
                    self.st.units_in_region.entry(region.clone()).or_default().insert(uid);
                    let s = self.st.stability.get(region).copied().unwrap_or(0.5);
                    self.st.stability.insert(region.clone(), clamp01(s - 0.05));
                }
            }
        }
        Ok(())
    }

    pub fn advance_turn(&mut self) {
        // snapshot pour tendances (t-1)
        self.st.prev_influence = self.st.influence.clone();
        self.st.prev_stability = self.st.stability.clone();

        // pression précédente (presence unité) pour trend MIL
        self.st.prev_pressure.clear();
        for (nid, _r) in self.sc.map.regions.iter() {
            let has_units = self.st.units_in_region.get(nid).map(|s| !s.is_empty()).unwrap_or(false);
            self.st.prev_pressure.insert(nid.clone(), if has_units { 0.8 } else { 0.1 });
        }

        // reset usage, recalcul log usage (simplifié)
        for v in self.st.corridor_used.values_mut() { *v = 0; }
        let regions: Vec<String> = self.st.units_in_region.keys().cloned().collect();
        for r in regions {
            let unit_count = self.st.units_in_region.get(&r).map(|s| s.len()).unwrap_or(0) as i64;
            if unit_count == 0 { continue; }
            let demand = unit_count * 10;
            for c in self.sc.map.corridors.iter() {
                if c.from == r || c.to == r {
                    let cid = corridor_id(&c.from, &c.to);
                    let used = self.st.corridor_used.get(&cid).copied().unwrap_or(0);
                    self.st.corridor_used.insert(cid, used + demand);
                }
            }
        }

        // drift + bruit min
        for (nid, s) in self.st.stability.clone().into_iter() {
            let noise: f64 = (self.rng.gen::<u8>() as f64 / 255.0 - 0.5) * 0.01;
            let drift = if s < 0.4 { -0.01 } else { 0.0 };
            self.st.stability.insert(nid, clamp01(s + drift + noise));
        }

        // diffusion modèle A
        self.diffuse();

        self.st.turn += 1;
    }

    pub fn cop_for(&self, player_id: &str) -> cop::Cop {
        let iq = self.st.intel_quality.get(player_id).copied().unwrap_or(0.5);
        let inf_noise_amp = 0.10 * (1.0 - iq);
        let stab_noise_amp = 0.08 * (1.0 - iq);

        let mut rng = ChaCha8Rng::seed_from_u64(self.st.seed ^ (self.st.turn as u64) ^ hash_player(player_id));

        let mut regions = BTreeMap::new();
        for (nid, _rdef) in self.sc.map.regions.iter() {
            let my_inf = self.st.influence.get(player_id).and_then(|m| m.get(nid)).copied().unwrap_or(0.0);
            let prev_inf = self.st.prev_influence.get(player_id).and_then(|m| m.get(nid)).copied().unwrap_or(0.0);

            let inf_noise: f64 = (rng.gen::<u8>() as f64 / 255.0 - 0.5) * inf_noise_amp;
            let inf_p = clamp01(my_inf + inf_noise);

            let stab = self.st.stability.get(nid).copied().unwrap_or(0.6);
            let prev_stab = self.st.prev_stability.get(nid).copied().unwrap_or(stab);

            let stab_noise: f64 = (rng.gen::<u8>() as f64 / 255.0 - 0.5) * stab_noise_amp;
            let stab_p = clamp01(stab + stab_noise);

            let pressure = {
                let has_units = self.st.units_in_region.get(nid).map(|s| !s.is_empty()).unwrap_or(false);
                if has_units { 0.8 } else { 0.1 }
            };
            let prev_pressure = self.st.prev_pressure.get(nid).copied().unwrap_or(pressure);

            regions.insert(
                nid.clone(),
                cop::RegionCop {
                    pol: cop::bin_influence(inf_p).to_string(),
                    soc: cop::bin_stability(stab_p).to_string(),
                    mil: cop::bin_pressure(pressure).to_string(),
                    pol_trend: cop::trend(prev_inf, my_inf).to_string(),
                    soc_trend: cop::trend(prev_stab, stab).to_string(),
                    mil_trend: cop::trend(prev_pressure, pressure).to_string(),
                },
            );
        }

        let mut corridors = BTreeMap::new();
        for c in self.sc.map.corridors.iter() {
            let cid = corridor_id(&c.from, &c.to);
            let used = self.st.corridor_used.get(&cid).copied().unwrap_or(0);
            let util = if c.capacity <= 0 { 1.0 } else { (used as f64) / (c.capacity as f64) };
            let log = cop::bin_logistics(util).to_string();
            let access = if util >= 1.0 { "partial" } else { "open" };
            corridors.insert(cid, cop::CorridorCop { log, access: access.to_string() });
        }

        let intel_quality = cop::bin_ternary(iq).to_string();
        let prediction_quality = cop::bin_ternary(iq * 0.9 + 0.05).to_string();

        cop::Cop {
            turn: self.st.turn,
            regions,
            corridors,
            insight: cop::InsightCop { intel_quality, prediction_quality },
            turn_hash: String::new(),
        }
    }

    pub fn hash_turn(&self, cop: &cop::Cop) -> String {
        let truth = serde_json::to_vec(&self.st).unwrap_or_default();
        let cop_bytes = serde_json::to_vec(cop).unwrap_or_default();
        hash::hash_bytes(&[&truth, &cop_bytes])
    }
}
