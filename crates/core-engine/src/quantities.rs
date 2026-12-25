use serde::{Deserialize, Serialize};
use std::fmt;

/// Ön tanımlı endüstriyel fiziksel ölçüm büyüklükleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PhysicalQuantity {
    Position,
    Force,
    Pressure,
    Flow,
    Temperature,
    Current,
    Voltage,
    Resistance,
    Velocity,
    Torque,
}

impl PhysicalQuantity {
    pub const ALL: &'static [PhysicalQuantity] = &[
        PhysicalQuantity::Position,
        PhysicalQuantity::Force,
        PhysicalQuantity::Pressure,
        PhysicalQuantity::Flow,
        PhysicalQuantity::Temperature,
        PhysicalQuantity::Current,
        PhysicalQuantity::Voltage,
        PhysicalQuantity::Resistance,
        PhysicalQuantity::Velocity,
        PhysicalQuantity::Torque,
    ];

    pub fn display_name(&self) -> &'static str {
        match self {
            PhysicalQuantity::Position => "Konum",
            PhysicalQuantity::Force => "Kuvvet",
            PhysicalQuantity::Pressure => "Basınç",
            PhysicalQuantity::Flow => "Akış (Debi)",
            PhysicalQuantity::Temperature => "Sıcaklık",
            PhysicalQuantity::Current => "Akım",
            PhysicalQuantity::Voltage => "Voltaj",
            PhysicalQuantity::Resistance => "Direnç",
            PhysicalQuantity::Velocity => "Hız",
            PhysicalQuantity::Torque => "Tork",
        }
    }

    pub fn default_unit(&self) -> MeasurementUnit {
        match self {
            PhysicalQuantity::Position => MeasurementUnit::Mm,
            PhysicalQuantity::Force => MeasurementUnit::KiloNewton,
            PhysicalQuantity::Pressure => MeasurementUnit::Bar,
            PhysicalQuantity::Flow => MeasurementUnit::LPerMin,
            PhysicalQuantity::Temperature => MeasurementUnit::Celsius,
            PhysicalQuantity::Current => MeasurementUnit::MilliAmpere,
            PhysicalQuantity::Voltage => MeasurementUnit::Volt,
            PhysicalQuantity::Resistance => MeasurementUnit::Ohm,
            PhysicalQuantity::Velocity => MeasurementUnit::MmPerSec,
            PhysicalQuantity::Torque => MeasurementUnit::NewtonMeter,
        }
    }

    pub fn supported_units(&self) -> &'static [MeasurementUnit] {
        match self {
            PhysicalQuantity::Position => &[
                MeasurementUnit::Mm,
                MeasurementUnit::Cm,
                MeasurementUnit::Meter,
                MeasurementUnit::MicroMeter,
                MeasurementUnit::Inch,
                MeasurementUnit::Degree,
                MeasurementUnit::Radian,
            ],
            PhysicalQuantity::Force => &[
                MeasurementUnit::Newton,
                MeasurementUnit::KiloNewton,
                MeasurementUnit::MegaNewton,
                MeasurementUnit::Kgf,
                MeasurementUnit::Gf,
                MeasurementUnit::Lbf,
            ],
            PhysicalQuantity::Pressure => &[
                MeasurementUnit::Bar,
                MeasurementUnit::MilliBar,
                MeasurementUnit::KiloPascal,
                MeasurementUnit::MegaPascal,
                MeasurementUnit::Pascal,
                MeasurementUnit::Psi,
            ],
            PhysicalQuantity::Flow => &[
                MeasurementUnit::LPerMin,
                MeasurementUnit::LPerSec,
                MeasurementUnit::M3PerHour,
                MeasurementUnit::MlPerMin,
                MeasurementUnit::Gpm,
            ],
            PhysicalQuantity::Temperature => &[
                MeasurementUnit::Celsius,
                MeasurementUnit::Fahrenheit,
                MeasurementUnit::Kelvin,
            ],
            PhysicalQuantity::Current => &[
                MeasurementUnit::MilliAmpere,
                MeasurementUnit::Ampere,
                MeasurementUnit::MicroAmpere,
            ],
            PhysicalQuantity::Voltage => &[
                MeasurementUnit::Volt,
                MeasurementUnit::MilliVolt,
            ],
            PhysicalQuantity::Resistance => &[
                MeasurementUnit::Ohm,
                MeasurementUnit::KiloOhm,
                MeasurementUnit::MilliOhm,
            ],
            PhysicalQuantity::Velocity => &[
                MeasurementUnit::MmPerSec,
                MeasurementUnit::MPerSec,
                MeasurementUnit::Rpm,
            ],
            PhysicalQuantity::Torque => &[
                MeasurementUnit::NewtonMeter,
                MeasurementUnit::KiloNewtonMeter,
            ],
        }
    }
}

