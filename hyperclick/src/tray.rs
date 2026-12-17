use crate::hooks::{is_clicker_active, set_clicker_active, shutdown_hooks};
use crate::window_filter::{read_window_title, set_own_window_visible, update_own_window_rect};
use eframe::egui;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, SetForegroundWindow, ShowWindow, SW_HIDE, SW_RESTORE, SW_SHOW,
};

static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);

fn apply_native_window_icon(hwnd: HWND) {
    const IMAGE_ICON: u32 = 1;
    const LR_DEFAULTSIZE: u32 = 0x0040;
    const LR_SHARED: u32 = 0x8000;
    const LR_LOADFROMFILE: u32 = 0x0010;
    const WM_SETICON: u32 = 0x0080;
    const ICON_SMALL: usize = 0;
    const ICON_BIG: usize = 1;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryA(lp_lib_file_name: *const u8) -> isize;
        fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> *const std::ffi::c_void;
        fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
    }

    type LoadImageWFn =
        unsafe extern "system" fn(isize, *const u16, u32, i32, i32, u32) -> isize;
    type SendMessageWFn = unsafe extern "system" fn(isize, u32, usize, isize) -> isize;

    unsafe {
        let user32 = LoadLibraryA(b"user32.dll\0".as_ptr());
        if user32 == 0 {
            return;
        }
        let p_load = GetProcAddress(user32, b"LoadImageW\0".as_ptr());
        let p_send = GetProcAddress(user32, b"SendMessageW\0".as_ptr());
        if p_load.is_null() || p_send.is_null() {
            return;
        }
        let load_image = std::mem::transmute::<*const std::ffi::c_void, LoadImageWFn>(p_load);
        let send_msg = std::mem::transmute::<*const std::ffi::c_void, SendMessageWFn>(p_send);
        let hinst = GetModuleHandleW(std::ptr::null());
        let res_id = 1usize as *const u16;

        let mut h_big = load_image(
            hinst,
            res_id,
            IMAGE_ICON,
            48,
            48,
            LR_DEFAULTCOLOR_ZERO | LR_SHARED,
        );
        let mut h_small = load_image(
            hinst,
            res_id,
            IMAGE_ICON,
            16,
            16,
            LR_DEFAULTCOLOR_ZERO | LR_SHARED,
        );

        if h_big == 0 {
            h_big = load_image(hinst, res_id, IMAGE_ICON, 0, 0, LR_DEFAULTSIZE | LR_SHARED);
        }
        if h_big == 0 || h_small == 0 {
            if let Some(ico_path) = crate::config::cached_local_icon_path() {
                if ico_path.is_file() {
                    let wide: Vec<u16> = ico_path
                        .to_string_lossy()
                        .encode_utf16()
                        .chain(std::iter::once(0))
                        .collect();
                    if h_big == 0 {
                        h_big = load_image(0, wide.as_ptr(), IMAGE_ICON, 48, 48, LR_LOADFROMFILE);
                    }
                    if h_small == 0 {
                        h_small =
                            load_image(0, wide.as_ptr(), IMAGE_ICON, 16, 16, LR_LOADFROMFILE);
                    }
                }
            }
        }

        if h_big != 0 {
            let _ = send_msg(hwnd.0 as isize, WM_SETICON, ICON_BIG, h_big);
        }
        if h_small != 0 {
            let _ = send_msg(hwnd.0 as isize, WM_SETICON, ICON_SMALL, h_small);
        }
    }
}

const LR_DEFAULTCOLOR_ZERO: u32 = 0;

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
        let hwnd = HWND(found as *mut std::ffi::c_void);
        MAIN_HWND.store(found, Ordering::Release);
        update_own_window_rect(hwnd);
        apply_native_window_icon(hwnd);
    }
}

