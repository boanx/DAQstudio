use arrow_schema::{DataType, Field, Schema};
use core_engine::ChannelCalibration;
use std::collections::HashMap;
use std::sync::Arc;

pub const COMMAND_COL_NAMES: [&str; 8] = [
    "commands.silindir_a_target",
    "commands.vana_b_target",
    "commands.silindir_c_target",
    "commands.ao0_valve_v",
    "commands.ao1_flow_v",
    "commands.ao2_force_v",
    "commands.target_vel_a",
    "commands.target_acc_a",
];

pub const FEEDBACK_COL_NAMES: [&str; 16] = [
    "feedbacks.ch0_pos_a_mm",
    "feedbacks.ch1_force_c_kn",
    "feedbacks.ch2_flow_b_lpm",
    "feedbacks.ch3_pressure_bar",
    "feedbacks.ch4_temp_c",
    "feedbacks.ch5_valve_current_ma",
    "feedbacks.ch6_supply_v",
    "feedbacks.ch7_rtd_ohm",
    "feedbacks.ch0_raw_v",
    "feedbacks.ch1_raw_ma",
    "feedbacks.ch2_raw_v",
    "feedbacks.ch3_raw_ma",
    "feedbacks.ch4_raw_ohm",
    "feedbacks.ch5_raw_ma",
    "feedbacks.ch6_raw_v",
    "feedbacks.ch7_raw_ohm",
];

pub const AUX_COL_NAMES: [&str; 12] = [
    "aux_params.err_a",
    "aux_params.err_b",
    "aux_params.err_c",
    "aux_params.loop_jitter_us",
    "aux_params.actual_hz",
    "aux_params.active_stage_idx",
    "aux_params.completed_loops",
    "aux_params.completion_pct",
    "aux_params.safety_trip_reason",
    "aux_params.estop_active",
    "aux_params.fault_count",
    "aux_params.cycle_tick",
];

/// Kullanıcının istediği sütun adlandırma şemasına (`global_timestamp_ns`, `test_elapsed_ms`,
/// `commands.*`, `feedbacks.*`, `aux_params.*`) ve zengin meta veriye sahip Arrow şemasını üretir.
pub fn build_daq_schema(
    scenario_name: &str,
    loop_hz: f64,
    calibrations: &[ChannelCalibration],
    scenario_json: &str,
) -> Arc<Schema> {
    let mut fields = Vec::with_capacity(2 + COMMAND_COL_NAMES.len() + FEEDBACK_COL_NAMES.len() + AUX_COL_NAMES.len());
    fields.push(Field::new("global_timestamp_ns", DataType::Int64, false));
    fields.push(Field::new("test_elapsed_ms", DataType::Float64, false));
    for name in COMMAND_COL_NAMES {
        fields.push(Field::new(name, DataType::Float64, false));
    }
    for name in FEEDBACK_COL_NAMES {
        fields.push(Field::new(name, DataType::Float64, false));
    }
    for name in AUX_COL_NAMES {
        fields.push(Field::new(name, DataType::Float64, false));
    }

    let mut meta = HashMap::new();
    meta.insert("daqstudio.version".to_string(), "0.1.0".to_string());
    meta.insert("daqstudio.scenario".to_string(), scenario_name.to_string());
    meta.insert("daqstudio.loop_hz".to_string(), format!("{loop_hz:.3}"));
    if !scenario_json.is_empty() {
        meta.insert("daqstudio.scenario_json".to_string(), scenario_json.to_string());
    }
    for cal in calibrations {
        meta.insert(
            format!("daqstudio.ch{}.meta", cal.channel_id),
            format!(
                "{}|{}|{}|{}|limits=[{},{}]",
                cal.name,
                cal.quantity.display_name(),
                cal.unit.symbol(),
                cal.electrical.display_name(),
                cal.operating_min,
                cal.operating_max
            ),
        );
    }

    Arc::new(Schema::new_with_metadata(fields, meta))
}
