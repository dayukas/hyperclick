use crate::config::{
    default_config_path, find_git_repo_root, parse_github_repo, resolve_crate_dir,
    set_run_on_startup, spawn_shortcut_sync, sync_windows_shortcuts, AtomicEngineConfig,
    ClickButton, ClickMode, ClickType, ClickWaypoint, HyperClickConfig, PositionMode,
    TriggerMode, UiTheme,
};
use crate::engine::{wake_workers, EngineTelemetry};
use crate::hooks::{
    begin_coord_pick, begin_hotkey_capture, cancel_hotkey_capture, is_capturing_hotkey,
    is_clicker_active, is_picking_coord, poll_captured_hotkey, poll_picked_coord,
    register_ui_context, set_clicker_active, shutdown_hooks, update_hook_binding,
};
use crate::tray::{
    ensure_main_hwnd_captured, hide_main_window, sync_own_window_bounds, TrayController,
};
use crate::window_filter::{enumerate_open_apps, OpenAppEntry};
use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Pos2, Rect, Rounding, Sense, Shape, Stroke,
    TextStyle, Vec2,
};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const AUTO_RECHECK_INTERVAL: Duration = Duration::from_secs(15 * 60);

const BG_OBSIDIAN: Color32 = Color32::from_rgb(9, 9, 11);
const BG_FROST_CANVAS: Color32 = Color32::from_rgb(6, 8, 14);
const BG_SURFACE: Color32 = Color32::from_rgb(16, 16, 21);
#[inline]
fn bg_surface_frost() -> Color32 {
    Color32::from_rgba_unmultiplied(18, 22, 33, 178)
}
const BG_WELL: Color32 = Color32::from_rgb(11, 11, 15);
#[inline]
fn bg_well_frost() -> Color32 {
    Color32::from_rgba_unmultiplied(6, 9, 16, 134)
}
const BG_CONTROL: Color32 = Color32::from_rgb(24, 24, 31);
#[inline]
fn bg_control_frost() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 14)
}
const BG_CONTROL_HOVER: Color32 = Color32::from_rgb(35, 36, 46);
#[inline]
fn bg_control_hover_frost() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 26)
}
const BORDER_HAIRLINE: Color32 = Color32::from_rgb(36, 36, 46);
#[inline]
fn border_frost() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 26)
}
const BORDER_CONTROL: Color32 = Color32::from_rgb(60, 62, 76);
#[inline]
fn border_control_frost() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 32)
}
const CYAN_ACCENT: Color32 = Color32::from_rgb(34, 211, 238);
const CYAN_DEEP_FILL: Color32 = Color32::from_rgb(12, 74, 96);
const CRIMSON_ACCENT: Color32 = Color32::from_rgb(225, 29, 72);
const EMERALD_ACCENT: Color32 = Color32::from_rgb(16, 185, 129);
const AMBER_ACCENT: Color32 = Color32::from_rgb(245, 158, 11);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(244, 244, 246);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(208, 211, 220);
const TEXT_MUTED: Color32 = Color32::from_rgb(142, 148, 162);

#[inline]
fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0_f32, 1.0_f32);
    let mix = |x: u8, y: u8| -> u8 {
        ((x as f32) + ((y as f32) - (x as f32)) * t)
            .round()
            .clamp(0.0_f32, 255.0_f32) as u8
    };
    Color32::from_rgba_premultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

#[inline]
fn is_frosted_ui(ui: &egui::Ui) -> bool {
    ui.visuals().extreme_bg_color != BG_OBSIDIAN
}

fn apply_theme_visuals(ctx: &egui::Context, theme: UiTheme) {
    let frosted = theme == UiTheme::Frosted;
    let mut visuals = egui::Visuals::dark();
    visuals.extreme_bg_color = if frosted { BG_FROST_CANVAS } else { BG_OBSIDIAN };
    visuals.panel_fill = if frosted { BG_FROST_CANVAS } else { BG_OBSIDIAN };
    visuals.window_fill = if frosted {
        Color32::from_rgba_unmultiplied(18, 21, 31, 236)
    } else {
        BG_SURFACE
    };
    visuals.faint_bg_color = if frosted {
        Color32::from_rgba_unmultiplied(24, 29, 42, 200)
    } else {
        Color32::from_rgb(21, 21, 27)
    };
    visuals.window_rounding = Rounding::same(if frosted { 12.0_f32 } else { 10.0_f32 });
    visuals.window_stroke = Stroke::new(
        1.0_f32,
        if frosted {
            Color32::from_rgba_unmultiplied(255, 255, 255, 34)
        } else {
            BORDER_HAIRLINE
        },
    );
    visuals.slider_trailing_fill = true;

    visuals.widgets.noninteractive.bg_fill = if frosted { bg_surface_frost() } else { BG_SURFACE };
    visuals.widgets.noninteractive.bg_stroke =
        Stroke::new(1.0_f32, if frosted { border_frost() } else { BORDER_HAIRLINE });
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_MUTED);
    visuals.widgets.noninteractive.rounding = Rounding::same(8.0_f32);

    visuals.widgets.inactive.bg_fill = if frosted { bg_control_frost() } else { BG_CONTROL };
    visuals.widgets.inactive.weak_bg_fill = if frosted { bg_control_frost() } else { BG_CONTROL };
    visuals.widgets.inactive.bg_stroke = Stroke::new(
        1.0_f32,
        if frosted { border_control_frost() } else { BORDER_CONTROL },
    );
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.2_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.rounding = Rounding::same(7.0_f32);

    visuals.widgets.hovered.bg_fill = if frosted {
        bg_control_hover_frost()
    } else {
        BG_CONTROL_HOVER
    };
    visuals.widgets.hovered.weak_bg_fill = if frosted {
        bg_control_hover_frost()
    } else {
        BG_CONTROL_HOVER
    };
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, CYAN_ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.3_f32, Color32::WHITE);
    visuals.widgets.hovered.rounding = Rounding::same(7.0_f32);

    visuals.widgets.active.bg_fill = CYAN_DEEP_FILL;
    visuals.widgets.active.weak_bg_fill = CYAN_DEEP_FILL;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, CYAN_ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.3_f32, Color32::WHITE);
    visuals.widgets.active.rounding = Rounding::same(7.0_f32);

    visuals.selection.bg_fill = CYAN_ACCENT;
    visuals.selection.stroke = Stroke::new(1.2_f32, BG_OBSIDIAN);
    ctx.set_visuals(visuals);
}

fn paint_soft_radial_ellipse(
    p: &egui::Painter,
    center: Pos2,
    rx: f32,
    ry: f32,
    rgb: (u8, u8, u8),
    peak_alpha: u8,
) {
    const SEGMENTS: usize = 36;
    const RINGS: usize = 10;
    let mut mesh = egui::Mesh::default();
    let c_col = Color32::from_rgba_unmultiplied(rgb.0, rgb.1, rgb.2, peak_alpha);
    mesh.colored_vertex(center, c_col);

    for ring in 1..=RINGS {
        let t = (ring as f32) / (RINGS as f32);
        let smooth = 1.0_f32 - t;
        let falloff = smooth * smooth * (0.45_f32 + 0.55_f32 * smooth);
        let alpha = ((peak_alpha as f32) * falloff).round().clamp(0.0_f32, 255.0_f32) as u8;
        let r_col = if alpha == 0 || ring == RINGS {
            Color32::TRANSPARENT
        } else {
            Color32::from_rgba_unmultiplied(rgb.0, rgb.1, rgb.2, alpha)
        };
        let cur_rx = rx * t;
        let cur_ry = ry * t;
        for seg in 0..SEGMENTS {
            let ang = (seg as f32) * std::f32::consts::TAU / (SEGMENTS as f32);
            let pos = Pos2::new(center.x + cur_rx * ang.cos(), center.y + cur_ry * ang.sin());
            mesh.colored_vertex(pos, r_col);
        }
    }

    let seg_u32 = SEGMENTS as u32;
    for seg in 0..seg_u32 {
        let next = if seg + 1 < seg_u32 { seg + 1 } else { 0 };
        mesh.add_triangle(0, 1 + seg, 1 + next);
    }

    for ring in 1..RINGS {
        let inner_base = 1 + ((ring - 1) as u32) * seg_u32;
        let outer_base = 1 + (ring as u32) * seg_u32;
        for seg in 0..seg_u32 {
            let next = if seg + 1 < seg_u32 { seg + 1 } else { 0 };
            let i0 = inner_base + seg;
            let i1 = inner_base + next;
            let o0 = outer_base + seg;
            let o1 = outer_base + next;
            mesh.add_triangle(i0, o0, o1);
            mesh.add_triangle(i0, o1, i1);
        }
    }

    p.add(Shape::mesh(mesh));
}

fn draw_frosted_backdrop(p: &egui::Painter, rect: Rect) {
    p.rect_filled(rect, Rounding::ZERO, BG_FROST_CANVAS);

    paint_soft_radial_ellipse(
        p,
        Pos2::new(rect.left() + rect.width() * 0.14_f32, rect.top() + rect.height() * 0.08_f32),
        rect.width() * 0.72_f32,
        rect.height() * 0.46_f32,
        (34, 211, 238),
        44,
    );
    paint_soft_radial_ellipse(
        p,
        Pos2::new(rect.left() + rect.width() * 0.86_f32, rect.top() + rect.height() * 0.16_f32),
        rect.width() * 0.62_f32,
        rect.height() * 0.42_f32,
        (59, 130, 246),
        36,
    );
    paint_soft_radial_ellipse(
        p,
        Pos2::new(rect.left() + rect.width() * 0.48_f32, rect.top() + rect.height() * 0.46_f32),
        rect.width() * 0.56_f32,
        rect.height() * 0.36_f32,
        (56, 189, 248),
        14,
    );
    paint_soft_radial_ellipse(
        p,
        Pos2::new(rect.left() + rect.width() * 0.50_f32, rect.bottom() - rect.height() * 0.04_f32),
        rect.width() * 0.68_f32,
        rect.height() * 0.48_f32,
        (14, 116, 144),
        38,
    );
}

fn draw_card_header(
    ui: &mut egui::Ui,
    frosted: bool,
    title: &str,
    subtitle: &str,
    header_right: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0_f32;
            ui.label(
                egui::RichText::new(title)
                    .size(13.5_f32)
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.label(
                egui::RichText::new(subtitle)
                    .size(11.0_f32)
                    .color(TEXT_MUTED),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            header_right(ui);
        });
    });
    ui.add_space(2.0_f32);
    let div_rect = ui.allocate_space(Vec2::new(ui.available_width(), 1.0_f32)).1;
    ui.painter().rect_filled(
        div_rect,
        Rounding::ZERO,
        if frosted {
            Color32::from_rgba_unmultiplied(255, 255, 255, 20)
        } else {
            BORDER_HAIRLINE
        },
    );
    ui.add_space(3.0_f32);
}

