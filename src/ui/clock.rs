//! Demand-driven UI repaint thread: 30 fps while the organism moves,
//! completely silent (0% CPU) when still.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const FRAME_PERIOD: Duration = Duration::from_millis(33);
const IDLE_POLL: Duration = Duration::from_millis(90);

pub struct Clock {
    active: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Clock {
    pub fn new() -> Self {
        Self {
            active: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(false)),
            handle: None,
        }
    }

    /// Start background repaint loop once an `egui::Context` is available.
    pub fn start(&mut self, ctx: egui::Context) {
        if self.handle.is_some() {
            return;
        }
        let active = Arc::clone(&self.active);
        let stop = Arc::clone(&self.stop);
        self.handle = Some(thread::spawn(move || {
            while !stop.load(Ordering::Acquire) {
                if active.load(Ordering::Acquire) {
                    ctx.request_repaint();
                    thread::sleep(FRAME_PERIOD);
                } else {
                    thread::sleep(IDLE_POLL);
                }
            }
        }));
    }

    /// Tell the clock whether the sculpture or UI needs continuous animation.
    #[inline]
    pub fn set_moving(&self, moving: bool) {
        self.active.store(moving, Ordering::Release);
    }

    #[cfg(test)]
    pub fn is_moving(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }
}

impl Default for Clock {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
