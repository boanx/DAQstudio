use crate::blocks::NodeBlockKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: u64,
    pub pos: [f32; 2],
    pub kind: NodeBlockKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub from_node: u64,
    pub from_port: usize,
    pub to_node: u64,
    pub to_port: usize,
}

/// JSON/TOML olarak kaydedilip yüklenebilen kodsuz blok diyagramı senaryosu.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioGraph {
    pub name: String,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

impl ScenarioGraph {
    pub fn default_cascade_demo() -> Self {
        use core_engine::{AxisTuningParams, TableProfile, WaveformKind};
        Self {
            name: "Kaskat Demo (Silindir A -> Vana B + Silindir C)".into(),
            nodes: vec![
                GraphNode {
                    id: 1,
                    pos: [40.0, 60.0],
                    kind: NodeBlockKind::Waveform {
                        kind: WaveformKind::SCurve {
                            start_val: 0.0,
                            target_val: 40.0,
                            max_vel: 50.0,
                            max_acc: 150.0,
                            max_jerk: 800.0,
                            repeat_ping_pong: true,
                        },
                    },
                },
                GraphNode {
                    id: 2,
                    pos: [40.0, 220.0],
                    kind: NodeBlockKind::HardwareInput {
                        channel_id: 0,
                        label: "Silindir A Konum".into(),
                    },
                },
                GraphNode {
                    id: 3,
                    pos: [320.0, 90.0],
                    kind: NodeBlockKind::PidFf {
                        tuning: AxisTuningParams::default_position_axis(),
                    },
                },
                GraphNode {
                    id: 4,
                    pos: [320.0, 260.0],
                    kind: NodeBlockKind::CascadeTrigger {
                        threshold: 40.0,
                        tolerance: 1.5,
                        dwell_ms: 80.0,
                    },
                },
                GraphNode {
                    id: 5,
                    pos: [600.0, 90.0],
                    kind: NodeBlockKind::HardwareOutput {
                        channel_id: 8,
                        label: "AO0 Valf A".into(),
                    },
                },
                GraphNode {
                    id: 6,
                    pos: [600.0, 240.0],
                    kind: NodeBlockKind::TableCurve {
                        table: TableProfile::default(),
                        use_external_x: true,
                    },
                },
                GraphNode {
                    id: 7,
                    pos: [600.0, 390.0],
                    kind: NodeBlockKind::MathFormula {
                        expression: "15 + 10 * sin(2 * pi * 0.5 * t)".into(),
                    },
                },
                GraphNode {
                    id: 8,
                    pos: [860.0, 240.0],
                    kind: NodeBlockKind::SafetyLimit {
                        min_val: -48.0,
                        max_val: 48.0,
                        auto_stop: true,
                    },
                },
            ],
            edges: vec![
                GraphEdge { from_node: 1, from_port: 0, to_node: 3, to_port: 0 },
                GraphEdge { from_node: 2, from_port: 0, to_node: 3, to_port: 1 },
                GraphEdge { from_node: 3, from_port: 0, to_node: 5, to_port: 0 },
                GraphEdge { from_node: 2, from_port: 0, to_node: 4, to_port: 0 },
                GraphEdge { from_node: 1, from_port: 0, to_node: 4, to_port: 1 },
                GraphEdge { from_node: 2, from_port: 0, to_node: 6, to_port: 0 },
                GraphEdge { from_node: 6, from_port: 0, to_node: 8, to_port: 0 },
            ],
        }
    }

    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn from_json(s: &str) -> Result<Self, String> {
        serde_json::from_str(s).map_err(|e| e.to_string())
    }

    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn from_toml(s: &str) -> Result<Self, String> {
        toml::from_str(s).map_err(|e| e.to_string())
    }
}
