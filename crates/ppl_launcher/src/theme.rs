//! 1:1 PPL Launcher dark frosted-glass emerald theme for `egui`,
//! custom Segoe UI / Consolas font loader (full Cyrillic + Latin + UI symbols),
//! true antialiased rounded-corner GPU mesh gradients, studio glow, and reusable controls.

use egui::epaint::{Mesh, Vertex};
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2, Rect,
    Sense, Stroke, Style, Vec2, Visuals,
};
use std::f32::consts::FRAC_PI_2;
use std::fs;

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(
        ((r as u32 * a as u32 + 127) / 255) as u8,
        ((g as u32 * a as u32 + 127) / 255) as u8,
        ((b as u32 * a as u32 + 127) / 255) as u8,
        a,
    )
}

// Exact PPL Launcher Palette (1:1 match with original v1.2.0 WPF design)
pub const C_BG_TOP: Color32 = Color32::from_rgb(10, 16, 20);
pub const C_BG_BOT: Color32 = Color32::from_rgb(11, 22, 23);
pub const C_NAV_BG: Color32 = rgba(9, 14, 18, 244);
pub const C_STAGE_TOP: Color32 = Color32::from_rgb(16, 44, 36);
pub const C_STAGE_BOT: Color32 = Color32::from_rgb(10, 18, 22);
pub const C_CARD: Color32 = rgba(17, 27, 32, 235);
pub const C_CARD_DARK: Color32 = rgba(13, 22, 27, 232);
pub const C_CARD_SOFT: Color32 = rgba(23, 35, 42, 232);
pub const C_ITEM_BG: Color32 = rgba(20, 31, 37, 220);
pub const C_INPUT_BG: Color32 = rgba(9, 15, 19, 235);
pub const C_LOG_BG: Color32 = rgba(8, 12, 16, 235);
pub const C_BORDER: Color32 = rgba(148, 179, 170, 74);
pub const C_BORDER_STRONG: Color32 = rgba(148, 179, 170, 118);
pub const C_EMERALD: Color32 = Color32::from_rgb(34, 197, 94);
pub const C_EMERALD_FG: Color32 = Color32::from_rgb(6, 20, 12);
pub const C_EMERALD_BORDER: Color32 = rgba(34, 197, 94, 128);
pub const C_MINT: Color32 = Color32::from_rgb(187, 247, 208);
pub const C_MINT_BRIGHT: Color32 = Color32::from_rgb(134, 239, 172);
pub const C_LOG_TEXT: Color32 = Color32::from_rgb(167, 243, 208);
pub const C_TEXT: Color32 = Color32::from_rgb(241, 245, 249);
pub const C_MUTED: Color32 = Color32::from_rgb(148, 163, 184);
pub const C_WARN: Color32 = Color32::from_rgb(245, 158, 11);
pub const C_GOLD: Color32 = Color32::from_rgb(250, 204, 21);
pub const C_GOLD_SOFT: Color32 = Color32::from_rgb(254, 240, 138);
pub const C_SKY: Color32 = Color32::from_rgb(125, 211, 252);
pub const C_ERR: Color32 = Color32::from_rgb(239, 68, 68);
pub const C_CANCEL_BG: Color32 = rgba(52, 24, 30, 224);
pub const C_CANCEL_FG: Color32 = Color32::from_rgb(254, 202, 202);
pub const C_CANCEL_BORDER: Color32 = rgba(239, 68, 68, 130);
pub const C_SEL_BG: Color32 = rgba(26, 68, 49, 215);
pub const C_SEL_BORDER: Color32 = rgba(34, 197, 94, 185);

