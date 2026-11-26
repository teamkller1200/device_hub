//! 充電残量が少なくなったときの Windows 通知 (トースト) と、そのしきい値の保存.
use tauri_winrt_notification::Toast;
use windows_registry::CURRENT_USER;

/// 通知の送り主として表示されるアプリ ID。HKCU に登録すれば、ショートカット無しでも名前付きで出せる
const APP_ID: &str = "DeviceHub";
const SETTINGS: &str = r"Software\DeviceHub";
const THRESHOLD: &str = "LowBatteryPercent";
/// 一度通知したら、充電するか、しきい値よりこれだけ回復するまで再通知しない (15↔16% の行き来で連発しないため)
const REARM_MARGIN: u8 = 5;
pub const DEFAULT_THRESHOLD: u8 = 20;

/// 保存されたしきい値 (%)。0 は通知オフ。未保存なら既定値.
pub fn threshold() -> u8 {
    CURRENT_USER
        .open(SETTINGS)
        .and_then(|k| k.get_u32(THRESHOLD))
        .map(|v| v.min(100) as u8)
        .unwrap_or(DEFAULT_THRESHOLD)
}

pub fn set_threshold(v: u8) -> Result<(), String> {
    CURRENT_USER.create(SETTINGS).and_then(|k| k.set_u32(THRESHOLD, v as u32)).map_err(|e| e.to_string())
}

/// 通知すべきかを決め、`notified` (今回の低残量で通知済みか) を更新する.
pub fn should_alert(notified: &mut bool, battery: u8, charging: bool, threshold: u8) -> bool {
    if threshold == 0 || charging || battery > threshold.saturating_add(REARM_MARGIN) {
        *notified = false;
        return false;
    }
    if battery <= threshold && !*notified {
        *notified = true;
        return true;
    }
    false
}

pub fn low_battery(battery: u8) -> Result<(), String> {
    register_app_id();
    Toast::new(APP_ID)
        .title("マウスの充電が少なくなっています")
        .text1(&format!("HyperX Pulsefire Haste の残りは {battery}% です。充電してください。"))
        .show()
        .map_err(|e| e.to_string())
}

fn register_app_id() {
    let key = format!(r"Software\Classes\AppUserModelId\{APP_ID}");
    let _ = CURRENT_USER.create(key).and_then(|k| k.set_string("DisplayName", "Device Hub"));
}

#[cfg(test)]
mod tests {
    use super::should_alert;

    #[test]
    fn alerts_once_per_low_spell() {
        let mut n = false;
        assert!(!should_alert(&mut n, 40, false, 20)); // まだ多い
        assert!(should_alert(&mut n, 20, false, 20)); // しきい値ちょうどで通知
        assert!(!should_alert(&mut n, 19, false, 20)); // 続けて下がっても再通知しない
        assert!(!should_alert(&mut n, 22, false, 20)); // 少し戻っただけでは解除しない
        assert!(!should_alert(&mut n, 20, false, 20));
        assert!(!should_alert(&mut n, 10, true, 20)); // 充電中は通知しない (解除される)
        assert!(should_alert(&mut n, 18, false, 20)); // 充電をやめてまだ低ければ再通知
        assert!(!should_alert(&mut n, 26, false, 20)); // しきい値+5 を超えたら解除
        assert!(should_alert(&mut n, 20, false, 20));
        let mut off = false;
        assert!(!should_alert(&mut off, 1, false, 0)); // 0 はオフ
    }
}
