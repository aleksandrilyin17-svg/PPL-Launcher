//! 4 Native Hub Tabs:
//! - Wardrobe (`Гардероб`) — 1:1 with `docs/screenshots/02_wardrobe.png`
//! - Screenshots (`Снимки`) — with thumbnail cache, Open / Copy CF_DIB / Delete
//! - Schematics (`Схемы`) — clean "Это в разработке" / "Work in progress" placeholder (`AGENTS.md` rule)
//! - Advent (`Адвент`) — 41-day Dec 1 – Jan 10 calendar, 1:1 with `docs/screenshots/04_advent.png`

use crate::avatar3d::Avatar3DScene;
use crate::theme::*;
use egui::{Color32, CornerRadius, Margin, Rect, RichText, Sense, Stroke, Vec2};
use ppl_core_lib::bbmodel;
use ppl_core_lib::cosmetics;
use ppl_core_lib::holiday;
use ppl_core_lib::lang;
use ppl_core_lib::screenshots::{self, ShotEntry};
use ppl_core_lib::win32_util;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

pub struct HubState {
    pub selected_slot_idx: usize,
    pub selected_advent_day: i32,
    pub shots: Vec<ShotEntry>,
    pub shots_loaded: bool,
    pub shot_thumbs: HashMap<PathBuf, egui::TextureHandle>,
}

impl HubState {
    pub fn new() -> Self {
        let cur_day = holiday::get_current_advent_day(41);
        Self {
            selected_slot_idx: 0,
            selected_advent_day: cur_day.clamp(1, 41),
            shots: Vec::new(),
            shots_loaded: false,
            shot_thumbs: HashMap::new(),
        }
    }

    pub fn reload_shots(&mut self) {
        self.shots = screenshots::load_shots();
        self.shots_loaded = true;
        // Evict stale textures for deleted files
        let valid: std::collections::HashSet<&PathBuf> = self.shots.iter().map(|s| &s.full_path).collect();
        self.shot_thumbs.retain(|k, _| valid.contains(k));
    }

    fn ensure_thumb(&mut self, ctx: &egui::Context, path: &PathBuf) -> Option<egui::TextureId> {
        if let Some(h) = self.shot_thumbs.get(path) {
            return Some(h.id());
        }
        let bytes = fs::read(path).ok()?;
        let img = bbmodel::decode_png_rgba(&bytes)?;
        // Downscale large screenshots for crisp, low-VRAM thumbnail display (max 360px wide)
        let (tw, th, data) = downscale_rgba(&img.data, img.width, img.height, 360);
        let ci = egui::ColorImage::from_rgba_unmultiplied([tw as usize, th as usize], &data);
        let key = format!("shot_thumb_{}", path.display());
        let handle = ctx.load_texture(key, ci, egui::TextureOptions::LINEAR);
        let id = handle.id();
        self.shot_thumbs.insert(path.clone(), handle);
        Some(id)
    }
}

