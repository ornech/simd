use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Means { FORCE, CYBER, INFO, ECO, INST }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Layer { POL, SOC, LOG, MIL, INT }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Intensity { Low, Medium, High }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Order {
    #[serde(rename = "apply_means")]
    ApplyMeans { region: String, means: Means, layer: Layer, intensity: Intensity },

    #[serde(rename = "deploy_force")]
    DeployForce { region: String, unit: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrdersEnvelope {
    pub turn: u32,
    pub orders: Vec<Order>,
}
