use crate::config::{
    compute_cycle_wait_us, AtomicEngineConfig, ClickButton, ClickMode, ClickType, ClickWaypoint,
    PositionMode,
};
use crate::hooks::{is_clicker_active, set_clicker_active, set_unlimited_mode_active};
use crate::injector::{
    current_cursor_pos, play_toggle_cue, post_background_click_cached, BackgroundClickCache,
    ButtonGuard, PreparedBatch,
};
use crate::timer::{
    optimize_engine_thread, optimize_unlimited_thread, qpc_now, yield_thread,
    ActivePrecisionGuard, QpcHybridTimer,
};
use crate::window_filter::{
    find_target_hwnd, is_cursor_over_own_window, is_foreground_responsive, is_valid_window,
    CachedWindowFilter,
};
use std::cell::UnsafeCell;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::Thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;

#[repr(align(128))]
#[derive(Default)]
pub struct CacheAlignedU64(pub AtomicU64);

#[repr(align(128))]
#[derive(Default)]
pub struct CacheAlignedBool(pub AtomicBool);

#[repr(align(128))]
#[derive(Default)]
pub struct CacheAlignedU8(pub AtomicU8);

#[derive(Default)]
pub struct EngineTelemetry {
    pub total_clicks: CacheAlignedU64,
    pub live_cps: CacheAlignedU64,
    pub time_remaining_secs: CacheAlignedU64,
    pub delay_remaining_ms: CacheAlignedU64,
    pub uipi_blocked: CacheAlignedBool,
    /// 0 = active/idle, 1 = cursor over own window, 2 = waiting for app filter, 3 = target window busy
    pub pause_reason: CacheAlignedU8,
}

impl EngineTelemetry {
    #[inline]
    pub fn reset_clicks(&self) {
        self.total_clicks.0.store(0, Ordering::Relaxed);
        self.live_cps.0.store(0, Ordering::Relaxed);
    }
}

/// Cache-padded TTAS spin-lock using `std::hint::spin_loop()` so Unlimited Mode
/// synchronizes exclusive SendInput dispatch with zero OS mutex overhead.
#[repr(align(128))]
pub struct SpinLock<T> {
    locked: AtomicBool,
    data: UnsafeCell<T>,
}

unsafe impl<T: Send> Send for SpinLock<T> {}
unsafe impl<T: Send> Sync for SpinLock<T> {}

pub struct SpinLockGuard<'a, T> {
    lock: &'a SpinLock<T>,
}

impl<T> SpinLock<T> {
    pub const fn new(value: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            data: UnsafeCell::new(value),
        }
    }

    #[inline(always)]
    pub fn lock(&self) -> SpinLockGuard<'_, T> {
        loop {
            if self
                .locked
                .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
            {
                return SpinLockGuard { lock: self };
            }
            while self.locked.load(Ordering::Relaxed) {
                std::hint::spin_loop();
            }
        }
    }
}

impl<T> Deref for SpinLockGuard<'_, T> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        unsafe { &*self.lock.data.get() }
    }
}

impl<T> DerefMut for SpinLockGuard<'_, T> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T> Drop for SpinLockGuard<'_, T> {
    #[inline(always)]
    fn drop(&mut self) {
        self.lock.locked.store(false, Ordering::Release);
    }
}

static UNLIMITED_WORKER: OnceLock<Thread> = OnceLock::new();
static ENGINE_WORKER: OnceLock<Thread> = OnceLock::new();
static START_DELAY_ACTIVE: AtomicBool = AtomicBool::new(false);
static AUDIO_CUE_TX: OnceLock<std::sync::mpsc::SyncSender<()>> = OnceLock::new();

#[inline]
fn trigger_toggle_cue() {
    let tx = AUDIO_CUE_TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::sync_channel::<()>(1);
        let _ = std::thread::Builder::new()
            .name("hyperclick-audio-cue".to_string())
            .spawn(move || {
                while rx.recv().is_ok() {
                    play_toggle_cue();
                }
            });
        tx
    });
    let _ = tx.try_send(());
}

struct UnlimitedModeGuard;
impl Drop for UnlimitedModeGuard {
    #[inline]
    fn drop(&mut self) {
        set_unlimited_mode_active(false);
    }
}

#[inline]
pub fn wake_unlimited_worker() {
    if let Some(t) = UNLIMITED_WORKER.get() {
        t.unpark();
    }
}

#[inline]
pub fn wake_workers() {
    if let Some(t) = ENGINE_WORKER.get() {
        t.unpark();
    }
    if let Some(t) = UNLIMITED_WORKER.get() {
        t.unpark();
    }
}

