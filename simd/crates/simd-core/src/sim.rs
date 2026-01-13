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

    pub corridor_used: BTreeMap<String, i64>, // corridor_id -> used (arbitraire)
    pub intel_quality: BTreeMap<String, f64>, // player -> [0..1]

    // snapshots t-1 pour trends
    pub prev_influence: BTreeMap<String, BTreeMap<String, f64>>,
    pub prev_stability: BTreeMap<String, f64>,
    pub prev_pressure: BTreeMap<String, f64>,
}

#[derive(Debug, Clone)]
pub struct Engine {
    pub sc: Scenario,
    pub st: GameState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SimError {
    WrongTurn { expected: u32, got: u32 },
    UnknownRegion(String),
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

        // influence initiale: copie directe du scenario
        let mut influence = BTreeMap::new();
        for p in sc.players.iter() {
            let pid = p.id.clone();
            let pmap = sc.initial_state.influence.get(&pid).cloned().unwrap_or_default();
            influence.insert(pid, pmap);
        }

        // IQ initiale
        let mut intel_quality = BTreeMap::new();
        for p in sc.players.iter() {
            let pid = p.id.clone();
            let iq = sc.initial_state.intel_quality.get(&pid).copied().unwrap_or(0.5);
            intel_quality.insert(pid, clamp01(iq));
        }

        let prev_influence = influence.clone();
        let prev_stability = stability.clone();
        let mut prev_pressure = BTreeMap::new();
        for (nid, _r) in sc.map.regions.iter() {
            let has_units = units_in_region.get(nid).map(|s| !s.is_empty()).unwrap_or(false);
            prev_pressure.insert(nid.clone(), if has_units { 0.8 } else { 0.1 });
        }

        let st = GameState {
            turn: 0,
            seed: rng.gen::<u64>() ^ seed,
            scenario_name: sc.meta.name.clone(),
            influence,
            stability,
            units_in_region,
            corridor_used,
            intel_quality,
            prev_influence,
            prev_stability,
            prev_pressure,
        };

        Engine { sc, st }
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

    fn validate_order(&self, turn: u32, o: &Order) -> Result<(), SimError> {
        if turn != self.st.turn {
            return Err(SimError::WrongTurn { expected: self.st.turn, got: turn });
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

    fn build_neigh(&self) -> BTreeMap<String, Vec<String>> {
        let mut neigh: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for c in self.sc.map.corridors.iter() {
            neigh.entry(c.from.clone()).or_default().push(c.to.clone());
            neigh.entry(c.to.clone()).or_default().push(c.from.clone());
        }
        neigh
    }

    fn effective_degree(neigh: &BTreeMap<String, Vec<String>>, node: &str) -> usize {
        neigh.get(node).map(|v| v.len()).unwrap_or(0)
    }

    /// Isolement : pénalité passive réelle sur la stabilité (proxy SOC).
    /// Degré 0 => -0.03 / tour ; degré 1 => -0.015 / tour.
    fn apply_isolation_penalty(&mut self, neigh: &BTreeMap<String, Vec<String>>) {
        for (nid, stab) in self.st.stability.iter_mut() {
            let d = Self::effective_degree(neigh, nid);
            let penalty = match d {
                0 => 0.03,
                1 => 0.015,
                _ => 0.0,
            };
            *stab = clamp01(*stab - penalty);
        }
    }

    /// Contestation adverse : facteur [0..1] basé sur l'influence adverse locale + voisinage.
    fn contestation_factor(
        &self,
        neigh: &BTreeMap<String, Vec<String>>,
        player_id: &str,
        region: &str,
    ) -> f64 {
        let mut acc = 0.0;
        let mut n = 0u32;

        // locale
        for (pid, pmap) in self.st.influence.iter() {
            if pid == player_id { continue; }
            acc += pmap.get(region).copied().unwrap_or(0.0);
            n += 1;
        }

        // voisinage (pondéré)
        if let Some(ns) = neigh.get(region) {
            for r in ns {
                for (pid, pmap) in self.st.influence.iter() {
                    if pid == player_id { continue; }
                    acc += 0.5 * pmap.get(r).copied().unwrap_or(0.0);
                    n += 1;
                }
            }
        }

        if n == 0 { 0.0 } else { (acc / (n as f64)).clamp(0.0, 1.0) }
    }

    fn diffuse(&mut self) {
        let mut neigh: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for c in self.sc.map.corridors.iter() {
            neigh.entry(c.from.clone()).or_default().push(c.to.clone());
            neigh.entry(c.to.clone()).or_default().push(c.from.clone());
        }

        // stability diffuse (vers moyenne du voisinage)
        let old = self.st.stability.clone();
        let mut newmap = old.clone();
        for (node, cur) in old.iter() {
            let ns = neigh.get(node).cloned().unwrap_or_default();
            if ns.is_empty() { continue; }
            let mut acc = 0.0;
            for v in ns.iter() { acc += old.get(v).copied().unwrap_or(0.0); }
            let avg = acc / (ns.len() as f64);
            let blended = (0.92 * cur) + (0.08 * avg);
            newmap.insert(node.clone(), clamp01(blended));
        }
        self.st.stability = newmap;

        // influence diffuse (par joueur)
        let old_inf = self.st.influence.clone();
        for (pid, pmap) in old_inf.iter() {
            let oldp = pmap.clone();
            let mut newp = oldp.clone();
            for (node, _cur) in oldp.iter() {
                let cur = oldp.get(node).copied().unwrap_or(0.0);
                let ns = neigh.get(node).cloned().unwrap_or_default();
                if ns.is_empty() { continue; }
                let mut acc = 0.0;
                for v in ns.iter() { acc += oldp.get(v).copied().unwrap_or(0.0); }
                let avg = acc / (ns.len() as f64);
                let blended = (0.90 * cur) + (0.10 * avg);
                newp.insert(node.clone(), clamp01(blended));
            }
            self.st.influence.insert(pid.clone(), newp);
        }
    }

    pub fn apply_orders(&mut self, player_id: &str, turn: u32, orders: &[Order]) -> Result<(), SimError> {
        let neigh = self.build_neigh();
        for o in orders {
            self.validate_order(turn, o)?;
            match o {
                Order::ApplyMeans { region, means, layer, intensity } => {
                    let k = Self::intensity_scale(intensity);
                    let contest = self.contestation_factor(&neigh, player_id, region);
                    let k_pos = k * (1.0 - 0.60 * contest);
                    let k_neg = k * (1.0 + 0.40 * contest);

                    match (means, layer) {
                        (Means::INFO, Layer::SOC) => {
                            let s = self.st.stability.get(region).copied().unwrap_or(0.6);
                            self.st.stability.insert(region.clone(), clamp01(s - k_neg));
                        }
                        (Means::INFO, Layer::POL) => {
                            let pmap = self.st.influence.entry(player_id.to_string()).or_default();
                            let v = pmap.get(region).copied().unwrap_or(0.0);
                            pmap.insert(region.clone(), clamp01(v + k_pos));
                        }
                        (Means::INFO, Layer::INT) => {
                            let q = self.st.intel_quality.get(player_id).copied().unwrap_or(0.5);
                            self.st.intel_quality.insert(player_id.to_string(), clamp01(q - k_neg * 0.5));
                        }

                        (Means::CYBER, Layer::LOG) => {
                            for c in self.sc.map.corridors.iter() {
                                if c.from == *region || c.to == *region {
                                    let cid = corridor_id(&c.from, &c.to);
                                    let used = self.st.corridor_used.get(&cid).copied().unwrap_or(0);
                                    self.st.corridor_used.insert(cid, used + (k_pos * 200.0) as i64);
                                }
                            }
                        }
                        (Means::CYBER, Layer::MIL) => {
                            // cyber MIL : baisse stabilité + "pression" via unité fantôme
                            let s = self.st.stability.get(region).copied().unwrap_or(0.6);
                            self.st.stability.insert(region.clone(), clamp01(s - k_neg * 0.3));
                            let uid = format!("{player_id}_CYBER_T{turn}_{region}");
                            self.st.units_in_region.entry(region.clone()).or_default().insert(uid);
                        }
                        (Means::CYBER, Layer::INT) => {
                            let q = self.st.intel_quality.get(player_id).copied().unwrap_or(0.5);
                            self.st.intel_quality.insert(player_id.to_string(), clamp01(q - k_neg * 0.7));
                        }

                        (Means::ECO, Layer::LOG) => {
                            for c in self.sc.map.corridors.iter() {
                                if c.from == *region || c.to == *region {
                                    let cid = corridor_id(&c.from, &c.to);
                                    let used = self.st.corridor_used.get(&cid).copied().unwrap_or(0);
                                    self.st.corridor_used.insert(cid, used + (k_pos * 120.0) as i64);
                                }
                            }
                        }
                        (Means::ECO, Layer::SOC) => {
                            let s = self.st.stability.get(region).copied().unwrap_or(0.6);
                            self.st.stability.insert(region.clone(), clamp01(s + k_pos * 0.2));
                        }
                        (Means::ECO, Layer::POL) => {
                            let pmap = self.st.influence.entry(player_id.to_string()).or_default();
                            let v = pmap.get(region).copied().unwrap_or(0.0);
                            pmap.insert(region.clone(), clamp01(v + k_pos * 0.5));
                        }

                        (Means::INST, Layer::POL) => {
                            let pmap = self.st.influence.entry(player_id.to_string()).or_default();
                            let v = pmap.get(region).copied().unwrap_or(0.0);
                            pmap.insert(region.clone(), clamp01(v + k_pos * 0.5));
                        }
                        (Means::INST, Layer::LOG) => {
                            for c in self.sc.map.corridors.iter() {
                                if c.from == *region || c.to == *region {
                                    let cid = corridor_id(&c.from, &c.to);
                                    let used = self.st.corridor_used.get(&cid).copied().unwrap_or(0);
                                    self.st.corridor_used.insert(cid, (used - (k_neg * 120.0) as i64).max(0));
                                }
                            }
                        }

                        (Means::FORCE, Layer::MIL) => {
                            let uid = format!("{player_id}_FORCE_T{turn}_{region}");
                            self.st.units_in_region.entry(region.clone()).or_default().insert(uid);
                            let s = self.st.stability.get(region).copied().unwrap_or(0.6);
                            self.st.stability.insert(region.clone(), clamp01(s - k_neg * 0.8));
                        }
                        (Means::FORCE, Layer::LOG) => {
                            for c in self.sc.map.corridors.iter() {
                                if c.from == *region || c.to == *region {
                                    let cid = corridor_id(&c.from, &c.to);
                                    let used = self.st.corridor_used.get(&cid).copied().unwrap_or(0);
                                    self.st.corridor_used.insert(cid, used + (k_pos * 240.0) as i64);
                                }
                            }
                        }
                        (Means::FORCE, Layer::SOC) => {
                            let s = self.st.stability.get(region).copied().unwrap_or(0.6);
                            self.st.stability.insert(region.clone(), clamp01(s - k_neg));
                        }
                        (Means::FORCE, Layer::POL) => {
                            let pmap = self.st.influence.entry(player_id.to_string()).or_default();
                            let v = pmap.get(region).copied().unwrap_or(0.0);
                            pmap.insert(region.clone(), clamp01(v + k_pos * 0.3));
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

        // isolement (pénalité passive)
        let neigh = self.build_neigh();
        self.apply_isolation_penalty(&neigh);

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
        for (nid, _r) in self.sc.map.regions.iter() {
            let pmap = self.st.influence.get(player_id).cloned().unwrap_or_default();
            let my_inf = pmap.get(nid).copied().unwrap_or(0.0);

            let stab = self.st.stability.get(nid).copied().unwrap_or(0.6);

            let prev_inf = self.st.prev_influence.get(player_id)
                .and_then(|m| m.get(nid)).copied().unwrap_or(my_inf);
            let prev_stab = self.st.prev_stability.get(nid).copied().unwrap_or(stab);

            // bruit COP
            let inf_p = clamp01(my_inf + rng.gen_range(-inf_noise_amp..inf_noise_amp));
            let stab_p = clamp01(stab + rng.gen_range(-stab_noise_amp..stab_noise_amp));

            let has_units = self.st.units_in_region.get(nid).map(|s| !s.is_empty()).unwrap_or(false);
            let pressure = if has_units { 0.8 } else { 0.1 };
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
            let used = self.st.corridor_used.get(&cid).copied().unwrap_or(0) as f64;
            let cap = c.capacity.max(1) as f64;
            let ratio = (used / cap).clamp(0.0, 2.0);
            corridors.insert(cid, cop::CorridorCop { log: cop::bin_logistics(ratio).to_string(), access: (if ratio < 0.75 { "open" } else if ratio < 1.10 { "partial" } else { "locked" }).to_string() });
        }

        let intel_quality = cop::bin_ternary(iq).to_string();
        let prediction_quality = cop::bin_ternary(clamp01(0.2 + 0.8 * iq)).to_string();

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::{Scenario, Meta, PlayerDef, MapDef, RegionDef, CorridorDef, InitialState};

    fn mk_engine(contested: bool) -> Engine {
        let mut regions = BTreeMap::new();
        regions.insert("A".to_string(), RegionDef{ terrain:"plain".into(), population_k:1, industry_cap:0.5, energy_cap:0.5, logistics_hub:0.5, stability:1.0, legitimacy:0.5 });
        regions.insert("B".to_string(), RegionDef{ terrain:"plain".into(), population_k:1, industry_cap:0.5, energy_cap:0.5, logistics_hub:0.5, stability:1.0, legitimacy:0.5 });
        regions.insert("C".to_string(), RegionDef{ terrain:"plain".into(), population_k:1, industry_cap:0.5, energy_cap:0.5, logistics_hub:0.5, stability:1.0, legitimacy:0.5 });

        let corridors = vec![
            CorridorDef{ from:"A".into(), to:"B".into(), r#type:"road".into(), capacity:100, transit_h:1, risk:0.1, controllability:0.5 },
        ];

        let mut influence: BTreeMap<String, BTreeMap<String, f64>> = BTreeMap::new();
        influence.insert("p1".into(), BTreeMap::from([("A".into(), 0.2), ("C".into(), 0.2)]));
        if contested {
            influence.insert("p2".into(), BTreeMap::from([("A".into(), 0.8), ("B".into(), 0.6)]));
        } else {
            influence.insert("p2".into(), BTreeMap::new());
        }

        let units = BTreeMap::new();
        let intel_quality = BTreeMap::from([("p1".into(), 0.5), ("p2".into(), 0.5)]);

        let sc = Scenario{
            version:1,
            meta: Meta{ name:"test".into(), tick_h:1, turns:10 },
            players: vec![
                PlayerDef{ id:"p1".into(), roe:"std".into(), sensors: vec![], start_budget: 0 },
                PlayerDef{ id:"p2".into(), roe:"std".into(), sensors: vec![], start_budget: 0 },
            ],
            map: MapDef{ regions, corridors },
            initial_state: InitialState{ influence, units, intel_quality },
        };

        Engine::new(sc, 42)
    }

    #[test]
    fn invalid_combo_is_rejected() {
        let mut e = mk_engine(false);
        let res = e.apply_orders("p1", 0, &[Order::ApplyMeans{
            region:"A".into(),
            means: Means::CYBER,
            layer: Layer::POL, // invalide
            intensity: Intensity::Low,
        }]);
        assert!(matches!(res, Err(SimError::InvalidCombo{..})));
    }

    #[test]
    fn isolation_penalty_degrades_stability_for_isolated_node() {
        let mut e = mk_engine(false);
        let s0 = e.st.stability.get("C").copied().unwrap();
        e.advance_turn();
        let s1 = e.st.stability.get("C").copied().unwrap();
        assert!((s0 - 0.03 - s1).abs() < 1e-9, "expected -0.03, got {s0} -> {s1}");
    }

    #[test]
    fn contestation_reduces_influence_gain() {
        let mut e_free = mk_engine(false);
        let base_free = e_free.st.influence["p1"]["A"];
        e_free.apply_orders("p1", 0, &[Order::ApplyMeans{
            region:"A".into(),
            means: Means::INFO,
            layer: Layer::POL,
            intensity: Intensity::Medium,
        }]).unwrap();
        let gain_free = e_free.st.influence["p1"]["A"] - base_free;

        let mut e_cont = mk_engine(true);
        let base_cont = e_cont.st.influence["p1"]["A"];
        e_cont.apply_orders("p1", 0, &[Order::ApplyMeans{
            region:"A".into(),
            means: Means::INFO,
            layer: Layer::POL,
            intensity: Intensity::Medium,
        }]).unwrap();
        let gain_cont = e_cont.st.influence["p1"]["A"] - base_cont;

        assert!(gain_cont < gain_free, "contested gain should be lower: {gain_cont} vs {gain_free}");
    }
}
