use crate::config::{
    compute_click_wait_us, AtomicEngineConfig, ClickButton, ClickMode, ClickType, ClickWaypoint,
    PositionMode,
};
use crate::hooks::{is_clicker_active, set_clicker_active};
use crate::injector::{
    current_cursor_pos, play_toggle_cue, post_background_click, ButtonGuard, PreparedBatch,
};
use crate::timer::{
    optimize_engine_thread, optimize_unlimited_thread, qpc_now, QpcHybridTimer,
};
use crate::window_filter::{find_target_hwnd, CachedWindowFilter};
use std::cell::UnsafeCell;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::Thread;
use std::time::Duration;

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
/// synchronizes exclusive SendInput dispatch with zero OS mutex or thread sleep overhead.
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

#[inline]
pub fn wake_unlimited_worker() {
    if let Some(t) = UNLIMITED_WORKER.get() {
        t.unpark();
    }
}

#[inline(always)]
fn is_unlimited_worker_eligible(cfg: &AtomicEngineConfig) -> bool {
    let mode = ClickMode::from_u8(cfg.mode.load(Ordering::Relaxed));
    let unlimited =
        cfg.unlimited_anti_freeze.load(Ordering::Relaxed) || mode == ClickMode::MaxAntiFreeze;
    let click_type = ClickType::from_u8(cfg.click_type.load(Ordering::Relaxed));
    unlimited && mode != ClickMode::BackgroundHwnd && click_type != ClickType::Hold
}

#[inline]
fn box_muller_z() -> f64 {
    let u1 = fastrand::f64().max(1e-7);
    let u2 = fastrand::f64();
    (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
}

/// Right-skewed log-normal sample matching human neuromuscular inter-click variance.
/// Preserves expected mean near `base_us` while enforcing a physiological fast bound and natural tail.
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

/// Dedicated high-priority (`TIME_CRITICAL` + MMCSS `AVRT_PRIORITY_CRITICAL`) background thread
/// running a zero-sleep spin-locking loop whenever Unlimited Mode is active.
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
            let mut prepared_batch = PreparedBatch::new();
            let mut window_filter = CachedWindowFilter::new();
            let mut cached_filter_version = 0u64;
            let mut cached_waypoints: Vec<ClickWaypoint> = Vec::new();
            let mut cached_wp_version = 0u64;
            let mut waypoint_idx = 0usize;

            while !shutdown.load(Ordering::Acquire) {
                if !is_clicker_active() || !is_unlimited_worker_eligible(&cfg) {
                    std::thread::park_timeout(Duration::from_millis(50));
                    continue;
                }

                let guard = dispatch_guard.lock();
                guard.ensure_released();

                let mut cps_window_start = qpc_now();
                let mut cps_window_clicks = 0u64;
                let mut spin_cycles = 0u32;
                let mut window_allowed = true;

                // Pure spin-lock clicking loop: zero thread::sleep, zero SwitchToThread, zero WaitForSingleObject
                while !shutdown.load(Ordering::Relaxed)
                    && is_clicker_active()
                    && is_unlimited_worker_eligible(&cfg)
                {
                    spin_cycles = spin_cycles.wrapping_add(1);
                    if (spin_cycles & 4095) == 0 {
                        prepared_batch.refresh_metrics();
                    }

                    if cfg.corner_failsafe.load(Ordering::Relaxed) && (spin_cycles & 127) == 0 {
                        let (cx, cy) = current_cursor_pos();
                        if cx <= 4 && cy <= 4 {
                            guard.ensure_released();
                            set_clicker_active(false);
                            break;
                        }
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
                        if (spin_cycles & 127) == 0 || !window_allowed {
                            window_allowed = window_filter.is_foreground_allowed();
                        }
                        if !window_allowed {
                            std::hint::spin_loop();
                            continue;
                        }
                    } else {
                        window_allowed = true;
                    }

                    let button = ClickButton::from_u8(cfg.button.load(Ordering::Relaxed));
                    let pos_mode = PositionMode::from_u8(cfg.position_mode.load(Ordering::Relaxed));
                    let batch = (cfg.batch_size.load(Ordering::Relaxed) as usize).clamp(1, 128);
                    let fixed_xy = (
                        cfg.fixed_x.load(Ordering::Relaxed),
                        cfg.fixed_y.load(Ordering::Relaxed),
                    );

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
                        let (sent, uipi) = guard.send_prepared_batch(
                            &mut prepared_batch,
                            button,
                            count,
                            is_fixed,
                            target_xy,
                            None,
                        );
                        (sent as u64, uipi)
                    } else if click_limit_on {
                        let rem = cfg
                            .click_limit_count
                            .load(Ordering::Relaxed)
                            .saturating_sub(telemetry.total_clicks.0.load(Ordering::Relaxed))
                            .max(1) as usize;
                        let is_fixed = pos_mode == PositionMode::Fixed;
                        let (sent, uipi) = guard.send_prepared_batch(
                            &mut prepared_batch,
                            button,
                            batch.min(rem),
                            is_fixed,
                            fixed_xy,
                            None,
                        );
                        (sent as u64, uipi)
                    } else {
                        let is_fixed = pos_mode == PositionMode::Fixed;
                        let slice = prepared_batch.slice_for(button, batch, is_fixed, fixed_xy);
                        let mut burst_sent = 0u64;
                        let mut any_uipi = false;
                        for _ in 0..16 {
                            if !is_clicker_active() {
                                break;
                            }
                            let inserted = guard.send_raw_slice(slice);
                            if inserted == 0 {
                                any_uipi = true;
                                std::hint::spin_loop();
                                break;
                            }
                            burst_sent += (inserted as u64) / 2;
                        }
                        (burst_sent, any_uipi)
                    };

                    telemetry.uipi_blocked.0.store(blocked, Ordering::Relaxed);
                    if dispatched > 0 {
                        telemetry
                            .total_clicks
                            .0
                            .fetch_add(dispatched, Ordering::Relaxed);
                        cps_window_clicks += dispatched;
                    }

                    let now_qpc = qpc_now();
                    let elapsed_secs = timer.ticks_to_secs(now_qpc - cps_window_start);
                    if elapsed_secs >= 0.10 {
                        let cps = ((cps_window_clicks as f64) / elapsed_secs).round() as u64;
                        telemetry.live_cps.0.store(cps, Ordering::Relaxed);
                        cps_window_start = now_qpc;
                        cps_window_clicks = 0;
                    }
                }

                guard.ensure_released();
                drop(guard);
                waypoint_idx = 0;
                if !is_clicker_active() {
                    telemetry.live_cps.0.store(0, Ordering::Relaxed);
                }
            }
        })
        .expect("failed to spawn Unlimited spin-lock worker thread");
}

