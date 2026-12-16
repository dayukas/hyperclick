use crate::config::{ClickButton, PositionMode, HYPERCLICK_EXTRA_INFO};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_MOVE_NOCOALESCE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, MOUSE_EVENT_FLAGS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, PostMessageW, RealChildWindowFromPoint, MB_OK,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualScreenMetrics {
    pub vx: i32,
    pub vy: i32,
    pub vw: i32,
    pub vh: i32,
}

impl VirtualScreenMetrics {
    #[inline]
    pub fn query() -> Self {
        unsafe {
            Self {
                vx: GetSystemMetrics(SM_XVIRTUALSCREEN),
                vy: GetSystemMetrics(SM_YVIRTUALSCREEN),
                vw: GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
                vh: GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
            }
        }
    }

    #[inline(always)]
    pub fn to_absolute(self, x: i32, y: i32) -> (i32, i32) {
        let nx = (((x - self.vx) as i64 * 65536) / (self.vw as i64)).clamp(0, 65535) as i32;
        let ny = (((y - self.vy) as i64 * 65536) / (self.vh as i64)).clamp(0, 65535) as i32;
        (nx, ny)
    }
}

#[inline(always)]
fn button_flags(button: ClickButton) -> (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS, u32) {
    match button {
        ClickButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
        ClickButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        ClickButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        ClickButton::X1 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
        ClickButton::X2 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
    }
}

#[inline(always)]
fn make_mouse_input_with_metrics(
    flags: MOUSE_EVENT_FLAGS,
    mouse_data: u32,
    fixed_pos: Option<(i32, i32)>,
    metrics: VirtualScreenMetrics,
) -> INPUT {
    let (dx, dy, final_flags) = if let Some((x, y)) = fixed_pos {
        let (nx, ny) = metrics.to_absolute(x, y);
        (
            nx,
            ny,
            flags
                | MOUSEEVENTF_ABSOLUTE
                | MOUSEEVENTF_MOVE
                | MOUSEEVENTF_MOVE_NOCOALESCE
                | MOUSEEVENTF_VIRTUALDESK,
        )
    } else {
        (0, 0, flags)
    };

    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: mouse_data,
                dwFlags: final_flags,
                time: 0,
                dwExtraInfo: HYPERCLICK_EXTRA_INFO,
            },
        },
    }
}

#[inline(always)]
fn make_mouse_input(
    flags: MOUSE_EVENT_FLAGS,
    mouse_data: u32,
    fixed_pos: Option<(i32, i32)>,
) -> INPUT {
    let metrics = if fixed_pos.is_some() {
        VirtualScreenMetrics::query()
    } else {
        VirtualScreenMetrics {
            vx: 0,
            vy: 0,
            vw: 1920,
            vh: 1080,
        }
    };
    make_mouse_input_with_metrics(flags, mouse_data, fixed_pos, metrics)
}

#[inline(always)]
fn make_relative_move_input(dx: i32, dy: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_MOVE_NOCOALESCE,
                time: 0,
                dwExtraInfo: HYPERCLICK_EXTRA_INFO,
            },
        },
    }
}

#[inline(always)]
pub fn current_cursor_pos() -> (i32, i32) {
    let mut pt = POINT::default();
    unsafe {
        if GetCursorPos(&mut pt).is_ok() {
            (pt.x, pt.y)
        } else {
            (100, 100)
        }
    }
}

#[inline]
pub fn play_toggle_cue() {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBeep(u_type: u32) -> i32;
    }
    unsafe {
        let _ = MessageBeep(MB_OK.0);
    }
}

/// Pre-built heap-boxed `[INPUT; 512]` kernel payload cached per engine thread so stacks
/// stay tiny while Unlimited and 0%-duty fast paths run up to 256 clicks in one `SendInput` call.
pub struct PreparedBatch {
    buf: Box<[INPUT; 512]>,
    key_button: ClickButton,
    key_is_fixed: bool,
    key_fixed_xy: (i32, i32),
    key_count: usize,
    metrics: VirtualScreenMetrics,
    valid: bool,
}

impl PreparedBatch {
    pub fn new() -> Self {
        let down = make_mouse_input(MOUSEEVENTF_LEFTDOWN, 0, None);
        Self {
            buf: Box::new([down; 512]),
            key_button: ClickButton::Left,
            key_is_fixed: false,
            key_fixed_xy: (0, 0),
            key_count: 0,
            metrics: VirtualScreenMetrics::query(),
            valid: false,
        }
    }

