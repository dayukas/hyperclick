use crate::hooks::{set_clicker_active, shutdown_hooks};
use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

fn build_programmatic_icon() -> Icon {
    let size = 16usize;
    let mut rgba = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let border = x == 0 || y == 0 || x == size - 1 || y == size - 1;
            let cross = (x >= 6 && x <= 9 && y >= 3 && y <= 12)
                || (y >= 6 && y <= 9 && x >= 3 && x <= 12);
            if border || cross {
                rgba.extend_from_slice(&[34, 211, 238, 255]); // Electric cyan
            } else {
                rgba.extend_from_slice(&[9, 9, 11, 255]); // Pure obsidian
            }
        }
    }
    Icon::from_rgba(rgba, size as u32, size as u32).expect("valid 16x16 icon")
}

pub struct TrayController {
    _tray: TrayIcon,
}

impl TrayController {
    pub fn init(
        ctx: egui::Context,
        hidden_in_tray: Arc<AtomicBool>,
        shutdown: Arc<AtomicBool>,
    ) -> Option<Self> {
        let menu = Menu::new();
        let show_item = MenuItem::new("Show HyperClick", true, None);
        let quit_item = MenuItem::new("Exit", true, None);
        let show_id = show_item.id().clone();
        let quit_id = quit_item.id().clone();
        let _ = menu.append(&show_item);
        let _ = menu.append(&quit_item);

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("HyperClick (0% UI Idle)")
            .with_icon(build_programmatic_icon())
            .build()
            .ok()?;

        let ctx_tray = ctx.clone();
        let hidden_tray = hidden_in_tray.clone();
        std::thread::Builder::new()
            .name("hyperclick-tray-events".to_string())
            .spawn(move || {
                let rx = TrayIconEvent::receiver();
                while let Ok(event) = rx.recv() {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        ..
                    } = event
                    {
                        hidden_tray.store(false, Ordering::Release);
                        ctx_tray.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx_tray.send_viewport_cmd(egui::ViewportCommand::Focus);
                        ctx_tray.request_repaint();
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
                        hidden_menu.store(false, Ordering::Release);
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                        ctx.request_repaint();
                    } else if event.id == quit_id {
                        set_clicker_active(false);
                        shutdown.store(true, Ordering::Release);
                        hidden_menu.store(false, Ordering::Release);
                        shutdown_hooks();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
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

        Some(Self { _tray: tray })
    }
}
