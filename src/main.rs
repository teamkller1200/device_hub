#![windows_subsystem = "windows"]
//! Razer Huntsman Mini + HyperX Pulsefire Haste Wireless を一か所で管理する (egui, Fluent 風デザイン).
mod gamekeys;
mod notify;
mod proto;
mod settings;
mod single;
mod startup;
mod tray;

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Layout, Margin,
    RichText, Sense, Stroke, Theme, Ui, vec2,
};
use proto::{HX_POLL, HyperX, Razer, Res, reopen};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// トレイの充電量を更新する間隔。1 回は 2 リクエスト (数 ms) なので 10 秒ごとでも負荷にならない
const POLL: Duration = Duration::from_secs(10);

// ------------------------------------------------------------ テーマ (WinUI 3 / Fluent の配色を参考)
#[derive(Clone, Copy)]
struct Pal {
    bg: Color32,
    side: Color32,
    card: Color32,
    stroke: Color32,
    text: Color32,
    sub: Color32,
    accent: Color32,
    on_accent: Color32,
    info_bg: Color32,
    warn_bg: Color32,
    ok: Color32,
    warn: Color32,
    err: Color32,
}

const LIGHT: Pal = Pal {
    bg: Color32::from_rgb(0xF3, 0xF3, 0xF3),
    side: Color32::from_rgb(0xEB, 0xEB, 0xEB),
    card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    stroke: Color32::from_rgb(0xE5, 0xE5, 0xE5),
    text: Color32::from_rgb(0x1B, 0x1B, 0x1B),
    sub: Color32::from_rgb(0x61, 0x61, 0x61),
    accent: Color32::from_rgb(0x00, 0x5F, 0xB8),
    on_accent: Color32::WHITE,
    info_bg: Color32::from_rgb(0xE8, 0xF1, 0xFB),
    warn_bg: Color32::from_rgb(0xFF, 0xF4, 0xCE),
    ok: Color32::from_rgb(0x0F, 0x7B, 0x0F),
    warn: Color32::from_rgb(0x9D, 0x5D, 0x00),
    err: Color32::from_rgb(0xC4, 0x2B, 0x1C),
};

const DARK: Pal = Pal {
    bg: Color32::from_rgb(0x20, 0x20, 0x20),
    side: Color32::from_rgb(0x1A, 0x1A, 0x1A),
    card: Color32::from_rgb(0x2B, 0x2B, 0x2B),
    stroke: Color32::from_rgb(0x3A, 0x3A, 0x3A),
    text: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    sub: Color32::from_rgb(0xC5, 0xC5, 0xC5),
    accent: Color32::from_rgb(0x60, 0xCD, 0xFF),
    on_accent: Color32::BLACK,
    info_bg: Color32::from_rgb(0x1F, 0x33, 0x44),
    warn_bg: Color32::from_rgb(0x43, 0x35, 0x19),
    ok: Color32::from_rgb(0x6C, 0xCB, 0x5F),
    warn: Color32::from_rgb(0xFC, 0xE1, 0x00),
    err: Color32::from_rgb(0xFF, 0x99, 0xA4),
};

fn pal(ui: &Ui) -> Pal {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

// Segoe Fluent Icons のコードポイント
const IC_KEYBOARD: &str = "\u{E765}";
const IC_MOUSE: &str = "\u{E962}";
const IC_REFRESH: &str = "\u{E72C}";
const IC_INFO: &str = "\u{E946}";
const IC_WARN: &str = "\u{E7BA}";

fn icons_family() -> FontFamily {
    FontFamily::Name("icons".into())
}

fn icon(s: &str, size: f32) -> RichText {
    RichText::new(s).font(FontId::new(size, icons_family()))
}

/// フォントは exe に埋め込まず Windows のものを読む (exe を軽く保つ)。無ければ egui 既定にフォールバック.
fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into()) + r"\Fonts\";
    let mut load = |key: &str, file: &str, index: u32| -> bool {
        match std::fs::read(dir.clone() + file) {
            Ok(b) => {
                let mut d = FontData::from_owned(b);
                d.index = index;
                fonts.font_data.insert(key.into(), Arc::new(d));
                true
            }
            Err(_) => false,
        }
    };
    // 英字も和文も 1 書体で描く (Segoe + 游ゴシックを混ぜるとベースラインがずれるため)
    let ui_font = load("ui", "YuGothR.ttc", 1) || load("ui", "meiryo.ttc", 2);
    let icons = load("icons", "SegoeIcons.ttf", 0);
    let prop = fonts.families.entry(FontFamily::Proportional).or_default();
    if ui_font {
        prop.insert(0, "ui".into());
    }
    let mut icon_fam: Vec<String> = if icons { vec!["icons".into()] } else { vec![] };
    icon_fam.extend(prop.clone());
    fonts.families.insert(icons_family(), icon_fam);
    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context) {
    for (theme, p) in [(Theme::Light, LIGHT), (Theme::Dark, DARK)] {
        ctx.style_mut_of(theme, |s| {
            use egui::TextStyle::*;
            s.text_styles = [
                (Heading, FontId::proportional(28.0)),
                (Body, FontId::proportional(14.0)),
                (Button, FontId::proportional(14.0)),
                (Small, FontId::proportional(12.0)),
                (Monospace, FontId::monospace(13.0)),
            ]
            .into();
            s.spacing.item_spacing = vec2(8.0, 8.0);
            s.spacing.button_padding = vec2(12.0, 6.0);
            s.spacing.interact_size.y = 32.0;
            s.spacing.slider_width = 260.0;
            let v = &mut s.visuals;
            v.panel_fill = p.bg;
            v.window_fill = p.card;
            v.extreme_bg_color = p.card;
            v.override_text_color = Some(p.text);
            v.selection.bg_fill = p.accent;
            v.selection.stroke = Stroke::new(1.0, p.on_accent);
            v.slider_trailing_fill = true;
            let r = CornerRadius::same(6);
            for w in [
                &mut v.widgets.noninteractive,
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
            ] {
                w.corner_radius = r;
            }
            v.widgets.inactive.weak_bg_fill = p.card;
            v.widgets.inactive.bg_fill = p.stroke;
            v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.stroke);
            v.widgets.hovered.weak_bg_fill = p.side;
            v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.stroke);
            v.widgets.active.weak_bg_fill = p.stroke;
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.stroke);
        });
    }
}

