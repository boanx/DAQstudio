use argon2::Argon2;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const DEFAULT_ADMIN_PIN: &str = "1234";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserRole {
    Operator,
    Admin,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SecurityFile {
    salt_hex: String,
    pin_hash_hex: String,
    auto_lock_minutes: u64,
}

/// Saf Rust `Argon2id` tabanlı RBAC yetkilendirme yöneticisi.
/// Açılışta varsayılan rol Operatör'dür. `./config/security.toml` yoksa varsayılan PIN `1234` oluşturur.
pub struct SecurityManager {
    pub role: UserRole,
    config_path: PathBuf,
    salt: [u8; 16],
    pin_hash: [u8; 32],
    pub auto_lock_duration: Duration,
    last_admin_activity: Instant,
    pub show_pin_modal: bool,
    pub pin_input: String,
    pub pin_error: String,
}

impl SecurityManager {
    pub fn load_or_create(config_dir: &std::path::Path) -> Self {
        let _ = fs::create_dir_all(config_dir);
        let config_path = config_dir.join("security.toml");
        if let Ok(text) = fs::read_to_string(&config_path) {
            if let Ok(parsed) = toml::from_str::<SecurityFile>(&text) {
                if let (Some(salt), Some(hash)) = (
                    hex_decode_16(&parsed.salt_hex),
                    hex_decode_32(&parsed.pin_hash_hex),
                ) {
                    return Self {
                        role: UserRole::Operator,
                        config_path,
                        salt,
                        pin_hash: hash,
                        auto_lock_duration: Duration::from_secs(parsed.auto_lock_minutes.max(1) * 60),
                        last_admin_activity: Instant::now(),
                        show_pin_modal: false,
                        pin_input: String::new(),
                        pin_error: String::new(),
                    };
                }
            }
        }

        // İlk taşınabilir açılış: varsayılan Admin PIN "1234"
        let salt = *b"DAQstudioSaltV01";
        let pin_hash = compute_argon2_hash(DEFAULT_ADMIN_PIN, &salt);
        let mgr = Self {
            role: UserRole::Operator,
            config_path,
            salt,
            pin_hash,
            auto_lock_duration: Duration::from_secs(15 * 60),
            last_admin_activity: Instant::now(),
            show_pin_modal: false,
            pin_input: String::new(),
            pin_error: String::new(),
        };
        let _ = mgr.save();
        mgr
    }

    pub fn save(&self) -> Result<(), String> {
        let data = SecurityFile {
            salt_hex: hex_encode(&self.salt),
            pin_hash_hex: hex_encode(&self.pin_hash),
            auto_lock_minutes: (self.auto_lock_duration.as_secs() / 60).max(1),
        };
        let text = toml::to_string_pretty(&data).map_err(|e| e.to_string())?;
        fs::write(&self.config_path, text).map_err(|e| e.to_string())
    }

    pub fn verify_pin(&self, pin: &str) -> bool {
        let candidate = compute_argon2_hash(pin, &self.salt);
        constant_time_eq(&candidate, &self.pin_hash)
    }

    pub fn try_unlock(&mut self, pin: &str) -> bool {
        if self.verify_pin(pin) {
            self.role = UserRole::Admin;
            self.last_admin_activity = Instant::now();
            self.pin_input.clear();
            self.pin_error.clear();
            self.show_pin_modal = false;
            true
        } else {
            self.pin_error = "Hatalı Admin PIN kodu!".into();
            false
        }
    }

    pub fn lock(&mut self) {
        self.role = UserRole::Operator;
        self.pin_input.clear();
        self.pin_error.clear();
    }

    pub fn change_pin(&mut self, new_pin: &str) -> Result<(), String> {
        if new_pin.len() < 4 {
            return Err("Yeni PIN en az 4 karakter olmalıdır.".into());
        }
        self.pin_hash = compute_argon2_hash(new_pin, &self.salt);
        self.save()
    }

    pub fn touch_admin(&mut self) {
        self.last_admin_activity = Instant::now();
    }

    pub fn check_auto_lock(&mut self) {
        if self.role == UserRole::Admin
            && self.last_admin_activity.elapsed() > self.auto_lock_duration
        {
            self.lock();
        }
    }

    pub fn is_admin(&self) -> bool {
        self.role == UserRole::Admin
    }
}

fn compute_argon2_hash(pin: &str, salt: &[u8; 16]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let _ = Argon2::default().hash_password_into(pin.as_bytes(), salt, &mut out);
    out
}

fn constant_time_eq(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for i in 0..32 {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn hex_decode_16(s: &str) -> Option<[u8; 16]> {
    if s.len() != 32 {
        return None;
    }
    let mut out = [0u8; 16];
    for i in 0..16 {
        out[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

fn hex_decode_32(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_admin_pin_1234_verifies_via_argon2() {
        let dir = std::env::temp_dir().join("daqstudio_rbac_test");
        let _ = fs::remove_dir_all(&dir);
        let mut mgr = SecurityManager::load_or_create(&dir);
        assert_eq!(mgr.role, UserRole::Operator);
        assert!(!mgr.try_unlock("0000"));
        assert!(!mgr.is_admin());
        assert!(mgr.try_unlock("1234"));
        assert!(mgr.is_admin());
        mgr.lock();
        assert!(!mgr.is_admin());
        let _ = fs::remove_dir_all(&dir);
    }
}
