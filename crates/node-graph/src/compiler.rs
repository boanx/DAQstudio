use crate::blocks::NodeBlockKind;
use crate::schema::ScenarioGraph;
use crate::types::PortValueType;
use core_engine::{
    CompiledFormula, EngineStepContext, FormulaVars, PidFfController, ProfilePoint, RtPlanHook,
    TableProfile, WaveformKind,
};
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone)]
enum ExecOp {
    HwInput {
        channel_id: usize,
        out_reg: usize,
    },
    HwOutput {
        channel_id: usize,
        in_reg: usize,
    },
    Waveform {
        kind: WaveformKind,
        out_reg: usize,
    },
    TableCurve {
        table: TableProfile,
        in_reg: Option<usize>,
        out_reg: usize,
    },
    Formula {
        compiled: CompiledFormula,
        x_reg: Option<usize>,
        f_reg: Option<usize>,
        out_reg: usize,
    },
    CascadeTrigger {
        mon_reg: Option<usize>,
        cmd_reg: Option<usize>,
        threshold: f64,
        tolerance: f64,
        dwell_s: f64,
        acc_dwell_s: f64,
        trig_reg: usize,
        out_cmd_reg: usize,
    },
    PidFf {
        pid: PidFfController,
        sp_reg: Option<usize>,
        fb_reg: Option<usize>,
        out_reg: usize,
        err_reg: usize,
    },
    ScaleOffset {
        in_reg: Option<usize>,
        gain: f64,
        offset: f64,
        out_reg: usize,
    },
    Comparator {
        in_reg: Option<usize>,
        threshold: f64,
        greater_than: bool,
        out_reg: usize,
    },
    SafetyLimit {
        in_reg: Option<usize>,
        min_val: f64,
        max_val: f64,
        auto_stop: bool,
        out_reg: usize,
        alarm_reg: usize,
    },
    LoggerGate,
}

/// Kahn topolojik sıralamasıyla düzleştirilmiş, RT döngüde **sıfır bellek tahsisatlı** yürütme planı.
pub struct CompiledGraphPlan {
    pub name: String,
    ops: Vec<ExecOp>,
    registers: Vec<f64>,
}

