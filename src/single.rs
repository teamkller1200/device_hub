//! 二重起動の防止: 名前付きイベントを「起動中の目印」と「表示してほしい合図」の両方に使う.
use std::ptr::null;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject};

const NAME: &str = r"Local\DeviceHub.Show";

pub struct Instance(HANDLE);
// イベントのハンドルはスレッド間で使ってよい
unsafe impl Send for Instance {}

/// 最初の起動なら Some。既に起動中なら None を返す (`show_existing` なら先に起動した方へ表示を頼む).
pub fn claim(show_existing: bool) -> Option<Instance> {
    let name: Vec<u16> = NAME.encode_utf16().chain([0]).collect();
    // 自動リセット・初期状態は非シグナル
    let h = unsafe { CreateEventW(null(), 0, 0, name.as_ptr()) };
    if !h.is_null() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            if show_existing {
                SetEvent(h);
            }
            CloseHandle(h);
        }
        return None;
    }
    // 作成に失敗したときは防止をあきらめて普通に起動する
    Some(Instance(h))
}

impl Instance {
    /// 2 回目の起動から合図が来るたびに `on_show` を呼ぶ (別スレッド).
    pub fn listen(self, on_show: impl Fn() + Send + 'static) {
        if self.0.is_null() {
            return;
        }
        std::thread::spawn(move || {
            let me = self;
            while unsafe { WaitForSingleObject(me.0, INFINITE) } == WAIT_OBJECT_0 {
                on_show();
            }
        });
    }
}