#[inline(always)]
fn is_unlimited_worker_eligible(cfg: &AtomicEngineConfig) -> bool {
    let mode = ClickMode::from_u8(cfg.mode.load(Ordering::Relaxed));
    let unlimited =
        cfg.unlimited_anti_freeze.load(Ordering::Relaxed) || mode == ClickMode::MaxAntiFreeze;
    let interval_mode = cfg.interval_mode.load(Ordering::Relaxed);
    let click_type = ClickType::from_u8(cfg.click_type.load(Ordering::Relaxed));
    let pos_mode = PositionMode::from_u8(cfg.position_mode.load(Ordering::Relaxed));
    let tween_active =
        cfg.tween_move_enabled.load(Ordering::Relaxed) && pos_mode != PositionMode::Cursor;
    unlimited
        && !interval_mode
        && !tween_active
        && mode != ClickMode::BackgroundHwnd
        && click_type != ClickType::Hold
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WaitOutcome {
    Reached,
    Stopped,
    ConfigUpdated,
}

/// Sleeps long intervals/delays via `park_timeout` so STOP/Esc/config updates take effect in <0.1ms
/// with zero CPU usage, reserving QPC WaitableTimer + spin-tail strictly for the final <30ms.
fn interruptible_wait_until(
    deadline_qpc: i64,
    timer: &QpcHybridTimer,
    cfg: &AtomicEngineConfig,
    shutdown: &AtomicBool,
    active_started_at: Instant,
    telemetry: &EngineTelemetry,
    expected_cfg_ver: u64,
) -> WaitOutcome {
    let guard_ticks = timer.us_to_ticks(30_000);
    let time_limit_on = cfg.time_limit_enabled.load(Ordering::Relaxed);
    let limit_secs = cfg.time_limit_secs.load(Ordering::Relaxed).max(1);

    loop {
        if shutdown.load(Ordering::Relaxed) || !is_clicker_active() {
            return WaitOutcome::Stopped;
        }
        if cfg.config_version.load(Ordering::Acquire) != expected_cfg_ver
            || is_unlimited_worker_eligible(cfg)
        {
            return WaitOutcome::ConfigUpdated;
        }
        if time_limit_on {
            let elapsed = active_started_at.elapsed().as_secs();
            if elapsed >= limit_secs {
                telemetry.time_remaining_secs.0.store(0, Ordering::Relaxed);
                set_clicker_active(false);
                return WaitOutcome::Stopped;
            }
            telemetry
                .time_remaining_secs
                .0
                .store(limit_secs - elapsed, Ordering::Relaxed);
        }

        let now = qpc_now();
        let rem_ticks = deadline_qpc - now;
        if rem_ticks <= 0 {
            return WaitOutcome::Reached;
        }
        if rem_ticks <= guard_ticks {
            timer.wait_until(deadline_qpc);
            if shutdown.load(Ordering::Relaxed) || !is_clicker_active() {
                return WaitOutcome::Stopped;
            }
            return WaitOutcome::Reached;
        }

        let rem_us = timer.ticks_to_us(rem_ticks);
        let park_us = rem_us.saturating_sub(20_000).min(200_000);
        if park_us > 1_000 {
            std::thread::park_timeout(Duration::from_micros(park_us));
        } else {
            timer.wait_until(deadline_qpc);
            if shutdown.load(Ordering::Relaxed) || !is_clicker_active() {
                return WaitOutcome::Stopped;
            }
            return WaitOutcome::Reached;
        }
    }
}

#[inline]
fn box_muller_z() -> f64 {
    let u1 = fastrand::f64().max(1e-7);
    let u2 = fastrand::f64();
    (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
}

/// Right-skewed log-normal sample matching human neuromuscular inter-click variance.
#[inline]
fn sample_lognormal_us(base_us: u64, spread_pct: u8, std_dev_us: u64) -> u64 {
    if base_us == 0 {
        return 0;
    }
    let cv_from_pct = (spread_pct.min(75) as f64) / 100.0;
    let cv_from_us = if std_dev_us > 0 {
        (std_dev_us as f64) / (base_us as f64)
    } else {
        0.0
    };
    let cv = cv_from_pct.max(cv_from_us).min(0.85);
    if cv <= 0.001 {
        return base_us;
    }
    let z = box_muller_z().clamp(-2.8, 3.0);
    let sigma_ln = (1.0 + cv * cv).ln().sqrt();
    let mu_ln = (base_us as f64).ln() - 0.5 * sigma_ln * sigma_ln;
    (mu_ln + sigma_ln * z).exp().max(20.0).round() as u64
}

#[inline]
fn sample_spatial_offset(radius_px: u8) -> (i32, i32) {
    if radius_px == 0 {
        return (0, 0);
    }
    let r = radius_px.min(6) as i32;
    let sigma = (r as f64) * 0.45;
    let ox = (box_muller_z() * sigma).round().clamp(-r as f64, r as f64) as i32;
    let oy = (box_muller_z() * sigma).round().clamp(-r as f64, r as f64) as i32;
    (ox, oy)
}

/// Smooth ease-in-out Bezier glide to `(target_xy)` when >3px away, matching human wrist motion.
/// Returns `(completed, did_glide)` so `Stop`/Esc aborts immediately mid-path.
fn tween_cursor_to(
    target_xy: (i32, i32),
    duration_ms: u64,
    timer: &QpcHybridTimer,
    dispatch_guard: &SpinLock<ButtonGuard>,
    metrics: crate::injector::VirtualScreenMetrics,
    shutdown: &AtomicBool,
) -> (bool, bool) {
    let (sx, sy) = current_cursor_pos();
    let dx = (target_xy.0 - sx) as f64;
    let dy = (target_xy.1 - sy) as f64;
    let dist_sq = dx * dx + dy * dy;
    if dist_sq <= 9.0 {
        return (true, false);
    }

    let dist = dist_sq.sqrt();
    let dur_ms = duration_ms.clamp(15, 400);
    let steps = (dur_ms / 8).clamp(3, 40) as usize;
    let step_us = ((dur_ms * 1000) / (steps as u64)).max(2_000);

    let arc_mag = (fastrand::f64() * 2.0 - 1.0) * (dist * 0.08).min(24.0);
    let nx = -dy / dist;
    let ny = dx / dist;
    let cx = (sx as f64) + dx * 0.5 + nx * arc_mag;
    let cy = (sy as f64) + dy * 0.5 + ny * arc_mag;

    let sx_f = sx as f64;
    let sy_f = sy as f64;
    let tx_f = target_xy.0 as f64;
    let ty_f = target_xy.1 as f64;

    for i in 1..=steps {
        if shutdown.load(Ordering::Relaxed) || !is_clicker_active() {
            return (false, true);
        }
        let t = (i as f64) / (steps as f64);
        let u = t * t * (3.0 - 2.0 * t);
        let one_m = 1.0 - u;
        let px = (one_m * one_m * sx_f + 2.0 * one_m * u * cx + u * u * tx_f).round() as i32;
        let py = (one_m * one_m * sy_f + 2.0 * one_m * u * cy + u * u * ty_f).round() as i32;
        {
            let guard = dispatch_guard.lock();
            guard.move_cursor_abs(px, py, metrics);
        }
        if i < steps {
            timer.wait_until(qpc_now() + timer.us_to_ticks(step_us));
        }
    }
    (true, true)
}

/// Dedicated zero-sleep spin-burst worker with QPC-gated safety checks, local click accumulation,
/// and AIMD SendInput backpressure so Max Speed delivers maximum Rust CPS without freezing Windows.
fn spawn_unlimited_worker(
    cfg: Arc<AtomicEngineConfig>,
    shutdown: Arc<AtomicBool>,
    telemetry: Arc<EngineTelemetry>,
    dispatch_guard: Arc<SpinLock<ButtonGuard>>,
) {
    std::thread::Builder::new()
        .name("hyperclick-unlimited-spin".to_string())
        .spawn(move || {
            let _latency_guard = optimize_unlimited_thread();
            let _ = UNLIMITED_WORKER.set(std::thread::current());

            let timer = QpcHybridTimer::new();
            let cps_window_ticks = timer.us_to_ticks(100_000);
            let safety_interval_ticks = timer.us_to_ticks(16_000);
            let telemetry_flush_ticks = timer.us_to_ticks(25_000);
            let yield_slice_ticks = timer.us_to_ticks(900);

            let mut precision = ActivePrecisionGuard::new();
            let mut prepared_batch = PreparedBatch::new();
            let mut window_filter = CachedWindowFilter::new();
            let mut cached_filter_version = 0u64;
            let mut cached_waypoints: Vec<ClickWaypoint> = Vec::new();
            let mut cached_wp_version = 0u64;
            let mut waypoint_idx = 0usize;

            while !shutdown.load(Ordering::Acquire) {
                if !is_clicker_active()
                    || START_DELAY_ACTIVE.load(Ordering::Acquire)
                    || !is_unlimited_worker_eligible(&cfg)
                {
                    set_unlimited_mode_active(false);
                    precision.set_active(false);
                    if !is_clicker_active() {
                        telemetry.pause_reason.0.store(0, Ordering::Relaxed);
                    }
                    std::thread::park();
                    continue;
                }

                set_unlimited_mode_active(true);
                let _unlimited_mode_guard = UnlimitedModeGuard;
                precision.set_active(true);
                let guard = dispatch_guard.lock();
                guard.ensure_released();

                let active_started_at = Instant::now();
                let start_qpc = qpc_now();
                let mut cps_window_start = start_qpc;
                let mut cps_window_clicks = 0u64;
                let mut pending_clicks = 0u64;
                let mut last_telemetry_qpc = start_qpc;
                let mut last_safety_qpc = start_qpc - safety_interval_ticks;
                let mut last_yield_qpc = start_qpc;
                let mut burst_cycles = 0u32;
                let mut adaptive_cap = 256usize;
                let mut window_allowed = true;
                let mut cursor_over_own = false;
                let mut last_checked_fixed: Option<(i32, i32)> = None;

                let mut cached_cfg_ver = 0u64;
                let mut click_limit_on = false;
                let mut click_limit_target = 0u64;
                let mut pos_mode = PositionMode::Cursor;
                let mut fixed_xy = (960i32, 540i32);
                let mut button = ClickButton::Left;
                let mut target_batch = 64usize;
                let mut corner_failsafe = false;
                let mut time_limit_on = false;
                let mut time_limit_secs = 60u64;
                let mut window_filter_on = false;

                while !shutdown.load(Ordering::Relaxed)
                    && is_clicker_active()
                    && !START_DELAY_ACTIVE.load(Ordering::Acquire)
                {
                    let cfg_ver = cfg.config_version.load(Ordering::Acquire);
                    if cfg_ver != cached_cfg_ver {
                        cached_cfg_ver = cfg_ver;
                        if !is_unlimited_worker_eligible(&cfg) {
                            break;
                        }
                        click_limit_on = cfg.click_limit_enabled.load(Ordering::Relaxed);
                        click_limit_target = cfg.click_limit_count.load(Ordering::Relaxed);
                        pos_mode = PositionMode::from_u8(cfg.position_mode.load(Ordering::Relaxed));
                        fixed_xy = (
                            cfg.fixed_x.load(Ordering::Relaxed),
                            cfg.fixed_y.load(Ordering::Relaxed),
                        );
                        button = ClickButton::from_u8(cfg.button.load(Ordering::Relaxed));
                        target_batch = (cfg.batch_size.load(Ordering::Relaxed) as usize).clamp(1, 256);
                        corner_failsafe = cfg.corner_failsafe.load(Ordering::Relaxed);
                        time_limit_on = cfg.time_limit_enabled.load(Ordering::Relaxed);
                        time_limit_secs = cfg.time_limit_secs.load(Ordering::Relaxed).max(1);
                        window_filter_on = cfg.window_filter_enabled.load(Ordering::Relaxed);
                    }

                    burst_cycles = burst_cycles.wrapping_add(1);
                    let loop_qpc = qpc_now();

                    if click_limit_on {
                        let current_total = telemetry
                            .total_clicks
                            .0
                            .load(Ordering::Relaxed)
                            .saturating_add(pending_clicks);
                        if current_total >= click_limit_target {
                            if pending_clicks > 0 {
                                telemetry
                                    .total_clicks
                                    .0
                                    .fetch_add(pending_clicks, Ordering::Relaxed);
                                pending_clicks = 0;
                            }
                            guard.ensure_released();
                            set_clicker_active(false);
                            break;
                        }
                    }

                    let filter_ver = cfg.filter_version.load(Ordering::Acquire);
                    if filter_ver != cached_filter_version {
                        if let Ok(strings) = cfg.filter_strings.read() {
                            window_filter.update_patterns(filter_ver, &strings.0, &strings.1);
                            cached_filter_version = filter_ver;
                            window_allowed = true;
                            last_safety_qpc = loop_qpc - safety_interval_ticks;
                        }
                    }

                    // Gate kernel/UI safety checks at ~62.5 Hz (16 ms) via QPC instead of per-burst syscalls
                    let run_safety = loop_qpc - last_safety_qpc >= safety_interval_ticks
                        || (pos_mode == PositionMode::Fixed
                            && last_checked_fixed != Some(fixed_xy));

                    if run_safety {
                        last_safety_qpc = loop_qpc;
                        if (burst_cycles & 255) == 0 {
                            prepared_batch.refresh_metrics();
                        }

                        if corner_failsafe {
                            let (cx, cy) = current_cursor_pos();
                            if cx >= 0 && cx <= 4 && cy >= 0 && cy <= 4 {
                                guard.ensure_released();
                                set_clicker_active(false);
                                break;
                            }
                        }

                        if time_limit_on {
                            let elapsed = active_started_at.elapsed().as_secs();
                            if elapsed >= time_limit_secs {
                                telemetry.time_remaining_secs.0.store(0, Ordering::Relaxed);
                                guard.ensure_released();
                                set_clicker_active(false);
                                break;
                            }
                            telemetry
                                .time_remaining_secs
                                .0
                                .store(time_limit_secs - elapsed, Ordering::Relaxed);
                        } else {
                            telemetry.time_remaining_secs.0.store(0, Ordering::Relaxed);
                        }

                        if window_filter_on {
                            window_allowed = window_filter.is_foreground_allowed();
                        } else {
                            window_allowed = true;
                        }

                        if !is_foreground_responsive() {
                            if pending_clicks > 0 {
                                telemetry
                                    .total_clicks
                                    .0
                                    .fetch_add(pending_clicks, Ordering::Relaxed);
                                pending_clicks = 0;
                            }
                            telemetry.live_cps.0.store(0, Ordering::Relaxed);
                            telemetry.pause_reason.0.store(3, Ordering::Relaxed);
                            timer.sleep_micros(12_000);
                            let after_hang = qpc_now();
                            cps_window_start = after_hang;
                            cps_window_clicks = 0;
                            last_safety_qpc = after_hang - safety_interval_ticks;
                            continue;
                        }

                        cursor_over_own = if pos_mode != PositionMode::Sequence {
                            last_checked_fixed = (pos_mode == PositionMode::Fixed).then_some(fixed_xy);
                            is_cursor_over_own_window(last_checked_fixed)
                        } else {
                            false
                        };
                    }

                    if !window_allowed {
                        if pending_clicks > 0 {
                            telemetry
                                .total_clicks
                                .0
                                .fetch_add(pending_clicks, Ordering::Relaxed);
                            pending_clicks = 0;
                        }
                        telemetry.live_cps.0.store(0, Ordering::Relaxed);
                        telemetry.pause_reason.0.store(2, Ordering::Relaxed);
                        timer.sleep_micros(2_000);
                        let after_wait = qpc_now();
                        cps_window_start = after_wait;
                        cps_window_clicks = 0;
                        last_safety_qpc = after_wait - safety_interval_ticks;
                        continue;
                    }

                    if cursor_over_own {
                        if pending_clicks > 0 {
                            telemetry
                                .total_clicks
                                .0
                                .fetch_add(pending_clicks, Ordering::Relaxed);
                            pending_clicks = 0;
                        }
                        telemetry.live_cps.0.store(0, Ordering::Relaxed);
                        telemetry.pause_reason.0.store(1, Ordering::Relaxed);
                        timer.sleep_micros(20_000);
                        let after_own = qpc_now();
                        cps_window_start = after_own;
                        cps_window_clicks = 0;
                        last_safety_qpc = after_own - safety_interval_ticks;
                        continue;
                    }

                    telemetry.pause_reason.0.store(0, Ordering::Relaxed);

                    let batch = target_batch.min(adaptive_cap).max(1);
                    let count = if click_limit_on {
                        let rem = click_limit_target
                            .saturating_sub(
                                telemetry
                                    .total_clicks
                                    .0
                                    .load(Ordering::Relaxed)
                                    .saturating_add(pending_clicks),
                            )
                            .max(1) as usize;
                        batch.min(rem)
                    } else {
                        batch
                    };

                    if shutdown.load(Ordering::Relaxed) || !is_clicker_active() {
                        break;
                    }

                    let send_start = if run_safety { qpc_now() } else { loop_qpc };
                    let (dispatched, expected_clicks, blocked, partial_raw) =
                        if pos_mode == PositionMode::Sequence {
                            let wp_ver = cfg.waypoints_version.load(Ordering::Acquire);
                            if wp_ver != cached_wp_version {
                                if let Ok(wps) = cfg.waypoints.read() {
                                    cached_waypoints = wps.clone();
                                    cached_wp_version = wp_ver;
                                }
                            }
                            let (is_fixed, target_xy) = if let Some(wp) = cached_waypoints
                                .get(waypoint_idx % cached_waypoints.len().max(1))
                                .copied()
                            {
                                waypoint_idx = waypoint_idx.wrapping_add(1);
                                (true, (wp.x, wp.y))
                            } else {
                                (false, fixed_xy)
                            };
                            let (sent, uipi) = guard.send_prepared_batch(
                                &mut prepared_batch,
                                button,
                                count,
                                is_fixed,
                                target_xy,
                                None,
                            );
                            (sent as u64, count as u64, uipi, false)
                        } else {
                            let is_fixed = pos_mode == PositionMode::Fixed;
                            let slice = prepared_batch.slice_for(button, count, is_fixed, fixed_xy);
                            let inserted = guard.send_raw_slice(slice);
                            let uipi = inserted == 0;
                            let sent = (inserted as u64) / 2;
                            let partial = !uipi && (inserted as usize) < slice.len();
                            (sent, count as u64, uipi, partial)
                        };
                    let now_qpc = qpc_now();
                    let send_us = timer.ticks_to_us(now_qpc - send_start);

                    if dispatched > 0 {
                        cps_window_clicks += dispatched;
                        pending_clicks += dispatched;
                        if now_qpc - last_telemetry_qpc >= telemetry_flush_ticks
                            || (click_limit_on
                                && telemetry
                                    .total_clicks
                                    .0
                                    .load(Ordering::Relaxed)
                                    .saturating_add(pending_clicks)
                                    >= click_limit_target)
                        {
                            telemetry
                                .total_clicks
                                .0
                                .fetch_add(pending_clicks, Ordering::Relaxed);
                            pending_clicks = 0;
                            last_telemetry_qpc = now_qpc;
                        }
                    }

                    if blocked {
                        telemetry.uipi_blocked.0.store(true, Ordering::Relaxed);
                    } else if (burst_cycles & 31) == 0 {
                        telemetry.uipi_blocked.0.store(false, Ordering::Relaxed);
                    }

                    let window_ticks = now_qpc - cps_window_start;
                    if window_ticks >= cps_window_ticks {
                        let elapsed_secs = timer.ticks_to_secs(window_ticks);
                        if elapsed_secs > 0.0 {
                            let cps = ((cps_window_clicks as f64) / elapsed_secs).round() as u64;
                            telemetry.live_cps.0.store(cps, Ordering::Relaxed);
                        }
                        cps_window_start = now_qpc;
                        cps_window_clicks = 0;
                    }

                    // Zero-sleep AIMD anti-freeze controller: flat-out up to 256x when RIT is clear,
                    // halving and sleeping only on UIPI block, partial insert, or >1200 us kernel stall.
                    let partial_insert = partial_raw || (!blocked && dispatched < expected_clicks);
                    if blocked {
                        adaptive_cap = (adaptive_cap / 2).max(1);
                        timer.sleep_micros(1_200);
                    } else if partial_insert || send_us > 1_200 {
                        adaptive_cap = (adaptive_cap / 2).max(1);
                        if send_us > 2_000 {
                            timer.sleep_micros(450);
                        } else {
                            timer.sleep_micros(180);
                        }
                        last_yield_qpc = qpc_now();
                    } else {
                        if (burst_cycles & 1) == 0 && adaptive_cap < target_batch {
                            adaptive_cap = (adaptive_cap + 32).min(target_batch);
                        }
                        // Anti-flood micro-pacing sustains 150k-750k CPS while keeping Windows
                        // Raw Input Thread (csrss.exe), cursor motion, and UI completely lag-free.
                        if send_us > 600 {
                            timer.sleep_micros(360);
                            last_yield_qpc = qpc_now();
                        } else if dispatched >= 16 && send_us < 250 {
                            timer.sleep_micros(280);
                            last_yield_qpc = qpc_now();
                        } else if now_qpc - last_yield_qpc >= yield_slice_ticks
                            || (burst_cycles & 31) == 0
                        {
                            timer.sleep_micros(100);
                            last_yield_qpc = qpc_now();
                        }
                    }
                }

                if pending_clicks > 0 {
                    telemetry
                        .total_clicks
                        .0
                        .fetch_add(pending_clicks, Ordering::Relaxed);
                }
                guard.ensure_released();
                drop(guard);
                drop(_unlimited_mode_guard);
                precision.set_active(false);
                waypoint_idx = 0;
                yield_thread();
                if !is_clicker_active() {
                    telemetry.live_cps.0.store(0, Ordering::Relaxed);
                    telemetry.time_remaining_secs.0.store(0, Ordering::Relaxed);
                    telemetry.pause_reason.0.store(0, Ordering::Relaxed);
                }
            }
        })
        .expect("failed to spawn Unlimited anti-freeze burst thread");
}

/// Lock-free QPC engine loop with dynamic active-only kernel precision and sub-frame micro-batching
/// for high CPS targets without cursor lag or OS starvation.
pub fn spawn_engine_thread(
    cfg: Arc<AtomicEngineConfig>,
    shutdown: Arc<AtomicBool>,
    telemetry: Arc<EngineTelemetry>,
) {
    let dispatch_guard = Arc::new(SpinLock::new(ButtonGuard::new(ClickButton::Left)));
    spawn_unlimited_worker(
        cfg.clone(),
        shutdown.clone(),
        telemetry.clone(),
        dispatch_guard.clone(),
    );

    std::thread::Builder::new()
        .name("hyperclick-qpc-engine".to_string())
        .spawn(move || {
            let _latency_guard = optimize_engine_thread();
            let _ = ENGINE_WORKER.set(std::thread::current());
            let timer = QpcHybridTimer::new();
            let cps_window_ticks = timer.us_to_ticks(100_000);
            let mut precision = ActivePrecisionGuard::new();
            let mut prepared_batch = PreparedBatch::new();
            let mut window_filter = CachedWindowFilter::new();
            let mut cached_bg_title = String::new();
            let mut cached_bg_hwnd: Option<HWND> = None;
            let mut cached_bg_version = 0u64;
            let mut cached_waypoints: Vec<ClickWaypoint> = Vec::new();
            let mut cached_wp_version = 0u64;
            let mut waypoint_idx = 0usize;
            let mut bg_cache = BackgroundClickCache::default();
            let mut bg_adaptive_cap = 256usize;
            let mut bg_clean_cycles = 0u32;
            let mut micro_residual: f64 = 0.0;
            let mut was_active = false;
            let mut cycle_counter = 0u32;
            let mut wander_offset = (0i32, 0i32);
            let mut clicks_since_pause = 0u64;
            let mut next_pause_at = fastrand::u64(45..=95);

            let safety_interval_ticks = timer.us_to_ticks(16_000);
            let max_lag_ticks = timer.us_to_ticks(5_000);
            let mut next_tick = qpc_now();
            let mut cps_window_start = next_tick;
            let mut last_safety_qpc = next_tick - safety_interval_ticks;
            let mut cursor_over_own = false;
            let mut last_checked_fixed: Option<(i32, i32)> = None;
            let mut cps_window_clicks = 0u64;
            let mut active_started_at = Instant::now();

            while !shutdown.load(Ordering::Relaxed) {
                let active_now = is_clicker_active();
                if active_now != was_active {
                    was_active = active_now;
                    if cfg.sound_feedback.load(Ordering::Relaxed) {
                        trigger_toggle_cue();
                    }
                    if !active_now {
                        START_DELAY_ACTIVE.store(false, Ordering::Release);
                        dispatch_guard.lock().ensure_released();
                        precision.set_active(false);
                        telemetry.live_cps.0.store(0, Ordering::Relaxed);
                        telemetry.time_remaining_secs.0.store(0, Ordering::Relaxed);
                        telemetry.delay_remaining_ms.0.store(0, Ordering::Relaxed);
                        telemetry.pause_reason.0.store(0, Ordering::Relaxed);
                        wander_offset = (0, 0);
                        waypoint_idx = 0;
                        clicks_since_pause = 0;
                        yield_thread();
                    } else {
                        waypoint_idx = 0;
                        wander_offset = (0, 0);
                        clicks_since_pause = 0;
                        next_pause_at = fastrand::u64(45..=95);

                        let delay_secs = cfg.start_delay_secs.load(Ordering::Relaxed).min(60);
                        if delay_secs > 0 {
                            START_DELAY_ACTIVE.store(true, Ordering::Release);
                            let delay_start = Instant::now();
                            let total_ms = delay_secs * 1000;
                            let mut aborted = false;
                            loop {
                                if shutdown.load(Ordering::Relaxed) || !is_clicker_active() {
                                    aborted = true;
                                    break;
                                }
                                let elapsed_ms = delay_start.elapsed().as_millis() as u64;
                                if elapsed_ms >= total_ms {
                                    break;
                                }
                                let rem_ms = total_ms - elapsed_ms;
                                telemetry.delay_remaining_ms.0.store(rem_ms, Ordering::Relaxed);
                                std::thread::park_timeout(Duration::from_millis(rem_ms.min(100)));
                            }
                            telemetry.delay_remaining_ms.0.store(0, Ordering::Relaxed);
                            START_DELAY_ACTIVE.store(false, Ordering::Release);
                            if aborted {
                                was_active = false;
                                dispatch_guard.lock().ensure_released();
                                precision.set_active(false);
                                telemetry.live_cps.0.store(0, Ordering::Relaxed);
                                telemetry.time_remaining_secs.0.store(0, Ordering::Relaxed);
                                continue;
                            }
                        }

                        active_started_at = Instant::now();
                        next_tick = qpc_now();
                        cps_window_start = next_tick;
                        cps_window_clicks = 0;
                        if is_unlimited_worker_eligible(&cfg) {
                            wake_unlimited_worker();
                        } else {
                            precision.set_active(true);
                        }
                    }
                }

                if !active_now {
                    precision.set_active(false);
                    telemetry.live_cps.0.store(0, Ordering::Relaxed);
                    telemetry.time_remaining_secs.0.store(0, Ordering::Relaxed);
                    telemetry.delay_remaining_ms.0.store(0, Ordering::Relaxed);
                    telemetry.pause_reason.0.store(0, Ordering::Relaxed);
                    std::thread::park();
                    next_tick = qpc_now();
                    cps_window_start = next_tick;
                    last_safety_qpc = next_tick - safety_interval_ticks;
                    last_checked_fixed = None;
                    cps_window_clicks = 0;
                    continue;
                }

                if is_unlimited_worker_eligible(&cfg) {
                    precision.set_active(false);
                    wake_unlimited_worker();
                    std::thread::park();
                    next_tick = qpc_now();
                    cps_window_start = next_tick;
                    last_safety_qpc = next_tick - safety_interval_ticks;
                    last_checked_fixed = None;
                    cps_window_clicks = 0;
                    continue;
                }

                precision.set_active(true);
                cycle_counter = cycle_counter.wrapping_add(1);
                if (cycle_counter & 1023) == 0 {
                    prepared_batch.refresh_metrics();
                }

                let cycle_cfg_ver = cfg.config_version.load(Ordering::Acquire);
                let mode = ClickMode::from_u8(cfg.mode.load(Ordering::Relaxed));
                let target_cps = cfg.target_cps.load(Ordering::Relaxed);
                let interval_mode = cfg.interval_mode.load(Ordering::Relaxed);
                let interval_ms = cfg.interval_ms.load(Ordering::Relaxed).clamp(50, 3_600_000);
                let fast_path = !interval_mode && target_cps >= 500;

                if cfg.corner_failsafe.load(Ordering::Relaxed)
                    && (!fast_path || (cycle_counter & 31) == 0)
                {
                    let (cx, cy) = current_cursor_pos();
                    if cx >= 0 && cx <= 4 && cy >= 0 && cy <= 4 {
                        dispatch_guard.lock().ensure_released();
                        set_clicker_active(false);
                        continue;
                    }
                }

                if cfg.time_limit_enabled.load(Ordering::Relaxed) {
                    if !fast_path || (cycle_counter & 15) == 0 {
                        let limit_secs = cfg.time_limit_secs.load(Ordering::Relaxed).max(1);
                        let elapsed = active_started_at.elapsed().as_secs();
                        if elapsed >= limit_secs {
                            telemetry.time_remaining_secs.0.store(0, Ordering::Relaxed);
                            dispatch_guard.lock().ensure_released();
                            set_clicker_active(false);
                            continue;
                        }
                        telemetry
                            .time_remaining_secs
                            .0
                            .store(limit_secs - elapsed, Ordering::Relaxed);
                    }
                } else if (cycle_counter & 31) == 0 {
                    telemetry.time_remaining_secs.0.store(0, Ordering::Relaxed);
                }

                let click_limit_on = cfg.click_limit_enabled.load(Ordering::Relaxed);
                if click_limit_on
                    && telemetry.total_clicks.0.load(Ordering::Relaxed)
                        >= cfg.click_limit_count.load(Ordering::Relaxed)
                {
                    dispatch_guard.lock().ensure_released();
                    set_clicker_active(false);
                    continue;
                }

                let filter_ver = cfg.filter_version.load(Ordering::Acquire);
                if filter_ver != cached_bg_version {
                    if let Ok(strings) = cfg.filter_strings.read() {
                        window_filter.update_patterns(filter_ver, &strings.0, &strings.1);
                        if cached_bg_title != strings.2 {
                            cached_bg_title = strings.2.clone();
                            cached_bg_hwnd = None;
                        }
                        cached_bg_version = filter_ver;
                    }
                }

                if cfg.window_filter_enabled.load(Ordering::Relaxed)
                    && !window_filter.is_foreground_allowed()
                {
                    dispatch_guard.lock().ensure_released();
                    telemetry.live_cps.0.store(0, Ordering::Relaxed);
                    telemetry.pause_reason.0.store(2, Ordering::Relaxed);
                    timer.sleep_micros(4_000);
                    next_tick = qpc_now();
                    cps_window_start = next_tick;
                    cps_window_clicks = 0;
                    continue;
                }

                let now_cycle_qpc = qpc_now();
                let run_safety = now_cycle_qpc - last_safety_qpc >= safety_interval_ticks;
                if run_safety {
                    last_safety_qpc = now_cycle_qpc;
                    // Avoid choking a stalled target window or interrupting window drag/resize loops
                    if !is_foreground_responsive() {
                        telemetry.live_cps.0.store(0, Ordering::Relaxed);
                        telemetry.pause_reason.0.store(3, Ordering::Relaxed);
                        timer.sleep_micros(15_000);
                        next_tick = qpc_now();
                        cps_window_start = next_tick;
                        last_safety_qpc = next_tick - safety_interval_ticks;
                        cps_window_clicks = 0;
                        continue;
                    }
                }

                let wp_ver = cfg.waypoints_version.load(Ordering::Acquire);
                if wp_ver != cached_wp_version {
                    if let Ok(wps) = cfg.waypoints.read() {
                        cached_waypoints = wps.clone();
                        cached_wp_version = wp_ver;
                    }
                }

                let button = ClickButton::from_u8(cfg.button.load(Ordering::Relaxed));
                let click_type = ClickType::from_u8(cfg.click_type.load(Ordering::Relaxed));
                let pos_mode = PositionMode::from_u8(cfg.position_mode.load(Ordering::Relaxed));
                let fixed_xy = (
                    cfg.fixed_x.load(Ordering::Relaxed),
                    cfg.fixed_y.load(Ordering::Relaxed),
                );
                let gaussian = cfg.gaussian_jitter_enabled.load(Ordering::Relaxed);
                let spatial_px = if gaussian {
                    cfg.spatial_jitter_px.load(Ordering::Relaxed)
                } else {
                    0
                };

                let (mut is_fixed, mut target_xy) = match pos_mode {
                    PositionMode::Cursor => (false, fixed_xy),
                    PositionMode::Fixed => (true, fixed_xy),
                    PositionMode::Sequence => {
                        if let Some(wp) = cached_waypoints
                            .get(waypoint_idx % cached_waypoints.len().max(1))
                            .copied()
                        {
                            waypoint_idx = waypoint_idx.wrapping_add(1);
                            (true, (wp.x, wp.y))
                        } else {
                            (false, fixed_xy)
                        }
                    }
                };

                let rel_move_opt = if spatial_px > 0 {
                    let (ox, oy) = sample_spatial_offset(spatial_px);
                    if is_fixed {
                        target_xy = (target_xy.0 + ox, target_xy.1 + oy);
                        None
                    } else {
                        let dx = ox - wander_offset.0;
                        let dy = oy - wander_offset.1;
                        wander_offset = (ox, oy);
                        (dx != 0 || dy != 0).then_some((dx, dy))
                    }
                } else {
                    wander_offset = (0, 0);
                    None
                };
                if pos_mode == PositionMode::Sequence && cached_waypoints.is_empty() {
                    is_fixed = false;
                }
                let fixed_opt = is_fixed.then_some(target_xy);

                if mode != ClickMode::BackgroundHwnd {
                    if run_safety || fixed_opt != last_checked_fixed {
                        last_checked_fixed = fixed_opt;
                        cursor_over_own = is_cursor_over_own_window(fixed_opt);
                    }
                    if cursor_over_own {
                        dispatch_guard.lock().ensure_released();
                        telemetry.live_cps.0.store(0, Ordering::Relaxed);
                        telemetry.pause_reason.0.store(1, Ordering::Relaxed);
                        timer.sleep_micros(20_000);
                        next_tick = qpc_now();
                        cps_window_start = next_tick;
                        last_safety_qpc = next_tick - safety_interval_ticks;
                        cps_window_clicks = 0;
                        continue;
                    }
                }

                telemetry.pause_reason.0.store(0, Ordering::Relaxed);

                if mode != ClickMode::BackgroundHwnd
                    && is_fixed
                    && cfg.tween_move_enabled.load(Ordering::Relaxed)
                {
                    let (ok, glided) = tween_cursor_to(
                        target_xy,
                        cfg.tween_duration_ms.load(Ordering::Relaxed),
                        &timer,
                        &dispatch_guard,
                        prepared_batch.screen_metrics(),
                        &shutdown,
                    );
                    if !ok {
                        next_tick = qpc_now();
                        continue;
                    }
                    if glided {
                        next_tick = qpc_now();
                    }
                }

                if click_type == ClickType::Hold {
                    {
                        let guard = dispatch_guard.lock();
                        if !guard.is_pressed() {
                            if !guard.send_down(button, fixed_opt, rel_move_opt) {
                                telemetry.uipi_blocked.0.store(true, Ordering::Relaxed);
                            } else {
                                telemetry.uipi_blocked.0.store(false, Ordering::Relaxed);
                                telemetry.total_clicks.0.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                    std::thread::park_timeout(Duration::from_millis(25));
                    continue;
                }

                let duty = cfg.duty_cycle_pct.load(Ordering::Relaxed);
                let spread_pct = cfg.humanize_spread_pct.load(Ordering::Relaxed);
                let std_dev_us = cfg.jitter_std_dev_us.load(Ordering::Relaxed);
                let base_pulses = match click_type {
                    ClickType::Double => 2,
                    ClickType::Triple => 3,
                    _ => 1,
                };
                let pulses_per_cycle = if click_limit_on {
                    let rem = cfg
                        .click_limit_count
                        .load(Ordering::Relaxed)
                        .saturating_sub(telemetry.total_clicks.0.load(Ordering::Relaxed))
                        .max(1) as usize;
                    base_pulses.min(rem)
                } else {
                    base_pulses
                };

                // Coalesce high CPS (>=1000 CPS) into 2-4ms micro-batches with exact fractional residual
                // so target rates like 1,000, 1,500, or 25,000 CPS lock dead-on with minimal syscalls.
                let can_micro_batch = mode != ClickMode::BackgroundHwnd
                    && !interval_mode
                    && target_cps >= 1000
                    && !gaussian
                    && (duty == 0 || target_cps >= 2000)
                    && pos_mode != PositionMode::Sequence;

                let micro_batch_clicks = if can_micro_batch {
                    let window_secs = if target_cps >= 2000 { 0.004 } else { 0.002 };
                    let exact_cycles = (target_cps as f64) * window_secs + micro_residual;
                    let cycles_i = exact_cycles.floor().clamp(1.0, 256.0) as usize;
                    micro_residual = (exact_cycles - (cycles_i as f64)).clamp(0.0, 1.0);
                    let ideal_clicks = (cycles_i * base_pulses).min(256);
                    if click_limit_on {
                        let rem = cfg
                            .click_limit_count
                            .load(Ordering::Relaxed)
                            .saturating_sub(telemetry.total_clicks.0.load(Ordering::Relaxed))
                            .max(1) as usize;
                        ideal_clicks.min(rem)
                    } else {
                        ideal_clicks
                    }
                } else {
                    micro_residual = 0.0;
                    pulses_per_cycle
                };

                let (click_us, wait_base_us) =
                    compute_cycle_wait_us(target_cps, interval_mode, interval_ms, duty, false);
                let mut used_atomic_fast_path = false;
                let mut high_send_latency = false;
                let bg_unlimited =
                    mode == ClickMode::BackgroundHwnd && cfg.unlimited_anti_freeze.load(Ordering::Relaxed);
                let cached_metrics = prepared_batch.screen_metrics();

                let (dispatched, blocked) = match mode {
                    ClickMode::BackgroundHwnd => {
                        let valid_cached = cached_bg_hwnd.filter(|&h| is_valid_window(h));
                        let target_hwnd = if valid_cached.is_some() && (cycle_counter & 255) != 0 {
                            valid_cached
                        } else {
                            let found = find_target_hwnd(&cached_bg_title);
                            cached_bg_hwnd = found;
                            found
                        };
                        if let Some(hwnd) = target_hwnd {
                            let bg_count = if bg_unlimited {
                                (cfg.batch_size.load(Ordering::Relaxed) as usize)
                                    .clamp(1, 256)
                                    .min(bg_adaptive_cap)
                                    .max(1)
                            } else {
                                pulses_per_cycle
                            };
                            let (posted, queue_full) = post_background_click_cached(
                                hwnd,
                                button,
                                bg_count,
                                fixed_opt,
                                &mut bg_cache,
                            );
                            if queue_full {
                                bg_adaptive_cap = (bg_adaptive_cap / 2).max(1);
                                bg_clean_cycles = 0;
                                high_send_latency = true;
                            } else if bg_unlimited {
                                bg_clean_cycles = bg_clean_cycles.wrapping_add(1);
                                if (bg_clean_cycles & 3) == 0 && bg_adaptive_cap < 256 {
                                    bg_adaptive_cap = (bg_adaptive_cap + 8).min(256);
                                }
                            }
                            used_atomic_fast_path = true;
                            (posted as u64, false)
                        } else {
                            (0, false)
                        }
                    }
                    ClickMode::TargetCps | ClickMode::MaxAntiFreeze => {
                        if duty == 0 || click_us < 25.0 || (!interval_mode && target_cps >= 2000) {
                            let t0 = qpc_now();
                            let guard = dispatch_guard.lock();
                            let (sent, uipi) = guard.send_prepared_batch(
                                &mut prepared_batch,
                                button,
                                micro_batch_clicks,
                                is_fixed,
                                target_xy,
                                rel_move_opt,
                            );
                            let send_us = timer.ticks_to_us(qpc_now() - t0);
                            if send_us > 600 {
                                high_send_latency = true;
                            }
                            used_atomic_fast_path = true;
                            (sent as u64, uipi)
                        } else {
                            let base_us =
                                (click_us / (pulses_per_cycle as f64)).round().max(15.0) as u64;
                            let inter_gap_us =
                                (wait_base_us * 0.15).clamp(80.0, 450.0).round() as u64;
                            let mut fired = 0u64;
                            let mut any_blocked = false;
                            for p in 0..pulses_per_cycle {
                                let hold_us = if gaussian {
                                    sample_lognormal_us(base_us, spread_pct / 2, std_dev_us / 3)
                                } else {
                                    base_us
                                };
                                let step_move = if p == 0 { rel_move_opt } else { None };
                                {
                                    let guard = dispatch_guard.lock();
                                    if !guard.send_down_with_metrics(
                                        button,
                                        fixed_opt,
                                        step_move,
                                        Some(cached_metrics),
                                    ) {
                                        any_blocked = true;
                                        break;
                                    }
                                }
                                let hold_deadline = qpc_now() + timer.us_to_ticks(hold_us);
                                let hold_res = if hold_us >= 30_000 {
                                    interruptible_wait_until(
                                        hold_deadline,
                                        &timer,
                                        &cfg,
                                        &shutdown,
                                        active_started_at,
                                        &telemetry,
                                        cycle_cfg_ver,
                                    )
                                } else {
                                    timer.wait_until(hold_deadline);
                                    WaitOutcome::Reached
                                };
                                {
                                    let guard = dispatch_guard.lock();
                                    guard.send_up_with_metrics(
                                        button,
                                        fixed_opt,
                                        Some(cached_metrics),
                                    );
                                }
                                fired += 1;
                                if hold_res != WaitOutcome::Reached {
                                    break;
                                }
                                if p + 1 < pulses_per_cycle {
                                    let gap_us = if gaussian {
                                        sample_lognormal_us(inter_gap_us, spread_pct, 40)
                                    } else {
                                        inter_gap_us
                                    };
                                    timer.wait_until(qpc_now() + timer.us_to_ticks(gap_us));
                                }
                            }
                            (fired, any_blocked)
                        }
                    }
                };

                telemetry.uipi_blocked.0.store(blocked, Ordering::Relaxed);

                if dispatched > 0 {
                    telemetry
                        .total_clicks
                        .0
                        .fetch_add(dispatched, Ordering::Relaxed);
                    cps_window_clicks += dispatched;
                    clicks_since_pause += dispatched;
                }

                let now_qpc = qpc_now();
                let window_ticks = now_qpc - cps_window_start;
                if window_ticks >= cps_window_ticks {
                    let elapsed_secs = timer.ticks_to_secs(window_ticks);
                    if elapsed_secs > 0.0 {
                        let cps = ((cps_window_clicks as f64) / elapsed_secs).round() as u64;
                        telemetry.live_cps.0.store(cps, Ordering::Relaxed);
                    }
                    cps_window_start = now_qpc;
                    cps_window_clicks = 0;
                }

                if high_send_latency {
                    timer.sleep_micros(1_200);
                    next_tick = qpc_now();
                    continue;
                }

                let cycle_clicks = if can_micro_batch {
                    (micro_batch_clicks / base_pulses.max(1)).max(1) as f64
                } else {
                    1.0
                };
                let full_period_us = if bg_unlimited {
                    0
                } else {
                    ((click_us + wait_base_us) * cycle_clicks).round() as u64
                };
                let pause_target_us = if used_atomic_fast_path {
                    full_period_us
                } else {
                    wait_base_us.round() as u64
                };

                let fatigue_extra_us = if gaussian
                    && cfg.fatigue_pause_enabled.load(Ordering::Relaxed)
                    && clicks_since_pause >= next_pause_at
                {
                    clicks_since_pause = 0;
                    next_pause_at = fastrand::u64(45..=95);
                    fastrand::u64(15_000..=42_000)
                } else {
                    0
                };

                if gaussian {
                    let wait_us = sample_lognormal_us(pause_target_us, spread_pct, std_dev_us)
                        .saturating_add(fatigue_extra_us);
                    if wait_us > 0 {
                        next_tick = qpc_now() + timer.us_to_ticks(wait_us);
                        if wait_us >= 30_000 {
                            if interruptible_wait_until(
                                next_tick,
                                &timer,
                                &cfg,
                                &shutdown,
                                active_started_at,
                                &telemetry,
                                cycle_cfg_ver,
                            ) == WaitOutcome::ConfigUpdated
                            {
                                next_tick = qpc_now();
                            }
                        } else {
                            timer.wait_until(next_tick);
                        }
                    } else {
                        next_tick = qpc_now();
                    }
                } else if full_period_us > 0 {
                    next_tick += timer.us_to_ticks(full_period_us);
                    let after = qpc_now();
                    if after > next_tick {
                        if after - next_tick > max_lag_ticks {
                            next_tick = after;
                        }
                    } else {
                        let rem_ticks = next_tick - after;
                        if rem_ticks >= timer.us_to_ticks(30_000) {
                            if interruptible_wait_until(
                                next_tick,
                                &timer,
                                &cfg,
                                &shutdown,
                                active_started_at,
                                &telemetry,
                                cycle_cfg_ver,
                            ) == WaitOutcome::ConfigUpdated
                            {
                                next_tick = qpc_now();
                            }
                        } else {
                            timer.wait_until(next_tick);
                        }
                    }
                } else {
                    if bg_unlimited && (cycle_counter & 7) == 0 {
                        yield_thread();
                    }
                    next_tick = qpc_now();
                }
            }
        })
        .expect("failed to spawn lock-free QPC engine thread");
}
