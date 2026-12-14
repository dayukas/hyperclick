use crate::config::{
    find_git_repo_root, parse_github_repo, resolve_crate_dir, set_run_on_startup,
    AtomicEngineConfig, ClickButton, ClickMode, ClickType, ClickWaypoint, HyperClickConfig,
    PositionMode, TriggerMode,
};
use crate::engine::{wake_unlimited_worker, EngineTelemetry};
use crate::hooks::{
    begin_coord_pick, begin_hotkey_capture, is_capturing_hotkey, is_clicker_active,
    poll_captured_hotkey, poll_picked_coord, set_clicker_active, shutdown_hooks,
    update_hook_binding,
};
use crate::tray::{ensure_main_hwnd_captured, hide_main_window, TrayController};
use crate::window_filter::{enumerate_open_apps, OpenAppEntry};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const BG_OBSIDIAN: Color32 = Color32::from_rgb(9, 9, 11);
const BG_SURFACE: Color32 = Color32::from_rgb(17, 17, 22);
const BG_CONTROL: Color32 = Color32::from_rgb(26, 26, 33);
const BG_CONTROL_HOVER: Color32 = Color32::from_rgb(36, 36, 46);
const BORDER_HAIRLINE: Color32 = Color32::from_rgb(32, 32, 40);
const CYAN_ACCENT: Color32 = Color32::from_rgb(34, 211, 238);
const CYAN_DEEP_FILL: Color32 = Color32::from_rgb(8, 51, 68);
const CRIMSON_ACCENT: Color32 = Color32::from_rgb(225, 29, 72);
const EMERALD_ACCENT: Color32 = Color32::from_rgb(16, 185, 129);
const AMBER_ACCENT: Color32 = Color32::from_rgb(245, 158, 11);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(244, 244, 245);
const TEXT_MUTED: Color32 = Color32::from_rgb(142, 149, 162);

fn format_duration_us(us: f64) -> String {
    if us <= 0.05 {
        "instant".to_string()
    } else if us < 1_000.0 {
        format!("{us:.0} µs")
    } else if us < 1_000_000.0 {
        format!("{:.2} ms", us / 1_000.0)
    } else if us < 60_000_000.0 {
        format!("{:.2} s", us / 1_000_000.0)
    } else {
        format!("{:.1} min", us / 60_000_000.0)
    }
}

fn seg_button(ui: &mut egui::Ui, label: &str, active: bool, min_w: f32) -> egui::Response {
    let text_color = if active { BG_OBSIDIAN } else { TEXT_PRIMARY };
    let fill = if active { CYAN_ACCENT } else { Color32::TRANSPARENT };
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(11.5_f32).strong().color(text_color))
            .fill(fill)
            .stroke(Stroke::NONE)
            .rounding(Rounding::same(5.0_f32))
            .min_size(Vec2::new(min_w, 22.0_f32)),
    )
}

fn seg_track(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(BG_OBSIDIAN)
        .rounding(Rounding::same(7.0_f32))
        .inner_margin(3.0_f32)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(2.0_f32, 0.0_f32);
            ui.horizontal(add_contents);
        });
}

fn chip_button(ui: &mut egui::Ui, label: &str, active: bool, min_w: f32) -> egui::Response {
    let text_color = if active {
        BG_OBSIDIAN
    } else {
        Color32::from_rgb(212, 212, 218)
    };
    let fill = if active { CYAN_ACCENT } else { BG_CONTROL };
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(11.5_f32).strong().color(text_color))
            .fill(fill)
            .stroke(Stroke::NONE)
            .rounding(Rounding::same(6.0_f32))
            .min_size(Vec2::new(min_w, 24.0_f32)),
    )
}

