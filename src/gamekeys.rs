//! ゲームモード中に、選んだキーを無効にする.
//! Windows キーはキーボード自身がゲームモード中に止める。Alt+Tab などはソフト側 (低レベルキーボードフック) で止める。
use crate::proto::{Razer, reopen};
use eframe::egui;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::Duration;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const ALT_TAB: u32 = 1;
pub const ALT_F4: u32 = 2;
pub const CTRL_ESC: u32 = 4;
pub const CAPS: u32 = 8;
pub const PRESETS: [(u32, &str, &str); 4] = [
    (ALT_TAB, "Alt + Tab", "ウィンドウの切り替え"),
    (ALT_F4, "Alt + F4", "ウィンドウを閉じる"),
    (CTRL_ESC, "Ctrl + Esc", "スタートメニューを開く"),
    (CAPS, "Caps Lock", "大文字入力の切り替え"),
];
/// Synapse の既定に合わせる
pub const DEFAULT_PRESETS: u32 = ALT_TAB | ALT_F4;

static GAME_ON: AtomicBool = AtomicBool::new(false);
static PRESET_MASK: AtomicU32 = AtomicU32::new(0);
/// 追加で止めるキー (仮想キーコード 0..256 のビット表)
static KEYS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static CAPTURE: AtomicBool = AtomicBool::new(false);
/// キー登録待ちで押されたキー (0 = まだ)
static CAPTURED: AtomicU32 = AtomicU32::new(0);
static CTX: OnceLock<egui::Context> = OnceLock::new();

pub fn game_on() -> bool {
    GAME_ON.load(Relaxed)
}
pub fn set_game_on(on: bool) {
    GAME_ON.store(on, Relaxed);
}
pub fn set_presets(mask: u32) {
    PRESET_MASK.store(mask, Relaxed);
}
pub fn set_keys(keys: &[u32]) {
    let mut bits = [0u64; 4];
    for &vk in keys.iter().filter(|&&vk| vk < 256) {
        bits[vk as usize / 64] |= 1 << (vk % 64);
    }
    for (a, b) in KEYS.iter().zip(bits) {
        a.store(b, Relaxed);
    }
}
fn key_blocked(vk: u32) -> bool {
    vk < 256 && KEYS[vk as usize / 64].load(Relaxed) >> (vk % 64) & 1 == 1
}

/// 次に押されたキーを登録用に横取りする.
pub fn start_capture() {
    CAPTURED.store(0, Relaxed);
    CAPTURE.store(true, Relaxed);
}
pub fn cancel_capture() {
    CAPTURE.store(false, Relaxed);
}
pub fn capturing() -> bool {
    CAPTURE.load(Relaxed)
}
pub fn take_captured() -> Option<u32> {
    match CAPTURED.swap(0, Relaxed) {
        0 => None,
        vk => Some(vk),
    }
}

/// 止めるかどうかの判定 (フックから呼ぶ。テストできるよう Win32 に依存しない形にしてある).
pub fn should_block(vk: u32, alt: bool, ctrl: bool, presets: u32, custom: impl Fn(u32) -> bool) -> bool {
    let p = |f: u32| presets & f != 0;
    (p(ALT_TAB) && alt && vk == VK_TAB as u32)
        || (p(ALT_F4) && alt && vk == VK_F4 as u32)
        || (p(CTRL_ESC) && ctrl && vk == VK_ESCAPE as u32)
        || (p(CAPS) && vk == VK_CAPITAL as u32)
        || custom(vk)
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        let down = w == WM_KEYDOWN as usize || w == WM_SYSKEYDOWN as usize;
        if down && CAPTURE.swap(false, Relaxed) {
            CAPTURED.store(k.vkCode, Relaxed);
            if let Some(c) = CTX.get() {
                c.request_repaint();
            }
            return 1; // 登録用に押したキーは他のアプリに渡さない
        }
        // ソフトが送ったキー (LLKHF_INJECTED) は止めない
        if GAME_ON.load(Relaxed) && k.flags & LLKHF_INJECTED == 0 {
            let alt = k.flags & LLKHF_ALTDOWN != 0;
            let ctrl = unsafe { GetAsyncKeyState(VK_CONTROL as i32) } < 0;
            if should_block(k.vkCode, alt, ctrl, PRESET_MASK.load(Relaxed), key_blocked) {
                return 1;
            }
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, w, l) }
}

/// フック用スレッドと、ゲームモードの状態を 1 秒ごとに読むスレッドを起動する.
/// フックは UI と別スレッドに置く (UI が HID 通信で止まってもキー入力を遅らせないため)。
pub fn start(ctx: egui::Context) {
    let _ = CTX.set(ctx.clone());
    std::thread::spawn(|| unsafe {
        let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(null()), 0);
        if h.is_null() {
            return;
        }
        let mut msg = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {}
    });
    // Fn+U での切り替えもここで拾う。切れたら次の周回で開き直す
    std::thread::spawn(move || {
        let mut rz = reopen(Razer::open);
        loop {
            match rz.as_ref().map(|r| r.game_mode()) {
                Ok(Ok(on)) => {
                    if GAME_ON.swap(on, Relaxed) != on {
                        ctx.request_repaint();
                    }
                }
                _ => rz = reopen(Razer::open),
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

/// 仮想キーコードから、キーボードの配列に合わせたキー名を得る.
pub fn key_name(vk: u32) -> String {
    const EXTENDED: [u16; 14] = [
        VK_INSERT, VK_DELETE, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_RCONTROL,
        VK_RMENU, VK_DIVIDE, VK_NUMLOCK,
    ];
    let mut buf = [0u16; 64];
    let n = unsafe {
        let sc = MapVirtualKeyW(vk, MAPVK_VK_TO_VSC) as i32;
        let ext = if EXTENDED.contains(&(vk as u16)) { 1 << 24 } else { 0 };
        GetKeyNameTextW((sc << 16) | ext, buf.as_mut_ptr(), buf.len() as i32)
    };
    if n > 0 { String::from_utf16_lossy(&buf[..n as usize]) } else { format!("キー {vk:#04X}") }
}

pub fn parse_keys(s: &str) -> Vec<u32> {
    s.split(',').filter_map(|x| x.trim().parse().ok()).filter(|&vk| vk > 0 && vk < 256).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_only_selected_combos() {
        let none = |_| false;
        let tab = VK_TAB as u32;
        assert!(should_block(tab, true, false, ALT_TAB, none)); // Alt+Tab
        assert!(!should_block(tab, false, false, ALT_TAB, none)); // Tab 単体は通す
        assert!(!should_block(tab, true, false, ALT_F4, none)); // 選んでいない組み合わせは通す
        assert!(should_block(VK_F4 as u32, true, false, ALT_F4, none));
        assert!(!should_block(VK_F4 as u32, false, false, ALT_F4, none)); // F4 単体は通す
        assert!(should_block(VK_ESCAPE as u32, false, true, CTRL_ESC, none));
        assert!(!should_block(VK_ESCAPE as u32, false, false, CTRL_ESC, none));
        assert!(should_block(VK_CAPITAL as u32, false, false, CAPS, none));
        assert!(should_block(0x51, false, false, 0, |vk| vk == 0x51)); // 追加したキー (Q)
        assert!(!should_block(0x57, false, false, 0, |vk| vk == 0x51));
    }

    #[test]
    fn keys_round_trip() {
        assert_eq!(parse_keys("20, 91,abc,0,300,81"), vec![20, 91, 81]);
        set_keys(&[20, 91, 255]);
        assert!(key_blocked(20) && key_blocked(91) && key_blocked(255) && !key_blocked(21));
    }
}