pub fn install_fonts_and_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert("segoe_ui".into(), FontData::from_owned(bytes).into());
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "segoe_ui".into());
        }
    }
    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\segoeuib.ttf") {
        fonts.font_data.insert("segoe_ui_bold".into(), FontData::from_owned(bytes).into());
        fonts
            .families
            .insert(FontFamily::Name("bold".into()), vec!["segoe_ui_bold".into(), "segoe_ui".into()]);
    }
    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\seguisym.ttf") {
        fonts.font_data.insert("segoe_sym".into(), FontData::from_owned(bytes).into());
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.push("segoe_sym".into());
        }
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Name("bold".into())) {
            fam.push("segoe_sym".into());
        }
    }
    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts.font_data.insert("consolas".into(), FontData::from_owned(bytes).into());
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
            fam.insert(0, "consolas".into());
        }
    }
    ctx.set_fonts(fonts);

    let mut visuals = Visuals::dark();
    visuals.window_fill = C_BG_TOP;
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.extreme_bg_color = C_INPUT_BG;
    visuals.faint_bg_color = C_CARD_SOFT;
    visuals.override_text_color = Some(C_TEXT);
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(34, 197, 94, 80);
    visuals.selection.stroke = Stroke::new(1.0_f32, C_EMERALD);

    visuals.widgets.noninteractive.bg_fill = C_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = C_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, C_BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, C_TEXT);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = C_CARD_SOFT;
    visuals.widgets.inactive.weak_bg_fill = C_CARD_SOFT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, C_BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, C_TEXT);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(32, 49, 57, 240);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgba_unmultiplied(32, 49, 57, 240);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, C_EMERALD_BORDER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, C_TEXT);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = Color32::from_rgba_unmultiplied(22, 39, 46, 245);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgba_unmultiplied(22, 39, 46, 245);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, C_EMERALD);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, C_TEXT);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    let mut style = Style::default();
    style.visuals = visuals;
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.bar_inner_margin = 4.0;
    style.spacing.slider_rail_height = 5.0;
    ctx.set_style(style);
}

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn mono_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Paints a true rounded-corner smooth vertical gradient using a GPU triangle fan mesh
/// (zero square corner artifacts, single draw call), plus optional `stroke`.
pub fn paint_vertical_gradient(
    painter: &egui::Painter,
    rect: Rect,
    top: Color32,
    bottom: Color32,
    radius: f32,
    stroke: Stroke,
) {
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return;
    }
    let r = radius.clamp(0.0, (rect.width().min(rect.height())) * 0.5);
    let h = rect.height().max(1.0);
    let color_at_y = |y: f32| -> Color32 { lerp_color(top, bottom, (y - rect.top()) / h) };

    let mut perimeter: Vec<Pos2> = Vec::with_capacity(40);
    if r < 0.5 {
        perimeter.push(rect.left_top());
        perimeter.push(rect.right_top());
        perimeter.push(rect.right_bottom());
        perimeter.push(rect.left_bottom());
    } else {
        let segs = 8usize;
        let corners = [
            (Pos2::new(rect.right() - r, rect.top() + r), -FRAC_PI_2, 0.0),
            (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0, FRAC_PI_2),
            (Pos2::new(rect.left() + r, rect.bottom() - r), FRAC_PI_2, std::f32::consts::PI),
            (Pos2::new(rect.left() + r, rect.top() + r), std::f32::consts::PI, std::f32::consts::PI + FRAC_PI_2),
        ];
        for (center, a0, a1) in corners {
            for s in 0..=segs {
                let a = a0 + (a1 - a0) * (s as f32 / segs as f32);
                perimeter.push(Pos2::new(center.x + a.cos() * r, center.y + a.sin() * r));
            }
        }
    }

    let mut mesh = Mesh::default();
    let c = rect.center();
    mesh.vertices.push(Vertex {
        pos: c,
        uv: egui::epaint::WHITE_UV,
        color: color_at_y(c.y),
    });
    for &pt in &perimeter {
        mesh.vertices.push(Vertex {
            pos: pt,
            uv: egui::epaint::WHITE_UV,
            color: color_at_y(pt.y),
        });
    }
    let n = perimeter.len() as u32;
    for i in 0..n {
        let next = if i + 1 == n { 1 } else { i + 2 };
        mesh.indices.extend_from_slice(&[0, i + 1, next]);
    }
    painter.add(egui::Shape::mesh(mesh));

    if stroke.width > 0.0 {
        painter.rect_stroke(rect, CornerRadius::same(r.round() as u8), stroke, egui::StrokeKind::Inside);
    }
}

/// Paints a silky-smooth GPU vertex-interpolated radial studio glow (zero banding!).
pub fn paint_stage_center_glow(painter: &egui::Painter, rect: Rect, center: Pos2) {
    let clip = painter.with_clip_rect(rect.shrink(2.0));
    let rx = (rect.width() * 0.36).max(80.0);
    let ry = (rect.height() * 0.54).max(80.0);
    let segs = 40u32;
    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex {
        pos: center,
        uv: egui::epaint::WHITE_UV,
        color: Color32::from_rgba_unmultiplied(24, 128, 92, 42),
    });
    for i in 0..segs {
        let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
        mesh.vertices.push(Vertex {
            pos: Pos2::new(center.x + a.cos() * rx, center.y + a.sin() * ry),
            uv: egui::epaint::WHITE_UV,
            color: Color32::from_rgba_unmultiplied(24, 128, 92, 0),
        });
    }
    for i in 0..segs {
        let next = if i + 1 == segs { 1 } else { i + 2 };
        mesh.indices.extend_from_slice(&[0, i + 1, next]);
    }
    clip.add(egui::Shape::mesh(mesh));
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8 };
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

pub fn card_frame(margin: Margin) -> egui::Frame {
    egui::Frame::NONE
        .fill(C_CARD)
        .stroke(Stroke::new(1.0_f32, C_BORDER))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(margin)
}

pub fn dark_card_frame(margin: Margin) -> egui::Frame {
    egui::Frame::NONE
        .fill(C_CARD_DARK)
        .stroke(Stroke::new(1.0_f32, C_BORDER))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(margin)
}

pub fn emerald_card_frame(margin: Margin) -> egui::Frame {
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(15, 38, 33, 236))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(34, 197, 94, 96)))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(margin)
}