// ------------------------------------------------------------ 共通パーツ
fn card(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.stroke))
        .corner_radius(8)
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(16.0).strong());
            ui.add_space(4.0);
            add(ui);
        });
    ui.add_space(12.0);
}

fn info_bar(ui: &mut Ui, warn: bool, text: &str) {
    let p = pal(ui);
    Frame::new()
        .fill(if warn { p.warn_bg } else { p.info_bg })
        .corner_radius(6)
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(icon(if warn { IC_WARN } else { IC_INFO }, 16.0).color(if warn { p.warn } else { p.accent }));
                ui.label(text);
            });
        });
    ui.add_space(12.0);
}

/// 設定行: 左にラベルと説明、右にコントロール.
fn row(ui: &mut Ui, label: &str, desc: &str, add: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    ui.horizontal(|ui| {
        if desc.is_empty() {
            ui.label(label);
        } else {
            ui.vertical(|ui| {
                ui.label(label);
                ui.label(RichText::new(desc).small().color(p.sub));
            });
        }
        ui.with_layout(Layout::right_to_left(Align::Center), add);
    });
}

/// 縦積みの見出し (幅の広いコントロールを下の行に置くとき用).
fn stacked(ui: &mut Ui, label: &str, desc: &str) {
    let p = pal(ui);
    ui.label(label);
    ui.label(RichText::new(desc).small().color(p.sub));
}

