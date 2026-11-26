//! Razer Huntsman Mini / HyperX Pulsefire Haste Wireless の HID プロトコル.
//! Razer : 90byte feature report (interface 2)。[status, tid, remain(2), proto, size, class, cmd, args[80], crc, 0]
//!         crc = XOR(bytes 2..88)。tid=0x1F。OpenRazer 準拠、実機確認済み。
//! HyperX: 64byte output/input report (usage page 0xFF00)。[op, b1, b2, len, payload..]
//!         出典: github.com/okms/haste-control docs/PROTOCOL.md。
use hidapi::{HidApi, HidDevice};
use std::time::{Duration, Instant};

pub type Res<T> = Result<T, String>;

/// デバイス一覧を取り直して開く (抜き挿し後は以前のハンドルが使えないため).
pub fn reopen<T>(open: fn(&HidApi) -> Res<T>) -> Res<T> {
    HidApi::new().map_err(|e| e.to_string()).and_then(|api| open(&api))
}
fn e<E: std::fmt::Display>(x: E) -> String {
    x.to_string()
}

// ------------------------------------------------------------ Razer
const RZ_VID: u16 = 0x1532;
const RZ_PID: u16 = 0x0257;
const RZ_TID: u8 = 0x1F;
const VARSTORE: u8 = 0x01;
const BACKLIGHT: u8 = 0x05;
/// ゲームモードは LED 番号 0x08 の点灯状態として読み書きする (OpenRazer の GAME_LED)
const GAME_LED: u8 = 0x08;

pub fn razer_packet(cls: u8, cmd: u8, size: u8, args: &[u8]) -> [u8; 90] {
    let mut r = [0u8; 90];
    r[1] = RZ_TID;
    r[5] = size;
    r[6] = cls;
    r[7] = cmd;
    r[8..8 + args.len()].copy_from_slice(args);
    r[88] = r[2..88].iter().fold(0, |a, b| a ^ b);
    r
}

pub struct Razer(HidDevice);

impl Razer {
    pub fn open(api: &HidApi) -> Res<Self> {
        let d = api
            .device_list()
            .find(|d| d.vendor_id() == RZ_VID && d.product_id() == RZ_PID && d.interface_number() == 2)
            .ok_or("Razer Huntsman Mini が見つかりません")?;
        Ok(Self(d.open_device(api).map_err(e)?))
    }

    fn cmd(&self, cls: u8, cmd: u8, size: u8, args: &[u8]) -> Res<[u8; 90]> {
        let mut out = [0u8; 91];
        out[1..].copy_from_slice(&razer_packet(cls, cmd, size, args));
        // Synapse も同じ report を叩いているので、自分の応答が来るまで送り直す。
        // 普段は 1 回で通る。画面を長く止めないよう 300ms で打ち切る
        let end = Instant::now() + Duration::from_millis(300);
        while Instant::now() < end {
            self.0.send_feature_report(&out).map_err(e)?;
            std::thread::sleep(Duration::from_millis(2));
            let mut buf = [0u8; 91];
            self.0.get_feature_report(&mut buf).map_err(e)?;
            let r: [u8; 90] = buf[1..].try_into().unwrap();
            if r[1] == RZ_TID && r[6] == cls && r[7] == cmd {
                if r[0] != 0x02 {
                    return Err(format!("Razer 応答エラー status={:#x} (class {cls:#x} cmd {cmd:#x})", r[0]));
                }
                return Ok(r);
            }
        }
        Err("Razer: 応答なし (Synapse と競合?)".into())
    }

