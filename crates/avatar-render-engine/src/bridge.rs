//! Isolates all `nsh-gpu` trait glue in a single adapter module with smart frame pacing.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use nsh_gpu::{GpuContext, GpuFrame, GpuRenderer, GpuWaker};

use crate::{
    context::{EngineContext, FrameSurface},
    wgpu,
};

/// Nominal active render cadence: 120 Hz (rounded up to the next nanosecond).
pub const ACTIVE_FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000u64.div_ceil(120));

/// Active animation follows the compositor clock, not an independent sleep timer.
fn uses_display_clock(interval_ns: u64) -> bool {
    interval_ns != 0 && interval_ns <= ACTIVE_FRAME_INTERVAL.as_nanos() as u64
}

fn idle_timer_interval(interval_ns: u64) -> Option<Duration> {
    if interval_ns == 0 || uses_display_clock(interval_ns) {
        None
    } else {
        Some(Duration::from_nanos(interval_ns).min(Duration::from_millis(100)))
    }
}

/// Shared lightweight telemetry & on-demand wake hub between UI and one or more GPU viewports.
#[derive(Default)]
pub struct GpuFrameMetrics {
    fps: AtomicU32,
    next_waker_id: AtomicU64,
    wakers: Mutex<Vec<(u64, GpuWaker)>>,
}

impl GpuFrameMetrics {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            fps: AtomicU32::new(0),
            next_waker_id: AtomicU64::new(1),
            wakers: Mutex::new(Vec::new()),
        })
    }

    /// Last measured primary viewport render FPS (updated every ~500 ms).
    pub fn fps(&self) -> u32 {
        self.fps.load(Ordering::Relaxed)
    }

    pub fn set_fps(&self, fps: u32) {
        self.fps.store(fps, Ordering::Relaxed);
    }

    fn register_waker(&self, waker: GpuWaker) -> u64 {
        let id = self.next_waker_id.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut guard) = self.wakers.lock() {
            guard.push((id, waker));
        }
        id
    }

    fn unregister_waker(&self, id: u64) {
        if let Ok(mut guard) = self.wakers.lock() {
            guard.retain(|(entry_id, _)| *entry_id != id);
        }
    }

    /// Immediately wakes every registered GPU viewport to render an on-demand frame.
    pub fn wake(&self) {
        if let Ok(guard) = self.wakers.lock() {
            for (_, waker) in guard.iter() {
                waker.wake();
            }
        }
    }
}

/// Engine-internal renderer interface implemented by `avatar-render-pipeline`.
pub trait StageRenderer: Send + 'static {
    /// Request a single frame on this viewport when a background resource is ready.
    fn set_frame_waker(&mut self, _wake: Arc<dyn Fn() + Send + Sync>) {}

    /// Initializes GPU resources once the device is ready.
    fn prepare(&mut self, ctx: &EngineContext<'_>);

    /// Encodes a single frame's commands into `encoder` targeting `surface`.
    fn render(
        &mut self,
        ctx: &EngineContext<'_>,
        encoder: &mut wgpu::CommandEncoder,
        surface: &FrameSurface<'_>,
        dt_secs: f32,
    );

    /// Desired periodic frame pacing interval (`None` = pure on-demand).
    fn frame_interval(&self) -> Option<Duration> {
        Some(ACTIVE_FRAME_INTERVAL)
    }
}

/// Bridges any [`StageRenderer`] into `nsh_gpu::GpuRenderer` on NSH's dedicated render thread.
///
/// Active animation uses NSH's compositor frame clock (120 FPS on a 120 Hz display).
/// Idle breathing uses a separate low-rate demand timer; static views render on demand.
/// This avoids missing compositor ticks due to two independent active pacing clocks.
pub struct NshGpuBridge<R: StageRenderer> {
    inner: R,
    metrics: Arc<GpuFrameMetrics>,
    record_fps: bool,
    interval_ns: Arc<AtomicU64>,
    waker_id: Option<u64>,
    last_frame: Option<Instant>,
    fps_window_start: Instant,
    fps_window_frames: u32,
    stop_pacer: Arc<AtomicBool>,
    pacer_thread: Option<JoinHandle<()>>,
}

impl<R: StageRenderer> NshGpuBridge<R> {
    pub fn new(inner: R) -> Self {
        Self::with_metrics(inner, GpuFrameMetrics::new())
    }

    pub fn with_metrics(inner: R, metrics: Arc<GpuFrameMetrics>) -> Self {
        Self::with_options(inner, metrics, true)
    }

    /// Creates a secondary GPU viewport bridge that shares wake notifications with `metrics`
    /// without overwriting the primary viewport's FPS readout.
    pub fn with_shared_wake(inner: R, metrics: Arc<GpuFrameMetrics>) -> Self {
        Self::with_options(inner, metrics, false)
    }

