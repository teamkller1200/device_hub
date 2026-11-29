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

/// 起動・終了・自動起動の変更を %LOCALAPPDATA%\DeviceHub\device_hub.log に残す (自動起動されない原因を後から追うため).
/// 時刻は UNIX 秒。書けなくても動作には影響させない
pub fn log(msg: &str) {
    use std::io::Write;
    let Some(dir) = std::env::var_os("LOCALAPPDATA").map(|d| std::path::Path::new(&d).join("DeviceHub")) else { return };
    let _ = std::fs::create_dir_all(&dir);
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("device_hub.log")) {
        let _ = writeln!(f, "{secs} pid={} {msg}", std::process::id());
    }
}
