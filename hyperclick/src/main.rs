#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod engine;
mod hooks;
mod injector;
mod timer;
mod tray;
mod ui;
mod window_filter;

use config::{
    cleanup_old_update_binary, default_config_path, set_app_user_model_id, spawn_shortcut_sync,
    uninstall_windows_integration, AtomicEngineConfig, HyperClickConfig,
};
use engine::{spawn_engine_thread, EngineTelemetry};
use hooks::spawn_hook_thread;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use timer::init_process_precision;
use ui::HyperClickApp;

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a.eq_ignore_ascii_case("--uninstall")) {
        uninstall_windows_integration();
        return Ok(());
    }

    init_process_precision();
    set_app_user_model_id();
    cleanup_old_update_binary();
    let cfg_path = default_config_path();
    let config = HyperClickConfig::load_or_default(&cfg_path);
    spawn_shortcut_sync(config.auto_desktop_shortcut, false);

    spawn_hook_thread(
        config.hotkey_vk,
        config.hotkey_is_mouse,
        config.trigger_mode,
        config.esc_failsafe,
        config.button.vk_code(),
    );

    let atomic_cfg = Arc::new(AtomicEngineConfig::from_config(&config));
    let shutdown = Arc::new(AtomicBool::new(false));
    let telemetry = Arc::new(EngineTelemetry::default());
    spawn_engine_thread(atomic_cfg.clone(), shutdown.clone(), telemetry.clone());

    let icon_rgba = tray::build_app_icon_rgba(64, [34, 211, 238]);
    let native_options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([540.0_f32, 740.0_f32])
            .with_min_inner_size([500.0_f32, 650.0_f32])
            .with_icon(eframe::egui::IconData {
                rgba: icon_rgba,
                width: 64,
                height: 64,
            })
            .with_resizable(true),
        vsync: false,
        ..Default::default()
    };

    eframe::run_native(
        "HyperClick",
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(HyperClickApp::new(
                cc,
                config,
                atomic_cfg,
                telemetry,
                shutdown,
            )))
        }),
    )
}
