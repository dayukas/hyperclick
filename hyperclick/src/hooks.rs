use crate::config::{TriggerMode, HYPERCLICK_EXTRA_INFO};
use crate::timer::optimize_hook_thread;
use crate::window_filter::is_cursor_over_own_window;
use eframe::egui;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::OnceLock;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::{
    CreateEventW, CreateWaitableTimerExW, GetCurrentThreadId, SetEvent, SetWaitableTimer,
    WaitForMultipleObjects, WaitForSingleObject, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE,
    TIMER_ALL_ACCESS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP,
    WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_QUIT,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

const WM_APP_SYNC_HOOKS: u32 = WM_APP + 1;

#[repr(align(128))]
struct CachePaddedBool(AtomicBool);

struct HookShared {
    key_is_down: CachePaddedBool,
    running: AtomicBool,
    trigger_mode_hold: AtomicBool,
    esc_failsafe: AtomicBool,
    hotkey_vk: AtomicU32,
    hotkey_is_mouse: AtomicBool,
    injected_button_vk: AtomicU32,
    capturing_next: AtomicBool,
    capture_armed: AtomicBool,
    capture_started_ms: AtomicU64,
    captured_ready: AtomicBool,
    captured_vk: AtomicU32,
    captured_is_mouse: AtomicBool,
    picking_coord: AtomicBool,
    picked_ready: AtomicBool,
    picked_x: AtomicI32,
    picked_y: AtomicI32,
}

static CLICKER_ACTIVE: CachePaddedBool = CachePaddedBool(AtomicBool::new(false));
static UNLIMITED_MODE_ACTIVE: AtomicBool = AtomicBool::new(false);
static UI_REPAINT_PENDING: AtomicBool = AtomicBool::new(false);
static HOOK_SHARED: OnceLock<HookShared> = OnceLock::new();
static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static ASYNC_WAKE_EVENT: AtomicIsize = AtomicIsize::new(0);
static UI_CTX: OnceLock<egui::Context> = OnceLock::new();

pub fn register_ui_context(ctx: egui::Context) {
    let _ = UI_CTX.set(ctx);
}

#[inline]
fn request_ui_repaint() {
    if let Some(ctx) = UI_CTX.get() {
        ctx.request_repaint();
    }
}

#[inline]
fn schedule_ui_repaint() {
    UI_REPAINT_PENDING.store(true, Ordering::Release);
    wake_async_poll();
}

pub fn set_unlimited_mode_active(active: bool) {
    if UNLIMITED_MODE_ACTIVE.swap(active, Ordering::AcqRel) != active {
        wake_async_poll();
        request_hook_sync();
    }
}

#[inline]
fn monotonic_ms() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
}

#[inline]
fn wake_async_poll() {
    let raw = ASYNC_WAKE_EVENT.load(Ordering::Acquire);
    if raw != 0 {
        unsafe {
            let _ = SetEvent(HANDLE(raw as *mut std::ffi::c_void));
        }
    }
}

#[inline(always)]
fn need_keyboard_hook(s: &HookShared) -> bool {
    !s.hotkey_is_mouse.load(Ordering::Acquire)
        || s.esc_failsafe.load(Ordering::Acquire)
        || s.capturing_next.load(Ordering::Acquire)
        || s.picking_coord.load(Ordering::Acquire)
}

#[inline(always)]
fn need_mouse_hook(s: &HookShared) -> bool {
    let is_mouse = s.hotkey_is_mouse.load(Ordering::Acquire);
    let same_mouse_trigger = is_mouse
        && s.hotkey_vk.load(Ordering::Acquire) == s.injected_button_vk.load(Ordering::Acquire);
    // Keep WH_MOUSE_LL armed for instant Hold/Toggle on mouse triggers, unhooking only during
    // Max Speed bursts (unless trigger == injected button) so RIT stays hook-free at 50k+ CPS.
    same_mouse_trigger
        || (is_mouse && !(CLICKER_ACTIVE.0.load(Ordering::Acquire) && UNLIMITED_MODE_ACTIVE.load(Ordering::Acquire)))
        || s.capturing_next.load(Ordering::Acquire)
        || s.picking_coord.load(Ordering::Acquire)
}