pub fn sync_own_window_bounds() {
    if let Some(hwnd) = get_main_hwnd() {
        update_own_window_rect(hwnd);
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
    set_own_window_visible(false);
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
    set_own_window_visible(true);
    if let Some(hwnd) = get_main_hwnd() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
        update_own_window_rect(hwnd);
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

fn point_in_tri(px: f32, py: f32, a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let d1 = (px - b.0) * (a.1 - b.1) - (a.0 - b.0) * (py - b.1);
    let d2 = (px - c.0) * (b.1 - c.1) - (b.0 - c.0) * (py - c.1);
    let d3 = (px - a.0) * (c.1 - a.1) - (c.0 - a.0) * (py - a.1);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

pub fn build_app_icon_rgba(size: usize, rgb: [u8; 3]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(size * size * 4);
    let inv = 1.0_f32 / (size as f32);
    let a = (0.25_f32, 0.23_f32);
    let b = (0.39_f32, 0.77_f32);
    let c = (0.51_f32, 0.55_f32);
    let d = (0.78_f32, 0.45_f32);

    for y in 0..size {
        for x in 0..size {
            let u = (x as f32 + 0.5_f32) * inv;
            let v = (y as f32 + 0.5_f32) * inv;

            let dx = (u - 0.5_f32).abs() * 2.0_f32;
            let dy = (v - 0.5_f32).abs() * 2.0_f32;
            let half = 0.90_f32;
            let rad = 0.28_f32;
            let inner = half - rad;
            let qx = (dx - inner).max(0.0_f32);
            let qy = (dy - inner).max(0.0_f32);
            let d_box = (qx * qx + qy * qy).sqrt()
                + (dx - inner).max(dy - inner).min(0.0_f32)
                - rad;

            if d_box > 0.05_f32 {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }

            let alpha = ((0.05_f32 - d_box) / 0.05_f32).clamp(0.0_f32, 1.0_f32);
            let alpha_u8 = (alpha * 255.0_f32).round() as u8;

            let left_wing = point_in_tri(u, v, a, b, c);
            let right_wing = point_in_tri(u, v, a, c, d);
            let dist_tip = ((u - a.0).powi(2) + (v - a.1).powi(2)).sqrt();
            let spark_arc = dist_tip > 0.10_f32
                && dist_tip < 0.17_f32
                && u < 0.34_f32
                && v < 0.32_f32
                && !(u > a.0 && v > a.1);

            if left_wing {
                rgba.extend_from_slice(&[244, 244, 246, alpha_u8]);
            } else if right_wing || spark_arc {
                rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], alpha_u8]);
            } else if d_box >= -0.075_f32 {
                rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], alpha_u8]);
            } else {
                rgba.extend_from_slice(&[12, 12, 16, alpha_u8]);
            }
        }
    }
    rgba
}

fn build_programmatic_icon(rgb: [u8; 3]) -> Icon {
    let size = 32usize;
    let rgba = build_app_icon_rgba(size, rgb);
    Icon::from_rgba(rgba, size as u32, size as u32).expect("valid 32x32 icon")
}

pub struct TrayController {
    tray: TrayIcon,
    idle_icon: Icon,
    active_icon: Icon,
    last_active: bool,
    last_tip_sync: Instant,
}

impl TrayController {
    pub fn init(
        ctx: egui::Context,
        hidden_in_tray: Arc<AtomicBool>,
        shutdown: Arc<AtomicBool>,
    ) -> Option<Self> {
        ensure_main_hwnd_captured();

        let menu = Menu::new();
        let toggle_item = MenuItem::new("Start / Stop Clicking", true, None);
        let show_item = MenuItem::new("Show HyperClick", true, None);
        let quit_item = MenuItem::new("Exit", true, None);
        let toggle_id = toggle_item.id().clone();
        let show_id = show_item.id().clone();
        let quit_id = quit_item.id().clone();
        let _ = menu.append(&toggle_item);
        let _ = menu.append(&show_item);
        let _ = menu.append(&quit_item);

        let idle_icon = build_programmatic_icon([34, 211, 238]);
        let active_icon = build_programmatic_icon([16, 185, 129]);

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("HyperClick (Ready)")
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
                    if event.id == toggle_id {
                        set_clicker_active(!is_clicker_active());
                    } else if event.id == show_id {
                        restore_main_window(&hidden_menu, &ctx);
                    } else if event.id == quit_id {
                        set_clicker_active(false);
                        shutdown.store(true, Ordering::Release);
                        crate::engine::wake_workers();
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
            last_tip_sync: Instant::now(),
        })
    }

    pub fn sync_status(&mut self, active: bool, live_cps: u64) {
        if active != self.last_active {
            self.last_active = active;
            self.last_tip_sync = Instant::now();
            let icon = if active {
                self.active_icon.clone()
            } else {
                self.idle_icon.clone()
            };
            let _ = self.tray.set_icon(Some(icon));
            let tip = if active {
                format!("HyperClick ACTIVE ({live_cps} CPS)")
            } else {
                "HyperClick (Ready)".to_string()
            };
            let _ = self.tray.set_tooltip(Some(&tip));
        } else if active && self.last_tip_sync.elapsed() >= Duration::from_secs(5) {
            self.last_tip_sync = Instant::now();
            let tip = format!("HyperClick ACTIVE ({live_cps} CPS)");
            let _ = self.tray.set_tooltip(Some(&tip));
        }
    }
}
