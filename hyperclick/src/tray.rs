use crate::hooks::{set_clicker_active, shutdown_hooks};
use crate::window_filter::read_window_title;
use eframe::egui;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, SetForegroundWindow, ShowWindow, SW_HIDE, SW_RESTORE, SW_SHOW,
};

static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);

unsafe extern "system" fn capture_own_hwnd_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let title = read_window_title(hwnd);
    if title == "HyperClick" {
        let out = &mut *(lparam.0 as *mut isize);
        *out = hwnd.0 as isize;
        return BOOL(0);
    }
    BOOL(1)
}

pub fn ensure_main_hwnd_captured() {
    if MAIN_HWND.load(Ordering::Acquire) != 0 {
        return;
    }
    let mut found: isize = 0;
    unsafe {
        let _ = EnumThreadWindows(
            GetCurrentThreadId(),
            Some(capture_own_hwnd_proc),
            LPARAM((&mut found as *mut isize) as isize),
        );
    }
    if found != 0 {
        MAIN_HWND.store(found, Ordering::Release);
    }
}

#[inline]
fn get_main_hwnd() -> Option<HWND> {
    let raw = MAIN_HWND.load(Ordering::Acquire);
    if raw == 0 {
        None
    } else {
        Some(HWND(raw as *mut std::ffi::c_void))
    }
}

pub fn hide_main_window(hidden_in_tray: &AtomicBool, ctx: &egui::Context) {
    ensure_main_hwnd_captured();
    hidden_in_tray.store(true, Ordering::Release);
    if let Some(hwnd) = get_main_hwnd() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    } else {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }
}

pub fn restore_main_window(hidden_in_tray: &AtomicBool, ctx: &egui::Context) {
    hidden_in_tray.store(false, Ordering::Release);
    if let Some(hwnd) = get_main_hwnd() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

fn build_programmatic_icon(rgb: [u8; 3]) -> Icon {
    let size = 16usize;
    let mut rgba = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let border = x == 0 || y == 0 || x == size - 1 || y == size - 1;
            let cross = (x >= 6 && x <= 9 && y >= 3 && y <= 12)
                || (y >= 6 && y <= 9 && x >= 3 && x <= 12);
            if border || cross {
                rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            } else {
                rgba.extend_from_slice(&[9, 9, 11, 255]); // Pure obsidian
            }
        }
    }
    Icon::from_rgba(rgba, size as u32, size as u32).expect("valid 16x16 icon")
}

pub struct TrayController {
    tray: TrayIcon,
    idle_icon: Icon,
    active_icon: Icon,
    last_active: bool,
}

impl TrayController {
    pub fn init(
        ctx: egui::Context,
        hidden_in_tray: Arc<AtomicBool>,
        shutdown: Arc<AtomicBool>,
    ) -> Option<Self> {
        ensure_main_hwnd_captured();

        let menu = Menu::new();
        let show_item = MenuItem::new("Show HyperClick", true, None);
        let quit_item = MenuItem::new("Exit", true, None);
        let show_id = show_item.id().clone();
        let quit_id = quit_item.id().clone();
        let _ = menu.append(&show_item);
        let _ = menu.append(&quit_item);

        let idle_icon = build_programmatic_icon([34, 211, 238]); // Electric cyan
        let active_icon = build_programmatic_icon([16, 185, 129]); // Emerald active

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("HyperClick (Ready · 0% Idle CPU)")
            .with_icon(idle_icon.clone())
            .build()
            .ok()?;

        let ctx_tray = ctx.clone();
        let hidden_tray = hidden_in_tray.clone();
        std::thread::Builder::new()
            .name("hyperclick-tray-events".to_string())
            .spawn(move || {
                let rx = TrayIconEvent::receiver();
                while let Ok(event) = rx.recv() {
                    match event {
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                        | TrayIconEvent::DoubleClick {
                            button: MouseButton::Left,
                            ..
                        } => {
                            restore_main_window(&hidden_tray, &ctx_tray);
                        }
                        _ => {}
                    }
                }
            })
            .ok();

        let hidden_menu = hidden_in_tray;
        std::thread::Builder::new()
            .name("hyperclick-tray-menu".to_string())
            .spawn(move || {
                let rx = MenuEvent::receiver();
                while let Ok(event) = rx.recv() {
                    if event.id == show_id {
                        restore_main_window(&hidden_menu, &ctx);
                    } else if event.id == quit_id {
                        set_clicker_active(false);
                        shutdown.store(true, Ordering::Release);
                        crate::engine::wake_unlimited_worker();
                        restore_main_window(&hidden_menu, &ctx);
                        shutdown_hooks();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        ctx.request_repaint();
                        std::thread::spawn(|| {
                            std::thread::sleep(std::time::Duration::from_millis(350));
                            std::process::exit(0);
                        });
                        break;
                    }
                }
            })
            .ok();

        Some(Self {
            tray,
            idle_icon,
            active_icon,
            last_active: false,
        })
    }

    pub fn sync_status(&mut self, active: bool, live_cps: u64) {
        if active != self.last_active {
            self.last_active = active;
            let icon = if active {
                self.active_icon.clone()
            } else {
                self.idle_icon.clone()
            };
            let _ = self.tray.set_icon(Some(icon));
            let tip = if active {
                format!("HyperClick ACTIVE ({live_cps} CPS)")
            } else {
                "HyperClick (Ready · 0% Idle CPU)".to_string()
            };
            let _ = self.tray.set_tooltip(Some(&tip));
        }
    }
}
