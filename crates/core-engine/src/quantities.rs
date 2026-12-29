use serde::{Deserialize, Serialize};
use std::fmt;

/// Ölçüm ve gösterim için birim sistemi filtresi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum UnitSystem {
    #[default]
    Metric,
    Imperial,
    All,
}

impl UnitSystem {
    pub const ALL: &'static [UnitSystem] = &[
        UnitSystem::Metric,
        UnitSystem::Imperial,
        UnitSystem::All,
    ];

    pub fn display_name(&self) -> &'static str {
        match self {
            UnitSystem::Metric => "Metrik (SI)",
            UnitSystem::Imperial => "Imperial (US)",
            UnitSystem::All => "Tümü (Metrik + Imperial)",
        }
    }

    pub fn short_name(&self) -> &'static str {
        match self {
            UnitSystem::Metric => "SI",
            UnitSystem::Imperial => "IMP",
            UnitSystem::All => "TÜM",
        }
    }
}

impl fmt::Display for UnitSystem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Ön tanımlı endüstriyel fiziksel ölçüm büyüklükleri (22 temel test büyüklüğü).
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
    Time,
    Acceleration,
    Strain,
    Stress,
    Mass,
    Power,
    Energy,
    Frequency,
    Volume,
    Angle,
    Viscosity,
    Humidity,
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
        PhysicalQuantity::Time,
        PhysicalQuantity::Acceleration,
        PhysicalQuantity::Strain,
        PhysicalQuantity::Stress,
        PhysicalQuantity::Mass,
        PhysicalQuantity::Power,
        PhysicalQuantity::Energy,
        PhysicalQuantity::Frequency,
        PhysicalQuantity::Volume,
        PhysicalQuantity::Angle,
        PhysicalQuantity::Viscosity,
        PhysicalQuantity::Humidity,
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
            PhysicalQuantity::Time => "Zaman",
            PhysicalQuantity::Acceleration => "İvme",
            PhysicalQuantity::Strain => "Birim Şekil Değiştirme (Strain)",
            PhysicalQuantity::Stress => "Gerilme (Stress)",
            PhysicalQuantity::Mass => "Kütle",
            PhysicalQuantity::Power => "Güç",
            PhysicalQuantity::Energy => "Enerji / İş",
            PhysicalQuantity::Frequency => "Frekans",
            PhysicalQuantity::Volume => "Hacim",
            PhysicalQuantity::Angle => "Açı",
            PhysicalQuantity::Viscosity => "Viskozite",
            PhysicalQuantity::Humidity => "Bağıl Nem",
        }
    }

    pub fn default_unit(&self) -> MeasurementUnit {
        self.default_unit_for(UnitSystem::Metric)
    }

    pub fn default_unit_for(&self, sys: UnitSystem) -> MeasurementUnit {
        match sys {
            UnitSystem::Imperial => match self {
                PhysicalQuantity::Position => MeasurementUnit::Inch,
                PhysicalQuantity::Force => MeasurementUnit::Lbf,
                PhysicalQuantity::Pressure => MeasurementUnit::Psi,
                PhysicalQuantity::Flow => MeasurementUnit::Gpm,
                PhysicalQuantity::Temperature => MeasurementUnit::Fahrenheit,
                PhysicalQuantity::Current => MeasurementUnit::MilliAmpere,
                PhysicalQuantity::Voltage => MeasurementUnit::Volt,
                PhysicalQuantity::Resistance => MeasurementUnit::Ohm,
                PhysicalQuantity::Velocity => MeasurementUnit::InchPerSec,
                PhysicalQuantity::Torque => MeasurementUnit::PoundFoot,
                PhysicalQuantity::Time => MeasurementUnit::Second,
                PhysicalQuantity::Acceleration => MeasurementUnit::InPerSec2,
                PhysicalQuantity::Strain => MeasurementUnit::InPerIn,
                PhysicalQuantity::Stress => MeasurementUnit::Psi,
                PhysicalQuantity::Mass => MeasurementUnit::PoundMass,
                PhysicalQuantity::Power => MeasurementUnit::Horsepower,
                PhysicalQuantity::Energy => MeasurementUnit::FtLbf,
                PhysicalQuantity::Frequency => MeasurementUnit::Hertz,
                PhysicalQuantity::Volume => MeasurementUnit::GallonUs,
                PhysicalQuantity::Angle => MeasurementUnit::Degree,
                PhysicalQuantity::Viscosity => MeasurementUnit::SayboltUniversalSec,
                PhysicalQuantity::Humidity => MeasurementUnit::PercentRh,
            },
            UnitSystem::Metric | UnitSystem::All => match self {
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
                PhysicalQuantity::Time => MeasurementUnit::Second,
                PhysicalQuantity::Acceleration => MeasurementUnit::MPerSec2,
                PhysicalQuantity::Strain => MeasurementUnit::MicroStrain,
                PhysicalQuantity::Stress => MeasurementUnit::MegaPascal,
                PhysicalQuantity::Mass => MeasurementUnit::Kilogram,
                PhysicalQuantity::Power => MeasurementUnit::KiloWatt,
                PhysicalQuantity::Energy => MeasurementUnit::Joule,
                PhysicalQuantity::Frequency => MeasurementUnit::Hertz,
                PhysicalQuantity::Volume => MeasurementUnit::Liter,
                PhysicalQuantity::Angle => MeasurementUnit::Degree,
                PhysicalQuantity::Viscosity => MeasurementUnit::CentiStokes,
                PhysicalQuantity::Humidity => MeasurementUnit::PercentRh,
            },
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
                MeasurementUnit::Foot,
                MeasurementUnit::Mil,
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
                MeasurementUnit::Kip,
                MeasurementUnit::Ozf,
            ],
            PhysicalQuantity::Pressure => &[
                MeasurementUnit::Bar,
                MeasurementUnit::MilliBar,
                MeasurementUnit::KiloPascal,
                MeasurementUnit::MegaPascal,
                MeasurementUnit::Pascal,
                MeasurementUnit::Psi,
                MeasurementUnit::Ksi,
                MeasurementUnit::InHg,
                MeasurementUnit::InH2O,
            ],
            PhysicalQuantity::Flow => &[
                MeasurementUnit::LPerMin,
                MeasurementUnit::LPerSec,
                MeasurementUnit::M3PerHour,
                MeasurementUnit::MlPerMin,
                MeasurementUnit::Gpm,
                MeasurementUnit::Gph,
                MeasurementUnit::Cfm,
                MeasurementUnit::In3PerSec,
            ],
            PhysicalQuantity::Temperature => &[
                MeasurementUnit::Celsius,
                MeasurementUnit::Kelvin,
                MeasurementUnit::Fahrenheit,
                MeasurementUnit::Rankine,
            ],
            PhysicalQuantity::Current => &[
                MeasurementUnit::MilliAmpere,
                MeasurementUnit::Ampere,
                MeasurementUnit::MicroAmpere,
            ],
            PhysicalQuantity::Voltage => &[
                MeasurementUnit::Volt,
                MeasurementUnit::MilliVolt,
                MeasurementUnit::MicroVolt,
                MeasurementUnit::KiloVolt,
            ],
            PhysicalQuantity::Resistance => &[
                MeasurementUnit::Ohm,
                MeasurementUnit::KiloOhm,
                MeasurementUnit::MilliOhm,
                MeasurementUnit::MegaOhm,
            ],
            PhysicalQuantity::Velocity => &[
                MeasurementUnit::MmPerSec,
                MeasurementUnit::MPerSec,
                MeasurementUnit::KmPerHour,
                MeasurementUnit::Rpm,
                MeasurementUnit::InchPerSec,
                MeasurementUnit::FootPerSec,
                MeasurementUnit::FootPerMin,
                MeasurementUnit::Mph,
            ],
            PhysicalQuantity::Torque => &[
                MeasurementUnit::NewtonMeter,
                MeasurementUnit::KiloNewtonMeter,
                MeasurementUnit::NewtonMm,
                MeasurementUnit::PoundFoot,
                MeasurementUnit::PoundInch,
                MeasurementUnit::OunceInch,
            ],
            PhysicalQuantity::Time => &[
                MeasurementUnit::Second,
                MeasurementUnit::MilliSecond,
                MeasurementUnit::MicroSecond,
                MeasurementUnit::Minute,
                MeasurementUnit::Hour,
            ],
            PhysicalQuantity::Acceleration => &[
                MeasurementUnit::MPerSec2,
                MeasurementUnit::MmPerSec2,
                MeasurementUnit::GForce,
                MeasurementUnit::InPerSec2,
                MeasurementUnit::FtPerSec2,
            ],
            PhysicalQuantity::Strain => &[
                MeasurementUnit::MicroStrain,
                MeasurementUnit::MilliStrain,
                MeasurementUnit::PercentStrain,
                MeasurementUnit::MmPerM,
                MeasurementUnit::InPerIn,
            ],
            PhysicalQuantity::Stress => &[
                MeasurementUnit::MegaPascal,
                MeasurementUnit::KiloPascal,
                MeasurementUnit::GigaPascal,
                MeasurementUnit::NewtonPerMm2,
                MeasurementUnit::Psi,
                MeasurementUnit::Ksi,
            ],
            PhysicalQuantity::Mass => &[
                MeasurementUnit::Kilogram,
                MeasurementUnit::Gram,
                MeasurementUnit::Milligram,
                MeasurementUnit::MetricTon,
                MeasurementUnit::PoundMass,
                MeasurementUnit::OunceMass,
                MeasurementUnit::ShortTon,
            ],
            PhysicalQuantity::Power => &[
                MeasurementUnit::Watt,
                MeasurementUnit::KiloWatt,
                MeasurementUnit::MegaWatt,
                MeasurementUnit::Horsepower,
                MeasurementUnit::BtuPerHour,
                MeasurementUnit::FtLbfPerSec,
            ],
            PhysicalQuantity::Energy => &[
                MeasurementUnit::Joule,
                MeasurementUnit::KiloJoule,
                MeasurementUnit::WattHour,
                MeasurementUnit::KiloWattHour,
                MeasurementUnit::FtLbf,
                MeasurementUnit::Btu,
                MeasurementUnit::InLbf,
            ],
            PhysicalQuantity::Frequency => &[
                MeasurementUnit::Hertz,
                MeasurementUnit::KiloHertz,
                MeasurementUnit::MegaHertz,
                MeasurementUnit::Cpm,
            ],
            PhysicalQuantity::Volume => &[
                MeasurementUnit::Liter,
                MeasurementUnit::MilliLiter,
                MeasurementUnit::CubicMeter,
                MeasurementUnit::CubicCm,
                MeasurementUnit::GallonUs,
                MeasurementUnit::CubicInch,
                MeasurementUnit::CubicFoot,
                MeasurementUnit::FluidOunce,
            ],
            PhysicalQuantity::Angle => &[
                MeasurementUnit::Degree,
                MeasurementUnit::Radian,
                MeasurementUnit::MilliRadian,
                MeasurementUnit::Revolution,
            ],
            PhysicalQuantity::Viscosity => &[
                MeasurementUnit::CentiStokes,
                MeasurementUnit::CentiPoise,
                MeasurementUnit::PascalSec,
                MeasurementUnit::SayboltUniversalSec,
            ],
            PhysicalQuantity::Humidity => &[MeasurementUnit::PercentRh],
        }
    }

    pub fn units_for_system(&self, sys: UnitSystem) -> Vec<MeasurementUnit> {
        if sys == UnitSystem::All {
            return self.supported_units().to_vec();
        }
        let filtered: Vec<MeasurementUnit> = self
            .supported_units()
            .iter()
            .copied()
            .filter(|u| u.matches_system(sys))
            .collect();
        if filtered.is_empty() {
            self.supported_units().to_vec()
        } else {
            filtered
        }
    }
}