/// 横並びの選択ボタン (選択中はアクセント色).
fn segmented<T: PartialEq + Copy>(ui: &mut Ui, cur: &mut Option<T>, items: &[(T, &str)]) -> bool {
    let p = pal(ui);
    let mut changed = false;
    // 枠で囲んで「ひとまとまりの選択肢」だと分かるようにする
    Frame::new()
        .fill(p.bg)
        .stroke(Stroke::new(1.0, p.stroke))
        .corner_radius(8)
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for &(v, label) in items {
                    let sel = *cur == Some(v);
                    if ui.add(egui::Button::selectable(sel, label).min_size(vec2(72.0, 30.0))).clicked() && !sel {
                        *cur = Some(v);
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// トグルスイッチ (egui demo の toggle をアクセント色で).
fn toggle(ui: &mut Ui, on: &mut bool) -> egui::Response {
    let p = pal(ui);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(40.0, 20.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let r = rect.height() / 2.0;
    let (fill, stroke, knob) = if *on { (p.accent, p.accent, p.on_accent) } else { (Color32::TRANSPARENT, p.sub, p.sub) };
    ui.painter().rect(rect, r, fill, Stroke::new(1.0, stroke), egui::StrokeKind::Inside);
    let cx = egui::lerp((rect.left() + r)..=(rect.right() - r), t);
    ui.painter().circle_filled(egui::pos2(cx, rect.center().y), r * 0.6, knob);
    resp
}

fn accent_button(ui: &mut Ui, text: &str) -> egui::Response {
    let p = pal(ui);
    ui.add(egui::Button::new(RichText::new(text).color(p.on_accent)).fill(p.accent).min_size(vec2(110.0, 32.0)))
}

// ------------------------------------------------------------ 状態

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Keyboard,
    Mouse,
}

const FX: [&str; 5] = ["単色", "呼吸", "スペクトラム", "ウェーブ", "消灯"];

const CHARGE: [&str; 3] = ["放電中", "充電中", "満充電"];

#[derive(Clone, PartialEq)]
struct HxState {
    battery: u8,
    /// 0=放電中 1=充電中 2=満充電
    charge: u8,
    active: usize,
    enabled: [bool; 5],
    dpi: [u32; 5],
    poll: Option<usize>,
    lod: Option<u8>,
    led: [u8; 3],
    led_bri: u8,
}

struct DeviceHub {
    page: Page,
    toast: Option<(String, bool, Instant)>,
    rz: Res<Razer>,
    rz_info: Option<(String, String)>,
    rz_bri: u8,
    rz_fx: Option<usize>,
    rz_color: [u8; 3],
    rz_color_pending: bool,
    hx: Res<HyperX>,
    hx_asleep: bool,
    hx_saved: Option<HxState>,
    hx_edit: Option<HxState>,
    hx_led_dirty: bool,
    tray: Option<tray::Tray>,
    /// トレイと 2 回目の起動からの指示
    cmds: std::sync::mpsc::Receiver<tray::TrayCmd>,
    last_poll: Instant,
    /// トレイの「終了」で true。これ以外の閉じる操作はトレイに隠すだけ
    quitting: bool,
    autostart: bool,
    /// --minimized 起動時に隠し続けるフレーム数。eframe は 1 フレーム目の後に必ずウィンドウを表示するため
    hide_frames: u8,
    /// この残量 (%) 以下で通知。0 はオフ
    low_threshold: u8,
    low_notified: bool,
    /// ゲームモード中に止める組み合わせ (gamekeys::ALT_TAB など) と、追加のキー (仮想キーコード)
    game_presets: u32,
    game_keys: Vec<u32>,
}

impl DeviceHub {
    fn new(tray: Option<tray::Tray>, cmds: std::sync::mpsc::Receiver<tray::TrayCmd>) -> Self {
        let (rz, hx) = (reopen(Razer::open), reopen(HyperX::open));
        let mut s = Self {
            page: Page::Keyboard,
            toast: None,
            rz,
            rz_info: None,
            rz_bri: 255,
            rz_fx: None,
            rz_color: [0, 255, 0],
            rz_color_pending: false,
            hx,
            hx_asleep: false,
            hx_saved: None,
            hx_edit: None,
            hx_led_dirty: false,
            tray,
            cmds,
            last_poll: Instant::now(),
            quitting: false,
            autostart: startup::enabled(),
            low_threshold: notify::threshold(),
            low_notified: false,
            game_presets: settings::get_u32("GameBlockPresets").unwrap_or(gamekeys::DEFAULT_PRESETS),
            game_keys: gamekeys::parse_keys(&settings::get_string("GameBlockKeys").unwrap_or_default()),
            hide_frames: if std::env::args().any(|a| a == startup::MINIMIZED_ARG) { 2 } else { 0 },
        };
        let a = s.rz_load();
        let b = s.hx_load();
        // 起動時はエラーだけ知らせる (成功は画面の状態表示で分かる)
        if let Err(e) = a.and(b) {
            s.report(Err(e));
        }
        gamekeys::set_presets(s.game_presets);
        gamekeys::set_keys(&s.game_keys);
        s.update_tray();
        s
    }

    fn save_game_keys(&mut self) {
        gamekeys::set_presets(self.game_presets);
        gamekeys::set_keys(&self.game_keys);
        let keys = self.game_keys.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        let r = settings::set_u32("GameBlockPresets", self.game_presets)
            .and_then(|_| settings::set_string("GameBlockKeys", &keys));
        if let Err(e) = r {
            self.report(Err(format!("設定を保存できませんでした: {e}")));
        }
    }

    fn report(&mut self, r: Res<String>) {
        self.toast = Some(match r {
            Ok(m) => (m, false, Instant::now()),
            Err(e) => (e, true, Instant::now()),
        });
    }

    fn rz_load(&mut self) -> Res<String> {
        let rz = self.rz.as_ref()?;
        self.rz_info = Some((rz.firmware()?, rz.serial()?));
        self.rz_bri = rz.brightness()?;
        Ok("キーボードを読み込みました".into())
    }

    fn rz_apply_fx(&self) -> Res<String> {
        let rz = self.rz.as_ref()?;
        let Some(i) = self.rz_fx else { return Ok(String::new()) };
        let c = self.rz_color;
        match i {
            0 => rz.effect_static(c),
            1 => rz.effect_breathing(c),
            2 => rz.effect_spectrum(),
            3 => rz.effect_wave(),
            _ => rz.effect_off(),
        }?;
        Ok(format!("ライティングを「{}」にしました", FX[i]))
    }

    fn hx_load(&mut self) -> Res<String> {
        let hx = self.hx.as_ref()?;
        self.hx_asleep = !hx.awake()?;
        if self.hx_asleep {
            return Ok("マウスはスリープ中です".into());
        }
        let (battery, charge) = hx.battery()?;
        let d = hx.dpi()?;
        let poll = hx.polling()?;
        // LED 色は読み出せないので、画面上の値を引き継ぐ
        let (led, led_bri) = self.hx_edit.as_ref().map(|s| (s.led, s.led_bri)).unwrap_or(([255, 0, 0], 100));
        let st = HxState {
            battery,
            charge,
            active: d.active as usize,
            enabled: std::array::from_fn(|i| d.mask >> i & 1 == 1),
            dpi: d.dpi.map(|v| if v == 0 { 800 } else { v }),
            poll: HX_POLL.iter().position(|&x| x == poll),
            lod: Some(d.lod),
            led,
            led_bri,
        };
        self.hx_saved = Some(st.clone());
        self.hx_edit = Some(st);
        self.hx_led_dirty = false;
        Ok("マウスを読み込みました".into())
    }

    /// 定期取得: バッテリーだけ読む (編集中の値は触らない)。まだ未読込なら全部読む.
    fn hx_poll_battery(&mut self) {
        // 抜き挿しや PC のスリープ復帰で切れたハンドルは、ここで開き直す
        if self.hx.is_err() {
            self.hx = reopen(HyperX::open);
        }
        let Ok(hx) = &self.hx else { return };
        match hx.awake() {
            Ok(false) => self.hx_asleep = true,
            Ok(true) if self.hx_edit.is_none() => {
                let _ = self.hx_load();
            }
            Ok(true) => {
                self.hx_asleep = false;
                if let Ok((b, c)) = hx.battery() {
                    for s in [&mut self.hx_edit, &mut self.hx_saved].into_iter().flatten() {
                        s.battery = b;
                        s.charge = c;
                    }
                }
            }
            // 46 はドングル自身が答えるので、失敗はドングルとの通信が切れたということ。次回開き直す
            Err(e) => self.hx = Err(e),
        }
    }

    /// 「再読込」: 切れていたら開き直し、読めなければもう一度だけ開き直して読む.
    fn hx_reload(&mut self) -> Res<String> {
        if self.hx.is_err() {
            self.hx = reopen(HyperX::open);
        }
        self.hx_load().or_else(|_| {
            self.hx = reopen(HyperX::open);
            self.hx_load()
        })
    }

    fn rz_reload(&mut self) -> Res<String> {
        if self.rz.is_err() {
            self.rz = reopen(Razer::open);
        }
        self.rz_load().or_else(|_| {
            self.rz = reopen(Razer::open);
            self.rz_load()
        })
    }

    fn update_tray(&mut self) {
        let (p, charging, tip) = match (&self.hx, &self.hx_edit) {
            (Err(_), _) => (None, false, "HyperX: 未接続".to_string()),
            _ if self.hx_asleep => (None, false, "HyperX: スリープ中".into()),
            (Ok(_), Some(s)) => {
                (Some(s.battery), s.charge == 1, format!("HyperX Pulsefire Haste: {}%（{}）", s.battery, CHARGE[s.charge as usize]))
            }
            _ => (None, false, "HyperX: 応答なし".into()),
        };
        if let Some(t) = &mut self.tray {
            t.update(p, charging, tip);
        }
    }

    fn check_low_battery(&mut self) {
        let (Ok(_), Some(s), false) = (&self.hx, &self.hx_edit, self.hx_asleep) else { return };
        let (battery, charging) = (s.battery, s.charge != 0); // 満充電もケーブル接続中
        if notify::should_alert(&mut self.low_notified, battery, charging, self.low_threshold) {
            if let Err(e) = notify::low_battery(battery) {
                self.report(Err(format!("通知を出せませんでした: {e}")));
            }
        }
    }

    fn set_low_threshold(&mut self, v: u8) {
        self.low_threshold = v;
        self.low_notified = false; // 設定を変えたら、いま低ければすぐ知らせる
        let r = notify::set_threshold(v);
        let msg = if v == 0 { "残量の通知をオフにしました".to_string() } else { format!("残量が {v}% 以下になったら通知します") };
        self.report(r.map(|_| msg));
    }

    fn hx_dirty(&self) -> bool {
        self.hx_led_dirty || self.hx_saved != self.hx_edit
    }

    fn hx_save(&mut self) -> Res<String> {
        let hx = self.hx.as_ref()?;
        let (Some(new), Some(old)) = (self.hx_edit.clone(), self.hx_saved.clone()) else {
            return Err("先にマウスを読み込んでください".into());
        };
        if !new.enabled[new.active] {
            return Err("使用中のプロファイルは有効にしてください".into());
        }
        for i in 0..5 {
            if new.dpi[i] != old.dpi[i] {
                hx.set_dpi(i as u8, new.dpi[i])?;
            }
        }
        let mask = (0..5).filter(|&i| new.enabled[i]).fold(0u8, |m, i| m | 1 << i);
        hx.set_dpi_mask(mask)?;
        hx.set_dpi_active(new.active as u8)?;
        if let Some(p) = new.poll {
            hx.set_polling(p as u8)?;
        }
        if let Some(l) = new.lod {
            hx.set_lod(l)?;
        }
        if self.hx_led_dirty {
            hx.set_led_solid(new.led, new.led_bri)?;
        }
        hx.save()?;
        self.hx_saved = Some(new);
        self.hx_led_dirty = false;
        Ok("マウスに保存しました".into())
    }
}

// ------------------------------------------------------------ 画面
impl DeviceHub {
    fn nav_item(&mut self, ui: &mut Ui, page: Page, ic: &str, name: &str, status: (&str, Color32)) {
        let p = pal(ui);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
        let sel = self.page == page;
        if sel || resp.hovered() {
            ui.painter().rect_filled(rect, 6.0, if sel { p.card } else { p.stroke });
        }
        if sel {
            let pill = egui::Rect::from_center_size(egui::pos2(rect.left() + 3.0, rect.center().y), vec2(3.0, 18.0));
            ui.painter().rect_filled(pill, 2.0, p.accent);
        }
        let painter = ui.painter();
        let at = |x: f32, y: f32| egui::pos2(rect.left() + x, rect.top() + y);
        painter.text(at(18.0, 28.0), egui::Align2::LEFT_CENTER, ic, FontId::new(20.0, icons_family()), p.text);
        painter.text(at(52.0, 19.0), egui::Align2::LEFT_CENTER, name, FontId::proportional(14.0), p.text);
        painter.circle_filled(at(56.0, 38.0), 3.5, status.1);
        painter.text(at(64.0, 38.0), egui::Align2::LEFT_CENTER, status.0, FontId::proportional(12.0), p.sub);
        if resp.clicked() {
            self.page = page;
        }
    }

    fn header(&mut self, ui: &mut Ui, title: &str, sub: &str) -> bool {
        let p = pal(ui);
        let mut refresh = false;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.heading(RichText::new(title).strong());
                ui.label(RichText::new(sub).color(p.sub));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let b = egui::Button::new((icon(IC_REFRESH, 14.0), " 再読込")).min_size(vec2(96.0, 32.0));
                refresh = ui.add(b).clicked();
            });
        });
        ui.add_space(16.0);
        refresh
    }

    fn keyboard_page(&mut self, ui: &mut Ui) {
        let sub = match &self.rz_info {
            Some((fw, sn)) => format!("ファームウェア {fw}  ·  S/N {sn}"),
            None => "未接続".into(),
        };
        if self.header(ui, "Razer Huntsman Mini", &sub) {
            let r = self.rz_reload();
            self.report(r);
        }
        if let Err(e) = &self.rz {
            info_bar(ui, true, e);
            return;
        }
        info_bar(ui, false, "Razer Synapse の Chroma が有効だと、ここでの設定は上書きされることがあります。");

        let mut apply_fx = false;
        let mut apply_bri = false;
        let mut fx = self.rz_fx;
        let mut color = self.rz_color;
        let mut bri = self.rz_bri as f32 / 255.0 * 100.0;
        card(ui, "ライティング", |ui| {
            ui.label(RichText::new("効果を選ぶとすぐキーボードに反映されます").small().color(pal(ui).sub));
            ui.add_space(4.0);
            let items: Vec<(usize, &str)> = FX.iter().copied().enumerate().collect();
            apply_fx |= segmented(ui, &mut fx, &items);
            if matches!(fx, Some(0) | Some(1)) {
                ui.add_space(4.0);
                row(ui, "色", "", |ui| {
                    ui.spacing_mut().interact_size = vec2(56.0, 28.0);
                    ui.color_edit_button_srgb(&mut color);
                });
            }
            ui.separator();
            row(ui, "明るさ", "", |ui| {
                let r = ui.add(egui::Slider::new(&mut bri, 0.0..=100.0).suffix(" %").fixed_decimals(0));
                apply_bri = r.drag_stopped() || (r.changed() && !r.dragged());
            });
        });
        if color != self.rz_color {
            self.rz_color = color;
            self.rz_color_pending = true;
        }
        // カラーピッカーはドラッグ中に連続で値が変わるので、マウスを離した時にまとめて送る
        if self.rz_color_pending && ui.input(|i| i.pointer.any_released()) {
            self.rz_color_pending = false;
            apply_fx |= matches!(fx, Some(0) | Some(1));
        }
        self.rz_fx = fx;
        self.rz_bri = (bri / 100.0 * 255.0).round() as u8;
        if apply_fx {
            let r = self.rz_apply_fx();
            self.report(r);
        }
        if apply_bri {
            let r = self.rz.as_ref().map_err(Clone::clone).and_then(|rz| rz.set_brightness(self.rz_bri));
            self.report(r.map(|_| format!("明るさを {bri:.0}% にしました")));
        }
        self.game_mode_card(ui);
    }

    fn game_mode_card(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        if let Some(vk) = gamekeys::take_captured() {
            if !self.game_keys.contains(&vk) {
                self.game_keys.push(vk);
                self.save_game_keys();
            }
        }
        let mut on = gamekeys::game_on();
        let mut changed_on = false;
        let mut presets = self.game_presets;
        let mut remove = None;
        card(ui, "ゲームモード", |ui| {
            row(ui, "ゲームモード", "Fn + U でも切り替えられます", |ui| {
                changed_on = toggle(ui, &mut on).changed();
            });
            ui.separator();
            stacked(ui, "ゲームモード中に無効にするキー", "Windows キーは、ゲームモード中はキーボード自身が常に無効にします");
            ui.add_space(4.0);
            for (flag, name, desc) in gamekeys::PRESETS {
                row(ui, name, desc, |ui| {
                    let mut v = presets & flag != 0;
                    if toggle(ui, &mut v).changed() {
                        presets ^= flag;
                    }
                });
            }
            ui.separator();
            stacked(ui, "その他のキー", "追加したキーは、ゲームモード中ずっと無効になります");
            ui.horizontal_wrapped(|ui| {
                for (i, &vk) in self.game_keys.iter().enumerate() {
                    let b = egui::Button::new(format!("{}   ×", gamekeys::key_name(vk))).min_size(vec2(0.0, 30.0));
                    if ui.add(b).on_hover_text("クリックで削除").clicked() {
                        remove = Some(i);
                    }
                }
                if gamekeys::capturing() {
                    ui.label(RichText::new("追加するキーを押してください…").color(p.accent));
                    if ui.button("キャンセル").clicked() {
                        gamekeys::cancel_capture();
                    }
                } else if ui.add(egui::Button::new("＋ キーを追加").min_size(vec2(0.0, 30.0))).clicked() {
                    gamekeys::start_capture();
                }
            });
        });
        if changed_on {
            let r = self.rz.as_ref().map_err(Clone::clone).and_then(|rz| rz.set_game_mode(on));
            if r.is_ok() {
                gamekeys::set_game_on(on);
            }
            self.report(r.map(|_| format!("ゲームモードを{}にしました", if on { "オン" } else { "オフ" })));
        }
        if let Some(i) = remove {
            self.game_keys.remove(i);
            self.save_game_keys();
        }
        if presets != self.game_presets {
            self.game_presets = presets;
            self.save_game_keys();
        }
    }

    fn mouse_page(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let sub = match (&self.hx, &self.hx_edit, self.hx_asleep) {
            (Err(_), ..) => "未接続".into(),
            (_, _, true) => "スリープ中".into(),
            (_, Some(s), _) => format!("バッテリー {}%  ·  {}", s.battery, CHARGE[s.charge as usize]),
            _ => String::new(),
        };
        if self.header(ui, "HyperX Pulsefire Haste Wireless", &sub) {
            let r = self.hx_reload();
            self.report(r);
        }
        if let Err(e) = &self.hx {
            info_bar(ui, true, e);
            return;
        }
        if self.hx_asleep {
            info_bar(ui, true, "マウスがスリープ中です。マウスを動かしてから「再読込」を押してください。");
            return;
        }
        let Some(mut st) = self.hx_edit.clone() else {
            info_bar(ui, true, "マウスから応答がありません。マウスを動かしてから「再読込」を押してください。");
            return;
        };

        let mut low = self.low_threshold;
        let mut low_new = None;
        card(ui, "バッテリー", |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}%", st.battery)).size(32.0).strong());
                ui.label(RichText::new(CHARGE[st.charge as usize]).color(p.sub));
            });
            let c = match st.battery {
                0..=15 => p.err,
                16..=30 => p.warn,
                _ => p.ok,
            };
            ui.add(egui::ProgressBar::new(st.battery as f32 / 100.0).fill(c).desired_height(6.0).desired_width(ui.available_width()));
            ui.separator();
            // 説明文が長くスライダーと重なるので、操作部品は次の行に置く
            stacked(ui, "残量が少ないときに通知", "設定した残量以下になると Windows の通知でお知らせします");
            ui.horizontal(|ui| {
                let mut on = low > 0;
                if toggle(ui, &mut on).changed() {
                    low_new = Some(if on { notify::DEFAULT_THRESHOLD } else { 0 });
                }
                if low > 0 {
                    ui.add_space(12.0);
                    let mut v = low;
                    let r = ui.add(egui::Slider::new(&mut v, 5..=50).step_by(5.0).suffix(" % 以下"));
                    low = v;
                    if r.drag_stopped() || (r.changed() && !r.dragged()) {
                        low_new = Some(v);
                    }
                }
            });
        });
        // スライダーはドラッグ中も表示だけ追従させ、保存は離したときだけ
        if let Some(v) = low_new {
            self.set_low_threshold(v);
        } else {
            self.low_threshold = low;
        }

        card(ui, "DPI プロファイル", |ui| {
            ui.label(RichText::new("DPI ボタンで切り替わるのは「有効」なプロファイルだけです").small().color(p.sub));
            ui.add_space(4.0);
            for i in 0..5 {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut st.active, i, "");
                    let c = if st.enabled[i] { p.text } else { p.sub };
                    ui.label(RichText::new(format!("プロファイル {}", i + 1)).color(c));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        toggle(ui, &mut st.enabled[i]);
                        ui.add_space(12.0);
                        ui.add_enabled(
                            st.enabled[i],
                            egui::Slider::new(&mut st.dpi[i], 100..=16000).step_by(100.0).suffix(" DPI"),
                        );
                    });
                });
            }
            if !st.enabled[st.active] {
                ui.label(RichText::new("使用中のプロファイルは有効にしてください").small().color(p.err));
            }
        });

        card(ui, "パフォーマンス", |ui| {
            stacked(ui, "ポーリングレート", "高いほど反応が速く、バッテリー消費が増えます");
            segmented(ui, &mut st.poll, &[(0usize, "125 Hz"), (1, "250 Hz"), (2, "500 Hz"), (3, "1000 Hz")]);
            ui.separator();
            stacked(ui, "リフトオフ距離", "マウスを持ち上げたときにセンサーが止まる高さ");
            segmented(ui, &mut st.lod, &[(1u8, "1 mm"), (2, "2 mm")]);
        });

        let before = (st.led, st.led_bri);
        card(ui, "ライティング", |ui| {
            row(ui, "色", "保存すると単色で点灯します", |ui| {
                ui.spacing_mut().interact_size = vec2(56.0, 28.0);
                ui.color_edit_button_srgb(&mut st.led);
            });
            ui.separator();
            row(ui, "明るさ", "", |ui| {
                ui.add(egui::Slider::new(&mut st.led_bri, 0..=100).suffix(" %"));
            });
        });
        if (st.led, st.led_bri) != before {
            self.hx_led_dirty = true;
        }
        self.hx_edit = Some(st);
    }

    fn save_bar(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        ui.horizontal(|ui| {
            ui.label(icon(IC_INFO, 16.0).color(p.accent));
            ui.label("未保存の変更があります");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if accent_button(ui, "保存").clicked() {
                    let r = self.hx_save();
                    self.report(r);
                }
                if ui.add(egui::Button::new("元に戻す").min_size(vec2(96.0, 32.0))).clicked() {
                    self.hx_edit = self.hx_saved.clone();
                    self.hx_led_dirty = false;
                }
            });
        });
    }
}