fn build_rounded_glass_mesh(rect: Rect, radius: f32, tl: Color32, br: Color32) -> egui::Mesh {
    let r = radius
        .min(rect.width() * 0.5_f32)
        .min(rect.height() * 0.5_f32)
        .max(0.0_f32);
    let span = (rect.width() * 0.42_f32 + rect.height() * 0.90_f32).max(1.0_f32);
    let grad_at = |pos: Pos2| -> Color32 {
        let t = ((pos.x - rect.left()) * 0.42_f32 + (pos.y - rect.top()) * 0.90_f32) / span;
        lerp_color(tl, br, t)
    };

    const ARC_STEPS: usize = 6;
    let corners = [
        (
            Pos2::new(rect.right() - r, rect.top() + r),
            -std::f32::consts::FRAC_PI_2,
            0.0_f32,
        ),
        (
            Pos2::new(rect.right() - r, rect.bottom() - r),
            0.0_f32,
            std::f32::consts::FRAC_PI_2,
        ),
        (
            Pos2::new(rect.left() + r, rect.bottom() - r),
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            std::f32::consts::PI + std::f32::consts::FRAC_PI_2,
        ),
    ];

    let mut mesh = egui::Mesh::default();
    let center = rect.center();
    mesh.colored_vertex(center, grad_at(center));

    for &(cc, a0, a1) in &corners {
        for i in 0..=ARC_STEPS {
            let f = (i as f32) / (ARC_STEPS as f32);
            let ang = a0 + (a1 - a0) * f;
            let pos = Pos2::new(cc.x + r * ang.cos(), cc.y + r * ang.sin());
            mesh.colored_vertex(pos, grad_at(pos));
        }
    }

    let ring_len = (4 * (ARC_STEPS + 1)) as u32;
    for i in 0..ring_len {
        let next = if i + 1 < ring_len { i + 1 } else { 0 };
        mesh.add_triangle(0, 1 + i, 1 + next);
    }
    mesh
}

fn draw_studio_card(
    ui: &mut egui::Ui,
    card_id: &str,
    frosted: bool,
    body: impl FnOnce(&mut egui::Ui),
) {
    let persist_id = ui.make_persistent_id(card_id);
    let prev_rect = ui.ctx().data(|d| d.get_temp::<Rect>(persist_id));
    let hovered = prev_rect.is_some_and(|r| {
        ui.ctx()
            .input(|i| i.pointer.hover_pos().is_some_and(|pos| r.contains(pos)))
    });
    let hover_t = if hovered { 1.0_f32 } else { 0.0_f32 };

    let fill = if frosted {
        Color32::TRANSPARENT
    } else if hover_t > 0.5_f32 {
        Color32::from_rgb(19, 20, 26)
    } else {
        BG_SURFACE
    };
    let border_col = if frosted {
        if hover_t > 0.5_f32 {
            Color32::from_rgba_unmultiplied(34, 211, 238, 78)
        } else {
            border_frost()
        }
    } else if hover_t > 0.5_f32 {
        Color32::from_rgb(63, 63, 74)
    } else {
        BORDER_HAIRLINE
    };

    let bg_idx = if frosted {
        Some(ui.painter().add(Shape::Noop))
    } else {
        None
    };

    let radius = if frosted { 12.0_f32 } else { 10.0_f32 };
    let card_frame = egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border_col))
        .rounding(Rounding::same(radius))
        .inner_margin(8.5_f32);

    let resp = card_frame
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui);
        })
        .response;

    ui.ctx().data_mut(|d| d.insert_temp(persist_id, resp.rect));

    if let Some(idx) = bg_idx {
        let (tl, br) = if hover_t > 0.5_f32 {
            (
                Color32::from_rgba_unmultiplied(40, 50, 72, 184),
                Color32::from_rgba_unmultiplied(15, 20, 32, 160),
            )
        } else {
            (
                Color32::from_rgba_unmultiplied(34, 42, 60, 166),
                Color32::from_rgba_unmultiplied(12, 15, 24, 146),
            )
        };
        ui.painter().set(
            idx,
            Shape::mesh(build_rounded_glass_mesh(resp.rect, radius, tl, br)),
        );

        let rim_alpha = if hover_t > 0.5_f32 { 54 } else { 38 };
        let top_y = resp.rect.top() + 1.0_f32;
        ui.painter().line_segment(
            [
                Pos2::new(resp.rect.left() + 12.0_f32, top_y),
                Pos2::new(resp.rect.right() - 12.0_f32, top_y),
            ],
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, rim_alpha),
            ),
        );
        let left_x = resp.rect.left() + 1.0_f32;
        let glint_end_y =
            (resp.rect.top() + (resp.rect.height() * 0.45_f32).min(56.0_f32)).max(resp.rect.top() + 14.0_f32);
        ui.painter().line_segment(
            [
                Pos2::new(left_x, resp.rect.top() + 12.0_f32),
                Pos2::new(left_x, glint_end_y),
            ],
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, 18),
            ),
        );
    }
}

fn configure_native_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut loaded_ui = false;
    let mut loaded_mono = false;

    for path in [
        r"C:\Windows\Fonts\SegUIVar.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\segoeuisl.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_ui".to_owned(), egui::FontData::from_owned(bytes));
            if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
                list.insert(0, "win_ui".to_owned());
            }
            loaded_ui = true;
            break;
        }
    }

    for path in [
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\consola.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_mono".to_owned(), egui::FontData::from_owned(bytes));
            if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
                list.insert(0, "win_mono".to_owned());
            }
            loaded_mono = true;
            break;
        }
    }

    // Trim unused embedded default fonts from RAM when both native Windows fonts loaded
    if loaded_ui && loaded_mono {
        fonts.font_data.retain(|k, _| k == "win_ui" || k == "win_mono");
        for family in fonts.families.values_mut() {
            family.retain(|k| k == "win_ui" || k == "win_mono");
        }
    }

    ctx.set_fonts(fonts);
}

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

fn draw_brand_logo(ui: &mut egui::Ui, active: bool) {
    let size = Vec2::splat(34.0_f32);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    let accent = if active { EMERALD_ACCENT } else { CYAN_ACCENT };

    p.rect_filled(rect, Rounding::same(8.0_f32), Color32::from_rgb(14, 15, 20));
    p.rect_stroke(
        rect,
        Rounding::same(8.0_f32),
        Stroke::new(
            1.2_f32,
            if active {
                EMERALD_ACCENT
            } else {
                Color32::from_rgb(46, 48, 60)
            },
        ),
    );

    let pt = |nx: f32, ny: f32| {
        Pos2::new(
            rect.left() + rect.width() * nx,
            rect.top() + rect.height() * ny,
        )
    };
    let tip = pt(0.27_f32, 0.25_f32);
    let foot = pt(0.41_f32, 0.77_f32);
    let notch = pt(0.52_f32, 0.56_f32);
    let wing = pt(0.77_f32, 0.46_f32);

    p.add(Shape::convex_polygon(
        vec![tip, foot, notch],
        Color32::from_rgb(244, 244, 246),
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        vec![tip, notch, wing],
        accent,
        Stroke::NONE,
    ));
    p.line_segment(
        [pt(0.16_f32, 0.24_f32), pt(0.20_f32, 0.16_f32)],
        Stroke::new(1.4_f32, accent),
    );
}

fn seg_button(ui: &mut egui::Ui, label: &str, active: bool, min_w: f32) -> egui::Response {
    let frosted = is_frosted_ui(ui);
    let hover_id = ui.make_persistent_id(("seg_btn_hover", label, min_w.to_bits()));
    let prev_hovered = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(hover_id))
        .unwrap_or(false);
    let hover_t = ui.ctx().animate_bool(hover_id, prev_hovered && !active);

    let text_color = if active {
        BG_OBSIDIAN
    } else {
        lerp_color(TEXT_SECONDARY, Color32::WHITE, hover_t)
    };
    let inactive_hover = if frosted {
        Color32::from_rgba_unmultiplied(255, 255, 255, 22)
    } else {
        Color32::from_rgb(32, 34, 44)
    };
    let fill = if active {
        CYAN_ACCENT
    } else if hover_t > 0.01_f32 {
        lerp_color(Color32::TRANSPARENT, inactive_hover, hover_t)
    } else {
        Color32::TRANSPARENT
    };

    let resp = ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .size(12.0_f32)
                .strong()
                .color(text_color),
        )
        .fill(fill)
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(5.0_f32))
        .min_size(Vec2::new(min_w, 22.0_f32)),
    );
    ui.ctx()
        .data_mut(|d| d.insert_temp(hover_id, resp.hovered()));
    resp
}

fn seg_track(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let frosted = is_frosted_ui(ui);
    let rtl = ui.layout().main_dir() == egui::Direction::RightToLeft;
    let track_id = ui.next_auto_id().with("seg_w");
    let cached_w = if rtl {
        ui.ctx().data(|d| d.get_temp::<f32>(track_id))
    } else {
        None
    };

    egui::Frame::none()
        .fill(if frosted { bg_well_frost() } else { BG_WELL })
        .stroke(Stroke::new(
            1.0_f32,
            if frosted { border_frost() } else { BORDER_HAIRLINE },
        ))
        .rounding(Rounding::same(8.0_f32))
        .inner_margin(2.5_f32)
        .show(ui, |ui| {
            let desired = if rtl {
                Vec2::new(cached_w.unwrap_or(116.0_f32), 22.0_f32)
            } else {
                Vec2::ZERO
            };
            let inner = ui.allocate_ui_with_layout(
                desired,
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(2.0_f32, 0.0_f32);
                    add_contents(ui);
                    ui.min_rect().width()
                },
            );
            if rtl {
                let measured_w = inner.inner.max(1.0_f32);
                if cached_w.map_or(true, |w| (w - measured_w).abs() > 0.5_f32) {
                    ui.ctx().data_mut(|d| d.insert_temp(track_id, measured_w));
                    ui.ctx().request_repaint();
                }
            }
        });
}

/// Crisp rounded-square checkbox with custom vector checkmark and animated hover response.
fn clean_check(ui: &mut egui::Ui, checked: &mut bool, label: &str) -> bool {
    let frosted = is_frosted_ui(ui);
    let mut toggled = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0_f32;
        let (box_rect, box_resp) =
            ui.allocate_exact_size(Vec2::splat(15.0_f32), Sense::click());
        let label_resp = ui.add(
            egui::Label::new(
                egui::RichText::new(label)
                    .size(12.5_f32)
                    .color(if *checked { TEXT_PRIMARY } else { TEXT_SECONDARY }),
            )
            .selectable(false)
            .sense(Sense::click()),
        );
        let hovered = box_resp.hovered() || label_resp.hovered();
        if box_resp.clicked() || label_resp.clicked() {
            *checked = !*checked;
            toggled = true;
        }
        let hover_t = ui
            .ctx()
            .animate_bool(ui.make_persistent_id(("chk", label)), hovered);
        let p = ui.painter_at(box_rect.expand(1.0_f32));
        let base_fill = if frosted { bg_well_frost() } else { BG_WELL };
        let base_stroke = if frosted {
            border_control_frost()
        } else {
            BORDER_CONTROL
        };
        let fill = if *checked {
            CYAN_ACCENT
        } else {
            lerp_color(base_fill, Color32::from_rgb(32, 36, 48), hover_t)
        };
        let stroke = if *checked {
            Stroke::new(1.0_f32, Color32::from_rgb(103, 232, 249))
        } else {
            Stroke::new(1.0_f32, lerp_color(base_stroke, CYAN_ACCENT, hover_t))
        };
        p.rect_filled(box_rect, Rounding::same(4.0_f32), fill);
        p.rect_stroke(box_rect, Rounding::same(4.0_f32), stroke);
        if *checked {
            let p1 = Pos2::new(box_rect.left() + 3.4_f32, box_rect.top() + 7.7_f32);
            let p2 = Pos2::new(box_rect.left() + 6.3_f32, box_rect.top() + 10.6_f32);
            let p3 = Pos2::new(box_rect.left() + 11.7_f32, box_rect.top() + 4.6_f32);
            let tick_stroke = Stroke::new(1.9_f32, BG_OBSIDIAN);
            p.line_segment([p1, p2], tick_stroke);
            p.line_segment([p2, p3], tick_stroke);
        }
    });
    toggled
}

