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
fn make_mouse_input(
    flags: MOUSE_EVENT_FLAGS,
    mouse_data: u32,
    fixed_pos: Option<(i32, i32)>,
) -> INPUT {
    let (dx, dy, final_flags) = if let Some((x, y)) = fixed_pos {
        unsafe {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
            let nx = (((x - vx) as i64 * 65536) / (vw as i64)).clamp(0, 65535) as i32;
            let ny = (((y - vy) as i64 * 65536) / (vh as i64)).clamp(0, 65535) as i32;
            (
                nx,
                ny,
                flags
                    | MOUSEEVENTF_ABSOLUTE
                    | MOUSEEVENTF_MOVE
                    | MOUSEEVENTF_MOVE_NOCOALESCE
                    | MOUSEEVENTF_VIRTUALDESK,
            )
        }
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
    pub fn send_down(&self, button: ClickButton, fixed_pos: Option<(i32, i32)>) -> bool {
        self.active_button.store(button as u8, Ordering::Release);
        let (down_flag, _, data) = button_flags(button);
        let input = [make_mouse_input(down_flag, data, fixed_pos)];
        let inserted = unsafe { SendInput(&input, std::mem::size_of::<INPUT>() as i32) };
        if inserted > 0 {
            self.is_down.store(true, Ordering::Release);
            true
        } else {
            false
        }
    }

    #[inline(always)]
    pub fn send_up(&self, button: ClickButton, fixed_pos: Option<(i32, i32)>) -> bool {
        let (_, up_flag, data) = button_flags(button);
        let input = [make_mouse_input(up_flag, data, fixed_pos)];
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

    /// Dispatches up to 32 click pairs (64 stack INPUT events) in one kernel transition.
    #[inline(always)]
    pub fn send_atomic_batch(
        &self,
        button: ClickButton,
        click_count: usize,
        pos_mode: PositionMode,
        fixed_xy: (i32, i32),
    ) -> (usize, bool) {
        let count = click_count.clamp(1, 32);
        let fixed_opt = (pos_mode == PositionMode::Fixed).then_some(fixed_xy);
        let (down_flag, up_flag, data) = button_flags(button);
        // Move once on the first event of the batch; remaining pairs stay stationary in-place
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

pub fn post_background_click(
    hwnd: HWND,
    button: ClickButton,
    count: usize,
    fixed_opt: Option<(i32, i32)>,
) {
    let (down_msg, up_msg, mk_wparam) = match button {
        ClickButton::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP, 0x0002usize),
        ClickButton::Middle => (WM_MBUTTONDOWN, WM_MBUTTONUP, 0x0010usize),
        _ => (WM_LBUTTONDOWN, WM_LBUTTONUP, 0x0001usize),
    };
    unsafe {
        let (sx, sy) = fixed_opt.unwrap_or_else(current_cursor_pos);
        let mut parent_pt = POINT { x: sx, y: sy };
        let mut target_hwnd = hwnd;
        let mut client_pt = POINT { x: 0, y: 0 };

        if ScreenToClient(hwnd, &mut parent_pt).as_bool() {
            let child = RealChildWindowFromPoint(hwnd, parent_pt);
            if !child.is_invalid() && child != hwnd {
                let mut child_pt = POINT { x: sx, y: sy };
                if ScreenToClient(child, &mut child_pt).as_bool() {
                    target_hwnd = child;
                    client_pt = child_pt;
                } else {
                    client_pt = parent_pt;
                }
            } else {
                client_pt = parent_pt;
            }
        }

        let packed = (((client_pt.y as u32) & 0xFFFF) << 16) | ((client_pt.x as u32) & 0xFFFF);
        let lparam = LPARAM(packed as isize);
        for _ in 0..count {
            let _ = PostMessageW(target_hwnd, down_msg, WPARAM(mk_wparam), lparam);
            let _ = PostMessageW(target_hwnd, up_msg, WPARAM(0), lparam);
        }
    }
}