pub fn pill_badge(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32, border: Color32) {
    egui::Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(fg).font(bold_font(11.8)));
        });
}

pub fn action_button(
    ui: &mut egui::Ui,
    text: &str,
    bg: Color32,
    fg: Color32,
    border: Color32,
    size: Vec2,
    radius: u8,
    font_size: f32,
    bold: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let mut fill = bg;
        if !ui.is_enabled() {
            fill = Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), (bg.a() as f32 * 0.45) as u8);
        } else if resp.is_pointer_button_down_on() {
            fill = lerp_color(bg, Color32::BLACK, 0.14);
        } else if resp.hovered() {
            fill = lerp_color(bg, Color32::WHITE, 0.08);
        }
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(radius), fill);
        p.rect_stroke(rect, CornerRadius::same(radius), Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);

        let fid = if bold { bold_font(font_size) } else { FontId::proportional(font_size) };
        let txt_col = if ui.is_enabled() { fg } else { Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 120) };
        p.text(rect.center(), egui::Align2::CENTER_CENTER, text, fid, txt_col);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Primary glowing emerald PLAY CTA button (1:1 with original `01_play.png`).
pub fn play_cta_button(
    ui: &mut egui::Ui,
    text: &str,
    bg: Color32,
    fg: Color32,
    border: Color32,
    glow_color: Option<Color32>,
    size: Vec2,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if let Some(gc) = glow_color {
            if ui.is_enabled() {
                p.rect_filled(
                    rect.expand2(Vec2::new(6.0, 5.0)),
                    CornerRadius::same(16),
                    Color32::from_rgba_unmultiplied(gc.r(), gc.g(), gc.b(), 22),
                );
                p.rect_filled(
                    rect.expand2(Vec2::new(2.5, 2.5)),
                    CornerRadius::same(14),
                    Color32::from_rgba_unmultiplied(gc.r(), gc.g(), gc.b(), 44),
                );
            }
        }
        let mut fill = bg;
        if !ui.is_enabled() {
            fill = Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 120);
        } else if resp.is_pointer_button_down_on() {
            fill = lerp_color(bg, Color32::BLACK, 0.12);
        } else if resp.hovered() {
            fill = lerp_color(bg, Color32::WHITE, 0.09);
        }
        p.rect_filled(rect, CornerRadius::same(12), fill);
        p.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
        p.text(rect.center(), egui::Align2::CENTER_CENTER, text, bold_font(15.5), fg);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[derive(Clone, Copy)]
pub enum WinBtnKind {
    Minimize,
    Maximize,
    Close,
}

/// Crisp `30×30` rounded `8px` dark square window control button with vector-painted glyph (`—`, `□`, `×`).
pub fn window_ctrl_button(ui: &mut egui::Ui, kind: WinBtnKind) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let is_close = matches!(kind, WinBtnKind::Close);
        let fill = if resp.is_pointer_button_down_on() {
            if is_close { Color32::from_rgb(185, 42, 42) } else { lerp_color(C_CARD_SOFT, Color32::BLACK, 0.14) }
        } else if resp.hovered() {
            if is_close { Color32::from_rgba_unmultiplied(150, 36, 44, 220) } else { lerp_color(C_CARD_SOFT, Color32::WHITE, 0.09) }
        } else {
            C_CARD_SOFT
        };
        let border = if resp.hovered() && is_close { C_CANCEL_BORDER } else { C_BORDER };
        let fg = if resp.hovered() { Color32::WHITE } else { C_TEXT };
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(8), fill);
        p.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);

        let c = rect.center();
        match kind {
            WinBtnKind::Minimize => {
                p.line_segment(
                    [Pos2::new(c.x - 5.0, c.y + 0.5), Pos2::new(c.x + 5.0, c.y + 0.5)],
                    Stroke::new(1.4_f32, fg),
                );
            }
            WinBtnKind::Maximize => {
                let sq = Rect::from_center_size(c, Vec2::splat(9.0));
                p.rect_stroke(sq, CornerRadius::same(1), Stroke::new(1.3_f32, fg), egui::StrokeKind::Inside);
            }
            WinBtnKind::Close => {
                let d = 4.4;
                p.line_segment([Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)], Stroke::new(1.45_f32, fg));
                p.line_segment([Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)], Stroke::new(1.45_f32, fg));
            }
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn progress_bar(ui: &mut egui::Ui, pct: f32, height: f32) {
    let width = ui.available_width().max(60.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        let r = CornerRadius::same((height * 0.5).round() as u8);
        let p = ui.painter();
        p.rect_filled(rect, r, Color32::from_rgba_unmultiplied(6, 12, 16, 185));
        let frac = (pct / 100.0).clamp(0.0, 1.0);
        if frac > 0.005 {
            let fill_rect = Rect::from_min_size(rect.min, Vec2::new((rect.width() * frac).max(height), height));
            p.rect_filled(fill_rect, r, C_EMERALD);
        }
    }
}

pub fn section_header(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(C_MUTED).font(bold_font(11.0)));
}