/// Sleek slim-rail slider with precision thumb and smooth animated hover ring.
fn sleek_norm_slider(ui: &mut egui::Ui, norm: &mut f32, width: f32) -> bool {
    let frosted = is_frosted_ui(ui);
    let desired = Vec2::new(width.max(70.0_f32), 18.0_f32);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click_and_drag());
    let mut changed = false;
    let pad_x = 6.0_f32;
    let left_x = rect.left() + pad_x;
    let right_x = rect.right() - pad_x;
    let span = (right_x - left_x).max(1.0_f32);

    if (resp.clicked() || resp.dragged()) && resp.interact_pointer_pos().is_some() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let next = ((pos.x - left_x) / span).clamp(0.0_f32, 1.0_f32);
            if (next - *norm).abs() > 0.0005_f32 {
                *norm = next;
                changed = true;
            }
        }
    }

    let t = norm.clamp(0.0_f32, 1.0_f32);
    let cy = rect.center().y;
    let thumb_x = left_x + span * t;
    let rail = Rect::from_min_max(
        Pos2::new(left_x, cy - 2.5_f32),
        Pos2::new(right_x, cy + 2.5_f32),
    );
    let active_rail = Rect::from_min_max(
        Pos2::new(left_x, cy - 2.5_f32),
        Pos2::new(thumb_x.max(left_x + 2.0_f32), cy + 2.5_f32),
    );
    let p = ui.painter_at(rect.expand(4.0_f32));
    p.rect_filled(
        rail,
        Rounding::same(2.5_f32),
        if frosted { bg_well_frost() } else { BG_WELL },
    );
    p.rect_stroke(
        rail,
        Rounding::same(2.5_f32),
        Stroke::new(
            1.0_f32,
            if frosted { border_frost() } else { BORDER_HAIRLINE },
        ),
    );
    if thumb_x > left_x + 1.0_f32 {
        p.rect_filled(active_rail, Rounding::same(2.5_f32), CYAN_ACCENT);
    }

    let hot = resp.hovered() || resp.dragged();
    if hot {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hot_t = ui.ctx().animate_bool(resp.id, hot);
    let thumb_r = 5.2_f32 + 1.3_f32 * hot_t;
    let thumb_center = Pos2::new(thumb_x, cy);
    if frosted && hot_t > 0.02_f32 {
        p.circle_filled(
            thumb_center,
            thumb_r + 3.5_f32 * hot_t,
            Color32::from_rgba_unmultiplied(34, 211, 238, (46.0_f32 * hot_t) as u8),
        );
    }
    p.circle_filled(thumb_center, thumb_r, Color32::WHITE);
    p.circle_stroke(
        thumb_center,
        thumb_r,
        Stroke::new(1.6_f32 + 0.5_f32 * hot_t, CYAN_ACCENT),
    );
    changed
}

fn sleek_cps_slider(ui: &mut egui::Ui, cps: &mut u32, width: f32) -> bool {
    let max_ln = 10_000.0_f64.ln();
    let mut norm = ((*cps).clamp(1, 10_000) as f64).ln() as f32 / (max_ln as f32);
    if sleek_norm_slider(ui, &mut norm, width) {
        let next = 10_000.0_f64.powf(norm as f64).round().clamp(1.0, 10_000.0) as u32;
        if next != *cps {
            *cps = next;
            return true;
        }
    }
    false
}

fn sleek_pct_slider(ui: &mut egui::Ui, pct: &mut u8, width: f32) -> bool {
    let mut norm = ((*pct).min(100) as f32) / 100.0_f32;
    if sleek_norm_slider(ui, &mut norm, width) {
        let next = (norm * 100.0_f32).round().clamp(0.0_f32, 100.0_f32) as u8;
        if next != *pct {
            *pct = next;
            return true;
        }
    }
    false
}

fn sleek_batch_slider(ui: &mut egui::Ui, batch: &mut usize, width: f32) -> bool {
    let mut norm = (((*batch).clamp(1, 256) - 1) as f32) / 255.0_f32;
    if sleek_norm_slider(ui, &mut norm, width) {
        let next = (1.0_f32 + norm * 255.0_f32).round().clamp(1.0_f32, 256.0_f32) as usize;
        if next != *batch {
            *batch = next;
            return true;
        }
    }
    false
}

fn sample_unit_cubic_into(
    out: &mut Vec<(f32, f32)>,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    steps: usize,
) {
    for i in 1..=steps {
        let t = (i as f32) / (steps as f32);
        let u = 1.0_f32 - t;
        let x = u * u * u * p0.0
            + 3.0_f32 * u * u * t * p1.0
            + 3.0_f32 * u * t * t * p2.0
            + t * t * t * p3.0;
        let y = u * u * u * p0.1
            + 3.0_f32 * u * u * t * p1.1
            + 3.0_f32 * u * t * t * p2.1
            + t * t * t * p3.1;
        out.push((x, y));
    }
}

struct MouseContourTemplate {
    shadow: Vec<(f32, f32)>,
    shell: Vec<(f32, f32)>,
    brow: Vec<(f32, f32)>,
    seam: Vec<(f32, f32)>,
    tail_led: Vec<(f32, f32)>,
    left_poly: Vec<(f32, f32)>,
    right_poly: Vec<(f32, f32)>,
}

fn mouse_contour_template() -> &'static MouseContourTemplate {
    static TEMPLATE: OnceLock<MouseContourTemplate> = OnceLock::new();
    TEMPLATE.get_or_init(|| {
        let mut shadow = Vec::with_capacity(24);
        for i in 0..24 {
            let ang = (i as f32) * std::f32::consts::TAU / 24.0_f32;
            shadow.push((
                0.52_f32 + 0.29_f32 * ang.cos(),
                0.915_f32 + 0.045_f32 * ang.sin(),
            ));
        }

        let mut shell = Vec::with_capacity(56);
        shell.push((0.52_f32, 0.055_f32));
        sample_unit_cubic_into(&mut shell, (0.52_f32, 0.055_f32), (0.71_f32, 0.055_f32), (0.84_f32, 0.115_f32), (0.85_f32, 0.28_f32), 10);
        sample_unit_cubic_into(&mut shell, (0.85_f32, 0.28_f32), (0.86_f32, 0.39_f32), (0.81_f32, 0.48_f32), (0.815_f32, 0.56_f32), 8);
        sample_unit_cubic_into(&mut shell, (0.815_f32, 0.56_f32), (0.82_f32, 0.67_f32), (0.86_f32, 0.76_f32), (0.81_f32, 0.855_f32), 8);
        sample_unit_cubic_into(&mut shell, (0.81_f32, 0.855_f32), (0.76_f32, 0.925_f32), (0.65_f32, 0.955_f32), (0.52_f32, 0.955_f32), 8);
        sample_unit_cubic_into(&mut shell, (0.52_f32, 0.955_f32), (0.39_f32, 0.955_f32), (0.28_f32, 0.925_f32), (0.23_f32, 0.855_f32), 8);
        sample_unit_cubic_into(&mut shell, (0.23_f32, 0.855_f32), (0.18_f32, 0.76_f32), (0.22_f32, 0.67_f32), (0.225_f32, 0.56_f32), 8);
        sample_unit_cubic_into(&mut shell, (0.225_f32, 0.56_f32), (0.23_f32, 0.48_f32), (0.18_f32, 0.39_f32), (0.19_f32, 0.28_f32), 8);
        sample_unit_cubic_into(&mut shell, (0.19_f32, 0.28_f32), (0.20_f32, 0.115_f32), (0.33_f32, 0.055_f32), (0.52_f32, 0.055_f32), 10);

        let mut brow = vec![(0.28_f32, 0.105_f32)];
        sample_unit_cubic_into(&mut brow, (0.28_f32, 0.105_f32), (0.40_f32, 0.072_f32), (0.64_f32, 0.072_f32), (0.76_f32, 0.105_f32), 10);

        let mut seam = vec![(0.22_f32, 0.435_f32)];
        sample_unit_cubic_into(&mut seam, (0.22_f32, 0.435_f32), (0.34_f32, 0.465_f32), (0.42_f32, 0.445_f32), (0.445_f32, 0.42_f32), 6);
        seam.push((0.445_f32, 0.385_f32));
        sample_unit_cubic_into(&mut seam, (0.445_f32, 0.385_f32), (0.49_f32, 0.405_f32), (0.55_f32, 0.405_f32), (0.595_f32, 0.385_f32), 4);
        seam.push((0.595_f32, 0.42_f32));
        sample_unit_cubic_into(&mut seam, (0.595_f32, 0.42_f32), (0.62_f32, 0.445_f32), (0.70_f32, 0.465_f32), (0.82_f32, 0.435_f32), 6);

        let mut tail_led = vec![(0.40_f32, 0.885_f32)];
        sample_unit_cubic_into(&mut tail_led, (0.40_f32, 0.885_f32), (0.47_f32, 0.905_f32), (0.57_f32, 0.905_f32), (0.64_f32, 0.885_f32), 8);

        let mut left_poly = vec![(0.225_f32, 0.28_f32)];
        sample_unit_cubic_into(&mut left_poly, (0.225_f32, 0.28_f32), (0.23_f32, 0.135_f32), (0.34_f32, 0.082_f32), (0.472_f32, 0.082_f32), 9);
        left_poly.push((0.472_f32, 0.118_f32));
        sample_unit_cubic_into(&mut left_poly, (0.472_f32, 0.118_f32), (0.442_f32, 0.128_f32), (0.435_f32, 0.155_f32), (0.435_f32, 0.195_f32), 4);
        left_poly.push((0.435_f32, 0.32_f32));
        sample_unit_cubic_into(&mut left_poly, (0.435_f32, 0.32_f32), (0.435_f32, 0.365_f32), (0.442_f32, 0.385_f32), (0.468_f32, 0.398_f32), 4);
        sample_unit_cubic_into(&mut left_poly, (0.468_f32, 0.398_f32), (0.365_f32, 0.428_f32), (0.275_f32, 0.422_f32), (0.22_f32, 0.402_f32), 6);
        sample_unit_cubic_into(&mut left_poly, (0.22_f32, 0.402_f32), (0.218_f32, 0.36_f32), (0.22_f32, 0.32_f32), (0.225_f32, 0.28_f32), 4);

        let mut right_poly = vec![(0.568_f32, 0.082_f32)];
        sample_unit_cubic_into(&mut right_poly, (0.568_f32, 0.082_f32), (0.70_f32, 0.082_f32), (0.81_f32, 0.135_f32), (0.815_f32, 0.28_f32), 9);
        sample_unit_cubic_into(&mut right_poly, (0.815_f32, 0.28_f32), (0.82_f32, 0.32_f32), (0.822_f32, 0.36_f32), (0.82_f32, 0.402_f32), 4);
        sample_unit_cubic_into(&mut right_poly, (0.82_f32, 0.402_f32), (0.765_f32, 0.422_f32), (0.675_f32, 0.428_f32), (0.572_f32, 0.398_f32), 6);
        sample_unit_cubic_into(&mut right_poly, (0.572_f32, 0.398_f32), (0.598_f32, 0.385_f32), (0.605_f32, 0.365_f32), (0.605_f32, 0.32_f32), 4);
        right_poly.push((0.605_f32, 0.195_f32));
        sample_unit_cubic_into(&mut right_poly, (0.605_f32, 0.195_f32), (0.605_f32, 0.155_f32), (0.598_f32, 0.128_f32), (0.568_f32, 0.118_f32), 4);
        right_poly.push((0.568_f32, 0.082_f32));

        MouseContourTemplate {
            shadow,
            shell,
            brow,
            seam,
            tail_led,
            left_poly,
            right_poly,
        }
    })
}