impl fmt::Display for PhysicalQuantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Mühendislik birimleri ve SI tabanına dönüşüm tanımları.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MeasurementUnit {
    // Konum
    Mm,
    Cm,
    Meter,
    MicroMeter,
    Inch,
    Degree,
    Radian,
    // Kuvvet
    Newton,
    KiloNewton,
    MegaNewton,
    Kgf,
    Gf,
    Lbf,
    // Basınç
    Bar,
    MilliBar,
    KiloPascal,
    MegaPascal,
    Pascal,
    Psi,
    // Akış
    LPerMin,
    LPerSec,
    M3PerHour,
    MlPerMin,
    Gpm,
    // Sıcaklık
    Celsius,
    Fahrenheit,
    Kelvin,
    // Akım
    MilliAmpere,
    Ampere,
    MicroAmpere,
    // Voltaj
    Volt,
    MilliVolt,
    // Direnç
    Ohm,
    KiloOhm,
    MilliOhm,
    // Hız
    MmPerSec,
    MPerSec,
    Rpm,
    // Tork
    NewtonMeter,
    KiloNewtonMeter,
}

impl MeasurementUnit {
    pub fn symbol(&self) -> &'static str {
        match self {
            MeasurementUnit::Mm => "mm",
            MeasurementUnit::Cm => "cm",
            MeasurementUnit::Meter => "m",
            MeasurementUnit::MicroMeter => "µm",
            MeasurementUnit::Inch => "in",
            MeasurementUnit::Degree => "°",
            MeasurementUnit::Radian => "rad",
            MeasurementUnit::Newton => "N",
            MeasurementUnit::KiloNewton => "kN",
            MeasurementUnit::MegaNewton => "MN",
            MeasurementUnit::Kgf => "kgf",
            MeasurementUnit::Gf => "gf",
            MeasurementUnit::Lbf => "lbf",
            MeasurementUnit::Bar => "bar",
            MeasurementUnit::MilliBar => "mbar",
            MeasurementUnit::KiloPascal => "kPa",
            MeasurementUnit::MegaPascal => "MPa",
            MeasurementUnit::Pascal => "Pa",
            MeasurementUnit::Psi => "psi",
            MeasurementUnit::LPerMin => "L/min",
            MeasurementUnit::LPerSec => "L/s",
            MeasurementUnit::M3PerHour => "m³/h",
            MeasurementUnit::MlPerMin => "mL/min",
            MeasurementUnit::Gpm => "GPM",
            MeasurementUnit::Celsius => "°C",
            MeasurementUnit::Fahrenheit => "°F",
            MeasurementUnit::Kelvin => "K",
            MeasurementUnit::MilliAmpere => "mA",
            MeasurementUnit::Ampere => "A",
            MeasurementUnit::MicroAmpere => "µA",
            MeasurementUnit::Volt => "V",
            MeasurementUnit::MilliVolt => "mV",
            MeasurementUnit::Ohm => "Ω",
            MeasurementUnit::KiloOhm => "kΩ",
            MeasurementUnit::MilliOhm => "mΩ",
            MeasurementUnit::MmPerSec => "mm/s",
            MeasurementUnit::MPerSec => "m/s",
            MeasurementUnit::Rpm => "RPM",
            MeasurementUnit::NewtonMeter => "N·m",
            MeasurementUnit::KiloNewtonMeter => "kN·m",
        }
    }

    /// Değeri ait olduğu büyüklüğün SI taban birimine çevirir.
    /// (Konum: m [açılar rad], Kuvvet: N, Basınç: Pa, Akış: m³/s, Sıcaklık: K,
    ///  Akım: A, Voltaj: V, Direnç: Ω, Hız: m/s [RPM kendi ölçeğinde], Tork: N·m)
    pub fn to_si(&self, value: f64) -> f64 {
        match self {
            MeasurementUnit::Mm => value * 1e-3,
            MeasurementUnit::Cm => value * 1e-2,
            MeasurementUnit::Meter => value,
            MeasurementUnit::MicroMeter => value * 1e-6,
            MeasurementUnit::Inch => value * 0.0254,
            MeasurementUnit::Degree => value.to_radians(),
            MeasurementUnit::Radian => value,

            MeasurementUnit::Newton => value,
            MeasurementUnit::KiloNewton => value * 1e3,
            MeasurementUnit::MegaNewton => value * 1e6,
            MeasurementUnit::Kgf => value * 9.806_65,
            MeasurementUnit::Gf => value * 9.806_65e-3,
            MeasurementUnit::Lbf => value * 4.448_221_615_260_5,

            MeasurementUnit::Bar => value * 1e5,
            MeasurementUnit::MilliBar => value * 100.0,
            MeasurementUnit::KiloPascal => value * 1e3,
            MeasurementUnit::MegaPascal => value * 1e6,
            MeasurementUnit::Pascal => value,
            MeasurementUnit::Psi => value * 6_894.757_293_168,

            MeasurementUnit::LPerMin => value / 60_000.0,
            MeasurementUnit::LPerSec => value / 1_000.0,
            MeasurementUnit::M3PerHour => value / 3_600.0,
            MeasurementUnit::MlPerMin => value / 60_000_000.0,
            MeasurementUnit::Gpm => value * 3.785_411_784 / 60_000.0,

            MeasurementUnit::Celsius => value + 273.15,
            MeasurementUnit::Fahrenheit => (value - 32.0) * (5.0 / 9.0) + 273.15,
            MeasurementUnit::Kelvin => value,

            MeasurementUnit::MilliAmpere => value * 1e-3,
            MeasurementUnit::Ampere => value,
            MeasurementUnit::MicroAmpere => value * 1e-6,

            MeasurementUnit::Volt => value,
            MeasurementUnit::MilliVolt => value * 1e-3,

            MeasurementUnit::Ohm => value,
            MeasurementUnit::KiloOhm => value * 1e3,
            MeasurementUnit::MilliOhm => value * 1e-3,

            MeasurementUnit::MmPerSec => value * 1e-3,
            MeasurementUnit::MPerSec => value,
            MeasurementUnit::Rpm => value,

            MeasurementUnit::NewtonMeter => value,
            MeasurementUnit::KiloNewtonMeter => value * 1e3,
        }
    }

    /// SI taban birimindeki değeri bu birime çevirir.
    pub fn from_si(&self, si: f64) -> f64 {
        match self {
            MeasurementUnit::Mm => si * 1e3,
            MeasurementUnit::Cm => si * 1e2,
            MeasurementUnit::Meter => si,
            MeasurementUnit::MicroMeter => si * 1e6,
            MeasurementUnit::Inch => si / 0.0254,
            MeasurementUnit::Degree => si.to_degrees(),
            MeasurementUnit::Radian => si,

            MeasurementUnit::Newton => si,
            MeasurementUnit::KiloNewton => si * 1e-3,
            MeasurementUnit::MegaNewton => si * 1e-6,
            MeasurementUnit::Kgf => si / 9.806_65,
            MeasurementUnit::Gf => si / 9.806_65e-3,
            MeasurementUnit::Lbf => si / 4.448_221_615_260_5,

            MeasurementUnit::Bar => si * 1e-5,
            MeasurementUnit::MilliBar => si * 1e-2,
            MeasurementUnit::KiloPascal => si * 1e-3,
            MeasurementUnit::MegaPascal => si * 1e-6,
            MeasurementUnit::Pascal => si,
            MeasurementUnit::Psi => si / 6_894.757_293_168,

            MeasurementUnit::LPerMin => si * 60_000.0,
            MeasurementUnit::LPerSec => si * 1_000.0,
            MeasurementUnit::M3PerHour => si * 3_600.0,
            MeasurementUnit::MlPerMin => si * 60_000_000.0,
            MeasurementUnit::Gpm => si * 60_000.0 / 3.785_411_784,

            MeasurementUnit::Celsius => si - 273.15,
            MeasurementUnit::Fahrenheit => (si - 273.15) * (9.0 / 5.0) + 32.0,
            MeasurementUnit::Kelvin => si,

            MeasurementUnit::MilliAmpere => si * 1e3,
            MeasurementUnit::Ampere => si,
            MeasurementUnit::MicroAmpere => si * 1e6,

            MeasurementUnit::Volt => si,
            MeasurementUnit::MilliVolt => si * 1e3,

            MeasurementUnit::Ohm => si,
            MeasurementUnit::KiloOhm => si * 1e-3,
            MeasurementUnit::MilliOhm => si * 1e3,

            MeasurementUnit::MmPerSec => si * 1e3,
            MeasurementUnit::MPerSec => si,
            MeasurementUnit::Rpm => si,

            MeasurementUnit::NewtonMeter => si,
            MeasurementUnit::KiloNewtonMeter => si * 1e-3,
        }
    }

    /// Aynı fiziksel büyüklükteki iki birim arasında değer dönüştürür.
    pub fn convert_value(value: f64, from: MeasurementUnit, to: MeasurementUnit) -> f64 {
        if from == to {
            return value;
        }
        to.from_si(from.to_si(value))
    }
}