    #[inline]
    pub fn refresh_metrics(&mut self) {
        let latest = VirtualScreenMetrics::query();
        if latest != self.metrics {
            self.metrics = latest;
            self.valid = false;
        }
    }

    #[inline(always)]
    pub fn screen_metrics(&self) -> VirtualScreenMetrics {
        self.metrics
    }

    #[inline(always)]
    pub fn slice_for(
        &mut self,
        button: ClickButton,
        click_count: usize,
        is_fixed: bool,
        fixed_xy: (i32, i32),
    ) -> &[INPUT] {
        let count = click_count.clamp(1, 256);
        if self.valid
            && self.key_button == button
            && self.key_is_fixed == is_fixed
            && self.key_count == count
        {
            if is_fixed && self.key_fixed_xy != fixed_xy {
                let (nx, ny) = self.metrics.to_absolute(fixed_xy.0, fixed_xy.1);
                self.buf[0].Anonymous.mi.dx = nx;
                self.buf[0].Anonymous.mi.dy = ny;
                self.key_fixed_xy = fixed_xy;
            }
            return &self.buf[..count * 2];
        }

        let fixed_opt = is_fixed.then_some(fixed_xy);
        let (down_flag, up_flag, data) = button_flags(button);
        let first_down =
            make_mouse_input_with_metrics(down_flag, data, fixed_opt, self.metrics);
        let down = make_mouse_input_with_metrics(down_flag, data, None, self.metrics);
        let up = make_mouse_input_with_metrics(up_flag, data, None, self.metrics);

        self.buf[0] = first_down;
        self.buf[1] = up;
        for i in 1..count {
            self.buf[i * 2] = down;
            self.buf[i * 2 + 1] = up;
        }
        self.key_button = button;
        self.key_is_fixed = is_fixed;
        self.key_fixed_xy = fixed_xy;
        self.key_count = count;
        self.valid = true;

        &self.buf[..count * 2]
    }
}

/// Lock-free RAII Drop Guard ensuring mouse UP is always dispatched on stop/panic.
pub struct ButtonGuard {
    active_button: AtomicU8,
    is_down: AtomicBool,
}

impl ButtonGuard {
    pub fn new(button: ClickButton) -> Self {
        Self {
            active_button: AtomicU8::new(button as u8),
            is_down: AtomicBool::new(false),
        }
    }

    #[inline(always)]
    pub fn is_pressed(&self) -> bool {
        self.is_down.load(Ordering::Acquire)
    }

    #[inline(always)]
    pub fn send_raw_slice(&self, slice: &[INPUT]) -> u32 {
        unsafe { SendInput(slice, std::mem::size_of::<INPUT>() as i32) }
    }

    #[inline(always)]
    pub fn move_cursor_abs(&self, x: i32, y: i32, metrics: VirtualScreenMetrics) {
        let input = [make_mouse_input_with_metrics(
            MOUSE_EVENT_FLAGS(0),
            0,
            Some((x, y)),
            metrics,
        )];
        unsafe {
            let _ = SendInput(&input, std::mem::size_of::<INPUT>() as i32);
        }
    }

    #[inline(always)]
    pub fn send_down(
        &self,
        button: ClickButton,
        fixed_pos: Option<(i32, i32)>,
        rel_move: Option<(i32, i32)>,
    ) -> bool {
        self.send_down_with_metrics(button, fixed_pos, rel_move, None)
    }

