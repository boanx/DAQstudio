//! NI-DAQmx C ABI tanımları.
//! KRİTİK: Derleme zamanında `#[link(name = "nicaiu")]` KESİNLİKLE YAPILMAZ!
//! Tüm fonksiyon işaretçileri çalışma anında `libloading` ile dinamik yüklenir.

use std::ffi::{c_char, c_void};

pub type TaskHandle = *mut c_void;
pub type Int32 = i32;
pub type UInt32 = u32;
pub type UInt64 = u64;
pub type Bool32 = u32;
pub type Float64 = f64;

pub const DAQMX_VAL_CFG_DEFAULT: Int32 = -1;
pub const DAQMX_VAL_VOLTS: Int32 = 10348;
pub const DAQMX_VAL_AMPS: Int32 = 10342;
pub const DAQMX_VAL_OHMS: Int32 = 10384;
pub const DAQMX_VAL_RISING: Int32 = 10280;
pub const DAQMX_VAL_CONT_SAMPS: Int32 = 10123;
pub const DAQMX_VAL_GROUP_BY_CHANNEL: Bool32 = 0;
pub const DAQMX_VAL_GROUP_BY_SCAN_NUMBER: Bool32 = 1;
pub const DAQMX_VAL_INTERNAL: Int32 = 10200;

pub type FnCreateTask = unsafe extern "C" fn(task_name: *const c_char, task_handle: *mut TaskHandle) -> Int32;
pub type FnCreateAIVoltageChan = unsafe extern "C" fn(
    task_handle: TaskHandle,
    physical_channel: *const c_char,
    name_to_assign: *const c_char,
    terminal_config: Int32,
    min_val: Float64,
    max_val: Float64,
    units: Int32,
    custom_scale_name: *const c_char,
) -> Int32;
pub type FnCreateAICurrentChan = unsafe extern "C" fn(
    task_handle: TaskHandle,
    physical_channel: *const c_char,
    name_to_assign: *const c_char,
    terminal_config: Int32,
    min_val: Float64,
    max_val: Float64,
    units: Int32,
    shunt_resistor_loc: Int32,
    ext_shunt_resistor_val: Float64,
    custom_scale_name: *const c_char,
) -> Int32;
pub type FnCreateAIResistanceChan = unsafe extern "C" fn(
    task_handle: TaskHandle,
    physical_channel: *const c_char,
    name_to_assign: *const c_char,
    min_val: Float64,
    max_val: Float64,
    units: Int32,
    resistance_config: Int32,
    current_excit_source: Int32,
    current_excit_val: Float64,
    custom_scale_name: *const c_char,
) -> Int32;
pub type FnCreateAOVoltageChan = unsafe extern "C" fn(
    task_handle: TaskHandle,
    physical_channel: *const c_char,
    name_to_assign: *const c_char,
    min_val: Float64,
    max_val: Float64,
    units: Int32,
    custom_scale_name: *const c_char,
) -> Int32;
pub type FnCfgSampClkTiming = unsafe extern "C" fn(
    task_handle: TaskHandle,
    source: *const c_char,
    rate: Float64,
    active_edge: Int32,
    sample_mode: Int32,
    samps_per_chan: UInt64,
) -> Int32;
pub type FnStartTask = unsafe extern "C" fn(task_handle: TaskHandle) -> Int32;
pub type FnReadAnalogF64 = unsafe extern "C" fn(
    task_handle: TaskHandle,
    num_samps_per_chan: Int32,
    timeout: Float64,
    fill_mode: Bool32,
    read_array: *mut Float64,
    array_size_in_samps: UInt32,
    samps_per_chan_read: *mut Int32,
    reserved: *mut Bool32,
) -> Int32;
pub type FnWriteAnalogF64 = unsafe extern "C" fn(
    task_handle: TaskHandle,
    num_samps_per_chan: Int32,
    auto_start: Bool32,
    timeout: Float64,
    data_layout: Bool32,
    write_array: *const Float64,
    samps_per_chan_written: *mut Int32,
    reserved: *mut Bool32,
) -> Int32;
pub type FnStopTask = unsafe extern "C" fn(task_handle: TaskHandle) -> Int32;
pub type FnClearTask = unsafe extern "C" fn(task_handle: TaskHandle) -> Int32;
pub type FnGetExtendedErrorInfo = unsafe extern "C" fn(error_string: *mut c_char, buffer_size: UInt32) -> Int32;