impl fmt::Display for MeasurementUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

/// Sensörün donanımdan okunan elektriksel ham sinyal türü.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ElectricalInputKind {
    Voltage,
    Current,
    Resistance,
}

impl ElectricalInputKind {
    pub fn display_name(&self) -> &'static str {
        match self {
            ElectricalInputKind::Voltage => "Voltaj",
            ElectricalInputKind::Current => "Akım",
            ElectricalInputKind::Resistance => "Direnç",
        }
    }

    pub fn raw_unit_symbol(&self) -> &'static str {
        match self {
            ElectricalInputKind::Voltage => "V",
            ElectricalInputKind::Current => "mA",
            ElectricalInputKind::Resistance => "Ω",
        }
    }
}

/// Ön tanımlı elektriksel sensör giriş aralıkları ve kopuk kablo eşikleri.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ElectricalPreset {
    VoltagePm10V,
    Voltage0To10V,
    VoltagePm5V,
    Voltage0To5V,
    BridgeMvPerV { max_mv_per_v: f64 },
    Current4To20mA,
    Current0To20mA,
    CurrentPm20mA,
    RtdPt100,
    RtdPt1000,
    Potentiometer0To5kOhm,
    Potentiometer0To10kOhm,
    CustomRange {
        kind: ElectricalInputKind,
        min_raw: f64,
        max_raw: f64,
        wire_break_low: Option<f64>,
        wire_break_high: Option<f64>,
    },
}