fn fill_star_poly(
    painter: &egui::Painter,
    pts: &[Pos2],
    center: Pos2,
    fill: Color32,
    stroke: Stroke,
) {
    if pts.len() < 3 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, fill);
    for &p in pts {
        mesh.colored_vertex(p, fill);
    }
    let n = pts.len() as u32;
    for i in 0..n {
        let next = if i + 1 < n { i + 1 } else { 0 };
        mesh.add_triangle(0, 1 + i, 1 + next);
    }
    painter.add(Shape::mesh(mesh));
    if stroke != Stroke::NONE {
        painter.add(Shape::closed_line(pts.to_vec(), stroke));
    }
}

fn point_in_poly(pt: Pos2, poly: &[Pos2]) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let pi = poly[i];
        let pj = poly[j];
        if ((pi.y > pt.y) != (pj.y > pt.y))
            && (pt.x < (pj.x - pi.x) * (pt.y - pi.y) / (pj.y - pi.y + 1e-6) + pi.x)
        {
            inside = !inside;
        }
        j = i;
    }
    inside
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
    started_at: Instant,
    startup_update_checked: bool,
    last_update_check: Instant,
    last_bounds_sync: Instant,
    pending_save_at: Option<Instant>,
    last_hook_sig: (u32, bool, TriggerMode, bool, u32),
    shortcut_feedback: Arc<Mutex<Option<(String, Instant)>>>,
}

