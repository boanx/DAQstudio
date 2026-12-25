use serde::{Deserialize, Serialize};

/// Görsel blok diyagramındaki tip güvenli bağlantı pin türleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PortValueType {
    Analog,
    Digital,
    Command,
    Feedback,
    Trigger,
}

impl PortValueType {
    pub fn display_name(&self) -> &'static str {
        match self {
            PortValueType::Analog => "Analog (f64)",
            PortValueType::Digital => "Dijital (0/1)",
            PortValueType::Command => "Komut",
            PortValueType::Feedback => "Geri Besleme",
            PortValueType::Trigger => "Tetikleyici",
        }
    }

    pub fn rgb(&self) -> [u8; 3] {
        match self {
            PortValueType::Analog => [56, 189, 248],   // Cyan
            PortValueType::Digital => [250, 204, 21],  // Amber
            PortValueType::Command => [74, 222, 128],  // Emerald
            PortValueType::Feedback => [192, 132, 252], // Violet
            PortValueType::Trigger => [248, 113, 113], // Coral/Red
        }
    }

    /// Çıkış pininden giriş pinine bağlantının tip uyumluluğunu denetler.
    pub fn can_connect(self, to: PortValueType) -> bool {
        if self == to {
            return true;
        }
        matches!(
            (self, to),
            (PortValueType::Analog, PortValueType::Command)
                | (PortValueType::Analog, PortValueType::Feedback)
                | (PortValueType::Feedback, PortValueType::Analog)
                | (PortValueType::Command, PortValueType::Analog)
                | (PortValueType::Digital, PortValueType::Trigger)
                | (PortValueType::Trigger, PortValueType::Digital)
        )
    }
}