/// Lock-free QPC engine loop pinned to the best P-core with TIME_CRITICAL + MMCSS boost.
/// Delegates Unlimited Mode exclusively to the dedicated zero-sleep spin-lock worker thread.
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
            let timer = QpcHybridTimer::new();
            let mut prepared_batch = PreparedBatch::new();
            let mut window_filter = CachedWindowFilter::new();
            let mut cached_bg_title = String::new();
            let mut cached_bg_version = 0u64;
            let mut cached_waypoints: Vec<ClickWaypoint> = Vec::new();
            let mut cached_wp_version = 0u64;
            let mut waypoint_idx = 0usize;
            let mut was_active = false;
            let mut cycle_counter = 0u32;
            let mut wander_offset = (0i32, 0i32);
            let mut clicks_since_pause = 0u64;
            let mut next_pause_at = fastrand::u64(45..=95);

            let max_lag_ticks = timer.us_to_ticks(4_000);
            let mut next_tick = qpc_now();
            let mut cps_window_start = qpc_now();
            let mut cps_window_clicks = 0u64;

            while !shutdown.load(Ordering::Relaxed) {
                let active_now = is_clicker_active();
                if active_now != was_active {
                    was_active = active_now;
                    if cfg.sound_feedback.load(Ordering::Relaxed) {
                        play_toggle_cue();
                    }
                    if !active_now {
                        dispatch_guard.lock().ensure_released();
                        wander_offset = (0, 0);
                        waypoint_idx = 0;
                        clicks_since_pause = 0;
                    } else {
                        waypoint_idx = 0;
                        wander_offset = (0, 0);
                        clicks_since_pause = 0;
                        next_pause_at = fastrand::u64(45..=95);
                        if is_unlimited_worker_eligible(&cfg) {
                            wake_unlimited_worker();
                        }
                    }
                }

                if !active_now {
                    telemetry.live_cps.0.store(0, Ordering::Relaxed);
                    std::thread::sleep(Duration::from_millis(2));
                    next_tick = qpc_now();
                    cps_window_start = next_tick;
                    cps_window_clicks = 0;
                    continue;
                }

                if is_unlimited_worker_eligible(&cfg) {
                    wake_unlimited_worker();
                    std::thread::sleep(Duration::from_millis(4));
                    next_tick = qpc_now();
                    cps_window_start = next_tick;
                    cps_window_clicks = 0;
                    continue;
                }

                cycle_counter = cycle_counter.wrapping_add(1);
                if (cycle_counter & 1023) == 0 {
                    prepared_batch.refresh_metrics();
                }

                let mode = ClickMode::from_u8(cfg.mode.load(Ordering::Relaxed));
                let target_cps = cfg.target_cps.load(Ordering::Relaxed);
                let fast_path = target_cps >= 500;

                if cfg.corner_failsafe.load(Ordering::Relaxed)
                    && (!fast_path || (cycle_counter & 31) == 0)
                {
                    let (cx, cy) = current_cursor_pos();
                    if cx <= 4 && cy <= 4 {
                        dispatch_guard.lock().ensure_released();
                        set_clicker_active(false);
                        continue;
                    }
                }

                if cfg.click_limit_enabled.load(Ordering::Relaxed)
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
                        cached_bg_title = strings.2.clone();
                        cached_bg_version = filter_ver;
                    }
                }

                if cfg.window_filter_enabled.load(Ordering::Relaxed)
                    && !window_filter.is_foreground_allowed()
                {
                    dispatch_guard.lock().ensure_released();
                    std::thread::sleep(Duration::from_millis(4));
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
                    std::thread::sleep(Duration::from_millis(4));
                    continue;
                }

                let duty = cfg.duty_cycle_pct.load(Ordering::Relaxed);
                let spread_pct = cfg.humanize_spread_pct.load(Ordering::Relaxed);
                let std_dev_us = cfg.jitter_std_dev_us.load(Ordering::Relaxed);
                let pulses_per_cycle = if click_type == ClickType::Double { 2 } else { 1 };

                let mut used_atomic_fast_path = false;

                let (dispatched, blocked) = match mode {
                    ClickMode::BackgroundHwnd => {
                        if let Some(hwnd) = find_target_hwnd(&cached_bg_title) {
                            post_background_click(hwnd, button, pulses_per_cycle, fixed_opt);
                            used_atomic_fast_path = true;
                            (pulses_per_cycle as u64, false)
                        } else {
                            (0, false)
                        }
                    }
                    ClickMode::TargetCps | ClickMode::MaxAntiFreeze => {
                        let (click_us, _) = compute_click_wait_us(target_cps, duty, false);
                        // 0% duty cycle or ultra-high CPS sends [DOWN, UP] in a single cached SendInput transition
                        if duty == 0 || click_us < 25.0 || target_cps >= 2000 {
                            let guard = dispatch_guard.lock();
                            let (sent, uipi) = guard.send_prepared_batch(
                                &mut prepared_batch,
                                button,
                                pulses_per_cycle,
                                is_fixed,
                                target_xy,
                                rel_move_opt,
                            );
                            used_atomic_fast_path = true;
                            (sent as u64, uipi)
                        } else {
                            let base_us = click_us.round() as u64;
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
                                timer.wait_until(qpc_now() + timer.us_to_ticks(hold_us));
                                {
                                    let guard = dispatch_guard.lock();
                                    guard.send_up(button, fixed_opt);
                                }
                                fired += 1;
                                if p + 1 < pulses_per_cycle {
                                    let gap_us = if gaussian {
                                        sample_lognormal_us(200, spread_pct, 40)
                                    } else {
                                        200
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
                let elapsed_secs = timer.ticks_to_secs(now_qpc - cps_window_start);
                if elapsed_secs >= 0.10 {
                    let cps = ((cps_window_clicks as f64) / elapsed_secs).round() as u64;
                    telemetry.live_cps.0.store(cps, Ordering::Relaxed);
                    cps_window_start = now_qpc;
                    cps_window_clicks = 0;
                }

                let (c, w) = compute_click_wait_us(target_cps, duty, false);
                let target_wait_us = if used_atomic_fast_path { c + w } else { w };
                let mut wait_us = if gaussian {
                    sample_lognormal_us(target_wait_us.round() as u64, spread_pct, std_dev_us)
                } else {
                    target_wait_us.round() as u64
                };
                if gaussian
                    && cfg.fatigue_pause_enabled.load(Ordering::Relaxed)
                    && clicks_since_pause >= next_pause_at
                {
                    clicks_since_pause = 0;
                    next_pause_at = fastrand::u64(45..=95);
                    wait_us = wait_us.saturating_add(fastrand::u64(15_000..=42_000));
                }
                if wait_us > 0 {
                    next_tick += timer.us_to_ticks(wait_us);
                    let after = qpc_now();
                    if after > next_tick {
                        if after - next_tick > max_lag_ticks {
                            next_tick = after;
                        }
                    } else {
                        timer.wait_until(next_tick);
                    }
                } else {
                    next_tick = qpc_now();
                }
            }
        })
        .expect("failed to spawn lock-free QPC engine thread");
}