fn downscale_rgba(src: &[u8], w: u32, h: u32, max_w: u32) -> (u32, u32, Vec<u8>) {
    if w <= max_w || w == 0 || h == 0 {
        return (w, h, src.to_vec());
    }
    let nw = max_w;
    let nh = ((h as u64 * nw as u64) / w as u64).max(1) as u32;
    let mut out = vec![0u8; (nw * nh * 4) as usize];
    for y in 0..nh {
        let sy = ((y as u64 * h as u64) / nh as u64).min(h as u64 - 1) as usize;
        for x in 0..nw {
            let sx = ((x as u64 * w as u64) / nw as u64).min(w as u64 - 1) as usize;
            let si = (sy * w as usize + sx) * 4;
            let di = (y as usize * nw as usize + x as usize) * 4;
            out[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
    (nw, nh, out)
}

pub enum HubAction {
    None,
    CosmeticsChanged,
    Toast(String),
}

// ============================================================================
// 1. Wardrobe Tab (`Гардероб`) — 1:1 with `docs/screenshots/02_wardrobe.png`
// ============================================================================

pub fn draw_wardrobe_tab(
    ui: &mut egui::Ui,
    state: &mut HubState,
    wardrobe_scene: &mut Avatar3DScene,
    wardrobe_tex_id: Option<egui::TextureId>,
    wardrobe_rect_out: &mut Option<Rect>,
) -> HubAction {
    let mut action = HubAction::None;
    let slots = cosmetics::slots();
    if state.selected_slot_idx >= slots.len() {
        state.selected_slot_idx = 0;
    }

    let area = ui.available_rect_before_wrap().shrink2(Vec2::new(18.0, 14.0));
    let left_w = 248.0f32;
    let right_w = 342.0f32;
    let gap = 14.0f32;
    let center_w = (area.width() - left_w - right_w - gap * 2.0).max(200.0);

    let left_rect = Rect::from_min_size(area.min, Vec2::new(left_w, area.height()));
    let center_rect = Rect::from_min_size(
        egui::Pos2::new(left_rect.right() + gap, area.top()),
        Vec2::new(center_w, area.height()),
    );
    let right_rect = Rect::from_min_size(
        egui::Pos2::new(center_rect.right() + gap, area.top()),
        Vec2::new(right_w, area.height()),
    );

    // LEFT COLUMN: Slots List + Custom Cape PNG + Unequip All
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left_rect), |ui| {
        card_frame(Margin::same(14)).show(ui, |ui| {
            ui.set_min_size(Vec2::new(left_w - 28.0, area.height() - 28.0));
            ui.label(RichText::new(lang::t("ГАРДЕРОБ", "WARDROBE")).color(C_MINT_BRIGHT).font(bold_font(11.0)));
            ui.label(RichText::new(lang::t("Слоты образа", "Outfit Slots")).color(C_TEXT).font(bold_font(17.0)));
            ui.add_space(10.0);

            let list_h = (area.height() - 165.0).max(160.0);
            egui::ScrollArea::vertical()
                .id_salt("wardrobe_slots_scroll")
                .max_height(list_h)
                .show(ui, |ui| {
                for (idx, slot) in slots.iter().enumerate() {
                    let is_sel = idx == state.selected_slot_idx;
                    let eq_key = cosmetics::get_selected(slot.key);
                    let eq_item = slot.items.iter().find(|it| it.key == eq_key);
                    let sub_lbl = if eq_key == "NONE" {
                        lang::t("Не надето", "None")
                    } else {
                        eq_item.map(|i| i.title()).unwrap_or(eq_key.as_str())
                    };
                    let dot_col = eq_item
                        .map(|i| Color32::from_rgb(i.swatch_rgb[0], i.swatch_rgb[1], i.swatch_rgb[2]))
                        .unwrap_or(Color32::from_rgb(70, 88, 96));

                    let bg = if is_sel { C_SEL_BG } else { C_ITEM_BG };
                    let border = if is_sel { C_SEL_BORDER } else { C_BORDER };
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
                    let p = ui.painter();
                    let fill = if resp.hovered() && !is_sel { lerp_color(bg, Color32::WHITE, 0.05) } else { bg };
                    p.rect_filled(r, CornerRadius::same(10), fill);
                    p.rect_stroke(r, CornerRadius::same(10), Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);

                    // Swatch circle
                    p.circle_filled(egui::Pos2::new(r.left() + 18.0, r.center().y), 6.0, dot_col);
                    p.text(
                        egui::Pos2::new(r.left() + 34.0, r.top() + 14.0),
                        egui::Align2::LEFT_CENTER,
                        slot.title(),
                        bold_font(13.0),
                        if is_sel { C_MINT } else { C_TEXT },
                    );
                    p.text(
                        egui::Pos2::new(r.left() + 34.0, r.top() + 32.0),
                        egui::Align2::LEFT_CENTER,
                        sub_lbl,
                        egui::FontId::proportional(11.0),
                        if eq_key == "NONE" { C_MUTED } else { C_MINT_BRIGHT },
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        state.selected_slot_idx = idx;
                        // Automatically rotate to back when selecting Capes/Wings/Back, front otherwise
                        if matches!(slot.key, "CAPES" | "WINGS" | "BACK") {
                            wardrobe_scene.target_yaw = 198.0;
                        } else {
                            wardrobe_scene.target_yaw = 18.0;
                        }
                    }
                    ui.add_space(5.0);
                }
            });

            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.horizontal(|ui| {
                    let half = (ui.available_width() - 6.0) * 0.5;
                    if action_button(
                        ui,
                        lang::t("+ Плащ PNG", "+ Cape PNG"),
                        C_CARD_SOFT,
                        C_MINT,
                        C_EMERALD_BORDER,
                        Vec2::new(half, 34.0),
                        8,
                        12.0,
                        true,
                    )
                    .clicked()
                    {
                        if let Some(p) = win32_util::pick_file_dialog(
                            lang::t("Выбери PNG текстуру плаща", "Select Cape PNG texture"),
                            &[("PNG Image", "*.png")],
                        ) {
                            if cosmetics::import_custom_cape(&p) {
                                cosmetics::set_selected("CAPES", "CUSTOM_PNG");
                                wardrobe_scene.target_yaw = 198.0;
                                action = HubAction::CosmeticsChanged;
                            } else {
                                action = HubAction::Toast(
                                    lang::t("Не удалось загрузить PNG плаща", "Failed to load cape PNG").into(),
                                );
                            }
                        }
                    }
                    ui.add_space(6.0);
                    if action_button(
                        ui,
                        lang::t("Снять всё", "Clear all"),
                        C_CANCEL_BG,
                        C_CANCEL_FG,
                        C_CANCEL_BORDER,
                        Vec2::new(half, 34.0),
                        8,
                        12.0,
                        true,
                    )
                    .clicked()
                    {
                        cosmetics::clear_all();
                        action = HubAction::CosmeticsChanged;
                    }
                });
            });
        });
    });

    // CENTER COLUMN: Interactive 3D Avatar + Rotate 180° pill
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(center_rect), |ui| {
        paint_vertical_gradient(
            ui.painter(),
            center_rect,
            Color32::from_rgba_unmultiplied(15, 42, 35, 195),
            Color32::from_rgba_unmultiplied(10, 18, 22, 215),
            14.0,
            Stroke::new(1.0_f32, C_BORDER),
        );

        let av_rect = Rect::from_min_max(
            egui::Pos2::new(center_rect.left() + 8.0, center_rect.top() + 8.0),
            egui::Pos2::new(center_rect.right() - 8.0, center_rect.bottom() - 56.0),
        );
        *wardrobe_rect_out = Some(av_rect);

        if let Some(tid) = wardrobe_tex_id {
            ui.painter().image(
                tid,
                av_rect,
                Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        let drag = ui.interact(av_rect, ui.id().with("wardrobe_av_drag"), Sense::drag());
        if drag.dragged() {
            wardrobe_scene.is_dragging = true;
            wardrobe_scene.drag_delta(drag.drag_delta().x);
        } else {
            wardrobe_scene.is_dragging = false;
        }
        if drag.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }

        // Bottom pill: Rotate 180°
        let btn_w = 236.0f32;
        let btn_rect = Rect::from_center_size(
            egui::Pos2::new(center_rect.center().x, center_rect.bottom() - 28.0),
            Vec2::new(btn_w, 32.0),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(btn_rect), |ui| {
            if action_button(
                ui,
                lang::t("↻ Повернуть 180° • Тяни мышкой", "↻ Turn 180° • Drag to spin"),
                C_CARD_DARK,
                C_MINT,
                C_EMERALD_BORDER,
                Vec2::new(btn_w, 32.0),
                16,
                12.0,
                true,
            )
            .clicked()
            {
                wardrobe_scene.toggle_flip_180();
            }
        });
    });

    // RIGHT COLUMN: Items inside selected slot
    let slot = &slots[state.selected_slot_idx];
    let current_key = cosmetics::get_selected(slot.key);

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(right_rect), |ui| {
        card_frame(Margin::same(14)).show(ui, |ui| {
            ui.set_min_size(Vec2::new(right_w - 28.0, area.height() - 28.0));
            ui.horizontal(|ui| {
                ui.label(RichText::new(slot.title()).color(C_TEXT).font(bold_font(17.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    pill_badge(
                        ui,
                        &format!("{}", slot.items.len()),
                        C_MINT_BRIGHT,
                        C_CARD_DARK,
                        C_BORDER,
                    );
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(lang::t(
                    "Косметика синхронизируется с Minecraft 26.3 мгновенно",
                    "Cosmetics sync with Minecraft 26.3 immediately",
                ))
                .color(C_MUTED)
                .size(11.5),
            );
            ui.add_space(10.0);

            egui::ScrollArea::vertical()
                .id_salt("wardrobe_items_scroll")
                .max_height((area.height() - 102.0).max(160.0))
                .show(ui, |ui| {
                    for it in &slot.items {
                        let is_eq = current_key == it.key;
                        let bg = if is_eq { C_SEL_BG } else { C_ITEM_BG };
                        let border = if is_eq { C_SEL_BORDER } else { C_BORDER };

                        egui::Frame::NONE
                            .fill(bg)
                            .stroke(Stroke::new(1.0_f32, border))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    // Swatch dot
                                    let (dr, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                    let sw = Color32::from_rgb(it.swatch_rgb[0], it.swatch_rgb[1], it.swatch_rgb[2]);
                                    ui.painter().circle_filled(dr.center(), 6.5, sw);
                                    ui.painter().circle_stroke(dr.center(), 6.5, Stroke::new(1.0_f32, C_BORDER_STRONG));

                                    ui.vertical(|ui| {
                                        ui.set_max_width((right_w - 165.0).max(100.0));
                                        ui.label(
                                            RichText::new(it.title())
                                                .color(if is_eq { C_MINT } else { C_TEXT })
                                                .font(bold_font(13.0)),
                                        );
                                        ui.label(RichText::new(it.desc()).color(C_MUTED).size(11.2));
                                    });

                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let lbl = if is_eq {
                                            lang::t("✓ Надето", "✓ Equipped")
                                        } else {
                                            lang::t("Надеть", "Equip")
                                        };
                                        let b_bg = if is_eq { C_EMERALD } else { C_CARD_SOFT };
                                        let b_fg = if is_eq { C_EMERALD_FG } else { C_TEXT };
                                        let b_bd = if is_eq { C_EMERALD_BORDER } else { C_BORDER };
                                        if action_button(ui, lbl, b_bg, b_fg, b_bd, Vec2::new(84.0, 28.0), 7, 11.5, true)
                                            .clicked()
                                        {
                                            cosmetics::set_selected(slot.key, it.key);
                                            action = HubAction::CosmeticsChanged;
                                        }
                                    });
                                });
                            });
                        ui.add_space(6.0);
                    }
                });
        });
    });

    action
}