    pub fn firmware(&self) -> Res<String> {
        let r = self.cmd(0x00, 0x81, 0x02, &[])?;
        Ok(format!("{}.{}", r[8], r[9]))
    }
    pub fn serial(&self) -> Res<String> {
        let r = self.cmd(0x00, 0x82, 0x16, &[])?;
        let s = &r[8..30];
        let n = s.iter().position(|&b| b == 0).unwrap_or(s.len());
        Ok(String::from_utf8_lossy(&s[..n]).into())
    }
    pub fn brightness(&self) -> Res<u8> {
        Ok(self.cmd(0x0F, 0x84, 0x03, &[VARSTORE, BACKLIGHT])?[10])
    }
    pub fn set_brightness(&self, v: u8) -> Res<()> {
        self.cmd(0x0F, 0x04, 0x03, &[VARSTORE, BACKLIGHT, v]).map(drop)
    }
    // extended matrix effect: class 0x0F cmd 0x02 [varstore, led, effect, ...]
    pub fn effect_off(&self) -> Res<()> {
        self.cmd(0x0F, 0x02, 0x06, &[VARSTORE, BACKLIGHT, 0x00]).map(drop)
    }
    pub fn effect_static(&self, c: [u8; 3]) -> Res<()> {
        self.cmd(0x0F, 0x02, 0x09, &[VARSTORE, BACKLIGHT, 0x01, 0, 0, 1, c[0], c[1], c[2]]).map(drop)
    }
    pub fn effect_breathing(&self, c: [u8; 3]) -> Res<()> {
        self.cmd(0x0F, 0x02, 0x09, &[VARSTORE, BACKLIGHT, 0x02, 1, 0, 1, c[0], c[1], c[2]]).map(drop)
    }
    pub fn effect_spectrum(&self) -> Res<()> {
        self.cmd(0x0F, 0x02, 0x06, &[VARSTORE, BACKLIGHT, 0x03]).map(drop)
    }
    pub fn game_mode(&self) -> Res<bool> {
        Ok(self.cmd(0x03, 0x80, 0x03, &[VARSTORE, GAME_LED])?[10] == 1)
    }
    pub fn set_game_mode(&self, on: bool) -> Res<()> {
        self.cmd(0x03, 0x00, 0x03, &[VARSTORE, GAME_LED, on as u8]).map(drop)
    }
    pub fn effect_wave(&self) -> Res<()> {
        self.cmd(0x0F, 0x02, 0x06, &[VARSTORE, BACKLIGHT, 0x04, 1, 0x28]).map(drop)
    }
}

// ------------------------------------------------------------ HyperX
const HX_VID: u16 = 0x03F0;
const HX_PIDS: [u16; 2] = [0x028E, 0x048E]; // 無線ドングル / 有線
pub const HX_POLL: [u32; 4] = [125, 250, 500, 1000];

/// 単色の onboard エフェクト: DA パケット6個 (20色×6 = 120フレーム枠, フレーム数1).
pub fn hx_solid_frames(c: [u8; 3], bri: u8) -> Vec<Vec<u8>> {
    let c = c.map(|v| (v as u32 * bri.min(100) as u32 / 100) as u8);
    (0..6u8).map(|i| [vec![0xDA, 1, i, 0x3C], c.repeat(20)].concat()).collect()
}

pub struct Dpi {
    pub active: u8,
    pub mask: u8,
    pub dpi: [u32; 5],
    pub lod: u8,
}

pub struct HyperX(HidDevice);

impl HyperX {
    pub fn open(api: &HidApi) -> Res<Self> {
        let d = api
            .device_list()
            .find(|d| d.vendor_id() == HX_VID && HX_PIDS.contains(&d.product_id()) && d.usage_page() == 0xFF00)
            .ok_or("HyperX Pulsefire Haste Wireless が見つかりません")?;
        Ok(Self(d.open_device(api).map_err(e)?))
    }

    fn req(&self, b: &[u8]) -> Res<[u8; 64]> {
        let mut out = [0u8; 65];
        out[1..1 + b.len()].copy_from_slice(b);
        self.0.write(&out).map_err(e)?;
        let end = Instant::now() + Duration::from_millis(600);
        while Instant::now() < end {
            // 非同期イベント (FF 03 ..) や古い応答は読み飛ばす
            let mut r = [0u8; 64];
            if self.0.read_timeout(&mut r, 100).map_err(e)? > 0 && r[0] == b[0] {
                return Ok(r);
            }
        }
        Err(format!("HyperX: 応答なし (op {:#x}) — マウスがスリープ中なら動かして再試行", b[0]))
    }