    #[inline(always)]
    pub fn send_down_with_metrics(
        &self,
        button: ClickButton,
        fixed_pos: Option<(i32, i32)>,
        rel_move: Option<(i32, i32)>,
        cached_metrics: Option<VirtualScreenMetrics>,
    ) -> bool {
        self.active_button.store(button as u8, Ordering::Release);
        let (down_flag, _, data) = button_flags(button);
        let down_ev = match cached_metrics {
            Some(m) => make_mouse_input_with_metrics(down_flag, data, fixed_pos, m),
            None => make_mouse_input(down_flag, data, fixed_pos),
        };
        let inserted = if let Some((dx, dy)) = rel_move.filter(|&(x, y)| x != 0 || y != 0) {
            let inputs = [make_relative_move_input(dx, dy), down_ev];
            unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) }
        } else {
            let input = [down_ev];
            unsafe { SendInput(&input, std::mem::size_of::<INPUT>() as i32) }
        };
        if inserted > 0 {
            self.is_down.store(true, Ordering::Release);
            true
        } else {
            false
        }
    }

    #[inline(always)]
    pub fn send_up(&self, button: ClickButton, fixed_pos: Option<(i32, i32)>) -> bool {
        self.send_up_with_metrics(button, fixed_pos, None)
    }

    #[inline(always)]
    pub fn send_up_with_metrics(
        &self,
        button: ClickButton,
        fixed_pos: Option<(i32, i32)>,
        cached_metrics: Option<VirtualScreenMetrics>,
    ) -> bool {
        let (_, up_flag, data) = button_flags(button);
        let up_ev = match cached_metrics {
            Some(m) => make_mouse_input_with_metrics(up_flag, data, fixed_pos, m),
            None => make_mouse_input(up_flag, data, fixed_pos),
        };
        let input = [up_ev];
        let inserted = unsafe { SendInput(&input, std::mem::size_of::<INPUT>() as i32) };
        self.is_down.store(false, Ordering::Release);
        inserted > 0
    }

    #[inline]
    pub fn ensure_released(&self) {
        if self.is_down.swap(false, Ordering::AcqRel) {
            let btn = ClickButton::from_u8(self.active_button.load(Ordering::Acquire));
            let (_, up_flag, data) = button_flags(btn);
            let input = [make_mouse_input(up_flag, data, None)];
            unsafe {
                let _ = SendInput(&input, std::mem::size_of::<INPUT>() as i32);
            }
        }
    }

    /// Dispatches a cached `PreparedBatch` in a single kernel transition with zero array rebuild.
    #[inline(always)]
    pub fn send_prepared_batch(
        &self,
        prepared: &mut PreparedBatch,
        button: ClickButton,
        click_count: usize,
        is_fixed: bool,
        fixed_xy: (i32, i32),
        rel_move: Option<(i32, i32)>,
    ) -> (usize, bool) {
        if let Some((dx, dy)) = rel_move.filter(|&(x, y)| !is_fixed && (x != 0 || y != 0)) {
            let count = click_count.clamp(1, 31);
            let (down_flag, up_flag, data) = button_flags(button);
            let down = make_mouse_input(down_flag, data, None);
            let up = make_mouse_input(up_flag, data, None);
            let mut buf = [down; 64];
            buf[0] = make_relative_move_input(dx, dy);
            for i in 0..count {
                buf[1 + i * 2] = down;
                buf[2 + i * 2] = up;
            }
            let total = 1 + count * 2;
            let inserted =
                unsafe { SendInput(&buf[..total], std::mem::size_of::<INPUT>() as i32) };
            if inserted == 0 {
                (0, true)
            } else {
                (((inserted as usize).saturating_sub(1)) / 2, false)
            }
        } else {
            let slice = prepared.slice_for(button, click_count, is_fixed, fixed_xy);
            let inserted = unsafe { SendInput(slice, std::mem::size_of::<INPUT>() as i32) };
            if inserted == 0 {
                (0, true)
            } else {
                ((inserted as usize) / 2, false)
            }
        }
    }

    /// Dispatches up to 32 click pairs (64 stack INPUT events) in one kernel transition.
    #[allow(dead_code)]
    #[inline(always)]
    pub fn send_atomic_batch(
        &self,
        button: ClickButton,
        click_count: usize,
        pos_mode: PositionMode,
        fixed_xy: (i32, i32),
    ) -> (usize, bool) {
        let count = click_count.clamp(1, 32);
        let fixed_opt = (pos_mode != PositionMode::Cursor).then_some(fixed_xy);
        let (down_flag, up_flag, data) = button_flags(button);
        let first_down = make_mouse_input(down_flag, data, fixed_opt);
        let down = make_mouse_input(down_flag, data, None);
        let up = make_mouse_input(up_flag, data, None);
        let mut buf = [down; 64];
        buf[0] = first_down;
        buf[1] = up;
        for i in 1..count {
            buf[i * 2] = down;
            buf[i * 2 + 1] = up;
        }
        let inserted = unsafe { SendInput(&buf[..count * 2], std::mem::size_of::<INPUT>() as i32) };
        if inserted == 0 {
            (0, true)
        } else {
            ((inserted as usize) / 2, false)
        }
    }
}

