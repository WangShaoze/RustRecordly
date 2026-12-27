// ---------------- 采样线程 ----------------

use super::{ClickEvent, CursorMeta, CursorPoint, SessionClock};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::Duration;

#[cfg(windows)]
#[repr(C)]
struct WinPoint {
    x: i32,
    y: i32,
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetCursorPos(lp_point: *mut WinPoint) -> i32;
    fn GetAsyncKeyState(v_key: i32) -> i16;
    fn SetThreadDpiAwarenessContext(new_context: isize) -> isize;
}

/// 返回 (归一化 x, 归一化 y, 按键位掩码 bit0=左键 bit1=右键 bit2=中键)
fn sample_mouse(origin_x: i32, origin_y: i32, w: u32, h: u32) -> Option<(f64, f64, u8)> {
    #[cfg(windows)]
    unsafe {
        let mut p = WinPoint { x: 0, y: 0 };
        if GetCursorPos(&mut p) == 0 || w == 0 || h == 0 {
            return None;
        }
        let nx = ((p.x - origin_x) as f64 / w as f64).clamp(0.0, 1.0);
        let ny = ((p.y - origin_y) as f64 / h as f64).clamp(0.0, 1.0);
        let mut mask = 0u8;
        for (bit, vk) in [(0u8, 0x01i32), (1u8, 0x02), (2u8, 0x04)] {
            if GetAsyncKeyState(vk) & (1 << 15) != 0 {
                mask |= 1 << bit;
            }
        }
        Some((
            (nx * 10000.0).round() / 10000.0,
            (ny * 10000.0).round() / 10000.0,
            mask,
        ))
    }
    #[cfg(not(windows))]
    {
        let _ = (origin_x, origin_y, w, h);
        None
    }
}

/// 录屏的物理像素区域，鼠标坐标相对该区域归一化。
pub struct CaptureRegion {
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: u32,
    pub height: u32,
}

pub struct SamplerHandle {
    stop: Arc<AtomicBool>,
    join: Option<std::thread::JoinHandle<()>>,
    meta: Arc<Mutex<CursorMeta>>,
}

impl SamplerHandle {
    pub fn start(clock: SessionClock, region: CaptureRegion) -> Self {
        let CaptureRegion {
            origin_x,
            origin_y,
            width,
            height,
        } = region;
        let stop = Arc::new(AtomicBool::new(false));
        let meta = Arc::new(Mutex::new(CursorMeta {
            version: 1,
            width,
            height,
            points: Vec::new(),
            clicks: Vec::new(),
        }));
        let stop_c = Arc::clone(&stop);
        let meta_c = Arc::clone(&meta);
        let join = std::thread::Builder::new()
            .name("cursor-sampler".into())
            .spawn(move || {
                #[cfg(windows)]
                unsafe {
                    // 强制本采样线程使用物理像素坐标（Per-Monitor V2 = -4），
                    // 避免线程默认 DPI 感知非物理像素导致 GetCursorPos 返回缩放后的虚拟坐标，
                    // 与 ddagrab 物理像素画面错位。Windows 10 1703 以下忽略失败。
                    let _ = SetThreadDpiAwarenessContext(-4);
                }
                let mut prev_buttons = 0u8;
                while !stop_c.load(Ordering::SeqCst) {
                    let paused = clock.is_paused();
                    let t = (clock.elapsed_ms() as f64 / 1000.0 * 1000.0).round() / 1000.0;
                    if let Some((x, y, mask)) = sample_mouse(origin_x, origin_y, width, height) {
                        let mut m = meta_c.lock().unwrap();
                        if !paused {
                            // 轨迹采样（点击时间戳绝不在这里被修改）
                            m.points.push(CursorPoint { t, x, y });
                            for (bit, btn) in [(0u8, 0u8), (1u8, 1u8), (2u8, 2u8)] {
                                let b = 1u8 << bit;
                                if (mask & b) != 0 && (prev_buttons & b) == 0 {
                                    m.clicks.push(ClickEvent {
                                        t,
                                        x,
                                        y,
                                        button: btn,
                                    });
                                }
                            }
                        }
                        prev_buttons = mask;
                    }
                    std::thread::sleep(Duration::from_millis(16));
                }
            })
            .ok();
        Self { stop, join, meta }
    }

    pub fn stop_and_take(&mut self) -> Arc<Mutex<CursorMeta>> {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.join.take() {
            let _ = h.join();
        }
        Arc::clone(&self.meta)
    }
}

impl Drop for SamplerHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.join.take() {
            let _ = h.join();
        }
    }
}
