use crate::config::{
    compute_click_wait_us, AtomicEngineConfig, ClickButton, ClickMode, ClickType, PositionMode,
};
use crate::hooks::{is_clicker_active, set_clicker_active};
use crate::injector::{
    current_cursor_pos, play_toggle_cue, post_background_click, ButtonGuard,
};
use crate::timer::{cooperative_yield, optimize_engine_thread, qpc_now, QpcHybridTimer};
use crate::window_filter::{find_target_hwnd, CachedWindowFilter};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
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

#[inline]
fn sample_gaussian_us(base_us: u64, std_dev_us: u64) -> u64 {
    if std_dev_us == 0 || base_us == 0 {
        return base_us;
    }
    let u1 = fastrand::f64().max(1e-7);
    let u2 = fastrand::f64();
    let z = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
    let clamped_z = z.clamp(-3.0, 3.0);
    ((base_us as f64) + clamped_z * (std_dev_us as f64)).max(20.0).round() as u64
}

/// Lock-free QPC engine loop pinned to the best P-core with TIME_CRITICAL + MMCSS boost.
pub fn spawn_engine_thread(
    cfg: Arc<AtomicEngineConfig>,
    shutdown: Arc<AtomicBool>,
    telemetry: Arc<EngineTelemetry>,
) {
    std::thread::Builder::new()
        .name("hyperclick-qpc-engine".to_string())
        .spawn(move || {
            let _latency_guard = optimize_engine_thread();
            let timer = QpcHybridTimer::new();
            let guard = ButtonGuard::new(ClickButton::Left);
            let mut window_filter = CachedWindowFilter::new();
            let mut cached_bg_title = String::new();
            let mut cached_bg_version = 0u64;
            let mut was_active = false;
            let mut cycle_counter = 0u32;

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
                        guard.ensure_released();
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

                cycle_counter = cycle_counter.wrapping_add(1);

                let mode = ClickMode::from_u8(cfg.mode.load(Ordering::Relaxed));
                let target_cps = cfg.target_cps.load(Ordering::Relaxed);
                let unlimited = cfg.unlimited_anti_freeze.load(Ordering::Relaxed)
                    || mode == ClickMode::MaxAntiFreeze;
                let fast_path = unlimited || target_cps >= 500;

                if cfg.corner_failsafe.load(Ordering::Relaxed)
                    && (!fast_path || (cycle_counter & 31) == 0)
                {
                    let (cx, cy) = current_cursor_pos();
                    if cx <= 4 && cy <= 4 {
                        guard.ensure_released();
                        set_clicker_active(false);
                        continue;
                    }
                }

                if cfg.click_limit_enabled.load(Ordering::Relaxed)
                    && telemetry.total_clicks.0.load(Ordering::Relaxed)
                        >= cfg.click_limit_count.load(Ordering::Relaxed)
                {
                    guard.ensure_released();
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
                    && (!unlimited || (cycle_counter & 31) == 0)
                    && !window_filter.is_foreground_allowed()
                {
                    guard.ensure_released();
                    std::thread::sleep(Duration::from_millis(4));
                    next_tick = qpc_now();
                    continue;
                }

                let button = ClickButton::from_u8(cfg.button.load(Ordering::Relaxed));
                let click_type = ClickType::from_u8(cfg.click_type.load(Ordering::Relaxed));
                let pos_mode = PositionMode::from_u8(cfg.position_mode.load(Ordering::Relaxed));
                let fixed_xy = (
                    cfg.fixed_x.load(Ordering::Relaxed),
                    cfg.fixed_y.load(Ordering::Relaxed),
                );
                let fixed_opt = (pos_mode == PositionMode::Fixed).then_some(fixed_xy);

                if click_type == ClickType::Hold {
                    if !guard.is_pressed() {
                        if !guard.send_down(button, fixed_opt) {
                            telemetry.uipi_blocked.0.store(true, Ordering::Relaxed);
                        } else {
                            telemetry.uipi_blocked.0.store(false, Ordering::Relaxed);
                            telemetry.total_clicks.0.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    std::thread::sleep(Duration::from_millis(4));
                    continue;
                }

                let batch = cfg.batch_size.load(Ordering::Relaxed) as usize;
                let duty = cfg.duty_cycle_pct.load(Ordering::Relaxed);
                let gaussian = cfg.gaussian_jitter_enabled.load(Ordering::Relaxed);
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
                        if unlimited {
                            let remaining_cap = if cfg.click_limit_enabled.load(Ordering::Relaxed) {
                                cfg.click_limit_count
                                    .load(Ordering::Relaxed)
                                    .saturating_sub(telemetry.total_clicks.0.load(Ordering::Relaxed))
                                    .max(1) as usize
                            } else {
                                usize::MAX
                            };
                            let count = batch.clamp(1, 32).min(remaining_cap);
                            let (sent, uipi) =
                                guard.send_atomic_batch(button, count, pos_mode, fixed_xy);
                            if (sent < count && !uipi) || (cycle_counter & 63) == 0 {
                                // Non-blocking SwitchToThread yields only when queue fills or every 64 batches
                                cooperative_yield();
                            }
                            used_atomic_fast_path = true;
                            (sent as u64, uipi)
                        } else {
                            let (click_us, _) = compute_click_wait_us(target_cps, duty, false);
                            // 0% duty cycle or ultra-high CPS sends [DOWN, UP] in a single atomic SendInput transition
                            if duty == 0 || click_us < 25.0 || target_cps >= 2000 {
                                let (sent, uipi) = guard.send_atomic_batch(
                                    button,
                                    pulses_per_cycle,
                                    pos_mode,
                                    fixed_xy,
                                );
                                used_atomic_fast_path = true;
                                (sent as u64, uipi)
                            } else {
                                let base_us = click_us.round() as u64;
                                let mut fired = 0u64;
                                let mut any_blocked = false;
                                for p in 0..pulses_per_cycle {
                                    let hold_us = if gaussian {
                                        sample_gaussian_us(base_us, std_dev_us / 3)
                                    } else {
                                        base_us
                                    };
                                    if !guard.send_down(button, fixed_opt) {
                                        any_blocked = true;
                                        break;
                                    }
                                    timer.wait_until(qpc_now() + timer.us_to_ticks(hold_us));
                                    guard.send_up(button, fixed_opt);
                                    fired += 1;
                                    if p + 1 < pulses_per_cycle {
                                        timer.wait_until(qpc_now() + timer.us_to_ticks(200));
                                    }
                                }
                                (fired, any_blocked)
                            }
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
                }

                let now_qpc = qpc_now();
                let elapsed_secs = timer.ticks_to_secs(now_qpc - cps_window_start);
                if elapsed_secs >= 0.10 {
                    let cps = ((cps_window_clicks as f64) / elapsed_secs).round() as u64;
                    telemetry.live_cps.0.store(cps, Ordering::Relaxed);
                    cps_window_start = now_qpc;
                    cps_window_clicks = 0;
                }

                if !unlimited {
                    let (c, w) = compute_click_wait_us(target_cps, duty, false);
                    let target_wait_us = if used_atomic_fast_path { c + w } else { w };
                    let wait_us = if gaussian {
                        sample_gaussian_us(target_wait_us.round() as u64, std_dev_us)
                    } else {
                        target_wait_us.round() as u64
                    };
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
            }
        })
        .expect("failed to spawn lock-free QPC engine thread");
}