#[inline]
fn request_hook_sync() {
    let tid = HOOK_THREAD_ID.load(Ordering::Acquire);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_APP_SYNC_HOOKS, WPARAM(0), LPARAM(0));
        }
    }
}

#[inline(always)]
pub fn is_clicker_active() -> bool {
    CLICKER_ACTIVE.0.load(Ordering::Acquire)
}

pub fn set_clicker_active(value: bool) {
    let prev = CLICKER_ACTIVE.0.swap(value, Ordering::AcqRel);
    if prev != value {
        crate::engine::wake_workers();
        wake_async_poll();
        request_hook_sync();
        request_ui_repaint();
    }
}

pub fn shutdown_hooks() {
    set_clicker_active(false);
    if let Some(s) = HOOK_SHARED.get() {
        s.running.store(false, Ordering::Release);
    }
    crate::engine::wake_workers();
    wake_async_poll();
    let tid = HOOK_THREAD_ID.swap(0, Ordering::AcqRel);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn update_hook_binding(
    vk: u32,
    is_mouse: bool,
    trigger_mode: TriggerMode,
    esc_failsafe: bool,
    injected_button_vk: u32,
) {
    if let Some(s) = HOOK_SHARED.get() {
        let prev_vk = s.hotkey_vk.swap(vk, Ordering::AcqRel);
        let prev_mouse = s.hotkey_is_mouse.swap(is_mouse, Ordering::AcqRel);
        let same_mouse_trigger = is_mouse && vk == injected_button_vk;
        if prev_vk != vk || prev_mouse != is_mouse {
            let physical_down = vk != 0
                && !same_mouse_trigger
                && unsafe { GetAsyncKeyState(vk as i32) < 0 };
            s.key_is_down.0.store(physical_down, Ordering::Release);
        }
        s.injected_button_vk
            .store(injected_button_vk, Ordering::Release);
        let want_hold = trigger_mode == TriggerMode::Hold;
        let was_hold = s.trigger_mode_hold.swap(want_hold, Ordering::AcqRel);
        if want_hold && !was_hold && !s.key_is_down.0.load(Ordering::Acquire) {
            set_clicker_active(false);
        }
        s.esc_failsafe.store(esc_failsafe, Ordering::Release);
        wake_async_poll();
        request_hook_sync();
    }
}

pub fn begin_hotkey_capture() {
    if let Some(s) = HOOK_SHARED.get() {
        s.picking_coord.store(false, Ordering::Release);
        s.captured_ready.store(false, Ordering::Release);
        s.capture_armed.store(false, Ordering::Release);
        s.capture_started_ms.store(monotonic_ms(), Ordering::Release);
        s.capturing_next.store(true, Ordering::Release);
        wake_async_poll();
        request_hook_sync();
    }
}

pub fn cancel_hotkey_capture() {
    if let Some(s) = HOOK_SHARED.get() {
        s.capturing_next.store(false, Ordering::Release);
        s.capture_armed.store(false, Ordering::Release);
        wake_async_poll();
        request_hook_sync();
    }
}

pub fn is_capturing_hotkey() -> bool {
    HOOK_SHARED
        .get()
        .map(|s| s.capturing_next.load(Ordering::Acquire))
        .unwrap_or(false)
}

pub fn poll_captured_hotkey() -> Option<(u32, bool, String)> {
    let s = HOOK_SHARED.get()?;
    if s.captured_ready.swap(false, Ordering::AcqRel) {
        let vk = s.captured_vk.load(Ordering::Acquire);
        let is_mouse = s.captured_is_mouse.load(Ordering::Acquire);
        return Some((vk, is_mouse, format_vk_label(vk, is_mouse)));
    }
    None
}

pub fn begin_coord_pick() {
    if let Some(s) = HOOK_SHARED.get() {
        s.capturing_next.store(false, Ordering::Release);
        s.capture_armed.store(false, Ordering::Release);
        s.picked_ready.store(false, Ordering::Release);
        s.picking_coord.store(true, Ordering::Release);
        request_hook_sync();
    }
}

pub fn is_picking_coord() -> bool {
    HOOK_SHARED
        .get()
        .map(|s| s.picking_coord.load(Ordering::Acquire))
        .unwrap_or(false)
}

pub fn poll_picked_coord() -> Option<(i32, i32)> {
    let s = HOOK_SHARED.get()?;
    if s.picked_ready.swap(false, Ordering::AcqRel) {
        return Some((
            s.picked_x.load(Ordering::Acquire),
            s.picked_y.load(Ordering::Acquire),
        ));
    }
    None
}

pub fn format_vk_label(vk: u32, is_mouse: bool) -> String {
    if is_mouse {
        return match vk {
            0x01 => "LBUTTON".to_string(),
            0x02 => "RBUTTON".to_string(),
            0x04 => "MBUTTON".to_string(),
            0x05 => "XBUTTON1".to_string(),
            0x06 => "XBUTTON2".to_string(),
            other => format!("MOUSE_0x{other:02X}"),
        };
    }
    match vk {
        0x08 => "BACKSPACE".to_string(),
        0x09 => "TAB".to_string(),
        0x0D => "ENTER".to_string(),
        0x10 => "SHIFT".to_string(),
        0x11 => "CTRL".to_string(),
        0x12 => "ALT".to_string(),
        0x13 => "PAUSE".to_string(),
        0x14 => "CAPS_LOCK".to_string(),
        0x1B => "ESC".to_string(),
        0x20 => "SPACE".to_string(),
        0x21 => "PAGE_UP".to_string(),
        0x22 => "PAGE_DOWN".to_string(),
        0x23 => "END".to_string(),
        0x24 => "HOME".to_string(),
        0x25 => "LEFT".to_string(),
        0x26 => "UP".to_string(),
        0x27 => "RIGHT".to_string(),
        0x28 => "DOWN".to_string(),
        0x2C => "PRTSCR".to_string(),
        0x2D => "INSERT".to_string(),
        0x2E => "DELETE".to_string(),
        0x5B => "LWIN".to_string(),
        0x5C => "RWIN".to_string(),
        0x5D => "APPS".to_string(),
        0x60..=0x69 => format!("NUM{}", vk - 0x60),
        0x6A => "NUM*".to_string(),
        0x6B => "NUM+".to_string(),
        0x6D => "NUM-".to_string(),
        0x6E => "NUM.".to_string(),
        0x6F => "NUM/".to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x90 => "NUM_LOCK".to_string(),
        0x91 => "SCROLL_LOCK".to_string(),
        0xA0 => "LSHIFT".to_string(),
        0xA1 => "RSHIFT".to_string(),
        0xA2 => "LCTRL".to_string(),
        0xA3 => "RCTRL".to_string(),
        0xA4 => "LALT".to_string(),
        0xA5 => "RALT".to_string(),
        0xBA => ";".to_string(),
        0xBB => "=".to_string(),
        0xBC => ",".to_string(),
        0xBD => "-".to_string(),
        0xBE => ".".to_string(),
        0xBF => "/".to_string(),
        0xC0 => "`".to_string(),
        0xDB => "[".to_string(),
        0xDC => "\\".to_string(),
        0xDD => "]".to_string(),
        0xDE => "'".to_string(),
        0x30..=0x39 | 0x41..=0x5A => format!("{}", (vk as u8) as char),
        other => format!("VK_0x{other:02X}"),
    }
}

#[inline]
fn is_mouse_vk(vk: u32) -> bool {
    matches!(vk, 0x01 | 0x02 | 0x04 | 0x05 | 0x06)
}

#[inline]
fn accept_captured_vk(s: &HookShared, vk: u32, is_mouse: bool) {
    if s.capturing_next.swap(false, Ordering::AcqRel) {
        s.capture_armed.store(false, Ordering::Release);
        // Key/button is physically down right now; mark true so release doesn't false-trigger Toggle
        s.key_is_down.0.store(true, Ordering::Release);
        s.captured_vk.store(vk, Ordering::Release);
        s.captured_is_mouse.store(is_mouse, Ordering::Release);
        s.hotkey_vk.store(vk, Ordering::Release);
        s.hotkey_is_mouse.store(is_mouse, Ordering::Release);
        s.captured_ready.store(true, Ordering::Release);
        request_hook_sync();
        schedule_ui_repaint();
    }
}

pub fn spawn_hook_thread(
    vk: u32,
    is_mouse: bool,
    trigger_mode: TriggerMode,
    esc_failsafe: bool,
    injected_button_vk: u32,
) {
    let _ = HOOK_SHARED.set(HookShared {
        key_is_down: CachePaddedBool(AtomicBool::new(false)),
        running: AtomicBool::new(true),
        trigger_mode_hold: AtomicBool::new(trigger_mode == TriggerMode::Hold),
        esc_failsafe: AtomicBool::new(esc_failsafe),
        hotkey_vk: AtomicU32::new(vk),
        hotkey_is_mouse: AtomicBool::new(is_mouse),
        injected_button_vk: AtomicU32::new(injected_button_vk),
        capturing_next: AtomicBool::new(false),
        capture_armed: AtomicBool::new(false),
        capture_started_ms: AtomicU64::new(0),
        captured_ready: AtomicBool::new(false),
        captured_vk: AtomicU32::new(vk),
        captured_is_mouse: AtomicBool::new(is_mouse),
        picking_coord: AtomicBool::new(false),
        picked_ready: AtomicBool::new(false),
        picked_x: AtomicI32::new(0),
        picked_y: AtomicI32::new(0),
    });

    std::thread::Builder::new()
        .name("hyperclick-ll-hooks".to_string())
        .spawn(move || unsafe {
            optimize_hook_thread();
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            HOOK_THREAD_ID.store(GetCurrentThreadId(), Ordering::Release);

            let mut kb_hook: Option<HHOOK> = HOOK_SHARED
                .get()
                .filter(|s| need_keyboard_hook(s))
                .and_then(|_| {
                    SetWindowsHookExW(
                        WH_KEYBOARD_LL,
                        Some(keyboard_hook_proc),
                        HINSTANCE::default(),
                        0,
                    )
                    .ok()
                });
            let mut ms_hook: Option<HHOOK> = HOOK_SHARED
                .get()
                .filter(|s| need_mouse_hook(s))
                .and_then(|_| {
                    SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), HINSTANCE::default(), 0)
                        .ok()
                });

            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_APP_SYNC_HOOKS {
                    if let Some(s) = HOOK_SHARED.get() {
                        let want_kb = need_keyboard_hook(s);
                        if want_kb && kb_hook.is_none() {
                            kb_hook = SetWindowsHookExW(
                                WH_KEYBOARD_LL,
                                Some(keyboard_hook_proc),
                                HINSTANCE::default(),
                                0,
                            )
                            .ok();
                        } else if !want_kb {
                            if let Some(h) = kb_hook.take() {
                                let _ = UnhookWindowsHookEx(h);
                            }
                        }

                        let want_mouse = need_mouse_hook(s);
                        if want_mouse && ms_hook.is_none() {
                            ms_hook = SetWindowsHookExW(
                                WH_MOUSE_LL,
                                Some(mouse_hook_proc),
                                HINSTANCE::default(),
                                0,
                            )
                            .ok();
                        } else if !want_mouse {
                            if let Some(h) = ms_hook.take() {
                                let _ = UnhookWindowsHookEx(h);
                            }
                        }
                    }
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if let Some(h) = kb_hook {
                let _ = UnhookWindowsHookEx(h);
            }
            if let Some(h) = ms_hook {
                let _ = UnhookWindowsHookEx(h);
            }
        })
        .expect("failed to spawn low-level hook thread");

    // Dedicated TIME_CRITICAL GetAsyncKeyState poller (guarantees hotkeys never get dropped by games, RawInput, or mouse drivers)
    std::thread::Builder::new()
        .name("hyperclick-async-poll".to_string())
        .spawn(move || unsafe {
            optimize_hook_thread();
            let timer = CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
            .ok();
            let wake_evt = CreateEventW(None, false, false, None).ok();
            if let Some(ev) = wake_evt {
                ASYNC_WAKE_EVENT.store(ev.0 as isize, Ordering::Release);
            }

            while let Some(s) = HOOK_SHARED.get() {
                if !s.running.load(Ordering::Acquire) {
                    break;
                }

                if UI_REPAINT_PENDING.swap(false, Ordering::AcqRel) {
                    request_ui_repaint();
                }

                // 1. Esc cancels coordinate pick or stops active clicking even if fullscreen games swallow LL hooks
                let capturing_now = s.capturing_next.load(Ordering::Acquire);
                let esc_failsafe_on = s.esc_failsafe.load(Ordering::Acquire);
                if !capturing_now
                    && (esc_failsafe_on || s.picking_coord.load(Ordering::Acquire))
                    && GetAsyncKeyState(0x1B) < 0
                {
                    if s.picking_coord.swap(false, Ordering::AcqRel) {
                        request_hook_sync();
                        request_ui_repaint();
                    }
                    if esc_failsafe_on && CLICKER_ACTIVE.0.swap(false, Ordering::AcqRel) {
                        crate::engine::wake_workers();
                        request_hook_sync();
                        request_ui_repaint();
                    }
                }

                // 2. Capture any key or mouse button when hotkey listener is active
                if capturing_now {
                    if !s.capture_armed.load(Ordering::Acquire) {
                        let elapsed = monotonic_ms()
                            .saturating_sub(s.capture_started_ms.load(Ordering::Acquire));
                        let lbtn_down = GetAsyncKeyState(0x01) < 0;
                        if !lbtn_down && elapsed >= 70 {
                            s.capture_armed.store(true, Ordering::Release);
                        }
                    } else if GetAsyncKeyState(0x1B) < 0 {
                        // Esc cancels capture cleanly without changing the current hotkey
                        s.capturing_next.store(false, Ordering::Release);
                        s.capture_armed.store(false, Ordering::Release);
                        request_hook_sync();
                        request_ui_repaint();
                    } else {
                        for vk in 0x01u32..=0xFEu32 {
                            // Skip generic modifier VKs (0x10..=0x12), VK_PACKET (0xE7), and reserved slots
                            if matches!(
                                vk,
                                0x03 | 0x07 | 0x0A | 0x0B | 0x0E..=0x12 | 0x1B | 0x5E | 0xE7 | 0xFC..=0xFE
                            ) {
                                continue;
                            }
                            if GetAsyncKeyState(vk as i32) < 0 {
                                if vk == 0x01 && is_cursor_over_own_window(None) {
                                    s.capturing_next.store(false, Ordering::Release);
                                    s.capture_armed.store(false, Ordering::Release);
                                    request_hook_sync();
                                    request_ui_repaint();
                                } else {
                                    accept_captured_vk(s, vk, is_mouse_vk(vk));
                                }
                                break;
                            }
                        }
                    }
                } else {
                    // 3. Direct hardware state poll (skip ONLY when clicking with the exact same mouse button to avoid self-trigger)
                    let vk = s.hotkey_vk.load(Ordering::Acquire);
                    let is_mouse = s.hotkey_is_mouse.load(Ordering::Acquire);
                    let inj_vk = s.injected_button_vk.load(Ordering::Acquire);
                    if vk != 0 && !(is_mouse && vk == inj_vk) {
                        let down_now = GetAsyncKeyState(vk as i32) < 0;
                        handle_trigger_edge(s, down_now);
                    }
                }

                if UI_REPAINT_PENDING.swap(false, Ordering::AcqRel) {
                    request_ui_repaint();
                }

                let wait_100ns: i64 = if s.capturing_next.load(Ordering::Relaxed) {
                    -30_000 // 3 ms during hotkey capture
                } else if CLICKER_ACTIVE.0.load(Ordering::Relaxed) {
                    let is_mouse = s.hotkey_is_mouse.load(Ordering::Relaxed);
                    let same_mouse_trigger =
                        is_mouse && s.hotkey_vk.load(Ordering::Relaxed) == s.injected_button_vk.load(Ordering::Relaxed);
                    if s.esc_failsafe.load(Ordering::Relaxed)
                        || (s.trigger_mode_hold.load(Ordering::Relaxed) && !same_mouse_trigger)
                        || (is_mouse && UNLIMITED_MODE_ACTIVE.load(Ordering::Relaxed) && !same_mouse_trigger)
                    {
                        -20_000 // 2 ms while active for instant Hold release, Esc fail-safe, or mouse Toggle during Unlimited
                    } else {
                        -80_000 // 8 ms in Toggle mode
                    }
                } else {
                    -200_000 // 20 ms idle (~50 Hz ultra-lite backup poll for elevated windows)
                };

                if let Some(h) = timer {
                    if SetWaitableTimer(h, &wait_100ns, 0, None, None, false).is_ok() {
                        if let Some(ev) = wake_evt {
                            let handles = [h, ev];
                            let _ = WaitForMultipleObjects(&handles, false, INFINITE);
                        } else {
                            let _ = WaitForSingleObject(h, INFINITE);
                        }
                        continue;
                    }
                }
                let wait_ms = ((-wait_100ns / 10_000) as u32).max(1);
                if let Some(ev) = wake_evt {
                    let _ = WaitForSingleObject(ev, wait_ms);
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(wait_ms as u64));
                }
            }

            ASYNC_WAKE_EVENT.store(0, Ordering::Release);
            if let Some(ev) = wake_evt {
                let _ = CloseHandle(ev);
            }
            if let Some(h) = timer {
                let _ = CloseHandle(h);
            }
        })
        .expect("failed to spawn GetAsyncKeyState poller thread");
}