impl eframe::App for DeviceHub {
    // ウィンドウを最小化していても呼ばれるので、充電量の取得とトレイ更新はここで行う
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        use egui::ViewportCommand as V;
        while let Ok(cmd) = self.cmds.try_recv() {
            match cmd {
                tray::TrayCmd::Show => {
                    ctx.send_viewport_cmd(V::Visible(true));
                    ctx.send_viewport_cmd(V::Minimized(false));
                    ctx.send_viewport_cmd(V::Focus);
                }
                tray::TrayCmd::Quit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(V::Close);
                }
            }
        }
        if self.last_poll.elapsed() >= POLL {
            self.last_poll = Instant::now();
            self.hx_poll_battery();
        }
        self.update_tray();
        self.check_low_battery();
        ctx.request_repaint_after(POLL);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let p = pal(ui);
        if self.hide_frames > 0 {
            self.hide_frames -= 1;
            ui.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            ui.ctx().request_repaint();
        }
        // ×ボタンでは終了せずトレイに隠す (トレイが作れなかった時は普通に終了)
        if ui.input(|i| i.viewport().close_requested()) && !self.quitting && self.tray.is_some() {
            ui.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ui.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        let rz_status = match (&self.rz, &self.rz_info) {
            (Ok(_), Some(_)) => ("接続中".to_string(), p.ok),
            (Ok(_), None) => ("応答なし".into(), p.warn),
            _ => ("未接続".into(), p.sub),
        };
        let hx_status = match (&self.hx, &self.hx_edit) {
            (Err(_), _) => ("未接続".to_string(), p.sub),
            _ if self.hx_asleep => ("スリープ中".into(), p.warn),
            (Ok(_), Some(s)) => (format!("接続中 · {}%", s.battery), p.ok),
            _ => ("応答なし".into(), p.warn),
        };

        egui::Panel::left("nav")
            .resizable(false)
            .exact_size(240.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(p.side).inner_margin(Margin::same(12)))
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.label(RichText::new("  Device Hub").size(18.0).strong());
                ui.add_space(16.0);
                self.nav_item(ui, Page::Keyboard, IC_KEYBOARD, "Huntsman Mini", (&rz_status.0, rz_status.1));
                ui.add_space(4.0);
                self.nav_item(ui, Page::Mouse, IC_MOUSE, "Pulsefire Haste", (&hx_status.0, hx_status.1));
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.add_space(4.0);
                    ui.label(RichText::new("× で閉じてもタスクトレイに残ります").small().color(p.sub));
                    ui.horizontal(|ui| {
                        ui.label("Windows 起動時に開始");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut on = self.autostart;
                            if toggle(ui, &mut on).changed() {
                                let r = startup::set(on);
                                if r.is_ok() {
                                    self.autostart = on;
                                }
                                let msg = if on { "Windows 起動時に開始します" } else { "自動起動をオフにしました" };
                                self.report(r.map(|_| msg.into()));
                            }
                        });
                    });
                });
            });

        if self.page == Page::Mouse && self.hx_edit.is_some() && !self.hx_asleep && self.hx_dirty() {
            egui::Panel::bottom("savebar")
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::new().fill(p.card).stroke(Stroke::new(1.0, p.stroke)).inner_margin(Margin::symmetric(24, 12)))
                .show(ui, |ui| self.save_bar(ui));
        }

        if let Some((msg, err, t)) = self.toast.clone() {
            if t.elapsed() > Duration::from_secs(4) || msg.is_empty() {
                self.toast = None;
            } else {
                egui::Panel::bottom("toast")
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(Frame::new().fill(p.bg).inner_margin(Margin::symmetric(32, 8)))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(icon(if err { IC_WARN } else { IC_INFO }, 14.0).color(if err { p.err } else { p.ok }));
                            ui.label(RichText::new(msg).color(if err { p.err } else { p.sub }));
                        });
                    });
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            }
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.bg).inner_margin(Margin { left: 32, right: 32, top: 28, bottom: 8 }))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match self.page {
                    Page::Keyboard => self.keyboard_page(ui),
                    Page::Mouse => self.mouse_page(ui),
                });
            });
    }
}