impl CompiledGraphPlan {
    pub fn compile(graph: &ScenarioGraph) -> Result<Self, String> {
        let mut node_map: HashMap<u64, &crate::schema::GraphNode> = HashMap::new();
        for n in &graph.nodes {
            node_map.insert(n.id, n);
        }

        // Tip kontrolü ve giriş kenar tablosu
        let mut in_degree: HashMap<u64, usize> = graph.nodes.iter().map(|n| (n.id, 0)).collect();
        let mut adj: HashMap<u64, Vec<u64>> = HashMap::new();
        let mut incoming: HashMap<(u64, usize), (u64, usize)> = HashMap::new();

        for e in &graph.edges {
            let from_node = node_map
                .get(&e.from_node)
                .ok_or_else(|| format!("Kayıp kaynak düğüm: {}", e.from_node))?;
            let to_node = node_map
                .get(&e.to_node)
                .ok_or_else(|| format!("Kayıp hedef düğüm: {}", e.to_node))?;
            let from_ports = from_node.kind.output_ports();
            let to_ports = to_node.kind.input_ports();
            let (_, from_ty) = from_ports
                .get(e.from_port)
                .ok_or_else(|| format!("Geçersiz çıkış pini: {}#{}", e.from_node, e.from_port))?;
            let (_, to_ty) = to_ports
                .get(e.to_port)
                .ok_or_else(|| format!("Geçersiz giriş pini: {}#{}", e.to_node, e.to_port))?;
            if !from_ty.can_connect(*to_ty) {
                return Err(format!(
                    "Port tip uyuşmazlığı: {} -> {}",
                    from_ty.display_name(),
                    to_ty.display_name()
                ));
            }
            // Feedback pinleri cebirsel döngüyü kırmak için 1-tick gecikme (z^-1) kabul edilir.
            let breaks_cycle = *to_ty == PortValueType::Feedback && matches!(to_node.kind, NodeBlockKind::PidFf { .. });
            incoming.insert((e.to_node, e.to_port), (e.from_node, e.from_port));
            if !breaks_cycle {
                adj.entry(e.from_node).or_default().push(e.to_node);
                *in_degree.entry(e.to_node).or_insert(0) += 1;
            }
        }

        // Kahn Topolojik Sıralama
        let mut queue: VecDeque<u64> = in_degree
            .iter()
            .filter_map(|(&id, &deg)| if deg == 0 { Some(id) } else { None })
            .collect();
        let mut topo: Vec<u64> = Vec::with_capacity(graph.nodes.len());
        while let Some(u) = queue.pop_front() {
            topo.push(u);
            if let Some(nbrs) = adj.get(&u) {
                for &v in nbrs {
                    if let Some(d) = in_degree.get_mut(&v) {
                        *d -= 1;
                        if *d == 0 {
                            queue.push_back(v);
                        }
                    }
                }
            }
        }
        if topo.len() != graph.nodes.len() {
            return Err("Blok diyagramında geçersiz cebirsel döngü (cycle) tespit edildi!".into());
        }

        // Çıkış pinleri için düz yazmaç (register) tahsisi
        let mut out_reg_map: HashMap<(u64, usize), usize> = HashMap::new();
        let mut next_reg = 0usize;
        for &nid in &topo {
            let node = node_map[&nid];
            for p in 0..node.kind.output_ports().len() {
                out_reg_map.insert((nid, p), next_reg);
                next_reg += 1;
            }
        }

        let lookup_in = |nid: u64, port: usize| -> Option<usize> {
            incoming
                .get(&(nid, port))
                .and_then(|src| out_reg_map.get(src).copied())
        };

        let mut ops = Vec::with_capacity(topo.len());
        for &nid in &topo {
            let node = node_map[&nid];
            let op = match &node.kind {
                NodeBlockKind::HardwareInput { channel_id, .. } => ExecOp::HwInput {
                    channel_id: *channel_id,
                    out_reg: out_reg_map[&(nid, 0)],
                },
                NodeBlockKind::HardwareOutput { channel_id, .. } => {
                    if let Some(r) = lookup_in(nid, 0) {
                        ExecOp::HwOutput {
                            channel_id: *channel_id,
                            in_reg: r,
                        }
                    } else {
                        continue;
                    }
                }
                NodeBlockKind::Waveform { kind } => ExecOp::Waveform {
                    kind: *kind,
                    out_reg: out_reg_map[&(nid, 0)],
                },
                NodeBlockKind::TableCurve {
                    table,
                    use_external_x,
                } => {
                    let mut tbl = table.clone();
                    tbl.rebuild_cache();
                    ExecOp::TableCurve {
                        table: tbl,
                        in_reg: if *use_external_x {
                            lookup_in(nid, 0)
                        } else {
                            None
                        },
                        out_reg: out_reg_map[&(nid, 0)],
                    }
                }
                NodeBlockKind::MathFormula { expression } => ExecOp::Formula {
                    compiled: CompiledFormula::compile(expression)?,
                    x_reg: lookup_in(nid, 0),
                    f_reg: lookup_in(nid, 1),
                    out_reg: out_reg_map[&(nid, 0)],
                },
                NodeBlockKind::CascadeTrigger {
                    threshold,
                    tolerance,
                    dwell_ms,
                } => ExecOp::CascadeTrigger {
                    mon_reg: lookup_in(nid, 0),
                    cmd_reg: lookup_in(nid, 1),
                    threshold: *threshold,
                    tolerance: *tolerance,
                    dwell_s: dwell_ms.max(0.0) * 1e-3,
                    acc_dwell_s: 0.0,
                    trig_reg: out_reg_map[&(nid, 0)],
                    out_cmd_reg: out_reg_map[&(nid, 1)],
                },
                NodeBlockKind::PidFf { tuning } => ExecOp::PidFf {
                    pid: PidFfController::new(*tuning),
                    sp_reg: lookup_in(nid, 0),
                    fb_reg: lookup_in(nid, 1),
                    out_reg: out_reg_map[&(nid, 0)],
                    err_reg: out_reg_map[&(nid, 1)],
                },
                NodeBlockKind::ScaleOffset { gain, offset } => ExecOp::ScaleOffset {
                    in_reg: lookup_in(nid, 0),
                    gain: *gain,
                    offset: *offset,
                    out_reg: out_reg_map[&(nid, 0)],
                },
                NodeBlockKind::Comparator {
                    threshold,
                    greater_than,
                } => ExecOp::Comparator {
                    in_reg: lookup_in(nid, 0),
                    threshold: *threshold,
                    greater_than: *greater_than,
                    out_reg: out_reg_map[&(nid, 0)],
                },
                NodeBlockKind::SafetyLimit {
                    min_val,
                    max_val,
                    auto_stop,
                } => ExecOp::SafetyLimit {
                    in_reg: lookup_in(nid, 0),
                    min_val: *min_val,
                    max_val: *max_val,
                    auto_stop: *auto_stop,
                    out_reg: out_reg_map[&(nid, 0)],
                    alarm_reg: out_reg_map[&(nid, 1)],
                },
                NodeBlockKind::LoggerGate { .. } => ExecOp::LoggerGate,
            };
            ops.push(op);
        }

        Ok(Self {
            name: graph.name.clone(),
            ops,
            registers: vec![0.0; next_reg],
        })
    }

