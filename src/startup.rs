//! Windows 起動時の自動開始 (HKCU\...\Run). 管理者権限は不要.
use crate::proto::Res;
use windows_registry::CURRENT_USER;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "DeviceHub";
/// 自動起動時はウィンドウを出さずトレイだけで起動する
pub const MINIMIZED_ARG: &str = "--minimized";

pub fn enabled() -> bool {
    CURRENT_USER.open(RUN).and_then(|k| k.get_string(NAME)).is_ok()
}

/// 有効にすると、いま実行中の exe のパスを登録する.
pub fn set(on: bool) -> Res<()> {
    crate::settings::log(&format!("autostart set {on}"));
    let key = CURRENT_USER.create(RUN).map_err(|e| e.to_string())?;
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        key.set_string(NAME, format!("\"{}\" {MINIMIZED_ARG}", exe.display()))
    } else {
        key.remove_value(NAME)
    }
    .map_err(|e| e.to_string())
}