impl Drop for ButtonGuard {
    fn drop(&mut self) {
        self.ensure_released();
    }
}

#[derive(Default)]
pub struct BackgroundClickCache {
    parent_hwnd: isize,
    screen_xy: (i32, i32),
    target_hwnd: isize,
    lparam: isize,
    hits: u32,
}

#[inline]
pub fn post_background_click_cached(
    hwnd: HWND,
    button: ClickButton,
    count: usize,
    fixed_opt: Option<(i32, i32)>,
    cache: &mut BackgroundClickCache,
) -> (usize, bool) {
    const WM_XBUTTONDOWN_MSG: u32 = 0x020B;
    const WM_XBUTTONUP_MSG: u32 = 0x020C;
    let (down_msg, up_msg, down_wparam, up_wparam) = match button {
        ClickButton::Left => (WM_LBUTTONDOWN, WM_LBUTTONUP, 0x0001usize, 0usize),
        ClickButton::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP, 0x0002usize, 0usize),
        ClickButton::Middle => (WM_MBUTTONDOWN, WM_MBUTTONUP, 0x0010usize, 0usize),
        ClickButton::X1 => (
            WM_XBUTTONDOWN_MSG,
            WM_XBUTTONUP_MSG,
            (1usize << 16) | 0x0020usize,
            1usize << 16,
        ),
        ClickButton::X2 => (
            WM_XBUTTONDOWN_MSG,
            WM_XBUTTONUP_MSG,
            (2usize << 16) | 0x0040usize,
            2usize << 16,
        ),
    };
    let screen_xy = fixed_opt.unwrap_or_else(current_cursor_pos);
    let raw_parent = hwnd.0 as isize;
    let cache_valid = cache.parent_hwnd == raw_parent
        && cache.screen_xy == screen_xy
        && cache.target_hwnd != 0
        && (cache.hits & 63) != 0;

    let (target_hwnd, lparam) = if cache_valid {
        cache.hits = cache.hits.wrapping_add(1);
        (
            HWND(cache.target_hwnd as *mut std::ffi::c_void),
            LPARAM(cache.lparam),
        )
    } else {
        unsafe {
            let (sx, sy) = screen_xy;
            let mut parent_pt = POINT { x: sx, y: sy };
            let mut resolved_hwnd = hwnd;
            let mut client_pt = POINT { x: 0, y: 0 };

            if ScreenToClient(hwnd, &mut parent_pt).as_bool() {
                let child = RealChildWindowFromPoint(hwnd, parent_pt);
                if !child.is_invalid() && child != hwnd {
                    let mut child_pt = POINT { x: sx, y: sy };
                    if ScreenToClient(child, &mut child_pt).as_bool() {
                        resolved_hwnd = child;
                        client_pt = child_pt;
                    } else {
                        client_pt = parent_pt;
                    }
                } else {
                    client_pt = parent_pt;
                }
            }

            let packed =
                (((client_pt.y as u32) & 0xFFFF) << 16) | ((client_pt.x as u32) & 0xFFFF);
            let packed_lparam = packed as isize;
            cache.parent_hwnd = raw_parent;
            cache.screen_xy = screen_xy;
            cache.target_hwnd = resolved_hwnd.0 as isize;
            cache.lparam = packed_lparam;
            cache.hits = 1;
            (resolved_hwnd, LPARAM(packed_lparam))
        }
    };

    let mut posted = 0usize;
    let mut queue_full = false;
    unsafe {
        for _ in 0..count {
            if PostMessageW(target_hwnd, down_msg, WPARAM(down_wparam), lparam).is_err()
                || PostMessageW(target_hwnd, up_msg, WPARAM(up_wparam), lparam).is_err()
            {
                queue_full = true;
                break;
            }
            posted += 1;
        }
    }
    (posted, queue_full)
}

#[allow(dead_code)]
pub fn post_background_click(
    hwnd: HWND,
    button: ClickButton,
    count: usize,
    fixed_opt: Option<(i32, i32)>,
) {
    let mut cache = BackgroundClickCache::default();
    let _ = post_background_click_cached(hwnd, button, count, fixed_opt, &mut cache);
}