impl fmt::Display for PhysicalQuantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Mühendislik birimleri (Metrik/SI + Imperial/US + Evrensel) ve SI tabanına dönüşümleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MeasurementUnit {
    // Konum
    Mm,
    Cm,
    Meter,
    MicroMeter,
    Inch,
    Foot,
    Mil,
    Degree,
    Radian,
    // Kuvvet
    Newton,
    KiloNewton,
    MegaNewton,
    Kgf,
    Gf,
    Lbf,
    Kip,
    Ozf,
    // Basınç
    Bar,
    MilliBar,
    KiloPascal,
    MegaPascal,
    Pascal,
    Psi,
    Ksi,
    InHg,
    InH2O,
    // Akış
    LPerMin,
    LPerSec,
    M3PerHour,
    MlPerMin,
    Gpm,
    Gph,
    Cfm,
    In3PerSec,
    // Sıcaklık
    Celsius,
    Fahrenheit,
    Kelvin,
    Rankine,
    // Akım
    MilliAmpere,
    Ampere,
    MicroAmpere,
    // Voltaj
    Volt,
    MilliVolt,
    MicroVolt,
    KiloVolt,
    // Direnç
    Ohm,
    KiloOhm,
    MilliOhm,
    MegaOhm,
    // Hız
    MmPerSec,
    MPerSec,
    KmPerHour,
    Rpm,
    InchPerSec,
    FootPerSec,
    FootPerMin,
    Mph,
    // Tork
    NewtonMeter,
    KiloNewtonMeter,
    NewtonMm,
    PoundFoot,
    PoundInch,
    OunceInch,
    // Zaman
    Second,
    MilliSecond,
    MicroSecond,
    Minute,
    Hour,
    // İvme
    MPerSec2,
    MmPerSec2,
    GForce,
    InPerSec2,
    FtPerSec2,
    // Strain (Birim şekil değiştirme)
    MicroStrain,
    MilliStrain,
    PercentStrain,
    MmPerM,
    InPerIn,
    // Gerilme (Stress) — MegaPascal/KiloPascal/Psi/Ksi yukarıda mevcut
    GigaPascal,
    NewtonPerMm2,
    // Kütle
    Kilogram,
    Gram,
    Milligram,
    MetricTon,
    PoundMass,
    OunceMass,
    ShortTon,
    // Güç
    Watt,
    KiloWatt,
    MegaWatt,
    Horsepower,
    BtuPerHour,
    FtLbfPerSec,
    // Enerji
    Joule,
    KiloJoule,
    WattHour,
    KiloWattHour,
    FtLbf,
    Btu,
    InLbf,
    // Frekans
    Hertz,
    KiloHertz,
    MegaHertz,
    Cpm,
    // Hacim
    Liter,
    MilliLiter,
    CubicMeter,
    CubicCm,
    GallonUs,
    CubicInch,
    CubicFoot,
    FluidOunce,
    // Açı (Degree/Radian yukarıda mevcut)
    MilliRadian,
    Revolution,
    // Viskozite
    CentiStokes,
    CentiPoise,
    PascalSec,
    SayboltUniversalSec,
    // Bağıl Nem
    PercentRh,
}

