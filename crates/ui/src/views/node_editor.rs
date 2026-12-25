use crate::theme::*;
use core_engine::{AxisTuningParams, EngineCommand, RtEngineHandle, TableProfile, WaveformKind};
use egui::{Color32, Pos2, RichText, Ui};
use egui_snarl::ui::{PinInfo, SnarlPin, SnarlViewer, SnarlWidget};
use egui_snarl::{InPin, NodeId, OutPin, Snarl};
use node_graph::{CompiledGraphPlan, GraphEdge, GraphNode, NodeBlockKind, ScenarioGraph};
use std::collections::HashMap;
use std::path::Path;

pub struct NodeEditorState {
    pub snarl: Snarl<NodeBlockKind>,
    pub graph_name: String,
    pub last_compile_msg: String,
}

impl Default for NodeEditorState {
    fn default() -> Self {
        let mut s = Self {
            snarl: Snarl::new(),
            graph_name: "Kaskat Demo (Blok Diyagramı)".into(),
            last_compile_msg: "Hazır".into(),
        };
        s.load_from_graph(&ScenarioGraph::default_cascade_demo());
        s
    }
}

impl NodeEditorState {
    pub fn load_from_graph(&mut self, graph: &ScenarioGraph) {
        self.snarl = Snarl::new();
        self.graph_name = graph.name.clone();
        let mut id_map = HashMap::<u64, NodeId>::new();
        for n in &graph.nodes {
            let nid = self
                .snarl
                .insert_node(Pos2::new(n.pos[0], n.pos[1]), n.kind.clone());
            id_map.insert(n.id, nid);
        }
        for e in &graph.edges {
            if let (Some(&fnid), Some(&tnid)) = (id_map.get(&e.from_node), id_map.get(&e.to_node)) {
                self.snarl.connect(
                    egui_snarl::OutPinId {
                        node: fnid,
                        output: e.from_port,
                    },
                    egui_snarl::InPinId {
                        node: tnid,
                        input: e.to_port,
                    },
                );
            }
        }
    }

    pub fn export_to_graph(&self) -> ScenarioGraph {
        let mut nodes = Vec::new();
        let mut nid_to_u64 = HashMap::<NodeId, u64>::new();
        for (idx, (nid, info)) in self.snarl.nodes_ids_data().enumerate() {
            let u = (idx + 1) as u64;
            nid_to_u64.insert(nid, u);
            nodes.push(GraphNode {
                id: u,
                pos: [info.pos.x, info.pos.y],
                kind: info.value.clone(),
            });
        }
        let mut edges = Vec::new();
        for (from, to) in self.snarl.wires() {
            if let (Some(&fnid), Some(&tnid)) = (nid_to_u64.get(&from.node), nid_to_u64.get(&to.node)) {
                edges.push(GraphEdge {
                    from_node: fnid,
                    from_port: from.output,
                    to_node: tnid,
                    to_port: to.input,
                });
            }
        }
        ScenarioGraph {
            name: self.graph_name.clone(),
            nodes,
            edges,
        }
    }
}

struct DaqSnarlViewer;

impl SnarlViewer<NodeBlockKind> for DaqSnarlViewer {
    fn title(&mut self, node: &NodeBlockKind) -> String {
        node.title()
    }

    fn inputs(&mut self, node: &NodeBlockKind) -> usize {
        node.input_ports().len()
    }