#[inline(always)]
fn handle_trigger_edge(s: &HookShared, is_down: bool) {
    // Atomic edge deduplication ensures LL hook + GetAsyncKeyState poller never double-toggle
    let was_down = s.key_is_down.0.swap(is_down, Ordering::AcqRel);
    if was_down == is_down {
        return;
    }

    if s.trigger_mode_hold.load(Ordering::Acquire) {
        let prev = CLICKER_ACTIVE.0.swap(is_down, Ordering::AcqRel);
        if prev != is_down {
            crate::engine::wake_workers();
            request_hook_sync();
            schedule_ui_repaint();
        }
    } else if is_down {
        let prev = CLICKER_ACTIVE.0.load(Ordering::Acquire);
        let next = !prev;
        CLICKER_ACTIVE.0.store(next, Ordering::Release);
        crate::engine::wake_workers();
        request_hook_sync();
        schedule_ui_repaint();
    }
}

unsafe extern "system" fn keyboard_hook_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 {
        if let Some(s) = HOOK_SHARED.get() {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let msg = wparam.0 as u32;
            let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

            if is_down && kb.vkCode == 0x1B && s.picking_coord.swap(false, Ordering::AcqRel) {
                request_hook_sync();
                schedule_ui_repaint();
                return CallNextHookEx(None, code, wparam, lparam);
            }

            if is_down
                && kb.vkCode == 0x1B
                && s.esc_failsafe.load(Ordering::Acquire)
                && !s.capturing_next.load(Ordering::Acquire)
                && CLICKER_ACTIVE.0.swap(false, Ordering::AcqRel)
            {
                crate::engine::wake_workers();
                request_hook_sync();
                schedule_ui_repaint();
            }

            if is_down && s.capturing_next.load(Ordering::Acquire) {
                if kb.vkCode == 0x1B {
                    s.capturing_next.store(false, Ordering::Release);
                    s.capture_armed.store(false, Ordering::Release);
                    request_hook_sync();
                    schedule_ui_repaint();
                    return LRESULT(1);
                }
                if kb.vkCode != 0 && !matches!(kb.vkCode, 0x10..=0x12 | 0xE7) {
                    accept_captured_vk(s, kb.vkCode, false);
                    return LRESULT(1);
                }
            }

            if !s.hotkey_is_mouse.load(Ordering::Acquire)
                && s.hotkey_vk.load(Ordering::Acquire) == kb.vkCode
            {
                if is_down {
                    handle_trigger_edge(s, true);
                } else if is_up {
                    handle_trigger_edge(s, false);
                }
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // Fast-path exit for WM_MOUSEMOVE (0x0200): zero shared loads or struct derefs when cursor moves
        let msg = wparam.0 as u32;
        if msg == 0x0200 {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        if let Some(s) = HOOK_SHARED.get() {
            let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let is_self_injected =
                (ms.flags & LLMHF_INJECTED) != 0 && ms.dwExtraInfo == HYPERCLICK_EXTRA_INFO;

            if !is_self_injected {
                let xbutton = (ms.mouseData >> 16) as u16;
                let event_info: Option<(u32, bool)> = match msg {
                    WM_LBUTTONDOWN => Some((0x01, true)),
                    WM_LBUTTONUP => Some((0x01, false)),
                    WM_RBUTTONDOWN => Some((0x02, true)),
                    WM_RBUTTONUP => Some((0x02, false)),
                    WM_MBUTTONDOWN => Some((0x04, true)),
                    WM_MBUTTONUP => Some((0x04, false)),
                    WM_XBUTTONDOWN if xbutton == 1 => Some((0x05, true)),
                    WM_XBUTTONUP if xbutton == 1 => Some((0x05, false)),
                    WM_XBUTTONDOWN if xbutton == 2 => Some((0x06, true)),
                    WM_XBUTTONUP if xbutton == 2 => Some((0x06, false)),
                    _ => None,
                };

                if let Some((vk, is_down)) = event_info {
                    if is_down && s.picking_coord.swap(false, Ordering::AcqRel) {
                        s.picked_x.store(ms.pt.x, Ordering::Release);
                        s.picked_y.store(ms.pt.y, Ordering::Release);
                        s.picked_ready.store(true, Ordering::Release);
                        request_hook_sync();
                        schedule_ui_repaint();
                        return CallNextHookEx(None, code, wparam, lparam);
                    }

                    if is_down
                        && s.capturing_next.load(Ordering::Acquire)
                        && s.capture_armed.load(Ordering::Acquire)
                    {
                        if vk == 0x01 && is_cursor_over_own_window(None) {
                            s.capturing_next.store(false, Ordering::Release);
                            s.capture_armed.store(false, Ordering::Release);
                            request_hook_sync();
                            schedule_ui_repaint();
                        } else {
                            accept_captured_vk(s, vk, true);
                        }
                        return CallNextHookEx(None, code, wparam, lparam);
                    }

                    if s.hotkey_is_mouse.load(Ordering::Acquire)
                        && s.hotkey_vk.load(Ordering::Acquire) == vk
                    {
                        handle_trigger_edge(s, is_down);
                    }
                }
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}
