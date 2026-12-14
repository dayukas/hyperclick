use crate::config::{
    find_git_repo_root, parse_github_repo, resolve_crate_dir, set_run_on_startup,
    AtomicEngineConfig, ClickButton, ClickMode, ClickType, HyperClickConfig, PositionMode,
    TriggerMode,
};
use crate::engine::EngineTelemetry;
use crate::hooks::{
    begin_coord_pick, begin_hotkey_capture, is_clicker_active, poll_captured_hotkey,
    poll_picked_coord, set_clicker_active, shutdown_hooks, update_hook_binding,
};
use crate::tray::TrayController;
use crate::window_filter::{enumerate_open_apps, OpenAppEntry};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct HyperClickApp {
    config: HyperClickConfig,
    atomic_cfg: Arc<AtomicEngineConfig>,
    telemetry: Arc<EngineTelemetry>,
    shutdown: Arc<AtomicBool>,
    hidden_in_tray: Arc<AtomicBool>,
    _tray: Option<TrayController>,
    capturing_hotkey: bool,
    picking_coord: bool,
    show_choose_apps: bool,
    show_click_mode: bool,
    show_updates: bool,
    github_token: String,
    local_exe_path: String,
    available_release_tag: Arc<Mutex<Option<String>>>,
    update_in_progress: Arc<AtomicBool>,
    update_status: Arc<Mutex<String>>,
    open_apps_cache: Vec<OpenAppEntry>,
}