impl MeasurementUnit {
    /// Birimin ait olduğu sistem (`UnitSystem::All` = evrensel birim, her iki sistemde de gösterilir).
    pub fn system(&self) -> UnitSystem {
        match self {
            // Imperial / US
            MeasurementUnit::Inch
            | MeasurementUnit::Foot
            | MeasurementUnit::Mil
            | MeasurementUnit::Lbf
            | MeasurementUnit::Kip
            | MeasurementUnit::Ozf
            | MeasurementUnit::Psi
            | MeasurementUnit::Ksi
            | MeasurementUnit::InHg
            | MeasurementUnit::InH2O
            | MeasurementUnit::Gpm
            | MeasurementUnit::Gph
            | MeasurementUnit::Cfm
            | MeasurementUnit::In3PerSec
            | MeasurementUnit::Fahrenheit
            | MeasurementUnit::Rankine
            | MeasurementUnit::InchPerSec
            | MeasurementUnit::FootPerSec
            | MeasurementUnit::FootPerMin
            | MeasurementUnit::Mph
            | MeasurementUnit::PoundFoot
            | MeasurementUnit::PoundInch
            | MeasurementUnit::OunceInch
            | MeasurementUnit::InPerSec2
            | MeasurementUnit::FtPerSec2
            | MeasurementUnit::InPerIn
            | MeasurementUnit::PoundMass
            | MeasurementUnit::OunceMass
            | MeasurementUnit::ShortTon
            | MeasurementUnit::Horsepower
            | MeasurementUnit::BtuPerHour
            | MeasurementUnit::FtLbfPerSec
            | MeasurementUnit::FtLbf
            | MeasurementUnit::Btu
            | MeasurementUnit::InLbf
            | MeasurementUnit::GallonUs
            | MeasurementUnit::CubicInch
            | MeasurementUnit::CubicFoot
            | MeasurementUnit::FluidOunce
            | MeasurementUnit::SayboltUniversalSec => UnitSystem::Imperial,

            // Evrensel (hem Metrik hem Imperial)
            MeasurementUnit::Degree
            | MeasurementUnit::Radian
            | MeasurementUnit::MilliRadian
            | MeasurementUnit::Revolution
            | MeasurementUnit::MilliAmpere
            | MeasurementUnit::Ampere
            | MeasurementUnit::MicroAmpere
            | MeasurementUnit::Volt
            | MeasurementUnit::MilliVolt
            | MeasurementUnit::MicroVolt
            | MeasurementUnit::KiloVolt
            | MeasurementUnit::Ohm
            | MeasurementUnit::KiloOhm
            | MeasurementUnit::MilliOhm
            | MeasurementUnit::MegaOhm
            | MeasurementUnit::Rpm
            | MeasurementUnit::Second
            | MeasurementUnit::MilliSecond
            | MeasurementUnit::MicroSecond
            | MeasurementUnit::Minute
            | MeasurementUnit::Hour
            | MeasurementUnit::GForce
            | MeasurementUnit::Hertz
            | MeasurementUnit::KiloHertz
            | MeasurementUnit::MegaHertz
            | MeasurementUnit::Cpm
            | MeasurementUnit::PercentRh => UnitSystem::All,

            // Metrik / SI
            _ => UnitSystem::Metric,
        }
    }

