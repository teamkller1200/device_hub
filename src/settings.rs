//! アプリの設定を HKCU\Software\DeviceHub に保存する.
use windows_registry::CURRENT_USER;

const KEY: &str = r"Software\DeviceHub";

pub fn get_u32(name: &str) -> Option<u32> {
    CURRENT_USER.open(KEY).and_then(|k| k.get_u32(name)).ok()
}

pub fn set_u32(name: &str, v: u32) -> Result<(), String> {
    CURRENT_USER.create(KEY).and_then(|k| k.set_u32(name, v)).map_err(|e| e.to_string())
}

pub fn get_string(name: &str) -> Option<String> {
    CURRENT_USER.open(KEY).and_then(|k| k.get_string(name)).ok()
}

pub fn set_string(name: &str, v: &str) -> Result<(), String> {
    CURRENT_USER.create(KEY).and_then(|k| k.set_string(name, v)).map_err(|e| e.to_string())
}