impl ElectricalPreset {
    pub fn standard_presets() -> Vec<ElectricalPreset> {
        vec![
            ElectricalPreset::VoltagePm10V,
            ElectricalPreset::Voltage0To10V,
            ElectricalPreset::VoltagePm5V,
            ElectricalPreset::Voltage0To5V,
            ElectricalPreset::BridgeMvPerV { max_mv_per_v: 2.0 },
            ElectricalPreset::Current4To20mA,
            ElectricalPreset::Current0To20mA,
            ElectricalPreset::CurrentPm20mA,
            ElectricalPreset::RtdPt100,
            ElectricalPreset::RtdPt1000,
            ElectricalPreset::Potentiometer0To5kOhm,
            ElectricalPreset::Potentiometer0To10kOhm,
        ]
    }

    pub fn kind(&self) -> ElectricalInputKind {
        match self {
            ElectricalPreset::VoltagePm10V
            | ElectricalPreset::Voltage0To10V
            | ElectricalPreset::VoltagePm5V
            | ElectricalPreset::Voltage0To5V
            | ElectricalPreset::BridgeMvPerV { .. } => ElectricalInputKind::Voltage,
            ElectricalPreset::Current4To20mA
            | ElectricalPreset::Current0To20mA
            | ElectricalPreset::CurrentPm20mA => ElectricalInputKind::Current,
            ElectricalPreset::RtdPt100
            | ElectricalPreset::RtdPt1000
            | ElectricalPreset::Potentiometer0To5kOhm
            | ElectricalPreset::Potentiometer0To10kOhm => ElectricalInputKind::Resistance,
            ElectricalPreset::CustomRange { kind, .. } => *kind,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ElectricalPreset::VoltagePm10V => "Voltaj (±10 V)",
            ElectricalPreset::Voltage0To10V => "Voltaj (0..10 V)",
            ElectricalPreset::VoltagePm5V => "Voltaj (±5 V)",
            ElectricalPreset::Voltage0To5V => "Voltaj (0..5 V)",
            ElectricalPreset::BridgeMvPerV { .. } => "Köprü (mV/V)",
            ElectricalPreset::Current4To20mA => "Akım (4..20 mA)",
            ElectricalPreset::Current0To20mA => "Akım (0..20 mA)",
            ElectricalPreset::CurrentPm20mA => "Akım (±20 mA)",
            ElectricalPreset::RtdPt100 => "RTD PT100 (Ω)",
            ElectricalPreset::RtdPt1000 => "RTD PT1000 (Ω)",
            ElectricalPreset::Potentiometer0To5kOhm => "Potansiyometre (0..5 kΩ)",
            ElectricalPreset::Potentiometer0To10kOhm => "Potansiyometre (0..10 kΩ)",
            ElectricalPreset::CustomRange { .. } => "Özel Elektriksel Aralık",
        }
    }