// ============================================================================
// 2. Screenshots Tab (`Снимки`)
// ============================================================================

pub fn draw_screenshots_tab(ui: &mut egui::Ui, ctx: &egui::Context, state: &mut HubState) -> HubAction {
    let mut action = HubAction::None;
    if !state.shots_loaded {
        state.reload_shots();
    }

    let area = ui.available_rect_before_wrap().shrink2(Vec2::new(22.0, 16.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(area), |ui| {
        // Header row
        ui.horizontal(|ui| {
            ui.label(RichText::new(lang::t("Снимки экрана", "Screenshots")).color(C_TEXT).font(bold_font(20.0)));
            ui.add_space(8.0);
            pill_badge(
                ui,
                &format!("{}", state.shots.len()),
                C_MINT,
                Color32::from_rgba_unmultiplied(34, 197, 94, 40),
                C_EMERALD_BORDER,
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if action_button(
                    ui,
                    lang::t("Папка снимков", "Open folder"),
                    C_CARD_SOFT,
                    C_TEXT,
                    C_BORDER,
                    Vec2::new(124.0, 32.0),
                    8,
                    12.5,
                    false,
                )
                .clicked()
                {
                    let dir = screenshots::shots_dir();
                    win32_util::open_shell_target(&dir.to_string_lossy());
                }
                ui.add_space(8.0);
                if action_button(
                    ui,
                    lang::t("Обновить", "Refresh"),
                    C_CARD_SOFT,
                    C_MINT,
                    C_EMERALD_BORDER,
                    Vec2::new(98.0, 32.0),
                    8,
                    12.5,
                    true,
                )
                .clicked()
                {
                    state.reload_shots();
                }
            });
        });

        ui.add_space(12.0);

        if state.shots.is_empty() {
            card_frame(Margin::same(36)).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("📷").size(34.0));
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(lang::t("Пока нет скриншотов", "No screenshots yet"))
                            .color(C_TEXT)
                            .font(bold_font(17.0)),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(lang::t(
                            "Нажми F2 в Minecraft, и снимки появятся здесь автоматически.",
                            "Press F2 in Minecraft and your screenshots will appear here automatically.",
                        ))
                        .color(C_MUTED)
                        .size(13.0),
                    );
                });
            });
            return;
        }

        let mut to_delete: Option<PathBuf> = None;
        let shots_clone = state.shots.clone();
        let cols = 3usize;
        let gap = 12.0f32;
        let card_w = ((ui.available_width() - gap * (cols as f32 - 1.0) - 12.0) / cols as f32).max(220.0);

        egui::ScrollArea::vertical().id_salt("shots_grid_scroll").show(ui, |ui| {
            for row in shots_clone.chunks(cols) {
                ui.horizontal(|ui| {
                    for shot in row {
                        let thumb_id = state.ensure_thumb(ctx, &shot.full_path);
                        card_frame(Margin::same(10)).show(ui, |ui| {
                            ui.set_width(card_w - 20.0);
                            let img_h = (card_w - 20.0) * 0.5625;
                            let (ir, _) = ui.allocate_exact_size(Vec2::new(card_w - 20.0, img_h), Sense::click());
                            ui.painter().rect_filled(ir, CornerRadius::same(8), C_LOG_BG);
                            if let Some(tid) = thumb_id {
                                ui.painter().image(
                                    tid,
                                    ir,
                                    Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            }
                            ui.add_space(6.0);
                            ui.label(RichText::new(&shot.file_name).color(C_TEXT).font(bold_font(12.2)));
                            let kb = shot.size_bytes / 1024;
                            let meta = format!(
                                "{:04}-{:02}-{:02} {:02}:{:02} • {} КБ",
                                shot.modified_local.year,
                                shot.modified_local.month,
                                shot.modified_local.day,
                                shot.modified_local.hour,
                                shot.modified_local.minute,
                                kb
                            );
                            ui.label(RichText::new(meta).color(C_MUTED).size(11.0));
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if action_button(
                                    ui,
                                    lang::t("Открыть", "Open"),
                                    C_CARD_SOFT,
                                    C_TEXT,
                                    C_BORDER,
                                    Vec2::new(78.0, 26.0),
                                    6,
                                    11.5,
                                    false,
                                )
                                .clicked()
                                {
                                    win32_util::open_shell_target(&shot.full_path.to_string_lossy());
                                }
                                if action_button(
                                    ui,
                                    lang::t("Копировать", "Copy"),
                                    C_CARD_SOFT,
                                    C_MINT,
                                    C_EMERALD_BORDER,
                                    Vec2::new(88.0, 26.0),
                                    6,
                                    11.5,
                                    true,
                                )
                                .clicked()
                                {
                                    if let Ok(bytes) = fs::read(&shot.full_path) {
                                        if let Some(img) = bbmodel::decode_png_rgba(&bytes) {
                                            if win32_util::clipboard_set_rgba_image(img.width, img.height, &img.data) {
                                                action = HubAction::Toast(
                                                    lang::t("Снимок скопирован в буфер обмена", "Screenshot copied to clipboard").into(),
                                                );
                                            }
                                        }
                                    }
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if action_button(
                                        ui,
                                        "×",
                                        C_CANCEL_BG,
                                        C_CANCEL_FG,
                                        C_CANCEL_BORDER,
                                        Vec2::new(28.0, 26.0),
                                        6,
                                        13.0,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        to_delete = Some(shot.full_path.clone());
                                    }
                                });
                            });
                        });
                        ui.add_space(gap);
                    }
                });
                ui.add_space(gap);
            }
        });

        if let Some(del_path) = to_delete {
            if screenshots::delete_shot(&del_path) {
                state.reload_shots();
                action = HubAction::Toast(lang::t("Снимок удалён", "Screenshot deleted").into());
            }
        }
    });

    action
}