    fn show_input(
        &mut self,
        pin: &InPin,
        ui: &mut Ui,
        snarl: &mut Snarl<NodeBlockKind>,
    ) -> impl SnarlPin + 'static {
        let (lbl, ty) = snarl[pin.id.node].input_ports()[pin.id.input];
        ui.label(lbl);
        let [r, g, b] = ty.rgb();
        let col = Color32::from_rgb(r, g, b);
        PinInfo::circle().with_fill(col).with_wire_color(col)
    }

    fn outputs(&mut self, node: &NodeBlockKind) -> usize {
        node.output_ports().len()
    }

    fn show_output(
        &mut self,
        pin: &OutPin,
        ui: &mut Ui,
        snarl: &mut Snarl<NodeBlockKind>,
    ) -> impl SnarlPin + 'static {
        let (lbl, ty) = snarl[pin.id.node].output_ports()[pin.id.output];
        ui.label(lbl);
        let [r, g, b] = ty.rgb();
        let col = Color32::from_rgb(r, g, b);
        PinInfo::circle().with_fill(col).with_wire_color(col)
    }

    fn has_body(&mut self, _node: &NodeBlockKind) -> bool {
        true
    }

    fn show_body(
        &mut self,
        node: NodeId,
        _inputs: &[InPin],
        _outputs: &[OutPin],
        ui: &mut Ui,
        snarl: &mut Snarl<NodeBlockKind>,
    ) {
        match &mut snarl[node] {
            NodeBlockKind::MathFormula { expression } => {
                ui.add(egui::TextEdit::singleline(expression).desired_width(170.0));
            }
            NodeBlockKind::CascadeTrigger {
                threshold,
                tolerance,
                dwell_ms,
            } => {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(threshold).prefix("Eşik:"));
                    ui.add(egui::DragValue::new(tolerance).prefix("±"));
                    ui.add(egui::DragValue::new(dwell_ms).suffix("ms"));
                });
            }
            NodeBlockKind::SafetyLimit {
                min_val,
                max_val,
                auto_stop,
            } => {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(min_val).prefix("Min:"));
                    ui.add(egui::DragValue::new(max_val).prefix("Max:"));
                });
                ui.checkbox(auto_stop, "Otomatik Durdur");
            }
            NodeBlockKind::ScaleOffset { gain, offset } => {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(gain).prefix("x"));
                    ui.add(egui::DragValue::new(offset).prefix("+"));
                });
            }
            _ => {}
        }
    }

    fn has_graph_menu(&mut self, _pos: Pos2, _snarl: &mut Snarl<NodeBlockKind>) -> bool {
        true
    }

    fn show_graph_menu(
        &mut self,
        pos: Pos2,
        ui: &mut Ui,
        snarl: &mut Snarl<NodeBlockKind>,
    ) {
        ui.label("Blok Ekle");
        if ui.button("Sinyal Üreteci (S-Curve)").clicked() {
            snarl.insert_node(
                pos,
                NodeBlockKind::Waveform {
                    kind: WaveformKind::default(),
                },
            );
            ui.close();
        }
        if ui.button("Tablo Eğrisi").clicked() {
            snarl.insert_node(
                pos,
                NodeBlockKind::TableCurve {
                    table: TableProfile::default(),
                    use_external_x: true,
                },
            );
            ui.close();
        }
        if ui.button("Matematiksel Formül").clicked() {
            snarl.insert_node(
                pos,
                NodeBlockKind::MathFormula {
                    expression: "20 * sin(2 * pi * 0.5 * t)".into(),
                },
            );
            ui.close();
        }
        if ui.button("Kaskat Tetikleyici").clicked() {
            snarl.insert_node(
                pos,
                NodeBlockKind::CascadeTrigger {
                    threshold: 40.0,
                    tolerance: 1.5,
                    dwell_ms: 80.0,
                },
            );
            ui.close();
        }
        if ui.button("PID + Feed-Forward").clicked() {
            snarl.insert_node(
                pos,
                NodeBlockKind::PidFf {
                    tuning: AxisTuningParams::default_position_axis(),
                },
            );
            ui.close();
        }
        if ui.button("Emniyet Limiti").clicked() {
            snarl.insert_node(
                pos,
                NodeBlockKind::SafetyLimit {
                    min_val: -50.0,
                    max_val: 50.0,
                    auto_stop: true,
                },
            );
            ui.close();
        }
    }

    fn connect(&mut self, from: &OutPin, to: &InPin, snarl: &mut Snarl<NodeBlockKind>) {
        let (_, from_ty) = snarl[from.id.node].output_ports()[from.id.output];
        let (_, to_ty) = snarl[to.id.node].input_ports()[to.id.input];
        if from_ty.can_connect(to_ty) {
            snarl.connect(from.id, to.id);
        }
    }

    fn disconnect(&mut self, from: &OutPin, to: &InPin, snarl: &mut Snarl<NodeBlockKind>) {
        snarl.disconnect(from.id, to.id);
    }
}

pub fn show_node_editor_view(
    ui: &mut Ui,
    state: &mut NodeEditorState,
    engine: &RtEngineHandle,
    scenarios_dir: &Path,
    status_msg: &mut String,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new("Kodsuz Blok Diyagramı (egui-snarl)")
                .size(16.0)
                .strong()
                .color(ACCENT_CYAN),
        );
        ui.text_edit_singleline(&mut state.graph_name);
        if ui.button("⚙ Derle & Çalıştır").clicked() {
            let g = state.export_to_graph();
            match CompiledGraphPlan::compile(&g) {
                Ok(plan) => {
                    let count = plan.op_count();
                    engine.send(EngineCommand::SetCustomHook(Some(Box::new(plan))));
                    state.last_compile_msg = format!("✓ Derlendi ({count} işlem) ve RT motora bağlandı.");
                    *status_msg = state.last_compile_msg.clone();
                }
                Err(e) => {
                    state.last_compile_msg = format!("✖ Derleme Hatası: {e}");
                    *status_msg = state.last_compile_msg.clone();
                }
            }
        }
        if ui.button("↩ Native Kaskat Moda Dön").clicked() {
            engine.send(EngineCommand::SetCustomHook(None));
            state.last_compile_msg = "Native Kaskat yürütücüye dönüldü.".into();
        }
        if ui.button("💾 JSON Kaydet").clicked() {
            let _ = std::fs::create_dir_all(scenarios_dir);
            if let Ok(json) = state.export_to_graph().to_json() {
                let p = scenarios_dir.join("node_graph.json");
                let _ = std::fs::write(&p, json);
                state.last_compile_msg = format!("Kaydedildi: {}", p.display());
            }
        }
        ui.label(RichText::new(&state.last_compile_msg).small().color(ACCENT_AMBER));
    });
    ui.separator();

    let mut viewer = DaqSnarlViewer;
    SnarlWidget::new()
        .id_salt("daqstudio_snarl")
        .show(&mut state.snarl, &mut viewer, ui);
}