    pub fn raw_unit_symbol(&self) -> &'static str {
        match self {
            ElectricalPreset::BridgeMvPerV { .. } => "mV/V",
            _ => self.kind().raw_unit_symbol(),
        }
    }

    /// `(min_raw, max_raw)` elektriksel çalışma aralığını döndürür.
    pub fn raw_range(&self) -> (f64, f64) {
        match self {
            ElectricalPreset::VoltagePm10V => (-10.0, 10.0),
            ElectricalPreset::Voltage0To10V => (0.0, 10.0),
            ElectricalPreset::VoltagePm5V => (-5.0, 5.0),
            ElectricalPreset::Voltage0To5V => (0.0, 5.0),
            ElectricalPreset::BridgeMvPerV { max_mv_per_v } => (-*max_mv_per_v, *max_mv_per_v),
            ElectricalPreset::Current4To20mA => (4.0, 20.0),
            ElectricalPreset::Current0To20mA => (0.0, 20.0),
            ElectricalPreset::CurrentPm20mA => (-20.0, 20.0),
            ElectricalPreset::RtdPt100 => (80.0, 200.0),
            ElectricalPreset::RtdPt1000 => (800.0, 2000.0),
            ElectricalPreset::Potentiometer0To5kOhm => (0.0, 5_000.0),
            ElectricalPreset::Potentiometer0To10kOhm => (0.0, 10_000.0),
            ElectricalPreset::CustomRange {
                min_raw, max_raw, ..
            } => (*min_raw, *max_raw),
        }
    }

    /// Kopuk kablo / kısa devre eşiklerini `(low, high)` olarak döndürür.
    pub fn wire_break_thresholds(&self) -> (Option<f64>, Option<f64>) {
        match self {
            ElectricalPreset::Current4To20mA => (Some(3.6), Some(21.5)),
            ElectricalPreset::RtdPt100 => (Some(18.0), Some(400.0)),
            ElectricalPreset::RtdPt1000 => (Some(180.0), Some(4_000.0)),
            ElectricalPreset::CustomRange {
                wire_break_low,
                wire_break_high,
                ..
            } => (*wire_break_low, *wire_break_high),
            _ => (None, None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_conversions_are_accurate() {
        let kn = MeasurementUnit::convert_value(1000.0, MeasurementUnit::Newton, MeasurementUnit::KiloNewton);
        assert!((kn - 1.0).abs() < 1e-9);

        let psi = MeasurementUnit::convert_value(1.0, MeasurementUnit::Bar, MeasurementUnit::Psi);
        assert!((psi - 14.503_773_8).abs() < 1e-4);

        let f = MeasurementUnit::convert_value(100.0, MeasurementUnit::Celsius, MeasurementUnit::Fahrenheit);
        assert!((f - 212.0).abs() < 1e-6);

        let m3h = MeasurementUnit::convert_value(60.0, MeasurementUnit::LPerMin, MeasurementUnit::M3PerHour);
        assert!((m3h - 3.6).abs() < 1e-9);
    }
}
