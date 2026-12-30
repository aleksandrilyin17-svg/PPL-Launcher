//! 1:1 PPL Launcher dark frosted-glass emerald theme for `egui`,
//! custom Segoe UI / Consolas font loader (full Cyrillic + Latin + UI symbols),
//! and reusable custom-painted cards, gradient backgrounds, pills, and progress bars.

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2, Rect, Sense, Stroke, Style, Vec2, Visuals};
use std::fs;

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(
        ((r as u32 * a as u32 + 127) / 255) as u8,
        ((g as u32 * a as u32 + 127) / 255) as u8,
        ((b as u32 * a as u32 + 127) / 255) as u8,
        a,
    )
}

// Exact PPL Launcher Palette (1:1 match with MainWindow.cs / SetupWindow.cs / UpdateWindow.cs)
pub const C_BG_TOP: Color32 = Color32::from_rgb(10, 16, 20);
pub const C_BG_BOT: Color32 = Color32::from_rgb(13, 27, 27);
pub const C_NAV_BG: Color32 = rgba(8, 12, 16, 235);
pub const C_STAGE_TOP: Color32 = Color32::from_rgb(15, 42, 35);
#[allow(dead_code)]
pub const C_STAGE_MID: Color32 = Color32::from_rgb(13, 28, 30);
pub const C_STAGE_BOT: Color32 = Color32::from_rgb(10, 18, 22);
pub const C_CARD: Color32 = rgba(19, 29, 34, 232);
pub const C_CARD_DARK: Color32 = rgba(14, 24, 29, 222);
pub const C_CARD_SOFT: Color32 = rgba(26, 39, 46, 225);
pub const C_ITEM_BG: Color32 = rgba(22, 34, 40, 210);
pub const C_INPUT_BG: Color32 = rgba(10, 15, 18, 220);
pub const C_LOG_BG: Color32 = rgba(7, 11, 14, 220);
pub const C_BORDER: Color32 = rgba(148, 179, 170, 78);
pub const C_BORDER_STRONG: Color32 = rgba(148, 179, 170, 115);
pub const C_EMERALD: Color32 = Color32::from_rgb(34, 197, 94);
#[allow(dead_code)]
pub const C_EMERALD_HOVER: Color32 = Color32::from_rgb(52, 211, 108);
pub const C_EMERALD_FG: Color32 = Color32::from_rgb(6, 20, 12);
pub const C_EMERALD_BORDER: Color32 = rgba(34, 197, 94, 120);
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
pub const C_CANCEL_BG: Color32 = rgba(58, 28, 34, 215);
pub const C_CANCEL_FG: Color32 = Color32::from_rgb(254, 202, 202);
pub const C_CANCEL_BORDER: Color32 = rgba(239, 68, 68, 135);
pub const C_SEL_BG: Color32 = rgba(34, 197, 94, 58);
pub const C_SEL_BORDER: Color32 = rgba(34, 197, 94, 175);

pub fn install_fonts_and_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Load native Windows Segoe UI (crisp Cyrillic + Latin + UI symbols identical to WPF)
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
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 58));
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, C_TEXT);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(34, 52, 60, 240);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgba_unmultiplied(34, 52, 60, 240);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, C_EMERALD_BORDER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, C_TEXT);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = Color32::from_rgba_unmultiplied(24, 42, 48, 245);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgba_unmultiplied(24, 42, 48, 245);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, C_EMERALD);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, C_TEXT);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    let mut style = Style::default();
    style.visuals = visuals;
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.scroll.bar_width = 7.0;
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

/// Paints a smooth vertical linear gradient inside a clipped rounded rectangle.
pub fn paint_vertical_gradient(
    painter: &egui::Painter,
    rect: Rect,
    top: Color32,
    bottom: Color32,
    radius: f32,
    stroke: Stroke,
) {
    let steps = 24usize;
    let clip_painter = painter.with_clip_rect(rect);
    let h = rect.height() / steps as f32;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let c = lerp_color(top, bottom, t);
        let y0 = rect.top() + i as f32 * h;
        let y1 = if i + 1 == steps { rect.bottom() } else { y0 + h + 0.7 };
        let r = Rect::from_min_max(Pos2::new(rect.left(), y0), Pos2::new(rect.right(), y1));
        clip_painter.rect_filled(r, 0.0, c);
    }
    if stroke.width > 0.0 {
        painter.rect_stroke(rect, CornerRadius::same(radius as u8), stroke, egui::StrokeKind::Inside);
    }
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
        .corner_radius(CornerRadius::same(14))
        .inner_margin(margin)
}

pub fn dark_card_frame(margin: Margin) -> egui::Frame {
    egui::Frame::NONE
        .fill(C_CARD_DARK)
        .stroke(Stroke::new(1.0_f32, C_BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(margin)
}

pub fn emerald_card_frame(margin: Margin) -> egui::Frame {
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(16, 40, 35, 232))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(34, 197, 94, 100)))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(margin)
}

pub fn pill_badge(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32, border: Color32) {
    egui::Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(9, 4))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(fg).font(bold_font(11.5)));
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
            fill = lerp_color(bg, Color32::WHITE, 0.10);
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

pub fn progress_bar(ui: &mut egui::Ui, pct: f32, height: f32) {
    let width = ui.available_width().max(60.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        let r = CornerRadius::same((height * 0.5).round() as u8);
        let p = ui.painter();
        p.rect_filled(rect, r, Color32::from_rgba_unmultiplied(6, 12, 16, 175));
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