    pub fn op_count(&self) -> usize {
        self.ops.len()
    }
}

impl RtPlanHook for CompiledGraphPlan {
    fn name(&self) -> &str {
        &self.name
    }

    fn reset(&mut self) {
        self.registers.fill(0.0);
        for op in &mut self.ops {
            match op {
                ExecOp::PidFf { pid, .. } => pid.reset(),
                ExecOp::CascadeTrigger { acc_dwell_s, .. } => *acc_dwell_s = 0.0,
                _ => {}
            }
        }
    }

    fn execute_tick(&mut self, ctx: &mut EngineStepContext<'_>) {
        if ctx.estopped || !ctx.running {
            ctx.outputs.fill(0.0);
            return;
        }
        for op in &mut self.ops {
            match op {
                ExecOp::HwInput {
                    channel_id,
                    out_reg,
                } => {
                    self.registers[*out_reg] = ctx.process_image.read_input(*channel_id).eng;
                }
                ExecOp::HwOutput { channel_id, in_reg } => {
                    let v = self.registers[*in_reg];
                    if *channel_id >= 8 && *channel_id < 12 {
                        ctx.outputs[*channel_id - 8] = v;
                    }
                    ctx.process_image
                        .write_output(*channel_id, v, v, ctx.timestamp_ns);
                }
                ExecOp::Waveform { kind, out_reg } => {
                    self.registers[*out_reg] = kind.eval(ctx.elapsed_s).value;
                }
                ExecOp::TableCurve {
                    table,
                    in_reg,
                    out_reg,
                } => {
                    let x = in_reg.map(|r| self.registers[r]).unwrap_or(ctx.elapsed_s);
                    self.registers[*out_reg] = table.eval(x).0.value;
                }
                ExecOp::Formula {
                    compiled,
                    x_reg,
                    f_reg,
                    out_reg,
                } => {
                    let vars = FormulaVars {
                        t: ctx.elapsed_s,
                        x: x_reg.map(|r| self.registers[r]).unwrap_or(0.0),
                        f: f_reg.map(|r| self.registers[r]).unwrap_or(0.0),
                        cycle: 0.0,
                    };
                    self.registers[*out_reg] = compiled.eval(vars);
                }
                ExecOp::CascadeTrigger {
                    mon_reg,
                    cmd_reg,
                    threshold,
                    tolerance,
                    dwell_s,
                    acc_dwell_s,
                    trig_reg,
                    out_cmd_reg,
                } => {
                    let m = mon_reg.map(|r| self.registers[r]).unwrap_or(0.0);
                    if (m - *threshold).abs() <= *tolerance {
                        *acc_dwell_s += ctx.dt_s;
                    } else {
                        *acc_dwell_s = 0.0;
                    }
                    let fired = *acc_dwell_s >= *dwell_s;
                    self.registers[*trig_reg] = if fired { 1.0 } else { 0.0 };
                    let cmd = cmd_reg.map(|r| self.registers[r]).unwrap_or(0.0);
                    self.registers[*out_cmd_reg] = if fired { cmd } else { 0.0 };
                }
                ExecOp::PidFf {
                    pid,
                    sp_reg,
                    fb_reg,
                    out_reg,
                    err_reg,
                } => {
                    let sp = sp_reg.map(|r| self.registers[r]).unwrap_or(0.0);
                    let fb = fb_reg.map(|r| self.registers[r]).unwrap_or(0.0);
                    let res = pid.step(
                        ProfilePoint {
                            value: sp,
                            ..Default::default()
                        },
                        fb,
                        ctx.dt_s,
                    );
                    self.registers[*out_reg] = res.output;
                    self.registers[*err_reg] = res.following_error;
                }
                ExecOp::ScaleOffset {
                    in_reg,
                    gain,
                    offset,
                    out_reg,
                } => {
                    let x = in_reg.map(|r| self.registers[r]).unwrap_or(0.0);
                    self.registers[*out_reg] = x * (*gain) + *offset;
                }
                ExecOp::Comparator {
                    in_reg,
                    threshold,
                    greater_than,
                    out_reg,
                } => {
                    let x = in_reg.map(|r| self.registers[r]).unwrap_or(0.0);
                    let ok = if *greater_than {
                        x >= *threshold
                    } else {
                        x <= *threshold
                    };
                    self.registers[*out_reg] = if ok { 1.0 } else { 0.0 };
                }
                ExecOp::SafetyLimit {
                    in_reg,
                    min_val,
                    max_val,
                    auto_stop,
                    out_reg,
                    alarm_reg,
                } => {
                    let x = in_reg.map(|r| self.registers[r]).unwrap_or(0.0);
                    let out_of_range = x < *min_val || x > *max_val;
                    self.registers[*out_reg] = x.clamp(*min_val, *max_val);
                    self.registers[*alarm_reg] = if out_of_range { 1.0 } else { 0.0 };
                    if out_of_range && *auto_stop {
                        ctx.process_image.trigger_estop();
                    }
                }
                ExecOp::LoggerGate => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{GraphEdge, GraphNode};
    use core_engine::ProcessImage;

    #[test]
    fn default_graph_compiles_and_roundtrips_json_toml() {
        let g = ScenarioGraph::default_cascade_demo();
        let json = g.to_json().unwrap();
        let g2 = ScenarioGraph::from_json(&json).unwrap();
        let toml_s = g2.to_toml().unwrap();
        let g3 = ScenarioGraph::from_toml(&toml_s).unwrap();
        let mut plan = CompiledGraphPlan::compile(&g3).unwrap();
        assert!(plan.op_count() >= 7);

        let pi = ProcessImage::new();
        let mut outs = [0.0; 4];
        let mut ctx = EngineStepContext {
            elapsed_s: 0.1,
            dt_s: 0.001,
            estopped: false,
            running: true,
            targets: [0.0; 4],
            outputs: &mut outs,
            process_image: &pi,
            calibrations: &[],
            timestamp_ns: 1000,
        };
        plan.execute_tick(&mut ctx);
    }

    #[test]
    fn algebraic_cycle_is_rejected() {
        let g = ScenarioGraph {
            name: "Cycle".into(),
            nodes: vec![
                GraphNode { id: 1, pos: [0.0, 0.0], kind: NodeBlockKind::ScaleOffset { gain: 1.0, offset: 0.0 } },
                GraphNode { id: 2, pos: [10.0, 0.0], kind: NodeBlockKind::ScaleOffset { gain: 1.0, offset: 0.0 } },
            ],
            edges: vec![
                GraphEdge { from_node: 1, from_port: 0, to_node: 2, to_port: 0 },
                GraphEdge { from_node: 2, from_port: 0, to_node: 1, to_port: 0 },
            ],
        };
        assert!(CompiledGraphPlan::compile(&g).is_err());
    }
}