// ============================================================================
// 3. Schematics Tab (`Схемы`) — Strictly clean placeholder (`AGENTS.md` rule)
// ============================================================================

pub fn draw_schematics_tab(ui: &mut egui::Ui) {
    let area = ui.available_rect_before_wrap();
    let card_size = Vec2::new(440.0, 196.0);
    let card_rect = Rect::from_center_size(area.center(), card_size);

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(card_rect), |ui| {
        card_frame(Margin::same(32)).show(ui, |ui| {
            ui.set_min_size(card_size - Vec2::splat(64.0));
            ui.vertical_centered(|ui| {
                pill_badge(
                    ui,
                    lang::t("СХЕМЫ LITEMATICA", "LITEMATICA SCHEMATICS"),
                    C_MINT_BRIGHT,
                    Color32::from_rgba_unmultiplied(34, 197, 94, 34),
                    C_EMERALD_BORDER,
                );
                ui.add_space(16.0);
                ui.label(
                    RichText::new(lang::t("Это в разработке", "Work in progress"))
                        .color(C_TEXT)
                        .font(bold_font(26.0)),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(lang::t(
                        "Общий каталог схем появится позже — когда будет готова серверная часть.",
                        "The shared schematics catalog will arrive once the backend server is ready.",
                    ))
                    .color(C_MUTED)
                    .size(13.0),
                );
            });
        });
    });
}