fn section_divider(ui: &mut egui::Ui) {
    let rect = ui.allocate_space(Vec2::new(ui.available_width(), 1.0_f32)).1;
    ui.painter()
        .line_segment([rect.left_center(), rect.right_center()], Stroke::new(1.0_f32, BORDER_HAIRLINE));
}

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
    app_search_query: String,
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
        visuals.extreme_bg_color = BG_OBSIDIAN;
        visuals.panel_fill = BG_OBSIDIAN;
        visuals.window_fill = BG_SURFACE;
        visuals.faint_bg_color = Color32::from_rgb(21, 21, 27);
        visuals.window_rounding = Rounding::same(10.0_f32);
        visuals.window_stroke = Stroke::new(1.0_f32, BORDER_HAIRLINE);
        visuals.slider_trailing_fill = true;

        visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_HAIRLINE);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_MUTED);
        visuals.widgets.noninteractive.rounding = Rounding::same(8.0_f32);

        visuals.widgets.inactive.bg_fill = BG_CONTROL;
        visuals.widgets.inactive.weak_bg_fill = BG_CONTROL;
        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        visuals.widgets.inactive.rounding = Rounding::same(6.0_f32);

        visuals.widgets.hovered.bg_fill = BG_CONTROL_HOVER;
        visuals.widgets.hovered.weak_bg_fill = BG_CONTROL_HOVER;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, CYAN_ACCENT);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, Color32::WHITE);
        visuals.widgets.hovered.rounding = Rounding::same(6.0_f32);

        visuals.widgets.active.bg_fill = CYAN_DEEP_FILL;
        visuals.widgets.active.weak_bg_fill = CYAN_DEEP_FILL;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, CYAN_ACCENT);
        visuals.widgets.active.fg_stroke = Stroke::new(1.2_f32, Color32::WHITE);
        visuals.widgets.active.rounding = Rounding::same(6.0_f32);

        visuals.selection.bg_fill = CYAN_ACCENT;
        visuals.selection.stroke = Stroke::new(1.2_f32, BG_OBSIDIAN);
        cc.egui_ctx.set_visuals(visuals);

        cc.egui_ctx.style_mut(|style| {
            style.spacing.item_spacing = Vec2::new(8.0_f32, 7.0_f32);
            style.spacing.button_padding = Vec2::new(10.0_f32, 4.5_f32);
            style.spacing.interact_size.y = 24.0_f32;
            style.spacing.slider_width = 220.0_f32;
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
            app_search_query: String::new(),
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
        wake_unlimited_worker();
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

            let mut child_path_parts: Vec<String> = Vec::new();
            for candidate in [
                r"C:\w64devkit\bin",
                r"C:\Program Files\Rust stable GNU 1.100\bin",
            ] {
                if std::path::Path::new(candidate).is_dir() {
                    child_path_parts.push(candidate.to_string());
                }
            }
            if let Ok(existing) = std::env::var("PATH") {
                if !existing.is_empty() {
                    child_path_parts.push(existing);
                }
            }
            let child_path = child_path_parts.join(";");

            let mut cargo_cmd = Command::new("cargo");
            cargo_cmd
                .arg("build")
                .arg("--release")
                .current_dir(&crate_dir)
                .creation_flags(CREATE_NO_WINDOW);
            if !child_path.is_empty() {
                cargo_cmd.env("PATH", &child_path);
            }
            let out = cargo_cmd.output();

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
        let desired_size = Vec2::new(124.0_f32, 138.0_f32);
        let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());
        let painter = ui.painter_at(rect);
        let hover_pos = response.hover_pos();

        let body = rect.shrink2(Vec2::new(14.0_f32, 4.0_f32));
        let shell_rounding = Rounding {
            nw: 34.0_f32,
            ne: 34.0_f32,
            sw: 44.0_f32,
            se: 44.0_f32,
        };
        painter.rect_filled(body, shell_rounding, Color32::from_rgb(11, 11, 14));
        painter.rect_stroke(
            body,
            shell_rounding,
            Stroke::new(1.2_f32, Color32::from_rgb(48, 48, 58)),
        );

        let left_rect = Rect::from_min_max(
            Pos2::new(body.left() + 5.0_f32, body.top() + 5.0_f32),
            Pos2::new(body.center().x - 9.0_f32, body.top() + 54.0_f32),
        );
        let mid_rect = Rect::from_min_max(
            Pos2::new(body.center().x - 7.0_f32, body.top() + 12.0_f32),
            Pos2::new(body.center().x + 7.0_f32, body.top() + 48.0_f32),
        );
        let right_rect = Rect::from_min_max(
            Pos2::new(body.center().x + 9.0_f32, body.top() + 5.0_f32),
            Pos2::new(body.right() - 5.0_f32, body.top() + 54.0_f32),
        );
        let x2_rect = Rect::from_min_max(
            Pos2::new(body.left() - 6.0_f32, body.top() + 52.0_f32),
            Pos2::new(body.left() + 6.0_f32, body.top() + 74.0_f32),
        );
        let x1_rect = Rect::from_min_max(
            Pos2::new(body.left() - 6.0_f32, body.top() + 77.0_f32),
            Pos2::new(body.left() + 6.0_f32, body.top() + 99.0_f32),
        );

        painter.line_segment(
            [
                Pos2::new(body.left() + 8.0_f32, body.top() + 58.5_f32),
                Pos2::new(body.right() - 6.0_f32, body.top() + 58.5_f32),
            ],
            Stroke::new(1.0_f32, Color32::from_rgb(32, 32, 40)),
        );

        let regions = [
            (
                left_rect,
                ClickButton::Left,
                Rounding {
                    nw: 26.0_f32,
                    ne: 5.0_f32,
                    sw: 6.0_f32,
                    se: 6.0_f32,
                },
                "L",
                10.5_f32,
            ),
            (
                mid_rect,
                ClickButton::Middle,
                Rounding::same(6.0_f32),
                "",
                9.0_f32,
            ),
            (
                right_rect,
                ClickButton::Right,
                Rounding {
                    nw: 5.0_f32,
                    ne: 26.0_f32,
                    sw: 6.0_f32,
                    se: 6.0_f32,
                },
                "R",
                10.5_f32,
            ),
            (
                x2_rect,
                ClickButton::X2,
                Rounding::same(3.5_f32),
                "2",
                8.5_f32,
            ),
            (
                x1_rect,
                ClickButton::X1,
                Rounding::same(3.5_f32),
                "1",
                8.5_f32,
            ),
        ];

        for (r, btn, rounding, label, font_sz) in regions {
            let is_sel = *selected == btn;
            let is_hovered = hover_pos.is_some_and(|p| r.contains(p));
            let fill = if is_sel {
                CYAN_ACCENT
            } else if is_hovered {
                Color32::from_rgb(30, 41, 51)
            } else {
                Color32::from_rgb(22, 22, 28)
            };
            let stroke = if is_sel {
                Stroke::new(1.2_f32, Color32::from_rgb(165, 243, 252))
            } else if is_hovered {
                Stroke::new(1.2_f32, CYAN_ACCENT)
            } else {
                Stroke::new(1.0_f32, Color32::from_rgb(46, 46, 56))
            };

            painter.rect_filled(r, rounding, fill);
            painter.rect_stroke(r, rounding, stroke);
            if btn == ClickButton::Middle {
                let tick_color = if is_sel { BG_OBSIDIAN } else { TEXT_MUTED };
                for dy in [-6.5_f32, 0.0_f32, 6.5_f32] {
                    painter.line_segment(
                        [
                            Pos2::new(r.center().x - 3.5_f32, r.center().y + dy),
                            Pos2::new(r.center().x + 3.5_f32, r.center().y + dy),
                        ],
                        Stroke::new(1.3_f32, tick_color),
                    );
                }
            } else {
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::monospace(font_sz),
                    if is_sel {
                        BG_OBSIDIAN
                    } else if is_hovered {
                        Color32::WHITE
                    } else {
                        TEXT_MUTED
                    },
                );
            }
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
        ensure_main_hwnd_captured();

        if self.shutdown.load(Ordering::Acquire) {
            self.trigger_clean_exit(ctx);
            return;
        }

        if ctx.input(|i| i.viewport().close_requested()) {
            if self.config.minimize_to_tray {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                hide_main_window(&self.hidden_in_tray, ctx);
                return;
            }
            self.trigger_clean_exit(ctx);
            return;
        }

        let active = is_clicker_active();
        let live_cps = self.telemetry.live_cps.0.load(Ordering::Relaxed);
        if let Some(tray) = &mut self._tray {
            tray.sync_status(active, live_cps);
        }

        if self.hidden_in_tray.load(Ordering::Acquire) {
            return;
        }
        if ctx.input(|i| i.viewport().minimized.unwrap_or(false)) {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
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
            } else if !is_capturing_hotkey() {
                self.capturing_hotkey = false;
            }
        }

        if self.picking_coord {
            if let Some((px, py)) = poll_picked_coord() {
                if self.config.position_mode == PositionMode::Sequence {
                    self.config.waypoints.push(ClickWaypoint { x: px, y: py });
                } else {
                    self.config.fixed_x = px;
                    self.config.fixed_y = py;
                    self.config.position_mode = PositionMode::Fixed;
                }
                self.picking_coord = false;
                changed = true;
            }
        }

        let total_clicks = self.telemetry.total_clicks.0.load(Ordering::Relaxed);
        let uipi_blocked = self.telemetry.uipi_blocked.0.load(Ordering::Relaxed);
        let is_unlimited = self.config.unlimited_anti_freeze
            || self.config.mode == ClickMode::MaxAntiFreeze;
        let (click_us, wait_us) = self.config.click_wait_us();

        // Borderless elevated surface bands — zero boxy wireframe clutter
        let band_frame = egui::Frame::none()
            .fill(BG_SURFACE)
            .stroke(Stroke::NONE)
            .rounding(Rounding::same(10.0_f32))
            .inner_margin(13.0_f32);

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG_OBSIDIAN).inner_margin(15.0_f32))
            .show(ctx, |ui| {
                // Top ambient status hairline when running
                if active {
                    let bar = ui.allocate_space(Vec2::new(ui.available_width(), 2.0_f32)).1;
                    ui.painter().rect_filled(bar, Rounding::same(1.0_f32), EMERALD_ACCENT);
                    ui.add_space(6.0_f32);
                }

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());

                        // Header: App Title + Inline Live Stats + Primary CTA
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("HyperClick")
                                            .size(20.0_f32)
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                    ui.label(
                                        egui::RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                                            .size(11.0_f32)
                                            .color(TEXT_MUTED),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(if active { "Running" } else { "Ready" })
                                            .size(11.5_f32)
                                            .strong()
                                            .color(if active { EMERALD_ACCENT } else { TEXT_MUTED }),
                                    );
                                    ui.label(
                                        egui::RichText::new("·")
                                            .size(11.5_f32)
                                            .color(TEXT_MUTED),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!("{live_cps} CPS"))
                                            .monospace()
                                            .size(12.0_f32)
                                            .strong()
                                            .color(if active { CYAN_ACCENT } else { TEXT_PRIMARY }),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!("· {total_clicks} clicks"))
                                            .monospace()
                                            .size(11.5_f32)
                                            .color(TEXT_MUTED),
                                    );
                                    if total_clicks > 0
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("Reset")
                                                        .size(10.5_f32)
                                                        .color(TEXT_MUTED),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                    {
                                        self.telemetry.reset_clicks();
                                    }
                                });
                            });

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_label = if active {
                                    format!("STOP ({})", self.config.hotkey_label)
                                } else {
                                    format!("START ({})", self.config.hotkey_label)
                                };
                                let btn_fill = if active { CRIMSON_ACCENT } else { CYAN_ACCENT };
                                let btn_text = if active { Color32::WHITE } else { BG_OBSIDIAN };
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new(btn_label)
                                                .size(12.5_f32)
                                                .strong()
                                                .color(btn_text),
                                        )
                                        .fill(btn_fill)
                                        .stroke(Stroke::NONE)
                                        .rounding(Rounding::same(8.0_f32))
                                        .min_size(Vec2::new(124.0_f32, 34.0_f32)),
                                    )
                                    .clicked()
                                {
                                    set_clicker_active(!active);
                                }
                            });
                        });

                        if uipi_blocked {
                            ui.add_space(4.0_f32);
                            ui.colored_label(
                                CRIMSON_ACCENT,
                                "Blocked by elevated app: run HyperClick as Administrator.",
                            );
                        }

                        ui.add_space(10.0_f32);

                        // Trigger Band
                        band_frame.show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Trigger")
                                        .size(13.0_f32)
                                        .strong()
                                        .color(Color32::WHITE),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if !self.config.selected_apps.is_empty()
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("×").size(11.0_f32),
                                                )
                                                .min_size(Vec2::new(22.0_f32, 22.0_f32)),
                                            )
                                            .on_hover_text("Click in all apps")
                                            .clicked()
                                    {
                                        self.config.selected_apps.clear();
                                        self.config.window_filter_enabled = false;
                                        changed = true;
                                    }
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
                                let hotkey_lbl = if self.capturing_hotkey {
                                    "Press key or button...".to_string()
                                } else {
                                    format!("Hotkey: {}", self.config.hotkey_label)
                                };
                                let hotkey_btn = egui::Button::new(
                                    egui::RichText::new(hotkey_lbl)
                                        .monospace()
                                        .size(12.0_f32)
                                        .color(if self.capturing_hotkey {
                                            CYAN_ACCENT
                                        } else {
                                            Color32::WHITE
                                        }),
                                )
                                .fill(if self.capturing_hotkey {
                                    CYAN_DEEP_FILL
                                } else {
                                    BG_OBSIDIAN
                                })
                                .stroke(if self.capturing_hotkey {
                                    Stroke::new(1.0_f32, CYAN_ACCENT)
                                } else {
                                    Stroke::NONE
                                })
                                .rounding(Rounding::same(7.0_f32))
                                .min_size(Vec2::new(172.0_f32, 28.0_f32));

                                if ui.add(hotkey_btn).clicked() {
                                    self.capturing_hotkey = true;
                                    begin_hotkey_capture();
                                }

                                seg_track(ui, |ui| {
                                    if seg_button(
                                        ui,
                                        "Hold",
                                        self.config.trigger_mode == TriggerMode::Hold,
                                        52.0_f32,
                                    )
                                    .clicked()
                                    {
                                        self.config.trigger_mode = TriggerMode::Hold;
                                        changed = true;
                                    }
                                    if seg_button(
                                        ui,
                                        "Toggle",
                                        self.config.trigger_mode == TriggerMode::Toggle,
                                        58.0_f32,
                                    )
                                    .clicked()
                                    {
                                        self.config.trigger_mode = TriggerMode::Toggle;
                                        changed = true;
                                    }
                                });
                            });

                            ui.horizontal_wrapped(|ui| {
                                changed |= ui
                                    .checkbox(&mut self.config.esc_failsafe, "Esc stops")
                                    .changed();
                                changed |= ui
                                    .checkbox(&mut self.config.corner_failsafe, "Corner stop (0,0)")
                                    .changed();
                                changed |= ui
                                    .checkbox(&mut self.config.sound_feedback, "Sound")
                                    .changed();
                            });
                        });

                        ui.add_space(10.0_f32);

                        // Click Speed Band
                        band_frame.show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Click Speed")
                                        .size(13.0_f32)
                                        .strong()
                                        .color(Color32::WHITE),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let badge = if is_unlimited {
                                        format!("MAX SPEED · {}x", self.config.batch_size.clamp(1, 128))
                                    } else {
                                        format!("{} CPS", self.config.target_cps)
                                    };
                                    ui.label(
                                        egui::RichText::new(badge)
                                            .monospace()
                                            .size(12.0_f32)
                                            .strong()
                                            .color(CYAN_ACCENT),
                                    );
                                });
                            });

                            ui.horizontal_wrapped(|ui| {
                                if chip_button(ui, "Unlimited", is_unlimited, 76.0_f32).clicked() {
                                    let next = !is_unlimited;
                                    self.config.unlimited_anti_freeze = next;
                                    if self.config.mode != ClickMode::BackgroundHwnd {
                                        self.config.mode = if next {
                                            ClickMode::MaxAntiFreeze
                                        } else {
                                            ClickMode::TargetCps
                                        };
                                    }
                                    changed = true;
                                }

                                if ui
                                    .add_enabled(
                                        !is_unlimited,
                                        egui::DragValue::new(&mut self.config.target_cps)
                                            .range(1..=10000)
                                            .suffix(" CPS"),
                                    )
                                    .changed()
                                {
                                    self.config.unlimited_anti_freeze = false;
                                    if self.config.mode == ClickMode::MaxAntiFreeze {
                                        self.config.mode = ClickMode::TargetCps;
                                    }
                                    changed = true;
                                }

                                seg_track(ui, |ui| {
                                    for preset in [10u32, 100, 1000, 3000] {
                                        let is_selected =
                                            !is_unlimited && self.config.target_cps == preset;
                                        if seg_button(ui, &format!("{preset}"), is_selected, 40.0_f32)
                                            .clicked()
                                        {
                                            self.config.target_cps = preset;
                                            self.config.unlimited_anti_freeze = false;
                                            if self.config.mode == ClickMode::MaxAntiFreeze {
                                                self.config.mode = ClickMode::TargetCps;
                                            }
                                            changed = true;
                                        }
                                    }
                                });
                            });

                            if is_unlimited {
                                let mut batch_u32 = self.config.batch_size.clamp(1, 128) as u32;
                                if ui
                                    .add(
                                        egui::Slider::new(&mut batch_u32, 1..=128)
                                            .text("Batch size"),
                                    )
                                    .changed()
                                {
                                    self.config.batch_size = batch_u32 as usize;
                                    changed = true;
                                }
                                ui.label(
                                    egui::RichText::new("Dedicated spin-lock thread · 0 ms delay")
                                        .size(11.0_f32)
                                        .color(CYAN_ACCENT),
                                );
                            } else {
                                if ui
                                    .add(
                                        egui::Slider::new(&mut self.config.target_cps, 1..=2500)
                                            .logarithmic(true)
                                            .show_value(false),
                                    )
                                    .changed()
                                {
                                    self.config.unlimited_anti_freeze = false;
                                    if self.config.mode == ClickMode::MaxAntiFreeze {
                                        self.config.mode = ClickMode::TargetCps;
                                    }
                                    changed = true;
                                }

                                ui.horizontal_wrapped(|ui| {
                                    changed |= ui
                                        .add(
                                            egui::Slider::new(&mut self.config.duty_cycle_pct, 0..=100)
                                                .text("Button hold %"),
                                        )
                                        .changed();
                                    changed |= ui
                                        .checkbox(
                                            &mut self.config.gaussian_jitter_enabled,
                                            "Human-like",
                                        )
                                        .changed();
                                });

                                if self.config.gaussian_jitter_enabled {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            egui::RichText::new("Jitter:")
                                                .size(11.0_f32)
                                                .color(TEXT_MUTED),
                                        );
                                        changed |= ui
                                            .add(
                                                egui::DragValue::new(
                                                    &mut self.config.humanize_spread_pct,
                                                )
                                                .range(0..=75)
                                                .suffix("%"),
                                            )
                                            .changed();
                                        ui.label(
                                            egui::RichText::new("Drift:")
                                                .size(11.0_f32)
                                                .color(TEXT_MUTED),
                                        );
                                        changed |= ui
                                            .add(
                                                egui::DragValue::new(
                                                    &mut self.config.spatial_jitter_px,
                                                )
                                                .range(0..=6)
                                                .suffix(" px"),
                                            )
                                            .changed();
                                        changed |= ui
                                            .checkbox(
                                                &mut self.config.fatigue_pause_enabled,
                                                "Short pauses",
                                            )
                                            .changed();
                                    });
                                }

                                let timing_line = if self.config.duty_cycle_pct == 0 {
                                    format!("Tap: instant · Wait: {}", format_duration_us(wait_us))
                                } else {
                                    format!(
                                        "Hold: {} · Wait: {}",
                                        format_duration_us(click_us),
                                        format_duration_us(wait_us)
                                    )
                                };
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(timing_line)
                                            .size(11.0_f32)
                                            .color(TEXT_MUTED),
                                    );
                                    if self.config.target_cps > 500 {
                                        ui.label(
                                            egui::RichText::new("· Above 500 CPS may lag older games")
                                                .size(11.0_f32)
                                                .color(AMBER_ACCENT),
                                        );
                                    }
                                });
                            }
                        });

                        ui.add_space(10.0_f32);

                        // Mouse & Spot Band
                        band_frame.show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Mouse & Spot")
                                        .size(13.0_f32)
                                        .strong()
                                        .color(Color32::WHITE),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    seg_track(ui, |ui| {
                                        if seg_button(
                                            ui,
                                            "Single",
                                            self.config.click_type == ClickType::Single,
                                            48.0_f32,
                                        )
                                        .clicked()
                                        {
                                            self.config.click_type = ClickType::Single;
                                            changed = true;
                                        }
                                        if seg_button(
                                            ui,
                                            "Double",
                                            self.config.click_type == ClickType::Double,
                                            52.0_f32,
                                        )
                                        .clicked()
                                        {
                                            self.config.click_type = ClickType::Double;
                                            changed = true;
                                        }
                                        if seg_button(
                                            ui,
                                            "Hold Down",
                                            self.config.click_type == ClickType::Hold,
                                            68.0_f32,
                                        )
                                        .clicked()
                                        {
                                            self.config.click_type = ClickType::Hold;
                                            changed = true;
                                        }
                                    });
                                });
                            });

                            ui.add_space(2.0_f32);

                            ui.horizontal(|ui| {
                                changed |= Self::draw_interactive_mouse(ui, &mut self.config.button);
                                ui.add_space(10.0_f32);
                                ui.vertical(|ui| {
                                    let btn_name = match self.config.button {
                                        ClickButton::Left => "Left Button",
                                        ClickButton::Middle => "Middle Button",
                                        ClickButton::Right => "Right Button",
                                        ClickButton::X1 => "Side X1",
                                        ClickButton::X2 => "Side X2",
                                    };
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("Button:")
                                                .size(11.0_f32)
                                                .color(TEXT_MUTED),
                                        );
                                        ui.label(
                                            egui::RichText::new(btn_name)
                                                .size(11.5_f32)
                                                .strong()
                                                .color(CYAN_ACCENT),
                                        );
                                    });

                                    ui.add_space(3.0_f32);
                                    ui.label(
                                        egui::RichText::new("Where to click")
                                            .size(11.0_f32)
                                            .color(TEXT_MUTED),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        seg_track(ui, |ui| {
                                            if seg_button(
                                                ui,
                                                "Cursor",
                                                self.config.position_mode == PositionMode::Cursor,
                                                50.0_f32,
                                            )
                                            .clicked()
                                            {
                                                self.config.position_mode = PositionMode::Cursor;
                                                changed = true;
                                            }
                                            if seg_button(
                                                ui,
                                                "Fixed",
                                                self.config.position_mode == PositionMode::Fixed,
                                                46.0_f32,
                                            )
                                            .clicked()
                                            {
                                                self.config.position_mode = PositionMode::Fixed;
                                                changed = true;
                                            }
                                            if seg_button(
                                                ui,
                                                "Multi",
                                                self.config.position_mode == PositionMode::Sequence,
                                                46.0_f32,
                                            )
                                            .clicked()
                                            {
                                                self.config.position_mode = PositionMode::Sequence;
                                                changed = true;
                                            }
                                        });

                                        if self.config.position_mode != PositionMode::Cursor {
                                            let pick_lbl = if self.picking_coord {
                                                "Click screen..."
                                            } else if self.config.position_mode
                                                == PositionMode::Sequence
                                            {
                                                "+ Pick Spot"
                                            } else {
                                                "Pick Spot"
                                            };
                                            if ui.button(pick_lbl).clicked() {
                                                self.picking_coord = true;
                                                begin_coord_pick();
                                            }
                                        }
                                    });

                                    if self.config.position_mode == PositionMode::Fixed {
                                        ui.horizontal(|ui| {
                                            ui.label("X:");
                                            changed |= ui
                                                .add(egui::DragValue::new(&mut self.config.fixed_x))
                                                .changed();
                                            ui.label("Y:");
                                            changed |= ui
                                                .add(egui::DragValue::new(&mut self.config.fixed_y))
                                                .changed();
                                        });
                                    } else if self.config.position_mode == PositionMode::Sequence {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{} spots",
                                                    self.config.waypoints.len()
                                                ))
                                                .size(11.0_f32)
                                                .color(CYAN_ACCENT),
                                            );
                                            if !self.config.waypoints.is_empty()
                                                && ui.button("Clear").clicked()
                                            {
                                                self.config.waypoints.clear();
                                                changed = true;
                                            }
                                        });
                                        if !self.config.waypoints.is_empty() {
                                            let mut remove_idx: Option<usize> = None;
                                            egui::ScrollArea::vertical()
                                                .max_height(60.0_f32)
                                                .show(ui, |ui| {
                                                    for (idx, wp) in
                                                        self.config.waypoints.iter().enumerate()
                                                    {
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                egui::RichText::new(format!(
                                                                    "#{} ({}, {})",
                                                                    idx + 1,
                                                                    wp.x,
                                                                    wp.y
                                                                ))
                                                                .monospace()
                                                                .size(11.0_f32),
                                                            );
                                                            if ui.small_button("×").clicked() {
                                                                remove_idx = Some(idx);
                                                            }
                                                        });
                                                    }
                                                });
                                            if let Some(idx) = remove_idx {
                                                self.config.waypoints.remove(idx);
                                                changed = true;
                                            }
                                        }
                                    }

                                    let mut bg_mode = self.config.mode == ClickMode::BackgroundHwnd;
                                    if ui
                                        .checkbox(&mut bg_mode, "Click in background window")
                                        .changed()
                                    {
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
                                        changed |= ui
                                            .add(
                                                egui::TextEdit::singleline(
                                                    &mut self.config.target_hwnd_title,
                                                )
                                                .hint_text("Window title (e.g. Notepad)"),
                                            )
                                            .changed();
                                    }
                                });
                            });
                        });

                        ui.add_space(10.0_f32);
                        section_divider(ui);
                        ui.add_space(8.0_f32);

                        // Flat Bottom Limits & App Actions
                        ui.horizontal(|ui| {
                            changed |= ui
                                .checkbox(&mut self.config.click_limit_enabled, "Stop after")
                                .changed();
                            changed |= ui
                                .add_enabled(
                                    self.config.click_limit_enabled,
                                    egui::DragValue::new(&mut self.config.click_limit_count)
                                        .range(1..=10_000_000)
                                        .suffix(" clicks"),
                                )
                                .changed();

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .checkbox(&mut self.config.always_on_top, "Keep on top")
                                    .changed()
                                {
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

                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .checkbox(&mut self.config.run_on_startup, "Start with Windows")
                                .changed()
                            {
                                set_run_on_startup(self.config.run_on_startup);
                                changed = true;
                            }
                            changed |= ui
                                .checkbox(
                                    &mut self.config.minimize_to_tray,
                                    "Close (X) hides to tray",
                                )
                                .changed();
                        });

                        ui.add_space(4.0_f32);
                        ui.horizontal(|ui| {
                            if ui.button("Updates").clicked() {
                                self.show_updates = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("Exit")
                                                .strong()
                                                .color(Color32::from_rgb(251, 113, 133)),
                                        )
                                        .fill(Color32::from_rgb(32, 14, 20))
                                        .stroke(Stroke::NONE)
                                        .min_size(Vec2::new(54.0_f32, 24.0_f32)),
                                    )
                                    .clicked()
                                {
                                    self.trigger_clean_exit(ctx);
                                }
                                if ui
                                    .add(
                                        egui::Button::new("Hide to Tray")
                                            .min_size(Vec2::new(96.0_f32, 24.0_f32)),
                                    )
                                    .clicked()
                                {
                                    hide_main_window(&self.hidden_in_tray, ctx);
                                }
                            });
                        });
                    });
            });

        if self.show_choose_apps {
            egui::Window::new("Choose Apps")
                .open(&mut self.show_choose_apps)
                .default_width(360.0_f32)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new("Only click while one of these windows is focused:")
                            .size(11.5_f32)
                            .color(TEXT_MUTED),
                    );
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.app_search_query)
                                .hint_text("Search open windows...")
                                .desired_width(180.0_f32),
                        );
                        if ui.button("Refresh").clicked() {
                            self.open_apps_cache = enumerate_open_apps();
                        }
                        if ui.button("Clear").clicked() {
                            self.config.selected_apps.clear();
                            self.config.window_filter_enabled = false;
                            changed = true;
                        }
                    });
                    ui.separator();
                    let query_lower = self.app_search_query.trim().to_lowercase();
                    egui::ScrollArea::vertical().max_height(260.0_f32).show(ui, |ui| {
                        for app in &self.open_apps_cache {
                            if !query_lower.is_empty()
                                && !app.display_label.to_lowercase().contains(&query_lower)
                            {
                                continue;
                            }
                            let mut selected = self.config.selected_apps.contains(&app.display_label);
                            if ui.checkbox(&mut selected, &app.display_label).changed() {
                                if selected {
                                    self.config.selected_apps.push(app.display_label.clone());
                                } else {
                                    self.config.selected_apps.retain(|t| t != &app.display_label);
                                }
                                self.config.window_filter_enabled =
                                    !self.config.selected_apps.is_empty();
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
                            " · Checks only when you click a button"
                        ))
                        .small()
                        .color(TEXT_MUTED),
                    );
                    ui.add_space(4.0_f32);

                    ui.label(egui::RichText::new("GitHub Releases").strong());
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
                                .hint_text("Optional token for private repo"),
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
                    ui.label(egui::RichText::new("Local Git Pull & Rebuild").strong());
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
                    ui.label(egui::RichText::new("Swap Local .exe").strong());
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
                            ui.colored_label(CYAN_ACCENT, msg.as_str());
                        }
                    }
                });
        }

        if changed {
            self.atomic_cfg.publish(&self.config);
            if self.config.unlimited_anti_freeze || self.config.mode == ClickMode::MaxAntiFreeze {
                wake_unlimited_worker();
            }
            update_hook_binding(
                self.config.hotkey_vk,
                self.config.hotkey_is_mouse,
                self.config.trigger_mode,
                self.config.esc_failsafe,
                self.config.button.vk_code(),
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
                ctx.request_repaint_after(std::time::Duration::from_millis(400));
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        set_clicker_active(false);
        self.shutdown.store(true, Ordering::Release);
        wake_unlimited_worker();
        shutdown_hooks();
        self._tray = None;
    }
}
