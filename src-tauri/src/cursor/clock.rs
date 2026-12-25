// ---------------- 非暂停时钟 ----------------

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct ClockInner {
    accumulated: Duration,
    segment_started: Instant,
    paused: bool,
}

#[derive(Clone)]
pub struct SessionClock {
    inner: Arc<Mutex<ClockInner>>,
}

/// ddagrab 实测校准：Recorder::start 在写出首批字节时返回，首个视频帧 PTS=0
/// 出现在该时刻之后约 0.09~0.10s。时钟起点回拨 100ms 可让采样时间戳与视频 PTS 对齐（误差 <0.05s）。
fn segment_start_instant() -> Instant {
    Instant::now()
        .checked_sub(Duration::from_millis(100))
        .unwrap_or_else(Instant::now)
}

impl SessionClock {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(ClockInner {
                accumulated: Duration::ZERO,
                segment_started: segment_start_instant(),
                paused: false,
            })),
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        let g = self.inner.lock().unwrap();
        let d = if g.paused {
            g.accumulated
        } else {
            g.accumulated + g.segment_started.elapsed()
        };
        d.as_millis().min(u64::MAX as u128) as u64
    }

    pub fn pause(&self) {
        let mut g = self.inner.lock().unwrap();
        if !g.paused {
            let dt = g.segment_started.elapsed();
            g.accumulated += dt;
            g.paused = true;
        }
    }

    pub fn resume(&self) {
        let mut g = self.inner.lock().unwrap();
        if g.paused {
            g.segment_started = segment_start_instant();
            g.paused = false;
        }
    }

    pub fn is_paused(&self) -> bool {
        self.inner.lock().unwrap().paused
    }
}