// ============================================================================
// 4. Advent Calendar Tab (`Адвент`) — 41 Days (Dec 1 – Jan 10), 1:1 with `04_advent.png`
// ============================================================================

pub fn draw_advent_tab(ui: &mut egui::Ui, state: &mut HubState) -> HubAction {
    let mut action = HubAction::None;
    let is_ru = lang::is_ru();
    let gifts = cosmetics::advent_gifts();
    let claimed = cosmetics::advent_claimed_count();
    let unlocked = cosmetics::advent_unlocked_count();
    let is_ny = holiday::is_new_year_celebration();
    let disp_year = holiday::display_year();

    let area = ui.available_rect_before_wrap().shrink2(Vec2::new(20.0, 14.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(area), |ui| {
        // Top Festive Hero Strip
        emerald_card_frame(Margin::symmetric(18, 14)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(lang::t("АДВЕНТ-КАЛЕНДАРЬ ПЕПЕЛЕНДА • 41 ДЕНЬ", "PEPELAND ADVENT CALENDAR • 41 DAYS"))
                            .color(if is_ny { C_GOLD } else { C_MINT_BRIGHT })
                            .font(bold_font(11.0)),
                    );
                    ui.add_space(3.0);
                    let title = if is_ny {
                        lang::t("С Новым 2027 годом! Новогодние подарки открыты", "Happy New Year 2027! Holiday gifts unlocked")
                    } else {
                        lang::t("1 декабря — 10 января • Открывай подарки каждый день", "Dec 1 — Jan 10 • Claim a new cosmetic gift every day")
                    };
                    ui.label(RichText::new(title).color(C_TEXT).font(bold_font(17.5)));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        pill_badge(
                            ui,
                            &format!("{} {} / 41", lang::t("Открыто:", "Claimed:"), claimed),
                            C_MINT,
                            Color32::from_rgba_unmultiplied(34, 197, 94, 42),
                            C_EMERALD_BORDER,
                        );
                        let next_locked = holiday::get_next_locked_advent_day(41);
                        let cd_txt = if next_locked > 0 {
                            let secs = holiday::seconds_until_advent_day(next_locked);
                            format!(
                                "{} {}",
                                lang::t("Следующий через", "Next gift in"),
                                holiday::format_countdown(secs, is_ru)
                            )
                        } else {
                            lang::t("Все 41 день разблокированы!", "All 41 days unlocked!").into()
                        };
                        pill_badge(ui, &cd_txt, C_GOLD_SOFT, C_CARD_DARK, C_BORDER);

                        if claimed < unlocked {
                            if action_button(
                                ui,
                                lang::t("Открыть доступные", "Claim available"),
                                C_EMERALD,
                                C_EMERALD_FG,
                                C_EMERALD_BORDER,
                                Vec2::new(152.0, 26.0),
                                7,
                                12.0,
                                true,
                            )
                            .clicked()
                            {
                                let mut n = 0;
                                for g in gifts {
                                    if cosmetics::is_advent_unlocked(g.day) && !cosmetics::is_advent_claimed(g.day) {
                                        if cosmetics::claim_advent(g.day).is_some() {
                                            n += 1;
                                        }
                                    }
                                }
                                if n > 0 {
                                    action = HubAction::Toast(if is_ru {
                                        format!("Открыто подарков: {}", n)
                                    } else {
                                        format!("Claimed {} gift(s)", n)
                                    });
                                }
                            }
                        }
                    });
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.vertical_centered(|ui| {
                        let yr_col = if is_ny { C_GOLD } else { C_MINT };
                        ui.label(RichText::new(format!("{}", disp_year)).color(yr_col).font(bold_font(38.0)));
                        let ny_sub = if is_ny {
                            lang::t("🎉 Праздник!", "🎉 Celebrate!").to_string()
                        } else {
                            format!(
                                "{} {}: {}",
                                lang::t("До", "Until"),
                                holiday::next_year_target(),
                                holiday::format_countdown(holiday::seconds_until_new_year(), is_ru)
                            )
                        };
                        ui.label(RichText::new(ny_sub).color(C_MUTED).size(11.5));
                    });
                });
            });
        });

        ui.add_space(10.0);

        // 5-column scrollable grid of 41 days
        let bottom_strip_h = 84.0f32;
        let grid_h = (ui.available_height() - bottom_strip_h - 10.0).max(160.0);
        let cols = 5usize;
        let gap = 8.0f32;
        let tile_w = ((ui.available_width() - gap * (cols as f32 - 1.0) - 12.0) / cols as f32).max(150.0);

        egui::ScrollArea::vertical()
            .id_salt("advent_grid_scroll")
            .max_height(grid_h)
            .show(ui, |ui| {
            for row in gifts.chunks(cols) {
                ui.horizontal(|ui| {
                    for g in row {
                        let unlocked_day = cosmetics::is_advent_unlocked(g.day);
                        let claimed_day = cosmetics::is_advent_claimed(g.day);
                        let is_today = cosmetics::is_advent_today(g.day);
                        let is_sel = state.selected_advent_day == g.day;

                        let bg = if is_sel {
                            C_SEL_BG
                        } else if claimed_day {
                            Color32::from_rgba_unmultiplied(18, 42, 34, 225)
                        } else if is_today {
                            Color32::from_rgba_unmultiplied(54, 42, 16, 225)
                        } else if unlocked_day {
                            C_ITEM_BG
                        } else {
                            Color32::from_rgba_unmultiplied(14, 20, 24, 175)
                        };
                        let border = if is_sel {
                            C_EMERALD
                        } else if is_today {
                            C_GOLD
                        } else if claimed_day {
                            C_EMERALD_BORDER
                        } else {
                            C_BORDER
                        };

                        let (r, resp) = ui.allocate_exact_size(Vec2::new(tile_w, 72.0), Sense::click());
                        let p = ui.painter();
                        let fill = if resp.hovered() { lerp_color(bg, Color32::WHITE, 0.06) } else { bg };
                        p.rect_filled(r, CornerRadius::same(10), fill);
                        p.rect_stroke(r, CornerRadius::same(10), Stroke::new(if is_sel || is_today { 1.5_f32 } else { 1.0_f32 }, border), egui::StrokeKind::Inside);

                        // Top row: Date + status dot
                        let date_lbl = g.date_label();
                        let sw = Color32::from_rgb(g.swatch_rgb[0], g.swatch_rgb[1], g.swatch_rgb[2]);
                        p.circle_filled(egui::Pos2::new(r.left() + 14.0, r.top() + 16.0), 4.5, if unlocked_day { sw } else { C_MUTED });
                        p.text(
                            egui::Pos2::new(r.left() + 25.0, r.top() + 16.0),
                            egui::Align2::LEFT_CENTER,
                            &date_lbl,
                            bold_font(11.5),
                            if is_today { C_GOLD } else if g.is_january() { C_SKY } else { C_MINT_BRIGHT },
                        );

                        let badge = if claimed_day {
                            "✓"
                        } else if is_today {
                            "★"
                        } else if unlocked_day {
                            "🎁"
                        } else {
                            "🔒"
                        };
                        p.text(
                            egui::Pos2::new(r.right() - 10.0, r.top() + 16.0),
                            egui::Align2::RIGHT_CENTER,
                            badge,
                            bold_font(12.0),
                            if claimed_day { C_EMERALD } else if is_today { C_GOLD } else { C_MUTED },
                        );

                        // Title (clipped cleanly)
                        let title_txt = if unlocked_day {
                            truncate_chars(g.title(), 22)
                        } else {
                            lang::t("Секретный подарок", "Locked gift").to_string()
                        };
                        p.text(
                            egui::Pos2::new(r.left() + 10.0, r.top() + 38.0),
                            egui::Align2::LEFT_CENTER,
                            &title_txt,
                            bold_font(12.0),
                            if unlocked_day { C_TEXT } else { C_MUTED },
                        );

                        let sub_txt = if claimed_day {
                            lang::t("Получено", "Claimed")
                        } else if is_today {
                            lang::t("Сегодня!", "Today!")
                        } else if unlocked_day {
                            lang::t("Нажми, чтобы открыть", "Click to claim")
                        } else {
                            lang::t("Ещё не наступило", "Coming soon")
                        };
                        p.text(
                            egui::Pos2::new(r.left() + 10.0, r.top() + 56.0),
                            egui::Align2::LEFT_CENTER,
                            sub_txt,
                            egui::FontId::proportional(10.5),
                            if claimed_day { C_MINT_BRIGHT } else if is_today { C_GOLD_SOFT } else { C_MUTED },
                        );

                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            state.selected_advent_day = g.day;
                            if unlocked_day && !claimed_day {
                                let _ = cosmetics::claim_advent(g.day);
                                action = HubAction::Toast(if is_ru {
                                    format!("Открыт подарок дня {}: {}", g.day, g.title())
                                } else {
                                    format!("Claimed Day {} gift: {}", g.day, g.title())
                                });
                            }
                        }
                        ui.add_space(gap);
                    }
                });
                ui.add_space(gap);
            }
        });

        ui.add_space(8.0);

        // Bottom Selected Gift Strip
        if let Some(sel_gift) = gifts.iter().find(|g| g.day == state.selected_advent_day) {
            let unlocked_day = cosmetics::is_advent_unlocked(sel_gift.day);
            let claimed_day = cosmetics::is_advent_claimed(sel_gift.day);
            card_frame(Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let sw = Color32::from_rgb(sel_gift.swatch_rgb[0], sel_gift.swatch_rgb[1], sel_gift.swatch_rgb[2]);
                    let (dr, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                    ui.painter().rect_filled(dr, CornerRadius::same(8), sw);

                    ui.vertical(|ui| {
                        let hdr = if unlocked_day {
                            format!("{} • {}", sel_gift.date_label(), sel_gift.title())
                        } else {
                            format!("{} • {}", sel_gift.date_label(), lang::t("Секретный подарок", "Locked Gift"))
                        };
                        ui.label(RichText::new(hdr).color(C_TEXT).font(bold_font(14.5)));
                        let desc = if unlocked_day {
                            sel_gift.desc().to_string()
                        } else {
                            let secs = holiday::seconds_until_advent_day(sel_gift.day);
                            format!(
                                "{} {}",
                                lang::t("Откроется через", "Unlocks in"),
                                holiday::format_countdown(secs, is_ru)
                            )
                        };
                        ui.label(RichText::new(desc).color(C_MUTED).size(12.0));
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if claimed_day {
                            if action_button(
                                ui,
                                lang::t("Надеть сейчас", "Equip now"),
                                C_EMERALD,
                                C_EMERALD_FG,
                                C_EMERALD_BORDER,
                                Vec2::new(146.0, 34.0),
                                8,
                                13.0,
                                true,
                            )
                            .clicked()
                            {
                                cosmetics::equip_advent_gift(sel_gift);
                                action = HubAction::CosmeticsChanged;
                            }
                        } else if unlocked_day {
                            if action_button(
                                ui,
                                lang::t("Открыть подарок", "Claim gift"),
                                C_EMERALD,
                                C_EMERALD_FG,
                                C_EMERALD_BORDER,
                                Vec2::new(156.0, 34.0),
                                8,
                                13.0,
                                true,
                            )
                            .clicked()
                            {
                                let _ = cosmetics::claim_advent(sel_gift.day);
                                cosmetics::equip_advent_gift(sel_gift);
                                action = HubAction::CosmeticsChanged;
                            }
                        } else {
                            pill_badge(
                                ui,
                                lang::t("🔒 Ещё закрыто", "🔒 Locked"),
                                C_MUTED,
                                C_CARD_DARK,
                                C_BORDER,
                            );
                        }
                    });
                });
            });
        }
    });

    action
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut it = s.chars();
    let collected: String = it.by_ref().take(max_chars).collect();
    if it.next().is_some() {
        format!("{}…", collected)
    } else {
        collected
    }
}