    pub fn awake(&self) -> Res<bool> {
        let r = self.req(&[0x46])?;
        Ok(r[3] == 2 || r[4] == 1) // byte3: 1=無線 2=有線, 無線なら byte4=1 で起動中
    }
    /// (残量 %, 充電状態 0=放電中 1=充電中 2=満充電)
    pub fn battery(&self) -> Res<(u8, u8)> {
        let r = self.req(&[0x51])?;
        Ok((r[4], r[5].min(2)))
    }
    pub fn dpi(&self) -> Res<Dpi> {
        let r = self.req(&[0x53])?;
        Ok(Dpi {
            active: r[4],
            mask: r[5],
            dpi: std::array::from_fn(|i| u16::from_le_bytes([r[12 + 2 * i], r[13 + 2 * i]]) as u32 * 100),
            lod: r[37],
        })
    }
    pub fn polling(&self) -> Res<u32> {
        let r = self.req(&[0x50, 0x03])?;
        HX_POLL.get(r[53] as usize).copied().ok_or_else(|| format!("不明なポーリング値 {}", r[53]))
    }
    pub fn set_polling(&self, idx: u8) -> Res<()> {
        self.req(&[0xD0, 0, 0, 1, idx]).map(drop)
    }
    pub fn set_dpi(&self, idx: u8, dpi: u32) -> Res<()> {
        let s = (dpi as f32 / 100.0).round().clamp(1.0, 160.0) as u16;
        let [lo, hi] = s.to_le_bytes();
        self.req(&[0xD3, 0x02, idx, 0x02, lo, hi]).map(drop)
    }
    pub fn set_dpi_mask(&self, mask: u8) -> Res<()> {
        self.req(&[0xD3, 0x01, 0, 0x01, mask]).map(drop)
    }
    pub fn set_dpi_active(&self, idx: u8) -> Res<()> {
        self.req(&[0xD3, 0x00, 0, 0x01, idx]).map(drop)
    }
    pub fn set_lod(&self, lod: u8) -> Res<()> {
        self.req(&[0xD3, 0x05, 0, 0x01, lod, lod]).map(drop)
    }
    pub fn set_led_solid(&self, c: [u8; 3], bri: u8) -> Res<()> {
        // NGenuity と同じ順: store → フレーム表 → ヘッダ → DB 55
        self.req(&[0xD2, 0x00, 0x40, 0x08, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0x64, 0])?;
        for p in hx_solid_frames(c, bri) {
            self.req(&p)?;
        }
        self.req(&[0xD9, 0, 0, 0x03, 0x55, 1, 0x23])?;
        self.req(&[0xDB, 0x55]).map(drop)
    }
    pub fn save(&self) -> Res<()> {
        self.req(&[0xDE, 0xFF]).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn razer_crc() {
        let p = razer_packet(0x00, 0x81, 0x02, &[]);
        assert_eq!((p[1], p[5], p[6], p[7], p[88]), (0x1F, 0x02, 0x00, 0x81, 0x02 ^ 0x81));
        let p = razer_packet(0x0F, 0x02, 0x09, &[1, 5, 1, 0, 0, 1, 255, 0, 0]);
        assert_eq!(p[88], p[2..88].iter().fold(0, |a, b| a ^ b));
    }

    #[test]
    fn hyperx_frames() {
        let f = hx_solid_frames([200, 100, 0], 50);
        assert_eq!(f.len(), 6);
        assert!(f.iter().all(|p| p.len() == 64));
        assert_eq!(&f[3][..4], &[0xDA, 1, 3, 0x3C]);
        assert_eq!(&f[0][4..7], &[100, 50, 0]);
    }
}
