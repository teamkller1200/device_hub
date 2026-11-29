//! タスクトレイ: 32x32 RGBA に充電量の数字と残量バーを描き、クリック/メニューを UI に伝える.
use eframe::egui;
use std::sync::mpsc::Sender;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const SIZE: usize = 32;

// 3x5 ドットのビットマップ数字 (各行の下位 3bit を左から)
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b001, 0b001],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];
const DASH: [u8; 5] = [0, 0, 0b111, 0, 0];

/// `percent` が None ならスリープ/未接続として "--" を灰色で描く.
pub fn render(percent: Option<u8>, charging: bool) -> Vec<u8> {
    let mut px = vec![0u8; SIZE * SIZE * 4];
    let text = percent.map_or("--".to_string(), |p| p.min(100).to_string());
    let glyphs: Vec<[u8; 5]> = text.bytes().map(|c| if c == b'-' { DASH } else { DIGITS[(c - b'0') as usize] }).collect();

    // 文字のマスクを作る (文字間 1 ドット)。100% の 3 桁だけ縮小される
    let w = glyphs.len() * 4 - 1;
    let s = ((SIZE - 2) / w).min(4);
    let (x0, y0) = ((SIZE - w * s) / 2, (26 - 5 * s) / 2);
    let mut mask = [[false; SIZE]; SIZE];
    for (gi, g) in glyphs.iter().enumerate() {
        for (row, bits) in g.iter().enumerate() {
            for col in 0..3 {
                if bits >> (2 - col) & 1 == 1 {
                    for dy in 0..s {
                        for dx in 0..s {
                            mask[y0 + row * s + dy][x0 + (gi * 4 + col) * s + dx] = true;
                        }
                    }
                }
            }
        }
    }
    let mut put = |x: usize, y: usize, c: [u8; 4]| px[(y * SIZE + x) * 4..][..4].copy_from_slice(&c);
    // 明るい/暗いどちらのタスクバーでも読めるよう、黒い縁取りを先に描く
    for y in 0..SIZE {
        for x in 0..SIZE {
            let near = (y.saturating_sub(1)..=(y + 1).min(SIZE - 1))
                .any(|yy| (x.saturating_sub(1)..=(x + 1).min(SIZE - 1)).any(|xx| mask[yy][xx]));
            if near {
                put(x, y, [0, 0, 0, 255]);
            }
        }
    }
    let fg = if percent.is_some() { [255, 255, 255, 255] } else { [160, 160, 160, 255] };
    for y in 0..SIZE {
        for x in 0..SIZE {
            if mask[y][x] {
                put(x, y, fg);
            }
        }
    }

    // 下端の残量バー: 充電中は青、それ以外は残量で緑/黄/赤
    let color = match percent {
        _ if charging => [0x3B, 0x9E, 0xFF, 255],
        Some(0..=15) => [0xE8, 0x3B, 0x2B, 255],
        Some(16..=30) => [0xF5, 0xC5, 0x18, 255],
        Some(_) => [0x4C, 0xC2, 0x4A, 255],
        None => [0x80, 0x80, 0x80, 255],
    };
    // 充電中は残量が少ないと青がほとんど見えないので、バー全体を青にする (残量は数字で分かる)
    let filled = if charging { SIZE } else { 2 + (28 * percent.unwrap_or(0) as usize).div_ceil(100) };
    for y in 27..31 {
        for x in 1..31 {
            let edge = y == 27 || y == 30 || x == 1 || x == 30;
            put(x, y, if edge { [0, 0, 0, 255] } else if x < filled { color } else { [60, 60, 60, 255] });
        }
    }
    px
}

fn icon(percent: Option<u8>, charging: bool) -> Option<Icon> {
    Icon::from_rgba(render(percent, charging), SIZE as u32, SIZE as u32).ok()
}

pub enum TrayCmd {
    Show,
    Quit,
}

pub struct Tray {
    icon: TrayIcon,
    shown: Option<(Option<u8>, bool, String)>,
}

impl Tray {
    /// イベントループのスレッド (eframe の起動コールバック内) で作ること.
    /// 左クリックで「開く」、右クリックでメニュー (開く / 終了)。
    pub fn new(ctx: &egui::Context, tx: Sender<TrayCmd>) -> Option<Self> {
        let menu = Menu::with_items(&[
            &MenuItem::with_id("open", "開く", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("quit", "終了", true, None),
        ])
        .ok()?;
        let icon = TrayIconBuilder::new()
            .with_icon(icon(None, false)?)
            .with_tooltip("Device Hub")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .ok()?;

        // ウィンドウが隠れている間は UI が止まっているので、イベントのたびに起こす
        let (tx2, ctx2) = (tx.clone(), ctx.clone());
        let ctx = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                let _ = tx.send(TrayCmd::Show);
                ctx.request_repaint();
            }
        }));
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            let cmd = match e.id().0.as_str() {
                "open" => TrayCmd::Show,
                "quit" => TrayCmd::Quit,
                _ => return,
            };
            let _ = tx2.send(cmd);
            ctx2.request_repaint();
        })));
        Some(Self { icon, shown: None })
    }

    /// 変化があった時だけアイコンとツールチップを差し替える.
    pub fn update(&mut self, percent: Option<u8>, charging: bool, tooltip: String) {
        let next = (percent, charging, tooltip);
        if self.shown.as_ref() == Some(&next) {
            return;
        }
        let _ = self.icon.set_icon(icon(percent, charging));
        let _ = self.icon.set_tooltip(Some(&next.2));
        self.shown = Some(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn white(px: &[u8]) -> usize {
        px.chunks(4).filter(|c| c == &[255, 255, 255, 255]).count()
    }

    #[test]
    fn renders_digits_and_bar() {
        for p in [0u8, 7, 28, 99, 100] {
            let px = render(Some(p), false);
            assert_eq!(px.len(), SIZE * SIZE * 4);
            assert!(white(&px) > 0, "{p}% で数字が描かれていない");
        }
        // 残量が多いほどバーの緑が長い
        let green = |px: &[u8]| px.chunks(4).filter(|c| c == &[0x4C, 0xC2, 0x4A, 255]).count();
        assert!(green(&render(Some(90), false)) > green(&render(Some(40), false)));
        assert_eq!(white(&render(None, false)), 0); // スリープ時は灰色
    }
}