impl HyperClickApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: HyperClickConfig,
        atomic_cfg: Arc<AtomicEngineConfig>,
        telemetry: Arc<EngineTelemetry>,
        shutdown: Arc<AtomicBool>,
    ) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.extreme_bg_color = Color32::from_rgb(9, 9, 11);
        visuals.panel_fill = Color32::from_rgb(9, 9, 11);
        visuals.window_fill = Color32::from_rgb(17, 17, 20);
        visuals.faint_bg_color = Color32::from_rgb(20, 20, 24);
        visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(17, 17, 20);
        visuals.widgets.noninteractive.bg_stroke =
            Stroke::new(1.0_f32, Color32::from_rgb(39, 39, 42));
        visuals.widgets.noninteractive.fg_stroke =
            Stroke::new(1.0_f32, Color32::from_rgb(161, 161, 170));
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(24, 24, 27);
        visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(24, 24, 27);
        visuals.widgets.inactive.bg_stroke =
            Stroke::new(1.0_f32, Color32::from_rgb(45, 45, 52));
        visuals.widgets.inactive.fg_stroke =
            Stroke::new(1.0_f32, Color32::from_rgb(228, 228, 231));
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(34, 34, 42);
        visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(34, 34, 42);
        visuals.widgets.hovered.bg_stroke =
            Stroke::new(1.0_f32, Color32::from_rgb(34, 211, 238));
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, Color32::WHITE);
        visuals.widgets.active.bg_fill = Color32::from_rgb(8, 51, 68);
        visuals.widgets.active.weak_bg_fill = Color32::from_rgb(8, 51, 68);
        visuals.widgets.active.bg_stroke =
            Stroke::new(1.0_f32, Color32::from_rgb(34, 211, 238));
        visuals.selection.bg_fill = Color32::from_rgb(6, 182, 212);
        visuals.selection.stroke = Stroke::new(1.2_f32, Color32::from_rgb(9, 9, 11));
        cc.egui_ctx.set_visuals(visuals);

        cc.egui_ctx.style_mut(|style| {
            style.spacing.item_spacing = Vec2::new(8.0_f32, 6.0_f32);
            style.spacing.button_padding = Vec2::new(9.0_f32, 4.0_f32);
            style.spacing.slider_width = 210.0_f32;
        });

        if config.always_on_top {
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        }

        let hidden_in_tray = Arc::new(AtomicBool::new(false));
        let tray = TrayController::init(cc.egui_ctx.clone(), hidden_in_tray.clone(), shutdown.clone());

        Self {
            config,
            atomic_cfg,
            telemetry,
            shutdown,
            hidden_in_tray,
            _tray: tray,
            capturing_hotkey: false,
            picking_coord: false,
            show_choose_apps: false,
            show_click_mode: false,
            show_updates: false,
            github_token: String::new(),
            local_exe_path: String::new(),
            available_release_tag: Arc::new(Mutex::new(None)),
            update_in_progress: Arc::new(AtomicBool::new(false)),
            update_status: Arc::new(Mutex::new(String::new())),
            open_apps_cache: Vec::new(),
        }
    }

    fn trigger_clean_exit(&mut self, ctx: &egui::Context) {
        set_clicker_active(false);
        self.shutdown.store(true, Ordering::Release);
        self.hidden_in_tray.store(false, Ordering::Release);
        shutdown_hooks();
        self._tray = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn start_local_rebuild(
        source_dir: String,
        run_git_pull: bool,
        in_progress: Arc<AtomicBool>,
        status: Arc<Mutex<String>>,
        shutdown: Arc<AtomicBool>,
        ctx: egui::Context,
    ) {
        if in_progress.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Ok(mut s) = status.lock() {
            *s = if run_git_pull {
                "Running git pull --ff-only...".to_string()
            } else {
                "Building updated hyperclick.exe with cargo...".to_string()
            };
        }
        std::thread::spawn(move || {
            let input_dir = PathBuf::from(source_dir.trim().trim_matches('"'));
            let Some(crate_dir) = resolve_crate_dir(&input_dir) else {
                if let Ok(mut s) = status.lock() {
                    *s = "Cargo.toml not found in source folder or hyperclick/ subfolder."
                        .to_string();
                }
                in_progress.store(false, Ordering::Release);
                ctx.request_repaint();
                return;
            };

            if run_git_pull {
                let Some(git_root) = find_git_repo_root(&crate_dir) else {
                    if let Ok(mut s) = status.lock() {
                        *s = "No .git repository found in source folder or parent folders."
                            .to_string();
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                    return;
                };
                match Command::new("git")
                    .args(["pull", "--ff-only"])
                    .current_dir(&git_root)
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                {
                    Ok(o) if o.status.success() => {
                        if let Ok(mut s) = status.lock() {
                            *s = "git pull complete. Running cargo build --release in hyperclick/..."
                                .to_string();
                        }
                        ctx.request_repaint();
                    }
                    Ok(o) => {
                        let err_tail = String::from_utf8_lossy(&o.stderr)
                            .lines()
                            .last()
                            .unwrap_or("git pull failed")
                            .to_string();
                        if let Ok(mut s) = status.lock() {
                            *s = format!("git pull error: {err_tail}");
                        }
                        in_progress.store(false, Ordering::Release);
                        ctx.request_repaint();
                        return;
                    }
                    Err(e) => {
                        if let Ok(mut s) = status.lock() {
                            *s = format!("Could not run git: {e}");
                        }
                        in_progress.store(false, Ordering::Release);
                        ctx.request_repaint();
                        return;
                    }
                }
            }

            let current_exe = match std::env::current_exe() {
                Ok(p) => p,
                Err(e) => {
                    if let Ok(mut s) = status.lock() {
                        *s = format!("Cannot locate running executable: {e}");
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                    return;
                }
            };
            let built_exe = crate_dir.join("target").join("release").join("hyperclick.exe");
            let old_exe = current_exe.with_file_name("hyperclick.old.exe");
            let _ = std::fs::remove_file(&old_exe);

            let same_exe = current_exe == built_exe
                || matches!(
                    (std::fs::canonicalize(&current_exe), std::fs::canonicalize(&built_exe)),
                    (Ok(a), Ok(b)) if a == b
                );
            if same_exe {
                if let Err(e) = std::fs::rename(&current_exe, &old_exe) {
                    if let Ok(mut s) = status.lock() {
                        *s = format!("Failed to stage current exe: {e}");
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                    return;
                }
            }

            let out = Command::new("cargo")
                .arg("build")
                .arg("--release")
                .current_dir(&crate_dir)
                .creation_flags(CREATE_NO_WINDOW)
                .output();

            match out {
                Ok(o) if o.status.success() && built_exe.is_file() => {
                    if !same_exe {
                        if let Err(e) = std::fs::rename(&current_exe, &old_exe) {
                            if let Ok(mut s) = status.lock() {
                                *s = format!("Build OK, failed to swap running exe: {e}");
                            }
                            in_progress.store(false, Ordering::Release);
                            ctx.request_repaint();
                            return;
                        }
                        if let Err(e) = std::fs::copy(&built_exe, &current_exe) {
                            let _ = std::fs::rename(&old_exe, &current_exe);
                            if let Ok(mut s) = status.lock() {
                                *s = format!("Build OK, failed to copy new exe: {e}");
                            }
                            in_progress.store(false, Ordering::Release);
                            ctx.request_repaint();
                            return;
                        }
                    }
                    let launch_target = if same_exe { &built_exe } else { &current_exe };
                    if let Err(e) = Command::new(launch_target).spawn() {
                        if let Ok(mut s) = status.lock() {
                            *s = format!("Updated binary ready, relaunch failed: {e}");
                        }
                        in_progress.store(false, Ordering::Release);
                        ctx.request_repaint();
                        return;
                    }
                    shutdown.store(true, Ordering::Release);
                    set_clicker_active(false);
                    shutdown_hooks();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    ctx.request_repaint();
                }
                Ok(o) => {
                    if same_exe && old_exe.exists() && !current_exe.exists() {
                        let _ = std::fs::rename(&old_exe, &current_exe);
                    }
                    let err_tail = String::from_utf8_lossy(&o.stderr)
                        .lines()
                        .last()
                        .unwrap_or("cargo build failed")
                        .to_string();
                    if let Ok(mut s) = status.lock() {
                        *s = format!("Build error: {err_tail}");
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                }
                Err(e) => {
                    if same_exe && old_exe.exists() && !current_exe.exists() {
                        let _ = std::fs::rename(&old_exe, &current_exe);
                    }
                    if let Ok(mut s) = status.lock() {
                        *s = format!("Could not run cargo: {e}");
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                }
            }
        });
    }

    fn start_github_release_action(
        github_repo: String,
        token: String,
        install_now: bool,
        in_progress: Arc<AtomicBool>,
        available_tag: Arc<Mutex<Option<String>>>,
        status: Arc<Mutex<String>>,
        shutdown: Arc<AtomicBool>,
        ctx: egui::Context,
    ) {
        if in_progress.swap(true, Ordering::AcqRel) {
            return;
        }
        let Some((owner, repo)) = parse_github_repo(&github_repo) else {
            if let Ok(mut s) = status.lock() {
                *s = "Enter GitHub repo as owner/repo (e.g. dayukas/hyperclick).".to_string();
            }
            in_progress.store(false, Ordering::Release);
            return;
        };
        if let Ok(mut s) = status.lock() {
            *s = if install_now {
                format!("Downloading latest release from {owner}/{repo}...")
            } else {
                format!("Checking GitHub Releases on {owner}/{repo}...")
            };
        }
        std::thread::spawn(move || {
            let mut builder = self_update::backends::github::Update::configure();
            builder
                .repo_owner(&owner)
                .repo_name(&repo)
                .bin_name("hyperclick.exe")
                .target("x86_64-pc-windows-msvc")
                .current_version(self_update::cargo_crate_version!())
                .no_confirm(true)
                .show_download_progress(false)
                .show_output(false);
            let clean_tok = token.trim();
            if !clean_tok.is_empty() {
                builder.auth_token(clean_tok);
            } else if let Ok(env_tok) = std::env::var("GITHUB_TOKEN") {
                if !env_tok.trim().is_empty() {
                    builder.auth_token(env_tok.trim());
                }
            }

            let updater = match builder.build() {
                Ok(u) => u,
                Err(e) => {
                    if let Ok(mut s) = status.lock() {
                        *s = format!("GitHub updater config error: {e}");
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                    return;
                }
            };

            if !install_now {
                match updater.get_latest_release() {
                    Ok(rel) => {
                        let current = self_update::cargo_crate_version!();
                        let newer = self_update::version::bump_is_greater(current, &rel.version)
                            .unwrap_or(rel.version != current);
                        if newer {
                            if let Ok(mut t) = available_tag.lock() {
                                *t = Some(rel.version.clone());
                            }
                            if let Ok(mut s) = status.lock() {
                                *s = format!("Update available: v{} (current v{current})", rel.version);
                            }
                        } else {
                            if let Ok(mut t) = available_tag.lock() {
                                *t = None;
                            }
                            if let Ok(mut s) = status.lock() {
                                *s = format!("Up to date (v{current}).");
                            }
                        }
                    }
                    Err(e) => {
                        if let Ok(mut s) = status.lock() {
                            *s = format!("Release check failed: {e}");
                        }
                    }
                }
                in_progress.store(false, Ordering::Release);
                ctx.request_repaint();
                return;
            }

            match updater.update() {
                Ok(st) if st.updated() => {
                    if let Ok(mut s) = status.lock() {
                        *s = format!("Updated to v{}, relaunching...", st.version());
                    }
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = Command::new(exe).spawn();
                    }
                    shutdown.store(true, Ordering::Release);
                    set_clicker_active(false);
                    shutdown_hooks();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    ctx.request_repaint();
                }
                Ok(st) => {
                    if let Ok(mut s) = status.lock() {
                        *s = format!("Already on latest release (v{}).", st.version());
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                }
                Err(e) => {
                    if let Ok(mut s) = status.lock() {
                        *s = format!("GitHub update failed: {e}");
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                }
            }
        });
    }

    fn apply_local_exe_swap(
        new_exe_path: String,
        status: Arc<Mutex<String>>,
        shutdown: Arc<AtomicBool>,
        ctx: egui::Context,
    ) {
        let src = PathBuf::from(new_exe_path.trim().trim_matches('"'));
        if !src.is_file() {
            if let Ok(mut s) = status.lock() {
                *s = "Target .exe file not found.".to_string();
            }
            return;
        }
        let Ok(current_exe) = std::env::current_exe() else {
            return;
        };
        let old_exe = current_exe.with_file_name("hyperclick.old.exe");
        let _ = std::fs::remove_file(&old_exe);
        if let Err(e) = std::fs::rename(&current_exe, &old_exe) {
            if let Ok(mut s) = status.lock() {
                *s = format!("Failed to stage old exe: {e}");
            }
            return;
        }
        if let Err(e) = std::fs::copy(&src, &current_exe) {
            let _ = std::fs::rename(&old_exe, &current_exe);
            if let Ok(mut s) = status.lock() {
                *s = format!("Failed to copy new exe: {e}");
            }
            return;
        }
        if Command::new(&current_exe).spawn().is_ok() {
            shutdown.store(true, Ordering::Release);
            set_clicker_active(false);
            shutdown_hooks();
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
        }
    }

    fn draw_interactive_mouse(ui: &mut egui::Ui, selected: &mut ClickButton) -> bool {
        let mut changed = false;
        let desired_size = Vec2::new(134.0_f32, 162.0_f32);
        let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());
        let painter = ui.painter_at(rect);

        let shell_bg = Color32::from_rgb(9, 9, 11);
        let shell_stroke = Stroke::new(1.4_f32, Color32::from_rgb(45, 45, 52));
        let active_fill = Color32::from_rgb(6, 182, 212);
        let active_stroke = Stroke::new(1.4_f32, Color32::from_rgb(103, 232, 249));
        let idle_fill = Color32::from_rgb(20, 20, 24);
        let idle_stroke = Stroke::new(1.2_f32, Color32::from_rgb(52, 52, 60));

        let body = rect.shrink2(Vec2::new(8.0_f32, 2.0_f32));
        painter.rect_filled(body, 38.0_f32, shell_bg);
        painter.rect_stroke(body, 38.0_f32, shell_stroke);

        let left_rect = Rect::from_min_max(
            Pos2::new(body.left() + 6.0_f32, body.top() + 7.0_f32),
            Pos2::new(body.center().x - 10.0_f32, body.top() + 66.0_f32),
        );
        let mid_rect = Rect::from_min_max(
            Pos2::new(body.center().x - 8.0_f32, body.top() + 14.0_f32),
            Pos2::new(body.center().x + 8.0_f32, body.top() + 56.0_f32),
        );
        let right_rect = Rect::from_min_max(
            Pos2::new(body.center().x + 10.0_f32, body.top() + 7.0_f32),
            Pos2::new(body.right() - 6.0_f32, body.top() + 66.0_f32),
        );
        let x2_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 1.0_f32, body.top() + 68.0_f32),
            Pos2::new(rect.left() + 14.0_f32, body.top() + 92.0_f32),
        );
        let x1_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 1.0_f32, body.top() + 96.0_f32),
            Pos2::new(rect.left() + 14.0_f32, body.top() + 120.0_f32),
        );

        painter.line_segment(
            [
                Pos2::new(body.left() + 5.0_f32, body.top() + 71.0_f32),
                Pos2::new(body.right() - 5.0_f32, body.top() + 71.0_f32),
            ],
            Stroke::new(1.0_f32, Color32::from_rgb(39, 39, 42)),
        );

        let regions = [
            (left_rect, ClickButton::Left, 16.0_f32, "L"),
            (mid_rect, ClickButton::Middle, 6.0_f32, "M"),
            (right_rect, ClickButton::Right, 16.0_f32, "R"),
            (x2_rect, ClickButton::X2, 3.0_f32, "2"),
            (x1_rect, ClickButton::X1, 3.0_f32, "1"),
        ];

        for (r, btn, rounding, label) in regions {
            let is_sel = *selected == btn;
            painter.rect_filled(r, rounding, if is_sel { active_fill } else { idle_fill });
            painter.rect_stroke(r, rounding, if is_sel { active_stroke } else { idle_stroke });
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::monospace(10.0_f32),
                if is_sel {
                    Color32::from_rgb(9, 9, 11)
                } else {
                    Color32::from_rgb(161, 161, 170)
                },
            );
            if response.clicked() {
                if let Some(pos) = response.interact_pointer_pos() {
                    if r.contains(pos) {
                        *selected = btn;
                        changed = true;
                    }
                }
            }
        }
        changed
    }
}

impl eframe::App for HyperClickApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.shutdown.load(Ordering::Acquire) {
            self.trigger_clean_exit(ctx);
            return;
        }

        // Only hide to tray on window X if the user explicitly enabled "Close X -> Tray"
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.config.minimize_to_tray {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.hidden_in_tray.store(true, Ordering::Release);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                return;
            }
            self.trigger_clean_exit(ctx);
            return;
        }

        if self.hidden_in_tray.load(Ordering::Acquire)
            || ctx.input(|i| i.viewport().minimized.unwrap_or(false))
        {
            return;
        }

        let mut changed = false;

        if self.capturing_hotkey {
            if let Some((vk, is_mouse, label)) = poll_captured_hotkey() {
                self.config.hotkey_vk = vk;
                self.config.hotkey_is_mouse = is_mouse;
                self.config.hotkey_label = label;
                self.capturing_hotkey = false;
                changed = true;
            }
        }

        if self.picking_coord {
            if let Some((px, py)) = poll_picked_coord() {
                self.config.fixed_x = px;
                self.config.fixed_y = py;
                self.config.position_mode = PositionMode::Fixed;
                self.picking_coord = false;
                changed = true;
            }
        }

        let active = is_clicker_active();
        let live_cps = self.telemetry.live_cps.0.load(Ordering::Relaxed);
        let total_clicks = self.telemetry.total_clicks.0.load(Ordering::Relaxed);
        let uipi_blocked = self.telemetry.uipi_blocked.0.load(Ordering::Relaxed);
        let (click_us, wait_us) = self.config.click_wait_us();

        let card_frame = egui::Frame::none()
            .fill(Color32::from_rgb(17, 17, 20))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(39, 39, 42)))
            .rounding(8.0_f32)
            .inner_margin(10.0_f32);

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(
                    egui::RichText::new("HyperClick")
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let btn_label = if active {
                        if self.config.esc_failsafe {
                            "STOP (Esc)"
                        } else {
                            "STOP"
                        }
                    } else {
                        "START"
                    };
                    let btn_fill = if active {
                        Color32::from_rgb(225, 29, 72)
                    } else {
                        Color32::from_rgb(34, 211, 238)
                    };
                    let btn_text = if active {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(9, 9, 11)
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(btn_label).strong().color(btn_text),
                            )
                            .fill(btn_fill)
                            .min_size(Vec2::new(76.0_f32, 26.0_f32)),
                        )
                        .clicked()
                    {
                        set_clicker_active(!active);
                    }
                    ui.label(
                        egui::RichText::new(format!("{live_cps} CPS · {total_clicks} clicks"))
                            .monospace()
                            .color(if active {
                                Color32::from_rgb(34, 211, 238)
                            } else {
                                Color32::from_rgb(161, 161, 170)
                            }),
                    );
                });
            });
            if uipi_blocked {
                ui.colored_label(
                    Color32::from_rgb(244, 63, 94),
                    "UIPI blocked: run HyperClick as Administrator to click elevated apps.",
                );
            }
            ui.add_space(6.0_f32);

            // 1. Activation
            card_frame.show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("01. Activation").strong().color(Color32::WHITE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let apps_label = if self.config.selected_apps.is_empty() {
                            "Choose Apps".to_string()
                        } else {
                            format!("Apps ({})", self.config.selected_apps.len())
                        };
                        if ui.button(apps_label).clicked() {
                            self.open_apps_cache = enumerate_open_apps();
                            self.show_choose_apps = true;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    let select_label = if self.capturing_hotkey {
                        "Press key or mouse...".to_string()
                    } else {
                        format!("Hotkey: {}", self.config.hotkey_label)
                    };
                    if ui.button(select_label).clicked() {
                        self.capturing_hotkey = true;
                        begin_hotkey_capture();
                    }
                    changed |= ui.radio_value(&mut self.config.trigger_mode, TriggerMode::Hold, "Hold").changed();
                    changed |= ui.radio_value(&mut self.config.trigger_mode, TriggerMode::Toggle, "Toggle").changed();
                });
                ui.horizontal(|ui| {
                    changed |= ui
                        .checkbox(&mut self.config.esc_failsafe, "Esc Fail-Safe")
                        .changed();
                    changed |= ui
                        .checkbox(&mut self.config.corner_failsafe, "Corner (0,0) Fail-Safe")
                        .changed();
                    changed |= ui
                        .checkbox(&mut self.config.sound_feedback, "Sound Cue")
                        .changed();
                });
            });
            ui.add_space(6.0_f32);

            // 2. Clicks
            card_frame.show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("02. Clicks").strong().color(Color32::WHITE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Mode").clicked() {
                            self.show_click_mode = !self.show_click_mode;
                        }
                        changed |= ui.radio_value(&mut self.config.click_type, ClickType::Hold, "Hold").changed();
                        changed |= ui.radio_value(&mut self.config.click_type, ClickType::Double, "Double").changed();
                        changed |= ui.radio_value(&mut self.config.click_type, ClickType::Single, "Single").changed();
                    });
                });
                ui.horizontal(|ui| {
                    changed |= Self::draw_interactive_mouse(ui, &mut self.config.button);
                    ui.add_space(6.0_f32);
                    ui.vertical(|ui| {
                        changed |= ui.radio_value(&mut self.config.button, ClickButton::Left, "Left Button").changed();
                        changed |= ui.radio_value(&mut self.config.button, ClickButton::Middle, "Middle Button").changed();
                        changed |= ui.radio_value(&mut self.config.button, ClickButton::Right, "Right Button").changed();
                        changed |= ui.radio_value(&mut self.config.button, ClickButton::X1, "Side X1").changed();
                        changed |= ui.radio_value(&mut self.config.button, ClickButton::X2, "Side X2").changed();
                        if self.show_click_mode {
                            ui.separator();
                            ui.horizontal(|ui| {
                                changed |= ui.radio_value(&mut self.config.position_mode, PositionMode::Cursor, "Cursor").changed();
                                changed |= ui.radio_value(&mut self.config.position_mode, PositionMode::Fixed, "Fixed").changed();
                                let pick_lbl = if self.picking_coord { "Click..." } else { "Pick X/Y" };
                                if ui.button(pick_lbl).clicked() {
                                    self.picking_coord = true;
                                    begin_coord_pick();
                                }
                            });
                            if self.config.position_mode == PositionMode::Fixed {
                                ui.horizontal(|ui| {
                                    ui.label("X:");
                                    changed |= ui.add(egui::DragValue::new(&mut self.config.fixed_x)).changed();
                                    ui.label("Y:");
                                    changed |= ui.add(egui::DragValue::new(&mut self.config.fixed_y)).changed();
                                });
                            }
                            let mut bg_mode = self.config.mode == ClickMode::BackgroundHwnd;
                            if ui.checkbox(&mut bg_mode, "PostMessageW (Background)").changed() {
                                self.config.mode = if bg_mode {
                                    ClickMode::BackgroundHwnd
                                } else if self.config.unlimited_anti_freeze {
                                    ClickMode::MaxAntiFreeze
                                } else {
                                    ClickMode::TargetCps
                                };
                                changed = true;
                            }
                            if bg_mode {
                                changed |= ui.text_edit_singleline(&mut self.config.target_hwnd_title).changed();
                            }
                        }
                    });
                });
            });
            ui.add_space(6.0_f32);

            // 3. Click Rate
            card_frame.show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("03. Click Rate").strong().color(Color32::WHITE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let rate_badge = if self.config.unlimited_anti_freeze
                            || self.config.mode == ClickMode::MaxAntiFreeze
                        {
                            format!("UNLIMITED · {}x BATCH", self.config.batch_size.clamp(4, 16))
                        } else {
                            format!("{} CPS", self.config.target_cps)
                        };
                        ui.label(
                            egui::RichText::new(rate_badge)
                                .monospace()
                                .color(Color32::from_rgb(34, 211, 238)),
                        );
                    });
                });
                ui.horizontal(|ui| {
                    ui.label("CPS:");
                    if ui
                        .add(egui::DragValue::new(&mut self.config.target_cps).range(1..=10000))
                        .changed()
                    {
                        self.config.unlimited_anti_freeze = false;
                        if self.config.mode == ClickMode::MaxAntiFreeze {
                            self.config.mode = ClickMode::TargetCps;
                        }
                        changed = true;
                    }
                    for preset in [20u32, 100, 500, 1000, 3000] {
                        let is_selected = !self.config.unlimited_anti_freeze
                            && self.config.mode != ClickMode::MaxAntiFreeze
                            && self.config.target_cps == preset;
                        let mut btn = egui::Button::new(format!("{preset}"));
                        if is_selected {
                            btn = btn.fill(Color32::from_rgb(8, 51, 68));
                        }
                        if ui.add(btn).clicked() {
                            self.config.target_cps = preset;
                            self.config.unlimited_anti_freeze = false;
                            if self.config.mode == ClickMode::MaxAntiFreeze {
                                self.config.mode = ClickMode::TargetCps;
                            }
                            changed = true;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui
                        .checkbox(&mut self.config.unlimited_anti_freeze, "Unlimited (Anti-Freeze)")
                        .changed()
                    {
                        if self.config.mode != ClickMode::BackgroundHwnd {
                            self.config.mode = if self.config.unlimited_anti_freeze {
                                ClickMode::MaxAntiFreeze
                            } else {
                                ClickMode::TargetCps
                            };
                        }
                        changed = true;
                    }
                    changed |= ui
                        .checkbox(&mut self.config.gaussian_jitter_enabled, "Random (Gaussian Jitter)")
                        .changed();
                });
                changed |= ui
                    .add(egui::Slider::new(&mut self.config.duty_cycle_pct, 1..=99).text("Click Duty Cycle %"))
                    .changed();
                ui.label(
                    egui::RichText::new(format!("Click / Wait: {click_us:.1} µs / {wait_us:.1} µs"))
                        .monospace()
                        .color(Color32::from_rgb(34, 211, 238)),
                );
            });
            ui.add_space(6.0_f32);

            // 4. Limits & Tray
            card_frame.show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("04. Limits & Tray").strong().color(Color32::WHITE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new("Zero Telemetry")
                                .small()
                                .color(Color32::from_rgb(16, 185, 129)),
                        );
                    });
                });
                ui.horizontal(|ui| {
                    changed |= ui
                        .checkbox(&mut self.config.click_limit_enabled, "Enable Click Limit")
                        .changed();
                    changed |= ui
                        .add(egui::DragValue::new(&mut self.config.click_limit_count).range(1..=1_000_000))
                        .changed();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.checkbox(&mut self.config.always_on_top, "Always on Top").changed() {
                            let level = if self.config.always_on_top {
                                egui::WindowLevel::AlwaysOnTop
                            } else {
                                egui::WindowLevel::Normal
                            };
                            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
                            changed = true;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    if ui
                        .checkbox(&mut self.config.run_on_startup, "Autostart with Windows")
                        .changed()
                    {
                        set_run_on_startup(self.config.run_on_startup);
                        changed = true;
                    }
                    changed |= ui
                        .checkbox(&mut self.config.minimize_to_tray, "Close X -> Tray")
                        .changed();
                });
                ui.horizontal(|ui| {
                    if ui.button(concat!("Updates (v", env!("CARGO_PKG_VERSION"), ")")).clicked() {
                        self.show_updates = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("Exit").color(Color32::from_rgb(251, 113, 133)),
                                )
                                .min_size(Vec2::new(54.0_f32, 22.0_f32)),
                            )
                            .clicked()
                        {
                            self.trigger_clean_exit(ctx);
                        }
                        if ui.button("Minimize to Tray").clicked() {
                            self.hidden_in_tray.store(true, Ordering::Release);
                            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                        }
                    });
                });
            });
        });

        if self.show_choose_apps {
            egui::Window::new("Choose Apps")
                .open(&mut self.show_choose_apps)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().max_height(240.0_f32).show(ui, |ui| {
                        for app in &self.open_apps_cache {
                            let mut selected = self.config.selected_apps.contains(&app.display_label);
                            if ui.checkbox(&mut selected, &app.display_label).changed() {
                                if selected {
                                    self.config.selected_apps.push(app.display_label.clone());
                                } else {
                                    self.config.selected_apps.retain(|t| t != &app.display_label);
                                }
                                self.config.window_filter_enabled = !self.config.selected_apps.is_empty();
                                changed = true;
                            }
                        }
                    });
                });
        }

        if self.show_updates {
            egui::Window::new("Updates (GitHub / Local)")
                .open(&mut self.show_updates)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.set_min_width(380.0_f32);
                    let busy = self.update_in_progress.load(Ordering::Acquire);
                    ui.label(
                        egui::RichText::new(concat!(
                            "v",
                            env!("CARGO_PKG_VERSION"),
                            " · Zero background network calls (on-demand only)"
                        ))
                        .small()
                        .color(Color32::from_rgb(161, 161, 170)),
                    );
                    ui.add_space(4.0_f32);

                    ui.label(egui::RichText::new("1. GitHub Releases (self_update, no Rust needed)").strong());
                    ui.horizontal(|ui| {
                        ui.label("Repo:");
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(&mut self.config.github_repo)
                                    .hint_text("dayukas/hyperclick"),
                            )
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label("Token:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.github_token)
                                .password(true)
                                .hint_text("Optional PAT for private repo (not saved)"),
                        );
                    });
                    let pending_tag = self
                        .available_release_tag
                        .lock()
                        .ok()
                        .and_then(|t| t.clone());
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!busy, egui::Button::new("Check for Updates"))
                            .clicked()
                        {
                            Self::start_github_release_action(
                                self.config.github_repo.clone(),
                                self.github_token.clone(),
                                false,
                                self.update_in_progress.clone(),
                                self.available_release_tag.clone(),
                                self.update_status.clone(),
                                self.shutdown.clone(),
                                ctx.clone(),
                            );
                        }
                        let install_lbl = match &pending_tag {
                            Some(tag) => format!("Install v{tag}"),
                            None => "Download & Install Release".to_string(),
                        };
                        if ui
                            .add_enabled(!busy, egui::Button::new(install_lbl))
                            .clicked()
                        {
                            Self::start_github_release_action(
                                self.config.github_repo.clone(),
                                self.github_token.clone(),
                                true,
                                self.update_in_progress.clone(),
                                self.available_release_tag.clone(),
                                self.update_status.clone(),
                                self.shutdown.clone(),
                                ctx.clone(),
                            );
                        }
                    });

                    ui.separator();
                    ui.label(egui::RichText::new("2. Git Repo (git pull + cargo build --release)").strong());
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.config.source_dir)
                                .hint_text(r"C:\path\to\hyperclick"),
                        )
                        .changed();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!busy, egui::Button::new("Git Pull & Rebuild"))
                            .clicked()
                        {
                            let _ = self.config.save_toml("hyperclick.toml");
                            Self::start_local_rebuild(
                                self.config.source_dir.clone(),
                                true,
                                self.update_in_progress.clone(),
                                self.update_status.clone(),
                                self.shutdown.clone(),
                                ctx.clone(),
                            );
                        }
                        if ui
                            .add_enabled(!busy, egui::Button::new("Rebuild Only"))
                            .clicked()
                        {
                            let _ = self.config.save_toml("hyperclick.toml");
                            Self::start_local_rebuild(
                                self.config.source_dir.clone(),
                                false,
                                self.update_in_progress.clone(),
                                self.update_status.clone(),
                                self.shutdown.clone(),
                                ctx.clone(),
                            );
                        }
                        if ui.button("Reload TOML").clicked() {
                            self.config = HyperClickConfig::load_or_default("hyperclick.toml");
                            changed = true;
                            if let Ok(mut s) = self.update_status.lock() {
                                *s = "Reloaded hyperclick.toml settings.".to_string();
                            }
                        }
                    });

                    ui.separator();
                    ui.label("3. Swap From Local .exe Path:");
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut self.local_exe_path);
                        if ui.button("Swap & Relaunch").clicked() {
                            Self::apply_local_exe_swap(
                                self.local_exe_path.clone(),
                                self.update_status.clone(),
                                self.shutdown.clone(),
                                ctx.clone(),
                            );
                        }
                    });
                    if let Ok(msg) = self.update_status.lock() {
                        if !msg.is_empty() {
                            ui.add_space(4.0_f32);
                            ui.colored_label(Color32::from_rgb(34, 211, 238), msg.as_str());
                        }
                    }
                });
        }

        if changed {
            self.atomic_cfg.publish(&self.config);
            update_hook_binding(
                self.config.hotkey_vk,
                self.config.hotkey_is_mouse,
                self.config.trigger_mode,
                self.config.esc_failsafe,
            );
            let _ = self.config.save_toml("hyperclick.toml");
        }

        if !self.hidden_in_tray.load(Ordering::Acquire) {
            if active
                || self.capturing_hotkey
                || self.picking_coord
                || self.update_in_progress.load(Ordering::Acquire)
            {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            } else {
                // Near-0% idle CPU/GPU when waiting for hotkey
                ctx.request_repaint_after(std::time::Duration::from_millis(400));
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        set_clicker_active(false);
        self.shutdown.store(true, Ordering::Release);
        shutdown_hooks();
        self._tray = None;
    }
}