fn main() -> eframe::Result {
    let minimized = std::env::args().any(|a| a == startup::MINIMIZED_ARG);
    // 既に起動中なら、そちらのウィンドウを出してもらって終わる (自動起動の重複は何もしない)
    settings::log(&format!("start args={:?} autostart_registered={}", std::env::args().skip(1).collect::<Vec<_>>(), startup::enabled()));
    let Some(instance) = single::claim(!minimized) else {
        settings::log("exit: already running");
        return Ok(());
    };
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Device Hub")
            .with_inner_size([920.0, 680.0])
            .with_min_inner_size([780.0, 520.0])
            .with_visible(!minimized),
        ..Default::default()
    };
    let r = eframe::run_native(
        "Device Hub",
        opts,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            setup_style(&cc.egui_ctx);
            let (tx, cmds) = std::sync::mpsc::channel();
            let tray = tray::Tray::new(&cc.egui_ctx, tx.clone());
            if tray.is_none() {
                settings::log("tray icon could not be created");
            }
            let ctx = cc.egui_ctx.clone();
            instance.listen(move || {
                let _ = tx.send(tray::TrayCmd::Show);
                ctx.request_repaint();
            });
            gamekeys::start(cc.egui_ctx.clone());
            cc.egui_ctx.request_repaint(); // 非表示起動でも logic を回して定期取得を始める
            Ok(Box::new(DeviceHub::new(tray, cmds)))
        }),
    );
    settings::log(&format!("exit: {r:?}"));
    r
}

#[cfg(test)]
mod tests {
    #[test]
    fn hx_dirty_tracks_changes() {
        let s = super::HxState {
            battery: 50,
            charge: 0,
            active: 0,
            enabled: [true, false, false, false, false],
            dpi: [800; 5],
            poll: Some(3),
            lod: Some(1),
            led: [255, 0, 0],
            led_bri: 100,
        };
        let mut t = s.clone();
        assert!(s == t);
        t.dpi[2] = 1600;
        assert!(s != t);
    }
}