    fn with_options(inner: R, metrics: Arc<GpuFrameMetrics>, record_fps: bool) -> Self {
        Self {
            inner,
            metrics,
            record_fps,
            interval_ns: Arc::new(AtomicU64::new(ACTIVE_FRAME_INTERVAL.as_nanos() as u64)),
            waker_id: None,
            last_frame: None,
            fps_window_start: Instant::now(),
            fps_window_frames: 0,
            stop_pacer: Arc::new(AtomicBool::new(false)),
            pacer_thread: None,
        }
    }

    fn set_interval(&self, interval: Option<Duration>) {
        let interval_ns = interval.map_or(0, |d| d.as_nanos().min(u64::MAX as u128) as u64);
        let prev = self.interval_ns.swap(interval_ns, Ordering::AcqRel);
        if prev != interval_ns {
            if let Some(thread) = &self.pacer_thread {
                thread.thread().unpark();
            }
        }
    }

    fn start_pacer(&mut self, waker: GpuWaker) {
        if self.pacer_thread.is_some() {
            return;
        }
        let id = self.metrics.register_waker(waker.clone());
        self.waker_id = Some(id);
        let interval_ns = Arc::clone(&self.interval_ns);
        let stop = Arc::clone(&self.stop_pacer);
        let handle = std::thread::Builder::new()
            .name("avatar-gpu-pacer".to_owned())
            .spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    let interval = interval_ns.load(Ordering::Acquire);
                    let Some(period) = idle_timer_interval(interval) else {
                        // Active views use the compositor; static views need no timer.
                        std::thread::park();
                        continue;
                    };
                    let deadline = Instant::now() + period;
                    // An interval change or shutdown interrupts waiting immediately.
                    // A spurious/early park return cannot issue a premature frame.
                    loop {
                        if stop.load(Ordering::Acquire)
                            || interval_ns.load(Ordering::Acquire) != interval
                        {
                            break;
                        }
                        let remaining = deadline.saturating_duration_since(Instant::now());
                        if remaining.is_zero() {
                            waker.wake();
                            break;
                        }
                        std::thread::park_timeout(remaining);
                    }
                }
            })
            .ok();
        self.pacer_thread = handle;
    }
}

impl<R: StageRenderer> Drop for NshGpuBridge<R> {
    fn drop(&mut self) {
        self.stop_pacer.store(true, Ordering::Release);
        if let Some(id) = self.waker_id.take() {
            self.metrics.unregister_waker(id);
        }
        if let Some(handle) = self.pacer_thread.take() {
            handle.thread().unpark();
            let _ = handle.join();
        }
    }
}

impl<R: StageRenderer> GpuRenderer for NshGpuBridge<R> {
    fn prepare(&mut self, context: &GpuContext<'_>) {
        let ctx = EngineContext::new(context.device(), context.queue());
        let waker = context.waker();
        self.inner.set_frame_waker(Arc::new(move || {
            waker.wake();
        }));
        self.inner.prepare(&ctx);
        self.set_interval(self.inner.frame_interval());
        self.start_pacer(context.waker());
    }

    fn animating(&self) -> bool {
        // NSH already schedules this on the compositor clock. Only idle mode
        // uses the demand timer, to avoid dropping active frames between clocks.
        uses_display_clock(self.interval_ns.load(Ordering::Acquire))
    }

    fn render(&mut self, frame: &mut GpuFrame<'_>) {
        let now = Instant::now();
        let dt = self
            .last_frame
            .map(|prev| now.duration_since(prev).as_secs_f32())
            .unwrap_or(ACTIVE_FRAME_INTERVAL.as_secs_f32())
            .clamp(0.0, 0.1);
        self.last_frame = Some(now);

        if self.record_fps {
            self.fps_window_frames += 1;
            let elapsed = now.duration_since(self.fps_window_start).as_secs_f32();
            if elapsed >= 0.45 {
                let measured = (self.fps_window_frames as f32 / elapsed).round() as u32;
                self.metrics.set_fps(measured);
                self.fps_window_frames = 0;
                self.fps_window_start = now;
            }
        }

        // Clone Arc-backed wgpu handles before mutably borrowing NSH's command encoder.
        let device = frame.device().clone();
        let queue = frame.queue().clone();
        let target = frame.target().clone();
        let width = frame.width();
        let height = frame.height();
        let format = frame.format();
        let encoder = frame.encoder();

        let ctx = EngineContext::new(&device, &queue);
        let surface = FrameSurface {
            target: &target,
            width,
            height,
            format,
        };
        self.inner.render(&ctx, encoder, &surface, dt);

        self.set_interval(self.inner.frame_interval());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_idle_frames_use_a_separate_timer() {
        let active = ACTIVE_FRAME_INTERVAL.as_nanos() as u64;
        assert!(uses_display_clock(active));
        assert!(idle_timer_interval(active).is_none());
        let idle = Duration::from_millis(33);
        assert!(!uses_display_clock(idle.as_nanos() as u64));
        assert_eq!(idle_timer_interval(idle.as_nanos() as u64), Some(idle));
        assert!(!uses_display_clock(0));
        assert!(idle_timer_interval(0).is_none());
    }
}