    pub fn matches_system(&self, sys: UnitSystem) -> bool {
        if sys == UnitSystem::All {
            return true;
        }
        let u_sys = self.system();
        u_sys == UnitSystem::All || u_sys == sys
    }

    pub fn symbol(&self) -> &'static str {
        match self {
            MeasurementUnit::Mm => "mm",
            MeasurementUnit::Cm => "cm",
            MeasurementUnit::Meter => "m",
            MeasurementUnit::MicroMeter => "µm",
            MeasurementUnit::Inch => "in",
            MeasurementUnit::Foot => "ft",
            MeasurementUnit::Mil => "mil",
            MeasurementUnit::Degree => "°",
            MeasurementUnit::Radian => "rad",
            MeasurementUnit::MilliRadian => "mrad",
            MeasurementUnit::Revolution => "rev",

            MeasurementUnit::Newton => "N",
            MeasurementUnit::KiloNewton => "kN",
            MeasurementUnit::MegaNewton => "MN",
            MeasurementUnit::Kgf => "kgf",
            MeasurementUnit::Gf => "gf",
            MeasurementUnit::Lbf => "lbf",
            MeasurementUnit::Kip => "kip",
            MeasurementUnit::Ozf => "ozf",

            MeasurementUnit::Bar => "bar",
            MeasurementUnit::MilliBar => "mbar",
            MeasurementUnit::KiloPascal => "kPa",
            MeasurementUnit::MegaPascal => "MPa",
            MeasurementUnit::GigaPascal => "GPa",
            MeasurementUnit::NewtonPerMm2 => "N/mm²",
            MeasurementUnit::Pascal => "Pa",
            MeasurementUnit::Psi => "psi",
            MeasurementUnit::Ksi => "ksi",
            MeasurementUnit::InHg => "inHg",
            MeasurementUnit::InH2O => "inH₂O",

            MeasurementUnit::LPerMin => "L/min",
            MeasurementUnit::LPerSec => "L/s",
            MeasurementUnit::M3PerHour => "m³/h",
            MeasurementUnit::MlPerMin => "mL/min",
            MeasurementUnit::Gpm => "GPM",
            MeasurementUnit::Gph => "GPH",
            MeasurementUnit::Cfm => "CFM",
            MeasurementUnit::In3PerSec => "in³/s",

            MeasurementUnit::Celsius => "°C",
            MeasurementUnit::Fahrenheit => "°F",
            MeasurementUnit::Kelvin => "K",
            MeasurementUnit::Rankine => "°R",

            MeasurementUnit::MilliAmpere => "mA",
            MeasurementUnit::Ampere => "A",
            MeasurementUnit::MicroAmpere => "µA",

            MeasurementUnit::Volt => "V",
            MeasurementUnit::MilliVolt => "mV",
            MeasurementUnit::MicroVolt => "µV",
            MeasurementUnit::KiloVolt => "kV",

            MeasurementUnit::Ohm => "Ω",
            MeasurementUnit::KiloOhm => "kΩ",
            MeasurementUnit::MilliOhm => "mΩ",
            MeasurementUnit::MegaOhm => "MΩ",

            MeasurementUnit::MmPerSec => "mm/s",
            MeasurementUnit::MPerSec => "m/s",
            MeasurementUnit::KmPerHour => "km/h",
            MeasurementUnit::Rpm => "RPM",
            MeasurementUnit::InchPerSec => "in/s",
            MeasurementUnit::FootPerSec => "ft/s",
            MeasurementUnit::FootPerMin => "ft/min",
            MeasurementUnit::Mph => "mph",

            MeasurementUnit::NewtonMeter => "N·m",
            MeasurementUnit::KiloNewtonMeter => "kN·m",
            MeasurementUnit::NewtonMm => "N·mm",
            MeasurementUnit::PoundFoot => "lb·ft",
            MeasurementUnit::PoundInch => "lb·in",
            MeasurementUnit::OunceInch => "oz·in",

            MeasurementUnit::Second => "s",
            MeasurementUnit::MilliSecond => "ms",
            MeasurementUnit::MicroSecond => "µs",
            MeasurementUnit::Minute => "min",
            MeasurementUnit::Hour => "h",

            MeasurementUnit::MPerSec2 => "m/s²",
            MeasurementUnit::MmPerSec2 => "mm/s²",
            MeasurementUnit::GForce => "g",
            MeasurementUnit::InPerSec2 => "in/s²",
            MeasurementUnit::FtPerSec2 => "ft/s²",

            MeasurementUnit::MicroStrain => "µε",
            MeasurementUnit::MilliStrain => "mε",
            MeasurementUnit::PercentStrain => "%ε",
            MeasurementUnit::MmPerM => "mm/m",
            MeasurementUnit::InPerIn => "in/in",

            MeasurementUnit::Kilogram => "kg",
            MeasurementUnit::Gram => "g",
            MeasurementUnit::Milligram => "mg",
            MeasurementUnit::MetricTon => "t",
            MeasurementUnit::PoundMass => "lb",
            MeasurementUnit::OunceMass => "oz",
            MeasurementUnit::ShortTon => "sh tn",

            MeasurementUnit::Watt => "W",
            MeasurementUnit::KiloWatt => "kW",
            MeasurementUnit::MegaWatt => "MW",
            MeasurementUnit::Horsepower => "HP",
            MeasurementUnit::BtuPerHour => "BTU/h",
            MeasurementUnit::FtLbfPerSec => "ft·lbf/s",

            MeasurementUnit::Joule => "J",
            MeasurementUnit::KiloJoule => "kJ",
            MeasurementUnit::WattHour => "Wh",
            MeasurementUnit::KiloWattHour => "kWh",
            MeasurementUnit::FtLbf => "ft·lbf",
            MeasurementUnit::Btu => "BTU",
            MeasurementUnit::InLbf => "in·lbf",

            MeasurementUnit::Hertz => "Hz",
            MeasurementUnit::KiloHertz => "kHz",
            MeasurementUnit::MegaHertz => "MHz",
            MeasurementUnit::Cpm => "CPM",

            MeasurementUnit::Liter => "L",
            MeasurementUnit::MilliLiter => "mL",
            MeasurementUnit::CubicMeter => "m³",
            MeasurementUnit::CubicCm => "cm³",
            MeasurementUnit::GallonUs => "gal (US)",
            MeasurementUnit::CubicInch => "in³",
            MeasurementUnit::CubicFoot => "ft³",
            MeasurementUnit::FluidOunce => "fl oz",

            MeasurementUnit::CentiStokes => "cSt",
            MeasurementUnit::CentiPoise => "cP",
            MeasurementUnit::PascalSec => "Pa·s",
            MeasurementUnit::SayboltUniversalSec => "SUS",

            MeasurementUnit::PercentRh => "%RH",
        }
    }

    /// Değeri ait olduğu büyüklüğün SI taban birimine çevirir.
    pub fn to_si(&self, value: f64) -> f64 {
        match self {
            // Konum / Uzunluk (SI: m) & Açı (SI: rad)
            MeasurementUnit::Mm => value * 1e-3,
            MeasurementUnit::Cm => value * 1e-2,
            MeasurementUnit::Meter => value,
            MeasurementUnit::MicroMeter => value * 1e-6,
            MeasurementUnit::Inch => value * 0.0254,
            MeasurementUnit::Foot => value * 0.3048,
            MeasurementUnit::Mil => value * 2.54e-5,
            MeasurementUnit::Degree => value.to_radians(),
            MeasurementUnit::Radian => value,
            MeasurementUnit::MilliRadian => value * 1e-3,
            MeasurementUnit::Revolution => value * std::f64::consts::TAU,

            // Kuvvet (SI: N)
            MeasurementUnit::Newton => value,
            MeasurementUnit::KiloNewton => value * 1e3,
            MeasurementUnit::MegaNewton => value * 1e6,
            MeasurementUnit::Kgf => value * 9.806_65,
            MeasurementUnit::Gf => value * 9.806_65e-3,
            MeasurementUnit::Lbf => value * 4.448_221_615_260_5,
            MeasurementUnit::Kip => value * 4_448.221_615_260_5,
            MeasurementUnit::Ozf => value * 0.278_013_850_953_78,

            // Basınç & Gerilme (SI: Pa)
            MeasurementUnit::Bar => value * 1e5,
            MeasurementUnit::MilliBar => value * 100.0,
            MeasurementUnit::KiloPascal => value * 1e3,
            MeasurementUnit::MegaPascal | MeasurementUnit::NewtonPerMm2 => value * 1e6,
            MeasurementUnit::GigaPascal => value * 1e9,
            MeasurementUnit::Pascal => value,
            MeasurementUnit::Psi => value * 6_894.757_293_168,
            MeasurementUnit::Ksi => value * 6_894_757.293_168,
            MeasurementUnit::InHg => value * 3_386.388_666_667,
            MeasurementUnit::InH2O => value * 249.088_91,

            // Akış / Debi (SI: m³/s)
            MeasurementUnit::LPerMin => value / 60_000.0,
            MeasurementUnit::LPerSec => value / 1_000.0,
            MeasurementUnit::M3PerHour => value / 3_600.0,
            MeasurementUnit::MlPerMin => value / 60_000_000.0,
            MeasurementUnit::Gpm => value * 3.785_411_784 / 60_000.0,
            MeasurementUnit::Gph => value * 3.785_411_784 / 3_600_000.0,
            MeasurementUnit::Cfm => value * 0.028_316_846_592 / 60.0,
            MeasurementUnit::In3PerSec => value * 1.638_706_4e-5,

            // Sıcaklık (SI: K)
            MeasurementUnit::Celsius => value + 273.15,
            MeasurementUnit::Fahrenheit => (value - 32.0) * (5.0 / 9.0) + 273.15,
            MeasurementUnit::Kelvin => value,
            MeasurementUnit::Rankine => value * (5.0 / 9.0),

            // Akım (SI: A)
            MeasurementUnit::MilliAmpere => value * 1e-3,
            MeasurementUnit::Ampere => value,
            MeasurementUnit::MicroAmpere => value * 1e-6,

            // Voltaj (SI: V)
            MeasurementUnit::Volt => value,
            MeasurementUnit::MilliVolt => value * 1e-3,
            MeasurementUnit::MicroVolt => value * 1e-6,
            MeasurementUnit::KiloVolt => value * 1e3,

            // Direnç (SI: Ω)
            MeasurementUnit::Ohm => value,
            MeasurementUnit::KiloOhm => value * 1e3,
            MeasurementUnit::MilliOhm => value * 1e-3,
            MeasurementUnit::MegaOhm => value * 1e6,

            // Hız (SI: m/s; RPM kendi ölçeğinde)
            MeasurementUnit::MmPerSec => value * 1e-3,
            MeasurementUnit::MPerSec => value,
            MeasurementUnit::KmPerHour => value / 3.6,
            MeasurementUnit::Rpm => value,
            MeasurementUnit::InchPerSec => value * 0.0254,
            MeasurementUnit::FootPerSec => value * 0.3048,
            MeasurementUnit::FootPerMin => value * 0.3048 / 60.0,
            MeasurementUnit::Mph => value * 0.447_04,

            // Tork (SI: N·m)
            MeasurementUnit::NewtonMeter => value,
            MeasurementUnit::KiloNewtonMeter => value * 1e3,
            MeasurementUnit::NewtonMm => value * 1e-3,
            MeasurementUnit::PoundFoot => value * 1.355_817_948_331_4,
            MeasurementUnit::PoundInch => value * 0.112_984_829_027_62,
            MeasurementUnit::OunceInch => value * 0.007_061_551_814_226,

            // Zaman (SI: s)
            MeasurementUnit::Second => value,
            MeasurementUnit::MilliSecond => value * 1e-3,
            MeasurementUnit::MicroSecond => value * 1e-6,
            MeasurementUnit::Minute => value * 60.0,
            MeasurementUnit::Hour => value * 3_600.0,

            // İvme (SI: m/s²)
            MeasurementUnit::MPerSec2 => value,
            MeasurementUnit::MmPerSec2 => value * 1e-3,
            MeasurementUnit::GForce => value * 9.806_65,
            MeasurementUnit::InPerSec2 => value * 0.0254,
            MeasurementUnit::FtPerSec2 => value * 0.3048,

            // Strain (SI: boyutsuz oran m/m == in/in)
            MeasurementUnit::MicroStrain => value * 1e-6,
            MeasurementUnit::MilliStrain | MeasurementUnit::MmPerM => value * 1e-3,
            MeasurementUnit::PercentStrain => value * 1e-2,
            MeasurementUnit::InPerIn => value,

            // Kütle (SI: kg)
            MeasurementUnit::Kilogram => value,
            MeasurementUnit::Gram => value * 1e-3,
            MeasurementUnit::Milligram => value * 1e-6,
            MeasurementUnit::MetricTon => value * 1_000.0,
            MeasurementUnit::PoundMass => value * 0.453_592_37,
            MeasurementUnit::OunceMass => value * 0.028_349_523_125,
            MeasurementUnit::ShortTon => value * 907.184_74,

            // Güç (SI: W)
            MeasurementUnit::Watt => value,
            MeasurementUnit::KiloWatt => value * 1e3,
            MeasurementUnit::MegaWatt => value * 1e6,
            MeasurementUnit::Horsepower => value * 745.699_871_582_27,
            MeasurementUnit::BtuPerHour => value * 0.293_071_07,
            MeasurementUnit::FtLbfPerSec => value * 1.355_817_948_331_4,

            // Enerji (SI: J)
            MeasurementUnit::Joule => value,
            MeasurementUnit::KiloJoule => value * 1e3,
            MeasurementUnit::WattHour => value * 3_600.0,
            MeasurementUnit::KiloWattHour => value * 3_600_000.0,
            MeasurementUnit::FtLbf => value * 1.355_817_948_331_4,
            MeasurementUnit::Btu => value * 1_055.055_852_62,
            MeasurementUnit::InLbf => value * 0.112_984_829_027_62,

            // Frekans (SI: Hz)
            MeasurementUnit::Hertz => value,
            MeasurementUnit::KiloHertz => value * 1e3,
            MeasurementUnit::MegaHertz => value * 1e6,
            MeasurementUnit::Cpm => value / 60.0,

            // Hacim (SI: m³)
            MeasurementUnit::Liter => value * 1e-3,
            MeasurementUnit::MilliLiter | MeasurementUnit::CubicCm => value * 1e-6,
            MeasurementUnit::CubicMeter => value,
            MeasurementUnit::GallonUs => value * 3.785_411_784e-3,
            MeasurementUnit::CubicInch => value * 1.638_706_4e-5,
            MeasurementUnit::CubicFoot => value * 0.028_316_846_592,
            MeasurementUnit::FluidOunce => value * 2.957_352_956_25e-5,

            // Viskozite (kinematik için cSt / SUS yaklaşık hidrolik yağ dönüşümü, dinamik için Pa·s)
            MeasurementUnit::CentiStokes => value,
            MeasurementUnit::SayboltUniversalSec => value / 4.634,
            MeasurementUnit::CentiPoise => value * 1e-3,
            MeasurementUnit::PascalSec => value,

            // Bağıl nem
            MeasurementUnit::PercentRh => value,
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
            MeasurementUnit::Foot => si / 0.3048,
            MeasurementUnit::Mil => si / 2.54e-5,
            MeasurementUnit::Degree => si.to_degrees(),
            MeasurementUnit::Radian => si,
            MeasurementUnit::MilliRadian => si * 1e3,
            MeasurementUnit::Revolution => si / std::f64::consts::TAU,

            MeasurementUnit::Newton => si,
            MeasurementUnit::KiloNewton => si * 1e-3,
            MeasurementUnit::MegaNewton => si * 1e-6,
            MeasurementUnit::Kgf => si / 9.806_65,
            MeasurementUnit::Gf => si / 9.806_65e-3,
            MeasurementUnit::Lbf => si / 4.448_221_615_260_5,
            MeasurementUnit::Kip => si / 4_448.221_615_260_5,
            MeasurementUnit::Ozf => si / 0.278_013_850_953_78,

            MeasurementUnit::Bar => si * 1e-5,
            MeasurementUnit::MilliBar => si * 1e-2,
            MeasurementUnit::KiloPascal => si * 1e-3,
            MeasurementUnit::MegaPascal | MeasurementUnit::NewtonPerMm2 => si * 1e-6,
            MeasurementUnit::GigaPascal => si * 1e-9,
            MeasurementUnit::Pascal => si,
            MeasurementUnit::Psi => si / 6_894.757_293_168,
            MeasurementUnit::Ksi => si / 6_894_757.293_168,
            MeasurementUnit::InHg => si / 3_386.388_666_667,
            MeasurementUnit::InH2O => si / 249.088_91,

            MeasurementUnit::LPerMin => si * 60_000.0,
            MeasurementUnit::LPerSec => si * 1_000.0,
            MeasurementUnit::M3PerHour => si * 3_600.0,
            MeasurementUnit::MlPerMin => si * 60_000_000.0,
            MeasurementUnit::Gpm => si * 60_000.0 / 3.785_411_784,
            MeasurementUnit::Gph => si * 3_600_000.0 / 3.785_411_784,
            MeasurementUnit::Cfm => si * 60.0 / 0.028_316_846_592,
            MeasurementUnit::In3PerSec => si / 1.638_706_4e-5,

            MeasurementUnit::Celsius => si - 273.15,
            MeasurementUnit::Fahrenheit => (si - 273.15) * (9.0 / 5.0) + 32.0,
            MeasurementUnit::Kelvin => si,
            MeasurementUnit::Rankine => si * (9.0 / 5.0),

            MeasurementUnit::MilliAmpere => si * 1e3,
            MeasurementUnit::Ampere => si,
            MeasurementUnit::MicroAmpere => si * 1e6,

            MeasurementUnit::Volt => si,
            MeasurementUnit::MilliVolt => si * 1e3,
            MeasurementUnit::MicroVolt => si * 1e6,
            MeasurementUnit::KiloVolt => si * 1e-3,

            MeasurementUnit::Ohm => si,
            MeasurementUnit::KiloOhm => si * 1e-3,
            MeasurementUnit::MilliOhm => si * 1e3,
            MeasurementUnit::MegaOhm => si * 1e-6,

            MeasurementUnit::MmPerSec => si * 1e3,
            MeasurementUnit::MPerSec => si,
            MeasurementUnit::KmPerHour => si * 3.6,
            MeasurementUnit::Rpm => si,
            MeasurementUnit::InchPerSec => si / 0.0254,
            MeasurementUnit::FootPerSec => si / 0.3048,
            MeasurementUnit::FootPerMin => si * 60.0 / 0.3048,
            MeasurementUnit::Mph => si / 0.447_04,

            MeasurementUnit::NewtonMeter => si,
            MeasurementUnit::KiloNewtonMeter => si * 1e-3,
            MeasurementUnit::NewtonMm => si * 1e3,
            MeasurementUnit::PoundFoot => si / 1.355_817_948_331_4,
            MeasurementUnit::PoundInch => si / 0.112_984_829_027_62,
            MeasurementUnit::OunceInch => si / 0.007_061_551_814_226,

            MeasurementUnit::Second => si,
            MeasurementUnit::MilliSecond => si * 1e3,
            MeasurementUnit::MicroSecond => si * 1e6,
            MeasurementUnit::Minute => si / 60.0,
            MeasurementUnit::Hour => si / 3_600.0,

            MeasurementUnit::MPerSec2 => si,
            MeasurementUnit::MmPerSec2 => si * 1e3,
            MeasurementUnit::GForce => si / 9.806_65,
            MeasurementUnit::InPerSec2 => si / 0.0254,
            MeasurementUnit::FtPerSec2 => si / 0.3048,

            MeasurementUnit::MicroStrain => si * 1e6,
            MeasurementUnit::MilliStrain | MeasurementUnit::MmPerM => si * 1e3,
            MeasurementUnit::PercentStrain => si * 1e2,
            MeasurementUnit::InPerIn => si,

            MeasurementUnit::Kilogram => si,
            MeasurementUnit::Gram => si * 1e3,
            MeasurementUnit::Milligram => si * 1e6,
            MeasurementUnit::MetricTon => si * 1e-3,
            MeasurementUnit::PoundMass => si / 0.453_592_37,
            MeasurementUnit::OunceMass => si / 0.028_349_523_125,
            MeasurementUnit::ShortTon => si / 907.184_74,

            MeasurementUnit::Watt => si,
            MeasurementUnit::KiloWatt => si * 1e-3,
            MeasurementUnit::MegaWatt => si * 1e-6,
            MeasurementUnit::Horsepower => si / 745.699_871_582_27,
            MeasurementUnit::BtuPerHour => si / 0.293_071_07,
            MeasurementUnit::FtLbfPerSec => si / 1.355_817_948_331_4,

            MeasurementUnit::Joule => si,
            MeasurementUnit::KiloJoule => si * 1e-3,
            MeasurementUnit::WattHour => si / 3_600.0,
            MeasurementUnit::KiloWattHour => si / 3_600_000.0,
            MeasurementUnit::FtLbf => si / 1.355_817_948_331_4,
            MeasurementUnit::Btu => si / 1_055.055_852_62,
            MeasurementUnit::InLbf => si / 0.112_984_829_027_62,

            MeasurementUnit::Hertz => si,
            MeasurementUnit::KiloHertz => si * 1e-3,
            MeasurementUnit::MegaHertz => si * 1e-6,
            MeasurementUnit::Cpm => si * 60.0,

            MeasurementUnit::Liter => si * 1e3,
            MeasurementUnit::MilliLiter | MeasurementUnit::CubicCm => si * 1e6,
            MeasurementUnit::CubicMeter => si,
            MeasurementUnit::GallonUs => si / 3.785_411_784e-3,
            MeasurementUnit::CubicInch => si / 1.638_706_4e-5,
            MeasurementUnit::CubicFoot => si / 0.028_316_846_592,
            MeasurementUnit::FluidOunce => si / 2.957_352_956_25e-5,

            MeasurementUnit::CentiStokes => si,
            MeasurementUnit::SayboltUniversalSec => si * 4.634,
            MeasurementUnit::CentiPoise => si * 1e3,
            MeasurementUnit::PascalSec => si,

            MeasurementUnit::PercentRh => si,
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
        let kn = MeasurementUnit::convert_value(
            1000.0,
            MeasurementUnit::Newton,
            MeasurementUnit::KiloNewton,
        );
        assert!((kn - 1.0).abs() < 1e-9);

        let psi = MeasurementUnit::convert_value(1.0, MeasurementUnit::Bar, MeasurementUnit::Psi);
        assert!((psi - 14.503_773_8).abs() < 1e-4);

        let f = MeasurementUnit::convert_value(
            100.0,
            MeasurementUnit::Celsius,
            MeasurementUnit::Fahrenheit,
        );
        assert!((f - 212.0).abs() < 1e-6);

        let m3h = MeasurementUnit::convert_value(
            60.0,
            MeasurementUnit::LPerMin,
            MeasurementUnit::M3PerHour,
        );
        assert!((m3h - 3.6).abs() < 1e-9);
    }

    #[test]
    fn metric_imperial_extended_quantities_and_filtering() {
        // Position
        let inches =
            MeasurementUnit::convert_value(25.4, MeasurementUnit::Mm, MeasurementUnit::Inch);
        assert!((inches - 1.0).abs() < 1e-9);
        let ft = MeasurementUnit::convert_value(1.0, MeasurementUnit::Foot, MeasurementUnit::Mm);
        assert!((ft - 304.8).abs() < 1e-6);

        // Force
        let lbf =
            MeasurementUnit::convert_value(1.0, MeasurementUnit::KiloNewton, MeasurementUnit::Lbf);
        assert!((lbf - 224.808_943).abs() < 1e-3);

        // Pressure & Stress
        let ksi =
            MeasurementUnit::convert_value(6.894_757, MeasurementUnit::MegaPascal, MeasurementUnit::Ksi);
        assert!((ksi - 1.0).abs() < 1e-4);

        // Flow
        let gpm = MeasurementUnit::convert_value(
            3.785_411_784,
            MeasurementUnit::LPerMin,
            MeasurementUnit::Gpm,
        );
        assert!((gpm - 1.0).abs() < 1e-6);

        // Temperature Rankine
        let r = MeasurementUnit::convert_value(
            0.0,
            MeasurementUnit::Celsius,
            MeasurementUnit::Rankine,
        );
        assert!((r - 491.67).abs() < 1e-2);

        // Velocity
        let mph =
            MeasurementUnit::convert_value(60.0, MeasurementUnit::Mph, MeasurementUnit::KmPerHour);
        assert!((mph - 96.560_64).abs() < 1e-3);

        // Torque
        let lbft = MeasurementUnit::convert_value(
            1.355_817_948,
            MeasurementUnit::NewtonMeter,
            MeasurementUnit::PoundFoot,
        );
        assert!((lbft - 1.0).abs() < 1e-6);

        // Acceleration
        let g =
            MeasurementUnit::convert_value(9.806_65, MeasurementUnit::MPerSec2, MeasurementUnit::GForce);
        assert!((g - 1.0).abs() < 1e-9);

        // Mass
        let lb = MeasurementUnit::convert_value(
            1.0,
            MeasurementUnit::Kilogram,
            MeasurementUnit::PoundMass,
        );
        assert!((lb - 2.204_622_6).abs() < 1e-4);

        // Power
        let hp = MeasurementUnit::convert_value(
            0.745_699_87,
            MeasurementUnit::KiloWatt,
            MeasurementUnit::Horsepower,
        );
        assert!((hp - 1.0).abs() < 1e-4);

        // Energy
        let btu =
            MeasurementUnit::convert_value(1_055.055_852_62, MeasurementUnit::Joule, MeasurementUnit::Btu);
        assert!((btu - 1.0).abs() < 1e-6);

        // Volume
        let gal = MeasurementUnit::convert_value(
            3.785_411_784,
            MeasurementUnit::Liter,
            MeasurementUnit::GallonUs,
        );
        assert!((gal - 1.0).abs() < 1e-6);

        // System filtering
        let metric_force = PhysicalQuantity::Force.units_for_system(UnitSystem::Metric);
        let imp_force = PhysicalQuantity::Force.units_for_system(UnitSystem::Imperial);
        assert!(metric_force.contains(&MeasurementUnit::KiloNewton));
        assert!(!metric_force.contains(&MeasurementUnit::Lbf));
        assert!(imp_force.contains(&MeasurementUnit::Lbf));
        assert!(!imp_force.contains(&MeasurementUnit::KiloNewton));
        assert_eq!(PhysicalQuantity::ALL.len(), 22);
    }
}
