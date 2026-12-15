use crate::config::{
    compute_cycle_wait_us, AtomicEngineConfig, ClickButton, ClickMode, ClickType, ClickWaypoint,
    PositionMode,
};
use crate::hooks::{is_clicker_active, set_clicker_active};
use crate::injector::{
    current_cursor_pos, play_toggle_cue, post_background_click, ButtonGuard, PreparedBatch,
};
use crate::timer::{
    optimize_engine_thread, optimize_unlimited_thread, qpc_now, ActivePrecisionGuard,
    QpcHybridTimer,
};
use crate::window_filter::{
    find_target_hwnd, is_cursor_over_own_window, is_foreground_responsive, is_valid_window,
    CachedWindowFilter,
};
use std::cell::UnsafeCell;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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

#[derive(Default)]
pub struct EngineTelemetry {
    pub total_clicks: CacheAlignedU64,
    pub live_cps: CacheAlignedU64,
    pub time_remaining_secs: CacheAlignedU64,
    pub delay_remaining_ms: CacheAlignedU64,
    pub uipi_blocked: CacheAlignedBool,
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
    expected_interval_mode: bool,
    expected_interval_ms: u64,
) -> WaitOutcome {
    let guard_ticks = timer.us_to_ticks(30_000);
    let time_limit_on = cfg.time_limit_enabled.load(Ordering::Relaxed);
    let limit_secs = cfg.time_limit_secs.load(Ordering::Relaxed).max(1);

    loop {
        if shutdown.load(Ordering::Relaxed) || !is_clicker_active() {
            return WaitOutcome::Stopped;
        }
        if cfg.interval_mode.load(Ordering::Relaxed) != expected_interval_mode
            || (expected_interval_mode
                && cfg.interval_ms.load(Ordering::Relaxed).clamp(50, 3_600_000)
                    != expected_interval_ms)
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

/// Dedicated burst worker with adaptive Win32k RIT backpressure and `IsHungAppWindow` safety
/// so Unlimited Mode delivers ultra-high CPS without locking the cursor or freezing Windows.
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
                    precision.set_active(false);
                    std::thread::park();
                    continue;
                }

                precision.set_active(true);
                let guard = dispatch_guard.lock();
                guard.ensure_released();

                let active_started_at = Instant::now();
                let mut cps_window_start = qpc_now();
                let mut cps_window_clicks = 0u64;
                let mut burst_cycles = 0u32;
                let mut window_allowed = true;

                while !shutdown.load(Ordering::Relaxed)
                    && is_clicker_active()
                    && !START_DELAY_ACTIVE.load(Ordering::Acquire)
                    && is_unlimited_worker_eligible(&cfg)
                {
                    burst_cycles = burst_cycles.wrapping_add(1);
                    if (burst_cycles & 2047) == 0 {
                        prepared_batch.refresh_metrics();
                    }

                    if cfg.corner_failsafe.load(Ordering::Relaxed) && (burst_cycles & 31) == 0 {
                        let (cx, cy) = current_cursor_pos();
                        if cx >= 0 && cx <= 4 && cy >= 0 && cy <= 4 {
                            guard.ensure_released();
                            set_clicker_active(false);
                            break;
                        }
                    }

                    if cfg.time_limit_enabled.load(Ordering::Relaxed) {
                        if (burst_cycles & 31) == 0 {
                            let limit_secs = cfg.time_limit_secs.load(Ordering::Relaxed).max(1);
                            let elapsed = active_started_at.elapsed().as_secs();
                            if elapsed >= limit_secs {
                                telemetry.time_remaining_secs.0.store(0, Ordering::Relaxed);
                                guard.ensure_released();
                                set_clicker_active(false);
                                break;
                            }
                            telemetry
                                .time_remaining_secs
                                .0
                                .store(limit_secs - elapsed, Ordering::Relaxed);
                        }
                    } else if (burst_cycles & 63) == 0 {
                        telemetry.time_remaining_secs.0.store(0, Ordering::Relaxed);
                    }

                    let click_limit_on = cfg.click_limit_enabled.load(Ordering::Relaxed);
                    if click_limit_on
                        && telemetry.total_clicks.0.load(Ordering::Relaxed)
                            >= cfg.click_limit_count.load(Ordering::Relaxed)
                    {
                        guard.ensure_released();
                        set_clicker_active(false);
                        break;
                    }

                    let filter_ver = cfg.filter_version.load(Ordering::Acquire);
                    if filter_ver != cached_filter_version {
                        if let Ok(strings) = cfg.filter_strings.read() {
                            window_filter.update_patterns(filter_ver, &strings.0, &strings.1);
                            cached_filter_version = filter_ver;
                            window_allowed = true;
                        }
                    }

                    if cfg.window_filter_enabled.load(Ordering::Relaxed) {
                        if (burst_cycles & 31) == 0 || !window_allowed {
                            window_allowed = window_filter.is_foreground_allowed();
                        }
                        if !window_allowed {
                            timer.sleep_micros(2_000);
                            continue;
                        }
                    } else {
                        window_allowed = true;
                    }

                    // Pause cleanly if target window hangs or user is dragging/resizing a window
                    if (burst_cycles & 15) == 0 && !is_foreground_responsive() {
                        timer.sleep_micros(15_000);
                        cps_window_start = qpc_now();
                        cps_window_clicks = 0;
                        continue;
                    }

                    let button = ClickButton::from_u8(cfg.button.load(Ordering::Relaxed));
                    let pos_mode = PositionMode::from_u8(cfg.position_mode.load(Ordering::Relaxed));
                    // Cap single SendInput burst to 64 clicks (128 INPUT entries) so RIT lock hold stays sub-millisecond
                    let batch = (cfg.batch_size.load(Ordering::Relaxed) as usize).clamp(1, 64);
                    let fixed_xy = (
                        cfg.fixed_x.load(Ordering::Relaxed),
                        cfg.fixed_y.load(Ordering::Relaxed),
                    );

                    // Skip clicking if pointer hovers over HyperClick's own window
                    if pos_mode != PositionMode::Sequence
                        && is_cursor_over_own_window((pos_mode == PositionMode::Fixed).then_some(fixed_xy))
                    {
                        timer.sleep_micros(20_000);
                        continue;
                    }

                    let count = if click_limit_on {
                        let rem = cfg
                            .click_limit_count
                            .load(Ordering::Relaxed)
                            .saturating_sub(telemetry.total_clicks.0.load(Ordering::Relaxed))
                            .max(1) as usize;
                        batch.min(rem)
                    } else {
                        batch
                    };

                    let send_start = qpc_now();
                    let (dispatched, blocked) = if pos_mode == PositionMode::Sequence {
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
                        (sent as u64, uipi)
                    } else {
                        let is_fixed = pos_mode == PositionMode::Fixed;
                        let slice = prepared_batch.slice_for(button, count, is_fixed, fixed_xy);
                        let inserted = guard.send_raw_slice(slice);
                        if inserted == 0 {
                            (0u64, true)
                        } else {
                            ((inserted as u64) / 2, false)
                        }
                    };
                    let send_us = timer.ticks_to_us(qpc_now() - send_start);

                    telemetry.uipi_blocked.0.store(blocked, Ordering::Relaxed);
                    if dispatched > 0 {
                        telemetry
                            .total_clicks
                            .0
                            .fetch_add(dispatched, Ordering::Relaxed);
                        cps_window_clicks += dispatched;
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

                    // Adaptive WaitableTimer pacing (zero CPU burn, keeps mouse & Windows smooth):
                    if blocked || send_us > 450 {
                        timer.sleep_micros(1_200);
                    } else if send_us > 200 || (burst_cycles & 7) == 0 {
                        timer.sleep_micros(150);
                    } else {
                        timer.sleep_micros(80);
                    }
                }

                guard.ensure_released();
                drop(guard);
                precision.set_active(false);
                waypoint_idx = 0;
                if !is_clicker_active() {
                    telemetry.live_cps.0.store(0, Ordering::Relaxed);
                    telemetry.time_remaining_secs.0.store(0, Ordering::Relaxed);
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
            let mut was_active = false;
            let mut cycle_counter = 0u32;
            let mut wander_offset = (0i32, 0i32);
            let mut clicks_since_pause = 0u64;
            let mut next_pause_at = fastrand::u64(45..=95);

            let max_lag_ticks = timer.us_to_ticks(5_000);
            let mut next_tick = qpc_now();
            let mut cps_window_start = qpc_now();
            let mut cps_window_clicks = 0u64;
            let mut active_started_at = Instant::now();

            while !shutdown.load(Ordering::Relaxed) {
                let active_now = is_clicker_active();
                if active_now != was_active {
                    was_active = active_now;
                    if cfg.sound_feedback.load(Ordering::Relaxed) {
                        play_toggle_cue();
                    }
                    if !active_now {
                        START_DELAY_ACTIVE.store(false, Ordering::Release);
                        dispatch_guard.lock().ensure_released();
                        precision.set_active(false);
                        telemetry.time_remaining_secs.0.store(0, Ordering::Relaxed);
                        telemetry.delay_remaining_ms.0.store(0, Ordering::Relaxed);
                        wander_offset = (0, 0);
                        waypoint_idx = 0;
                        clicks_since_pause = 0;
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
                    std::thread::park();
                    next_tick = qpc_now();
                    cps_window_start = next_tick;
                    cps_window_clicks = 0;
                    continue;
                }

                if is_unlimited_worker_eligible(&cfg) {
                    precision.set_active(false);
                    wake_unlimited_worker();
                    std::thread::park_timeout(Duration::from_millis(25));
                    next_tick = qpc_now();
                    cps_window_start = next_tick;
                    cps_window_clicks = 0;
                    continue;
                }

                precision.set_active(true);
                cycle_counter = cycle_counter.wrapping_add(1);
                if (cycle_counter & 1023) == 0 {
                    prepared_batch.refresh_metrics();
                }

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
                    timer.sleep_micros(4_000);
                    next_tick = qpc_now();
                    continue;
                }

                // Avoid choking a stalled target window or interrupting window drag/resize loops
                if (!fast_path || (cycle_counter & 15) == 0) && !is_foreground_responsive() {
                    timer.sleep_micros(15_000);
                    next_tick = qpc_now();
                    continue;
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
                    None
                };
                if pos_mode == PositionMode::Sequence && cached_waypoints.is_empty() {
                    is_fixed = false;
                }
                let fixed_opt = is_fixed.then_some(target_xy);

                if mode != ClickMode::BackgroundHwnd && is_cursor_over_own_window(fixed_opt) {
                    dispatch_guard.lock().ensure_released();
                    timer.sleep_micros(20_000);
                    next_tick = qpc_now();
                    continue;
                }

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

                // Coalesce ultra-high CPS (>1000 CPS) into 1ms micro-batches when on fast path
                // so we hit exact target CPS with ~1000 syscalls/sec and zero RIT/cursor lag.
                let can_micro_batch = mode != ClickMode::BackgroundHwnd
                    && !interval_mode
                    && target_cps > 1000
                    && !gaussian
                    && (duty == 0 || target_cps >= 2000)
                    && pos_mode != PositionMode::Sequence;

                let micro_batch_clicks = if can_micro_batch {
                    let ideal_clicks =
                        (((target_cps / 1000) as usize).clamp(1, 32) * base_pulses).min(64);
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
                    pulses_per_cycle
                };

                let (click_us, wait_base_us) =
                    compute_cycle_wait_us(target_cps, interval_mode, interval_ms, duty, false);
                let mut used_atomic_fast_path = false;
                let mut high_send_latency = false;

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
                            post_background_click(hwnd, button, pulses_per_cycle, fixed_opt);
                            used_atomic_fast_path = true;
                            (pulses_per_cycle as u64, false)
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
                                    if !guard.send_down(button, fixed_opt, step_move) {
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
                                        interval_mode,
                                        interval_ms,
                                    )
                                } else {
                                    timer.wait_until(hold_deadline);
                                    WaitOutcome::Reached
                                };
                                {
                                    let guard = dispatch_guard.lock();
                                    guard.send_up(button, fixed_opt);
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
                    (micro_batch_clicks / base_pulses).max(1) as f64
                } else {
                    1.0
                };
                let full_period_us = ((click_us + wait_base_us) * cycle_clicks).round() as u64;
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
                                interval_mode,
                                interval_ms,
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
                                interval_mode,
                                interval_ms,
                            ) == WaitOutcome::ConfigUpdated
                            {
                                next_tick = qpc_now();
                            }
                        } else {
                            timer.wait_until(next_tick);
                        }
                    }
                } else {
                    next_tick = qpc_now();
                }
            }
        })
        .expect("failed to spawn lock-free QPC engine thread");
}