impl HyperClickApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: HyperClickConfig,
        atomic_cfg: Arc<AtomicEngineConfig>,
        telemetry: Arc<EngineTelemetry>,
        shutdown: Arc<AtomicBool>,
    ) -> Self {
        configure_native_fonts(&cc.egui_ctx);
        register_ui_context(cc.egui_ctx.clone());
        apply_theme_visuals(&cc.egui_ctx, config.ui_theme);

        cc.egui_ctx.style_mut(|style| {
            style.animation_time = 0.08_f32;
            style.text_styles.insert(
                TextStyle::Body,
                FontId::new(13.0_f32, FontFamily::Proportional),
            );
            style.text_styles.insert(
                TextStyle::Button,
                FontId::new(12.5_f32, FontFamily::Proportional),
            );
            style.text_styles.insert(
                TextStyle::Small,
                FontId::new(11.5_f32, FontFamily::Proportional),
            );
            style.text_styles.insert(
                TextStyle::Monospace,
                FontId::new(12.0_f32, FontFamily::Monospace),
            );
            style.spacing.item_spacing = Vec2::new(8.0_f32, 4.0_f32);
            style.spacing.button_padding = Vec2::new(10.0_f32, 4.0_f32);
            style.spacing.interact_size.y = 22.0_f32;
            style.spacing.slider_width = 215.0_f32;
        });

        if config.always_on_top {
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        }

        let hidden_in_tray = Arc::new(AtomicBool::new(false));
        let tray = TrayController::init(cc.egui_ctx.clone(), hidden_in_tray.clone(), shutdown.clone());
        let now = Instant::now();

        let hook_sig = (
            config.hotkey_vk,
            config.hotkey_is_mouse,
            config.trigger_mode,
            config.esc_failsafe,
            config.button.vk_code(),
        );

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
            started_at: now,
            startup_update_checked: false,
            last_update_check: now,
            last_bounds_sync: now,
            pending_save_at: None,
            last_hook_sig: hook_sig,
            shortcut_feedback: Arc::new(Mutex::new(None)),
        }
    }

    fn flush_pending_save(&mut self) {
        if self.pending_save_at.take().is_some() {
            let _ = self.config.save_toml(default_config_path());
        }
    }

    fn effective_github_repo(&self) -> String {
        let trimmed = self.config.github_repo.trim();
        if trimmed.is_empty() {
            "dayukas/hyperclick".to_string()
        } else {
            trimmed.to_string()
        }
    }

    fn trigger_clean_exit(&mut self, ctx: &egui::Context) {
        self.flush_pending_save();
        set_clicker_active(false);
        self.shutdown.store(true, Ordering::Release);
        wake_workers();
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
                "Pulling latest commits...".to_string()
            } else {
                "Building hyperclick.exe...".to_string()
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
                            *s = "Git pull complete. Compiling release build...".to_string();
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
                            *s = format!("Git pull error: {err_tail}");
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
        silent: bool,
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
            if !silent {
                if let Ok(mut s) = status.lock() {
                    *s = "Enter repo as owner/repo (e.g. dayukas/hyperclick).".to_string();
                }
            }
            in_progress.store(false, Ordering::Release);
            return;
        };
        if !silent {
            if let Ok(mut s) = status.lock() {
                *s = if install_now {
                    format!("Downloading release from {owner}/{repo}...")
                } else {
                    format!("Checking {owner}/{repo} for updates...")
                };
            }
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
                    if !silent {
                        if let Ok(mut s) = status.lock() {
                            *s = format!("Updater config error: {e}");
                        }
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
                            if !silent {
                                if let Ok(mut s) = status.lock() {
                                    *s = format!("You're up to date (v{current}).");
                                }
                            }
                        }
                    }
                    Err(e) => {
                        if !silent {
                            if let Ok(mut s) = status.lock() {
                                *s = format!("Release check failed: {e}");
                            }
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
                        *s = format!("Update failed: {e}");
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
        let frosted = is_frosted_ui(ui);
        let mut changed = false;
        let desired_size = Vec2::new(122.0_f32, 144.0_f32);
        let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());
        let p = ui.painter_at(rect.expand(4.0_f32));
        let hover_pos = response.hover_pos();

        let pt = |u: f32, v: f32| {
            Pos2::new(
                rect.left() + rect.width() * u,
                rect.top() + rect.height() * v,
            )
        };

        let tmpl = mouse_contour_template();
        let map_pts = |src: &[(f32, f32)]| -> Vec<Pos2> {
            src.iter()
                .map(|&(u, v)| {
                    Pos2::new(
                        rect.left() + rect.width() * u,
                        rect.top() + rect.height() * v,
                    )
                })
                .collect()
        };

        let shadow_pts = map_pts(&tmpl.shadow);
        fill_star_poly(
            &p,
            &shadow_pts,
            pt(0.52_f32, 0.915_f32),
            Color32::from_rgba_unmultiplied(0, 0, 0, if frosted { 155 } else { 140 }),
            Stroke::NONE,
        );

        let shell_pts = map_pts(&tmpl.shell);
        let shell_fill = if frosted {
            Color32::from_rgba_unmultiplied(16, 20, 31, 218)
        } else {
            Color32::from_rgb(15, 16, 22)
        };
        let shell_stroke = if frosted {
            Color32::from_rgba_unmultiplied(255, 255, 255, 42)
        } else {
            Color32::from_rgb(48, 50, 64)
        };

        fill_star_poly(
            &p,
            &shell_pts,
            pt(0.52_f32, 0.53_f32),
            shell_fill,
            Stroke::new(1.4_f32, shell_stroke),
        );

        p.add(Shape::line(
            map_pts(&tmpl.brow),
            Stroke::new(
                1.0_f32,
                if frosted {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 58)
                } else {
                    Color32::from_rgb(64, 68, 86)
                },
            ),
        ));

        p.add(Shape::line(
            map_pts(&tmpl.seam),
            Stroke::new(1.1_f32, Color32::from_rgb(38, 40, 50)),
        ));

        let tail_led = map_pts(&tmpl.tail_led);
        if frosted {
            p.add(Shape::line(
                tail_led.clone(),
                Stroke::new(5.0_f32, Color32::from_rgba_unmultiplied(34, 211, 238, 36)),
            ));
        }
        p.add(Shape::line(
            tail_led,
            Stroke::new(
                2.0_f32,
                if frosted {
                    Color32::from_rgb(34, 211, 238)
                } else {
                    Color32::from_rgb(14, 116, 144)
                },
            ),
        ));

        // Recessed central scroll-wheel bay
        let bay_rect = Rect::from_min_max(pt(0.442_f32, 0.115_f32), pt(0.598_f32, 0.385_f32));
        p.rect_filled(
            bay_rect,
            Rounding::same(9.0_f32),
            if frosted { bg_well_frost() } else { Color32::from_rgb(8, 8, 11) },
        );
        p.rect_stroke(
            bay_rect,
            Rounding::same(9.0_f32),
            Stroke::new(
                1.0_f32,
                if frosted { border_frost() } else { Color32::from_rgb(34, 36, 46) },
            ),
        );

        let left_poly = map_pts(&tmpl.left_poly);
        let right_poly = map_pts(&tmpl.right_poly);
        let wheel_rect = Rect::from_min_max(pt(0.474_f32, 0.152_f32), pt(0.566_f32, 0.348_f32));

        let x2_poly = vec![
            pt(0.155_f32, 0.445_f32),
            pt(0.214_f32, 0.432_f32),
            pt(0.216_f32, 0.548_f32),
            pt(0.148_f32, 0.538_f32),
        ];
        let x1_poly = vec![
            pt(0.148_f32, 0.562_f32),
            pt(0.216_f32, 0.562_f32),
            pt(0.214_f32, 0.678_f32),
            pt(0.160_f32, 0.665_f32),
        ];

        let style_for = |btn: ClickButton, hovered: bool, _tag: &str| {
            let is_sel = *selected == btn;
            let ht = if hovered && !is_sel { 1.0_f32 } else { 0.0_f32 };
            let base_fill = if frosted {
                Color32::from_rgba_unmultiplied(28, 34, 48, 215)
            } else {
                Color32::from_rgb(24, 25, 33)
            };
            let hover_fill = if frosted {
                Color32::from_rgba_unmultiplied(32, 56, 74, 232)
            } else {
                Color32::from_rgb(28, 42, 54)
            };
            let base_stroke = if frosted {
                Color32::from_rgba_unmultiplied(255, 255, 255, 34)
            } else {
                Color32::from_rgb(56, 58, 74)
            };
            let fill = if is_sel {
                CYAN_ACCENT
            } else if ht > 0.5_f32 {
                hover_fill
            } else {
                base_fill
            };
            let stroke = if is_sel {
                Stroke::new(1.3_f32, Color32::from_rgb(165, 243, 252))
            } else if hovered {
                Stroke::new(1.2_f32, CYAN_ACCENT)
            } else {
                Stroke::new(1.0_f32, base_stroke)
            };
            let text_col = if is_sel {
                BG_OBSIDIAN
            } else if ht > 0.5_f32 {
                Color32::WHITE
            } else {
                TEXT_SECONDARY
            };
            (fill, stroke, text_col)
        };

        // Draw Left Paddle
        let l_hover = hover_pos.is_some_and(|pos| point_in_poly(pos, &left_poly));
        let (l_fill, l_stroke, l_txt) = style_for(ClickButton::Left, l_hover, "L");
        fill_star_poly(&p, &left_poly, pt(0.33_f32, 0.27_f32), l_fill, l_stroke);
        p.text(
            pt(0.335_f32, 0.275_f32),
            Align2::CENTER_CENTER,
            "L",
            FontId::monospace(11.5_f32),
            l_txt,
        );

        // Draw Right Paddle
        let r_hover = hover_pos.is_some_and(|pos| point_in_poly(pos, &right_poly));
        let (r_fill, r_stroke, r_txt) = style_for(ClickButton::Right, r_hover, "R");
        fill_star_poly(&p, &right_poly, pt(0.71_f32, 0.27_f32), r_fill, r_stroke);
        p.text(
            pt(0.705_f32, 0.275_f32),
            Align2::CENTER_CENTER,
            "R",
            FontId::monospace(11.5_f32),
            r_txt,
        );

        // Draw Knurled Scroll Wheel
        let m_hover = hover_pos.is_some_and(|pos| wheel_rect.expand(3.0_f32).contains(pos));
        let (m_fill, m_stroke, _) = style_for(ClickButton::Middle, m_hover, "M");
        p.rect_filled(wheel_rect, Rounding::same(5.5_f32), m_fill);
        p.rect_stroke(wheel_rect, Rounding::same(5.5_f32), m_stroke);
        let rib_color = if *selected == ClickButton::Middle {
            BG_OBSIDIAN
        } else {
            Color32::from_rgb(110, 114, 132)
        };
        for frac in [0.22_f32, 0.36_f32, 0.50_f32, 0.64_f32, 0.78_f32] {
            let ry = wheel_rect.top() + wheel_rect.height() * frac;
            p.line_segment(
                [
                    Pos2::new(wheel_rect.left() + 2.8_f32, ry),
                    Pos2::new(wheel_rect.right() - 2.8_f32, ry),
                ],
                Stroke::new(1.3_f32, rib_color),
            );
        }

        // Draw Thumb Shelf Line & Side Buttons
        p.line_segment(
            [pt(0.185_f32, 0.425_f32), pt(0.185_f32, 0.69_f32)],
            Stroke::new(1.0_f32, Color32::from_rgb(38, 40, 52)),
        );

        let x2_hover = hover_pos.is_some_and(|pos| point_in_poly(pos, &x2_poly));
        let (x2_fill, x2_stroke, x2_txt) = style_for(ClickButton::X2, x2_hover, "X2");
        fill_star_poly(&p, &x2_poly, pt(0.183_f32, 0.49_f32), x2_fill, x2_stroke);
        p.text(
            pt(0.184_f32, 0.492_f32),
            Align2::CENTER_CENTER,
            "2",
            FontId::monospace(9.0_f32),
            x2_txt,
        );

        let x1_hover = hover_pos.is_some_and(|pos| point_in_poly(pos, &x1_poly));
        let (x1_fill, x1_stroke, x1_txt) = style_for(ClickButton::X1, x1_hover, "X1");
        fill_star_poly(&p, &x1_poly, pt(0.183_f32, 0.62_f32), x1_fill, x1_stroke);
        p.text(
            pt(0.184_f32, 0.620_f32),
            Align2::CENTER_CENTER,
            "1",
            FontId::monospace(9.0_f32),
            x1_txt,
        );

        if l_hover || r_hover || m_hover || x1_hover || x2_hover {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                if wheel_rect.expand(3.0_f32).contains(pos) {
                    *selected = ClickButton::Middle;
                    changed = true;
                } else if point_in_poly(pos, &left_poly) {
                    *selected = ClickButton::Left;
                    changed = true;
                } else if point_in_poly(pos, &right_poly) {
                    *selected = ClickButton::Right;
                    changed = true;
                } else if point_in_poly(pos, &x2_poly) {
                    *selected = ClickButton::X2;
                    changed = true;
                } else if point_in_poly(pos, &x1_poly) {
                    *selected = ClickButton::X1;
                    changed = true;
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
                self.flush_pending_save();
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                hide_main_window(&self.hidden_in_tray, ctx);
                return;
            }
            self.trigger_clean_exit(ctx);
            return;
        }

        // Silent startup check (after 1.5s) and periodic 15m recheck for GitHub Releases
        if self.config.auto_check_updates && !self.update_in_progress.load(Ordering::Acquire) {
            let now = Instant::now();
            let should_check = if !self.startup_update_checked {
                if now.duration_since(self.started_at) >= Duration::from_millis(1500) {
                    self.startup_update_checked = true;
                    true
                } else {
                    false
                }
            } else {
                now.duration_since(self.last_update_check) >= AUTO_RECHECK_INTERVAL
            };

            if should_check {
                self.last_update_check = now;
                Self::start_github_release_action(
                    self.effective_github_repo(),
                    self.github_token.clone(),
                    false,
                    true,
                    self.update_in_progress.clone(),
                    self.available_release_tag.clone(),
                    self.update_status.clone(),
                    self.shutdown.clone(),
                    ctx.clone(),
                );
            }
        }

        let active = is_clicker_active();
        let live_cps = self.telemetry.live_cps.0.load(Ordering::Relaxed);
        if let Some(tray) = &mut self._tray {
            tray.sync_status(active, live_cps);
        }

        if self.hidden_in_tray.load(Ordering::Acquire) {
            if self.pending_save_at.is_some() {
                self.flush_pending_save();
            }
            return;
        }
        if ctx.input(|i| i.viewport().minimized.unwrap_or(false)) {
            self.flush_pending_save();
            let sleep_ms = if active { 400 } else { 10_000 };
            ctx.request_repaint_after(Duration::from_millis(sleep_ms));
            return;
        }
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        let bounds_interval = if active {
            if focused {
                Duration::from_millis(800)
            } else {
                Duration::from_millis(2500)
            }
        } else {
            Duration::from_millis(400)
        };
        if self.last_bounds_sync.elapsed() >= bounds_interval {
            self.last_bounds_sync = Instant::now();
            sync_own_window_bounds();
        }

        let mut changed = false;
        let was_capturing_hotkey = self.capturing_hotkey;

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
            } else if !is_picking_coord() {
                self.picking_coord = false;
            }
        }

        let total_clicks = self.telemetry.total_clicks.0.load(Ordering::Relaxed);
        let time_remaining = self.telemetry.time_remaining_secs.0.load(Ordering::Relaxed);
        let delay_remaining_ms = self.telemetry.delay_remaining_ms.0.load(Ordering::Relaxed);
        let uipi_blocked = self.telemetry.uipi_blocked.0.load(Ordering::Relaxed);
        let pause_reason = self.telemetry.pause_reason.0.load(Ordering::Relaxed);
        let is_unlimited = self.config.unlimited_anti_freeze
            || self.config.mode == ClickMode::MaxAntiFreeze;
        let is_interval = self.config.interval_mode && !is_unlimited;
        let (click_us, wait_us) = self.config.click_wait_us();
        let pending_release = self
            .available_release_tag
            .try_lock()
            .ok()
            .and_then(|t| t.clone());

        let frosted = self.config.ui_theme == UiTheme::Frosted;
        let screen_rect = ctx.screen_rect();
        {
            let bg_painter = ctx.layer_painter(egui::LayerId::background());
            if frosted {
                draw_frosted_backdrop(&bg_painter, screen_rect);
            } else {
                bg_painter.rect_filled(screen_rect, Rounding::ZERO, BG_OBSIDIAN);
            }
        }
        let header_bg = if frosted {
            Color32::from_rgba_unmultiplied(7, 9, 15, 132)
        } else {
            BG_OBSIDIAN
        };
        let footer_bg = if frosted {
            Color32::from_rgba_unmultiplied(6, 8, 12, 126)
        } else {
            BG_OBSIDIAN
        };

        let header_resp = egui::TopBottomPanel::top("hc_header")
            .show_separator_line(false)
            .frame(
                egui::Frame::none()
                    .fill(header_bg)
                    .inner_margin(egui::Margin {
                        left: 14.0_f32,
                        right: 14.0_f32,
                        top: 8.0_f32,
                        bottom: 8.0_f32,
                    }),
            )
            .show(ctx, |ui| {
                if active {
                    let bar = ui.allocate_space(Vec2::new(ui.available_width(), 2.0_f32)).1;
                    ui.painter()
                        .rect_filled(bar, Rounding::same(1.0_f32), EMERALD_ACCENT);
                    ui.add_space(6.0_f32);
                }

                ui.horizontal(|ui| {
                    draw_brand_logo(ui, active);
                    ui.add_space(4.0_f32);

                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0_f32, 1.0_f32);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("HyperClick")
                                    .size(18.0_f32)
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
                            let (status_label, status_color) = if active && delay_remaining_ms > 0 {
                                (
                                    format!("Delay {:.1}s...", (delay_remaining_ms as f32) / 1000.0),
                                    AMBER_ACCENT,
                                )
                            } else if active && pause_reason == 1 {
                                ("Over app (paused)".to_string(), AMBER_ACCENT)
                            } else if active && pause_reason == 2 {
                                ("Waiting for app".to_string(), AMBER_ACCENT)
                            } else if active && pause_reason == 3 {
                                ("Target busy".to_string(), AMBER_ACCENT)
                            } else if active {
                                ("Running".to_string(), EMERALD_ACCENT)
                            } else {
                                ("Ready".to_string(), TEXT_MUTED)
                            };
                            let (dot_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(8.0_f32), Sense::hover());
                            ui.painter()
                                .circle_filled(dot_rect.center(), 3.2_f32, status_color);
                            ui.label(
                                egui::RichText::new(status_label)
                                    .size(11.5_f32)
                                    .strong()
                                    .color(status_color),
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
                            if active && self.config.time_limit_enabled && time_remaining > 0 {
                                ui.label(
                                    egui::RichText::new(format!("· {time_remaining}s"))
                                        .monospace()
                                        .size(11.5_f32)
                                        .color(AMBER_ACCENT),
                                );
                            }
                            if total_clicks > 0
                                && ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("Reset")
                                                .size(11.0_f32)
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
                        let start_resp = ui.add(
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
                        );
                        start_resp.surrender_focus();
                        if start_resp.clicked() {
                            set_clicker_active(!active);
                        }
                    });
                });

                if uipi_blocked {
                    ui.add_space(4.0_f32);
                    ui.colored_label(
                        CRIMSON_ACCENT,
                        "Target window requires Administrator privileges.",
                    );
                }

            });
        {
            let r = header_resp.response.rect;
            let line_col = if frosted { border_frost() } else { BORDER_HAIRLINE };
            ctx.layer_painter(header_resp.response.layer_id).hline(
                screen_rect.x_range(),
                r.bottom() - 0.5_f32,
                Stroke::new(1.0_f32, line_col),
            );
        }

        let footer_resp = egui::TopBottomPanel::bottom("hc_footer")
            .show_separator_line(false)
            .frame(
                egui::Frame::none()
                    .fill(footer_bg)
                    .inner_margin(egui::Margin {
                        left: 14.0_f32,
                        right: 14.0_f32,
                        top: 7.0_f32,
                        bottom: 8.0_f32,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let update_btn_text = match &pending_release {
                        Some(tag) => format!("Update v{tag}"),
                        None => "Updates".to_string(),
                    };
                    let update_btn = if pending_release.is_some() {
                        egui::Button::new(
                            egui::RichText::new(update_btn_text)
                                .strong()
                                .color(BG_OBSIDIAN),
                        )
                        .fill(CYAN_ACCENT)
                        .stroke(Stroke::NONE)
                        .min_size(Vec2::new(86.0_f32, 26.0_f32))
                    } else {
                        egui::Button::new(update_btn_text)
                            .min_size(Vec2::new(78.0_f32, 26.0_f32))
                    };
                    if ui.add(update_btn).clicked() {
                        self.show_updates = true;
                    }

                    ui.add_space(4.0_f32);
                    seg_track(ui, |ui| {
                        if seg_button(ui, "Frosted", frosted, 56.0_f32).clicked() && !frosted {
                            self.config.ui_theme = UiTheme::Frosted;
                            apply_theme_visuals(ctx, self.config.ui_theme);
                            changed = true;
                        }
                        if seg_button(ui, "Normal", !frosted, 52.0_f32).clicked() && frosted {
                            self.config.ui_theme = UiTheme::Normal;
                            apply_theme_visuals(ctx, self.config.ui_theme);
                            changed = true;
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("Exit")
                                        .strong()
                                        .color(Color32::from_rgb(251, 113, 133)),
                                )
                                .fill(Color32::from_rgb(34, 14, 21))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(76, 26, 40)))
                                .min_size(Vec2::new(56.0_f32, 26.0_f32)),
                            )
                            .clicked()
                        {
                            self.trigger_clean_exit(ctx);
                        }
                        if ui
                            .add(
                                egui::Button::new("Minimize to Tray")
                                    .min_size(Vec2::new(118.0_f32, 26.0_f32)),
                            )
                            .clicked()
                        {
                            hide_main_window(&self.hidden_in_tray, ctx);
                        }
                    });
                });
            });
        {
            let r = footer_resp.response.rect;
            let line_col = if frosted { border_frost() } else { BORDER_HAIRLINE };
            ctx.layer_painter(footer_resp.response.layer_id).hline(
                screen_rect.x_range(),
                r.top() + 0.5_f32,
                Stroke::new(1.0_f32, line_col),
            );
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(egui::Margin {
                        left: 14.0_f32,
                        right: 14.0_f32,
                        top: 8.0_f32,
                        bottom: 6.0_f32,
                    }),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());

                        // Trigger Card
                        draw_studio_card(ui, "card_trigger", frosted, |ui| {
                            let mut header_changed = false;
                            draw_card_header(
                                ui,
                                frosted,
                                "Trigger",
                                "Bind a hotkey and choose which apps stay active.",
                                |ui| {
                                    if !self.config.selected_apps.is_empty()
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("×").size(11.0_f32),
                                                )
                                                .min_size(Vec2::new(22.0_f32, 22.0_f32)),
                                            )
                                            .on_hover_text("Clear app filter")
                                            .clicked()
                                    {
                                        self.config.selected_apps.clear();
                                        self.config.window_filter_enabled = false;
                                        header_changed = true;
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
                                },
                            );
                            changed |= header_changed;
                            ui.horizontal(|ui| {
                                    let hotkey_lbl = if self.capturing_hotkey {
                                        "Press key or mouse (Esc cancels)...".to_string()
                                    } else {
                                        format!("Key: {}", self.config.hotkey_label)
                                    };
                                    let well_bg = if frosted { bg_well_frost() } else { BG_WELL };
                                    let well_border = if frosted {
                                        border_control_frost()
                                    } else {
                                        BORDER_CONTROL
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
                                        well_bg
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if self.capturing_hotkey {
                                            CYAN_ACCENT
                                        } else {
                                            well_border
                                        },
                                    ))
                                    .rounding(Rounding::same(7.0_f32))
                                    .min_size(Vec2::new(172.0_f32, 27.0_f32));

                                    let hotkey_resp = ui.add(hotkey_btn);
                                    hotkey_resp.surrender_focus();
                                    if hotkey_resp.clicked() {
                                        if was_capturing_hotkey {
                                            self.capturing_hotkey = false;
                                            cancel_hotkey_capture();
                                        } else {
                                            self.picking_coord = false;
                                            self.capturing_hotkey = true;
                                            begin_hotkey_capture();
                                        }
                                    }

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            seg_track(ui, |ui| {
                                                let hold_resp = seg_button(
                                                    ui,
                                                    "Hold",
                                                    self.config.trigger_mode == TriggerMode::Hold,
                                                    56.0_f32,
                                                );
                                                hold_resp.surrender_focus();
                                                if hold_resp.clicked() {
                                                    self.config.trigger_mode = TriggerMode::Hold;
                                                    changed = true;
                                                }
                                                let toggle_resp = seg_button(
                                                    ui,
                                                    "Toggle",
                                                    self.config.trigger_mode == TriggerMode::Toggle,
                                                    62.0_f32,
                                                );
                                                toggle_resp.surrender_focus();
                                                if toggle_resp.clicked() {
                                                    self.config.trigger_mode = TriggerMode::Toggle;
                                                    changed = true;
                                                }
                                            });
                                        },
                                    );
                                });

                                ui.label(
                                    egui::RichText::new(
                                        "Click to bind any key or side mouse button · Hold or tap to toggle.",
                                    )
                                    .size(11.0_f32)
                                    .color(TEXT_MUTED),
                                );

                                ui.add_space(2.0_f32);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 14.0_f32;
                                    changed |= clean_check(
                                        ui,
                                        &mut self.config.esc_failsafe,
                                        "Stop on Esc",
                                    );
                                    changed |= clean_check(
                                        ui,
                                        &mut self.config.corner_failsafe,
                                        "Top-left failsafe",
                                    );
                                    changed |= clean_check(
                                        ui,
                                        &mut self.config.sound_feedback,
                                        "Click sound",
                                    );
                                });
                        });

                        ui.add_space(6.0_f32);

                        // Click Speed Card
                        let speed_badge = if is_unlimited {
                            format!("Max Speed · {}x", self.config.batch_size.clamp(1, 256))
                        } else if is_interval {
                            if self.config.interval_ms < 1000 {
                                format!("Every {} ms", self.config.interval_ms)
                            } else {
                                format!(
                                    "Every {:.1} s",
                                    (self.config.interval_ms as f64) / 1000.0
                                )
                            }
                        } else {
                            format!("{} CPS", self.config.target_cps)
                        };

                        draw_studio_card(ui, "card_speed", frosted, |ui| {
                            draw_card_header(
                                ui,
                                frosted,
                                "Click Speed",
                                "Balance raw pace with natural, human-like timing.",
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(speed_badge)
                                            .monospace()
                                            .size(12.0_f32)
                                            .strong()
                                            .color(CYAN_ACCENT),
                                    );
                                },
                            );
                            ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Profile")
                                            .size(11.5_f32)
                                            .color(TEXT_MUTED),
                                    );
                                    egui::ComboBox::from_id_salt("preset_combo")
                                        .width(128.0_f32)
                                        .selected_text(
                                            egui::RichText::new(&self.config.profile_name)
                                                .size(11.5_f32)
                                                .color(TEXT_PRIMARY),
                                        )
                                        .show_ui(ui, |ui| {
                                            for (key, label) in [
                                                ("slow_5s", "AFK Every 5s"),
                                                ("humanized_20", "Games 20 CPS"),
                                                ("fast_100", "Fast 100 CPS"),
                                                ("ultra_1000", "Ultra 1,000 CPS"),
                                                ("max_antifreeze", "Max Speed"),
                                            ] {
                                                if ui
                                                    .selectable_label(
                                                        self.config.profile_name == label,
                                                        label,
                                                    )
                                                    .clicked()
                                                {
                                                    self.config.apply_preset(key);
                                                    changed = true;
                                                }
                                            }
                                        });

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            seg_track(ui, |ui| {
                                                if seg_button(
                                                    ui,
                                                    "CPS",
                                                    !is_unlimited && !is_interval,
                                                    42.0_f32,
                                                )
                                                .clicked()
                                                {
                                                    self.config.interval_mode = false;
                                                    self.config.unlimited_anti_freeze = false;
                                                    if self.config.mode == ClickMode::MaxAntiFreeze {
                                                        self.config.mode = ClickMode::TargetCps;
                                                    }
                                                    self.config.profile_name = "Custom".to_string();
                                                    changed = true;
                                                }
                                                if seg_button(ui, "Every", is_interval, 48.0_f32)
                                                    .clicked()
                                                {
                                                    self.config.interval_mode = true;
                                                    self.config.unlimited_anti_freeze = false;
                                                    if self.config.mode == ClickMode::MaxAntiFreeze {
                                                        self.config.mode = ClickMode::TargetCps;
                                                    }
                                                    self.config.profile_name = "Custom".to_string();
                                                    changed = true;
                                                }
                                                if seg_button(ui, "Max", is_unlimited, 42.0_f32)
                                                    .clicked()
                                                {
                                                    self.config.unlimited_anti_freeze = true;
                                                    self.config.interval_mode = false;
                                                    if self.config.mode != ClickMode::BackgroundHwnd {
                                                        self.config.mode = ClickMode::MaxAntiFreeze;
                                                    }
                                                    self.config.profile_name = "Custom".to_string();
                                                    changed = true;
                                                }
                                            });
                                        },
                                    );
                                });

                                if is_interval {
                                    ui.horizontal(|ui| {
                                        let mut secs = (self
                                            .config
                                            .interval_ms
                                            .clamp(50, 3_600_000)
                                            as f64)
                                            / 1000.0;
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut secs)
                                                    .range(0.05..=3600.0)
                                                    .speed(0.1)
                                                    .fixed_decimals(2)
                                                    .suffix(" s"),
                                            )
                                            .changed()
                                        {
                                            self.config.interval_ms = (secs * 1000.0)
                                                .round()
                                                .clamp(50.0, 3_600_000.0)
                                                as u64;
                                            self.config.profile_name = "Custom".to_string();
                                            changed = true;
                                        }

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                seg_track(ui, |ui| {
                                                    for (ms, label) in [
                                                        (500u64, "0.5s"),
                                                        (5000u64, "5s"),
                                                        (30000u64, "30s"),
                                                        (60000u64, "60s"),
                                                    ] {
                                                        let selected =
                                                            self.config.interval_ms == ms;
                                                        if seg_button(ui, label, selected, 38.0_f32)
                                                            .clicked()
                                                        {
                                                            self.config.interval_ms = ms;
                                                            self.config.profile_name =
                                                                "Custom".to_string();
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                            },
                                        );
                                    });
                                } else if !is_unlimited {
                                    ui.horizontal(|ui| {
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut self.config.target_cps)
                                                    .range(1..=50000)
                                                    .suffix(" CPS"),
                                            )
                                            .changed()
                                        {
                                            self.config.profile_name = "Custom".to_string();
                                            changed = true;
                                        }

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                seg_track(ui, |ui| {
                                                    for preset in [10u32, 100, 1000, 3000] {
                                                        let is_selected =
                                                            self.config.target_cps == preset;
                                                        if seg_button(
                                                            ui,
                                                            &format!("{preset}"),
                                                            is_selected,
                                                            40.0_f32,
                                                        )
                                                        .clicked()
                                                        {
                                                            self.config.target_cps = preset;
                                                            self.config.profile_name =
                                                                "Custom".to_string();
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                            },
                                        );
                                    });
                                }

                                if is_unlimited {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("Burst size")
                                                .size(12.0_f32)
                                                .color(TEXT_SECONDARY),
                                        );
                                        let slider_w =
                                            (ui.available_width() - 48.0_f32).max(120.0_f32);
                                        if sleek_batch_slider(
                                            ui,
                                            &mut self.config.batch_size,
                                            slider_w,
                                        ) {
                                            self.config.profile_name = "Custom".to_string();
                                            changed = true;
                                        }
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{}x",
                                                self.config.batch_size.clamp(1, 256)
                                            ))
                                            .monospace()
                                            .size(12.0_f32)
                                            .color(CYAN_ACCENT),
                                        );
                                    });
                                    ui.label(
                                        egui::RichText::new(
                                            "Zero-sleep QPC spin bursts — adaptive anti-freeze, zero idle load",
                                        )
                                        .size(11.5_f32)
                                        .color(CYAN_ACCENT),
                                    );
                                } else {
                                    if !is_interval {
                                        let full_w = ui.available_width();
                                        if sleek_cps_slider(ui, &mut self.config.target_cps, full_w) {
                                            self.config.profile_name = "Custom".to_string();
                                            changed = true;
                                        }
                                    }

                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("Button hold %")
                                                .size(12.0_f32)
                                                .color(TEXT_SECONDARY),
                                        );
                                        let slider_w =
                                            (ui.available_width() - 168.0_f32).max(88.0_f32);
                                        changed |= sleek_pct_slider(
                                            ui,
                                            &mut self.config.duty_cycle_pct,
                                            slider_w,
                                        );
                                        changed |= ui
                                            .add(
                                                egui::DragValue::new(&mut self.config.duty_cycle_pct)
                                                    .range(0..=100)
                                                    .suffix("%"),
                                            )
                                            .changed();
                                        changed |= clean_check(
                                            ui,
                                            &mut self.config.gaussian_jitter_enabled,
                                            "Randomize",
                                        );
                                    });

                                    if self.config.gaussian_jitter_enabled {
                                        egui::Frame::none()
                                            .fill(if frosted { bg_well_frost() } else { BG_WELL })
                                            .stroke(Stroke::new(
                                                1.0_f32,
                                                if frosted { border_frost() } else { BORDER_HAIRLINE },
                                            ))
                                            .rounding(Rounding::same(7.0_f32))
                                            .inner_margin(egui::Margin::symmetric(8.0_f32, 5.0_f32))
                                            .show(ui, |ui| {
                                                ui.set_min_width(ui.available_width());
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.label(
                                                        egui::RichText::new("Spread:")
                                                            .size(11.5_f32)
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
                                                        egui::RichText::new("Move:")
                                                            .size(11.5_f32)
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
                                                    changed |= clean_check(
                                                        ui,
                                                        &mut self.config.fatigue_pause_enabled,
                                                        "Short pauses",
                                                    );
                                                });
                                            });
                                    }

                                    let timing_line = if self.config.duty_cycle_pct == 0 {
                                        format!("Instant tap · Pause: {}", format_duration_us(wait_us))
                                    } else {
                                        format!(
                                            "Hold: {} · Pause: {}",
                                            format_duration_us(click_us),
                                            format_duration_us(wait_us)
                                        )
                                    };
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            egui::RichText::new(timing_line)
                                                .size(11.5_f32)
                                                .color(TEXT_MUTED),
                                        );
                                        if !is_interval && self.config.target_cps > 500 {
                                            ui.label(
                                                egui::RichText::new(
                                                    "· Over 500 CPS can overwhelm older games",
                                                )
                                                .size(11.5_f32)
                                                .color(AMBER_ACCENT),
                                            );
                                        } else if self.config.duty_cycle_pct == 0
                                            && (is_interval || self.config.target_cps <= 100)
                                        {
                                            ui.label(
                                                egui::RichText::new(
                                                    "· Raise Hold % so games register clicks",
                                                )
                                                .size(11.5_f32)
                                                .color(TEXT_MUTED),
                                            );
                                        }
                                    });
                                }
                        });

                        ui.add_space(6.0_f32);

                        // Button & Position Card
                        draw_studio_card(ui, "card_button_pos", frosted, |ui| {
                            let mut header_changed = false;
                            draw_card_header(
                                ui,
                                frosted,
                                "Button & Position",
                                "Pick which mouse button fires and where clicks land.",
                                |ui| {
                                    seg_track(ui, |ui| {
                                        if seg_button(
                                            ui,
                                            "Single",
                                            self.config.click_type == ClickType::Single,
                                            44.0_f32,
                                        )
                                        .clicked()
                                        {
                                            self.config.click_type = ClickType::Single;
                                            header_changed = true;
                                        }
                                        if seg_button(
                                            ui,
                                            "Double",
                                            self.config.click_type == ClickType::Double,
                                            48.0_f32,
                                        )
                                        .clicked()
                                        {
                                            self.config.click_type = ClickType::Double;
                                            header_changed = true;
                                        }
                                        if seg_button(
                                            ui,
                                            "Triple",
                                            self.config.click_type == ClickType::Triple,
                                            44.0_f32,
                                        )
                                        .clicked()
                                        {
                                            self.config.click_type = ClickType::Triple;
                                            header_changed = true;
                                        }
                                        if seg_button(
                                            ui,
                                            "Hold",
                                            self.config.click_type == ClickType::Hold,
                                            42.0_f32,
                                        )
                                        .clicked()
                                        {
                                            self.config.click_type = ClickType::Hold;
                                            header_changed = true;
                                        }
                                    });
                                },
                            );
                            changed |= header_changed;
                            ui.horizontal(|ui| {
                                    changed |= Self::draw_interactive_mouse(ui, &mut self.config.button);
                                    ui.add_space(12.0_f32);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 5.0_f32;
                                        let btn_name = match self.config.button {
                                            ClickButton::Left => "Left Click",
                                            ClickButton::Middle => "Middle Wheel",
                                            ClickButton::Right => "Right Click",
                                            ClickButton::X1 => "Side 1 (Back)",
                                            ClickButton::X2 => "Side 2 (Forward)",
                                        };
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new("Button:")
                                                    .size(11.5_f32)
                                                    .color(TEXT_MUTED),
                                            );
                                            ui.label(
                                                egui::RichText::new(btn_name)
                                                    .size(12.5_f32)
                                                    .strong()
                                                    .color(CYAN_ACCENT),
                                            );
                                        });

                                        ui.label(
                                            egui::RichText::new("Position")
                                                .size(11.5_f32)
                                                .color(TEXT_MUTED),
                                        );
                                        ui.horizontal_wrapped(|ui| {
                                            seg_track(ui, |ui| {
                                                if seg_button(
                                                    ui,
                                                    "Cursor",
                                                    self.config.position_mode
                                                        == PositionMode::Cursor,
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
                                                    self.config.position_mode
                                                        == PositionMode::Sequence,
                                                    46.0_f32,
                                                )
                                                .clicked()
                                                {
                                                    self.config.position_mode =
                                                        PositionMode::Sequence;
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
                                                    self.capturing_hotkey = false;
                                                    self.picking_coord = true;
                                                    begin_coord_pick();
                                                }
                                            }
                                        });

                                        let pos_hint = match self.config.position_mode {
                                            PositionMode::Cursor => {
                                                "Clicks wherever your pointer rests on screen."
                                            }
                                            PositionMode::Fixed => {
                                                "Locks every click onto the coordinates below."
                                            }
                                            PositionMode::Sequence => {
                                                "Steps cleanly through your pinned spots in order."
                                            }
                                        };
                                        ui.label(
                                            egui::RichText::new(pos_hint)
                                                .size(11.0_f32)
                                                .color(TEXT_MUTED),
                                        );

                                        if self.config.position_mode == PositionMode::Fixed {
                                            ui.horizontal(|ui| {
                                                ui.label("X:");
                                                changed |= ui
                                                    .add(egui::DragValue::new(
                                                        &mut self.config.fixed_x,
                                                    ))
                                                    .changed();
                                                ui.label("Y:");
                                                changed |= ui
                                                    .add(egui::DragValue::new(
                                                        &mut self.config.fixed_y,
                                                    ))
                                                    .changed();
                                            });
                                        } else if self.config.position_mode == PositionMode::Sequence
                                        {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "{} spots",
                                                        self.config.waypoints.len()
                                                    ))
                                                    .size(11.5_f32)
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
                                                    .max_height(56.0_f32)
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
                                                                    .size(11.5_f32),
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

                                        if self.config.position_mode != PositionMode::Cursor {
                                            ui.horizontal_wrapped(|ui| {
                                                changed |= clean_check(
                                                    ui,
                                                    &mut self.config.tween_move_enabled,
                                                    "Smooth glide",
                                                );
                                                changed |= ui
                                                    .add_enabled(
                                                        self.config.tween_move_enabled,
                                                        egui::DragValue::new(
                                                            &mut self.config.tween_duration_ms,
                                                        )
                                                        .range(15..=400)
                                                        .suffix(" ms"),
                                                    )
                                                    .changed();
                                            });
                                        }

                                        let mut bg_mode =
                                            self.config.mode == ClickMode::BackgroundHwnd;
                                        if clean_check(
                                            ui,
                                            &mut bg_mode,
                                            "Click inside background window",
                                        ) {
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
                                            let title_w = ui.available_width().max(140.0_f32);
                                            changed |= ui
                                                .add(
                                                    egui::TextEdit::singleline(
                                                        &mut self.config.target_hwnd_title,
                                                    )
                                                    .desired_width(title_w)
                                                    .hint_text("Window title (e.g. Notepad)"),
                                                )
                                                .changed();
                                        }
                                    });
                                });
                        });

                        ui.add_space(6.0_f32);

                        // Limits & App Preferences Card
                        draw_studio_card(ui, "card_limits", frosted, |ui| {
                            draw_card_header(
                                ui,
                                frosted,
                                "Limits & Window",
                                "Cap long runs and set how HyperClick behaves.",
                                |_| {},
                            );
                            ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 12.0_f32;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0_f32;
                                        changed |= clean_check(
                                            ui,
                                            &mut self.config.click_limit_enabled,
                                            "Stop after",
                                        );
                                        changed |= ui
                                            .add_enabled(
                                                self.config.click_limit_enabled,
                                                egui::DragValue::new(
                                                    &mut self.config.click_limit_count,
                                                )
                                                .range(1..=10_000_000)
                                                .suffix(" clicks"),
                                            )
                                            .changed();
                                    });

                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0_f32;
                                        changed |= clean_check(
                                            ui,
                                            &mut self.config.time_limit_enabled,
                                            "Time limit",
                                        );
                                        changed |= ui
                                            .add_enabled(
                                                self.config.time_limit_enabled,
                                                egui::DragValue::new(
                                                    &mut self.config.time_limit_secs,
                                                )
                                                .range(1..=86_400)
                                                .suffix(" s"),
                                            )
                                            .changed();
                                    });

                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0_f32;
                                        ui.label(
                                            egui::RichText::new("Delay:")
                                                .size(12.0_f32)
                                                .color(TEXT_MUTED),
                                        );
                                        changed |= ui
                                            .add(
                                                egui::DragValue::new(
                                                    &mut self.config.start_delay_secs,
                                                )
                                                .range(0..=60)
                                                .suffix(" s"),
                                            )
                                            .changed();
                                    });
                                });

                                ui.add_space(2.0_f32);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 12.0_f32;
                                    if clean_check(
                                        ui,
                                        &mut self.config.always_on_top,
                                        "Always on top",
                                    ) {
                                        let level = if self.config.always_on_top {
                                            egui::WindowLevel::AlwaysOnTop
                                        } else {
                                            egui::WindowLevel::Normal
                                        };
                                        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                                            level,
                                        ));
                                        changed = true;
                                    }
                                    if clean_check(
                                        ui,
                                        &mut self.config.run_on_startup,
                                        "Launch with Windows",
                                    ) {
                                        set_run_on_startup(self.config.run_on_startup);
                                        changed = true;
                                    }
                                    changed |= clean_check(
                                        ui,
                                        &mut self.config.minimize_to_tray,
                                        "Minimize to tray on close",
                                    );
                                    if clean_check(
                                        ui,
                                        &mut self.config.auto_desktop_shortcut,
                                        "Desktop shortcut",
                                    ) {
                                        spawn_shortcut_sync(
                                            self.config.auto_desktop_shortcut,
                                            self.config.auto_desktop_shortcut,
                                        );
                                        changed = true;
                                    }
                                    if ui.small_button("Refresh Shortcut").clicked() {
                                        self.config.auto_desktop_shortcut = true;
                                        changed = true;
                                        let fb = self.shortcut_feedback.clone();
                                        let ctx_clone = ctx.clone();
                                        std::thread::spawn(move || {
                                            let msg = match sync_windows_shortcuts(true, true) {
                                                Ok(()) => "Desktop & Start Menu shortcuts updated".to_string(),
                                                Err(err) => format!("Shortcut error: {err}"),
                                            };
                                            if let Ok(mut guard) = fb.lock() {
                                                *guard = Some((msg, Instant::now()));
                                            }
                                            ctx_clone.request_repaint();
                                        });
                                    }
                                });
                                if let Ok(mut guard) = self.shortcut_feedback.try_lock() {
                                    if let Some((ref msg, at)) = *guard {
                                        if at.elapsed() < Duration::from_secs(5) {
                                            let col = if msg.starts_with("Shortcut error:") {
                                                CRIMSON_ACCENT
                                            } else {
                                                EMERALD_ACCENT
                                            };
                                            ui.label(egui::RichText::new(msg).size(11.0_f32).color(col));
                                        } else {
                                            *guard = None;
                                        }
                                    }
                                }
                        });
                    });
            });

        if self.show_choose_apps {
            let mut show_choose_apps = self.show_choose_apps;
            egui::Window::new("Choose Apps")
                .open(&mut show_choose_apps)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .constrain(true)
                .default_width(428.0_f32)
                .max_width(436.0_f32)
                .show(ctx, |ui| {
                    ui.set_min_width(404.0_f32);
                    ui.set_max_width(412.0_f32);
                    ui.label(
                        egui::RichText::new("Click only while one of these windows is focused:")
                            .size(12.0_f32)
                            .color(TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Clear").clicked() {
                            self.config.selected_apps.clear();
                            self.config.window_filter_enabled = false;
                            changed = true;
                        }
                        if ui.button("Refresh").clicked() {
                            self.open_apps_cache = enumerate_open_apps();
                        }
                        let search_w = ui.available_width().max(120.0_f32);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.app_search_query)
                                .hint_text("Filter open windows...")
                                .desired_width(search_w),
                        );
                    });
                    ui.separator();
                    let query_lower = self.app_search_query.trim().to_lowercase();
                    egui::ScrollArea::vertical().max_height(260.0_f32).show(ui, |ui| {
                        let mut shown_count = 0usize;
                        for app in &self.open_apps_cache {
                            if !query_lower.is_empty()
                                && !app.display_label.to_lowercase().contains(&query_lower)
                            {
                                continue;
                            }
                            shown_count += 1;
                            let mut selected = self.config.selected_apps.contains(&app.display_label);
                            if clean_check(ui, &mut selected, &app.display_label) {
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
                        if shown_count == 0 {
                            ui.label(
                                egui::RichText::new("No open windows match your filter.")
                                    .size(12.0_f32)
                                    .color(TEXT_MUTED),
                            );
                        }
                    });
                });
            self.show_choose_apps = show_choose_apps;
        }

        if self.show_updates {
            let mut show_updates = self.show_updates;
            let effective_repo = self.effective_github_repo();
            egui::Window::new("Updates (GitHub / Local)")
                .open(&mut show_updates)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .constrain(true)
                .default_width(452.0_f32)
                .max_width(460.0_f32)
                .show(ctx, |ui| {
                    ui.set_min_width(428.0_f32);
                    ui.set_max_width(436.0_f32);
                    let busy = self.update_in_progress.load(Ordering::Acquire);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(concat!("Version ", env!("CARGO_PKG_VERSION")))
                                .size(11.5_f32)
                                .color(TEXT_MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            changed |= clean_check(
                                ui,
                                &mut self.config.auto_check_updates,
                                "Auto-recheck every 15m",
                            );
                        });
                    });
                    ui.add_space(4.0_f32);

                    ui.label(egui::RichText::new("GitHub Releases").strong());
                    ui.horizontal(|ui| {
                        ui.add_sized([46.0_f32, 22.0_f32], egui::Label::new("Repo:"));
                        let field_w = ui.available_width().max(120.0_f32);
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(&mut self.config.github_repo)
                                    .desired_width(field_w)
                                    .hint_text("dayukas/hyperclick"),
                            )
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.add_sized([46.0_f32, 22.0_f32], egui::Label::new("Token:"));
                        let token_w = ui.available_width().max(120.0_f32);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.github_token)
                                .desired_width(token_w)
                                .password(true)
                                .hint_text("Optional token for private repo"),
                        );
                    });
                    let pending_tag = self
                        .available_release_tag
                        .try_lock()
                        .ok()
                        .and_then(|t| t.clone());
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!busy, egui::Button::new("Check for Updates"))
                            .clicked()
                        {
                            self.last_update_check = Instant::now();
                            Self::start_github_release_action(
                                effective_repo.clone(),
                                self.github_token.clone(),
                                false,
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
                            None => "Download & Install".to_string(),
                        };
                        if ui
                            .add_enabled(!busy, egui::Button::new(install_lbl))
                            .clicked()
                        {
                            Self::start_github_release_action(
                                effective_repo.clone(),
                                self.github_token.clone(),
                                true,
                                false,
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
                    let source_w = ui.available_width().max(120.0_f32);
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.config.source_dir)
                                .desired_width(source_w)
                                .hint_text(r"C:\path\to\hyperclick"),
                        )
                        .changed();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!busy, egui::Button::new("Git Pull & Rebuild"))
                            .clicked()
                        {
                            let _ = self.config.save_toml(default_config_path());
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
                            let _ = self.config.save_toml(default_config_path());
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
                            self.config =
                                HyperClickConfig::load_or_default(default_config_path());
                            apply_theme_visuals(ctx, self.config.ui_theme);
                            let level = if self.config.always_on_top {
                                egui::WindowLevel::AlwaysOnTop
                            } else {
                                egui::WindowLevel::Normal
                            };
                            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
                            spawn_shortcut_sync(self.config.auto_desktop_shortcut, false);
                            changed = true;
                            if let Ok(mut s) = self.update_status.lock() {
                                *s = "Reloaded hyperclick.toml settings.".to_string();
                            }
                        }
                    });

                    ui.separator();
                    ui.label(egui::RichText::new("Replace Binary (.exe)").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Swap & Relaunch").clicked() {
                            Self::apply_local_exe_swap(
                                self.local_exe_path.clone(),
                                self.update_status.clone(),
                                self.shutdown.clone(),
                                ctx.clone(),
                            );
                        }
                        let exe_w = ui.available_width().max(120.0_f32);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.local_exe_path)
                                .desired_width(exe_w)
                                .hint_text(r"C:\path\to\hyperclick.exe"),
                        );
                    });
                    if let Ok(msg) = self.update_status.try_lock() {
                        if !msg.is_empty() {
                            ui.add_space(4.0_f32);
                            ui.colored_label(CYAN_ACCENT, msg.as_str());
                        }
                    }
                });
            self.show_updates = show_updates;
        }

        if changed {
            self.atomic_cfg.publish(&self.config);
            wake_workers();
            let hook_sig = (
                self.config.hotkey_vk,
                self.config.hotkey_is_mouse,
                self.config.trigger_mode,
                self.config.esc_failsafe,
                self.config.button.vk_code(),
            );
            if hook_sig != self.last_hook_sig {
                self.last_hook_sig = hook_sig;
                update_hook_binding(
                    self.config.hotkey_vk,
                    self.config.hotkey_is_mouse,
                    self.config.trigger_mode,
                    self.config.esc_failsafe,
                    self.config.button.vk_code(),
                );
            }
            self.pending_save_at = Some(Instant::now() + Duration::from_millis(350));
        }

        if let Some(save_due) = self.pending_save_at {
            if Instant::now() >= save_due {
                self.flush_pending_save();
            }
        }

        if !self.hidden_in_tray.load(Ordering::Acquire) {
            if active {
                let interval_ms = if !focused {
                    600
                } else if is_unlimited {
                    160
                } else {
                    100
                };
                ctx.request_repaint_after(Duration::from_millis(interval_ms));
            } else if self.capturing_hotkey
                || self.picking_coord
                || self.update_in_progress.load(Ordering::Acquire)
            {
                ctx.request_repaint_after(Duration::from_millis(100));
            } else if self.pending_save_at.is_some() {
                ctx.request_repaint_after(Duration::from_millis(200));
            } else {
                ctx.request_repaint_after(Duration::from_secs(30));
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.flush_pending_save();
        set_clicker_active(false);
        self.shutdown.store(true, Ordering::Release);
        wake_workers();
        shutdown_hooks();
        self._tray = None;
    }
}
