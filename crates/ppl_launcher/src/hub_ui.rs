//! 4 Native Hub Tabs aligned 1:1 with original v1.2.0 `docs/screenshots/`:
//! - Wardrobe (`Гардероб`) — 1:1 with `02_wardrobe.png` (`28px` margins, `250px` left grouped slots
//!   `Основное`/`Аксессуары` + `+ Плащ PNG`/`Снять всё`, center 3D avatar card with `Повернуть 180° • Тяни мышкой`,
//!   `340px` right items list with `Локальная косметика PPL` & clean `✓ Надето`/`Надеть`)
//! - Screenshots (`Снимки`) — `28px` margins, thumbnail cache, Open / Copy CF_DIB / Delete
//! - Schematics (`Схемы`) — clean centered "Это в разработке" / "Work in progress" card (`AGENTS.md` rule)
//! - Advent (`Адвент`) — 1:1 with `04_advent.png` (single outer rounded `16px` card, flat top header + `2026` +
//!   `Открыть доступные`, clean 5-col day grid, bottom selected gift bar with emerald `Надеть подарок`)

use crate::avatar3d::Avatar3DScene;
use crate::theme::*;
use egui::{Color32, CornerRadius, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};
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
        let valid: std::collections::HashSet<&PathBuf> = self.shots.iter().map(|s| &s.full_path).collect();
        self.shot_thumbs.retain(|k, _| valid.contains(k));
    }

    fn ensure_thumb(&mut self, ctx: &egui::Context, path: &PathBuf) -> Option<egui::TextureId> {
        if let Some(h) = self.shot_thumbs.get(path) {
            return Some(h.id());
        }
        let bytes = fs::read(path).ok()?;
        let img = bbmodel::decode_png_rgba(&bytes)?;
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
// 1. Wardrobe Tab (`Гардероб`) — 1:1 with original `02_wardrobe.png`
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

    let body = ui.available_rect_before_wrap();
    let area = Rect::from_min_max(
        Pos2::new(body.left() + 28.0, body.top() + 20.0),
        Pos2::new(body.right() - 28.0, body.bottom() - 22.0),
    );
    let left_w = 250.0f32;
    let right_w = 340.0f32;
    let gap = 16.0f32;
    let center_w = (area.width() - left_w - right_w - gap * 2.0).max(200.0);

    let left_rect = Rect::from_min_size(area.min, Vec2::new(left_w, area.height()));
    let center_rect = Rect::from_min_size(
        Pos2::new(left_rect.right() + gap, area.top()),
        Vec2::new(center_w, area.height()),
    );
    let right_rect = Rect::from_min_size(
        Pos2::new(center_rect.right() + gap, area.top()),
        Vec2::new(right_w, area.height()),
    );

    // LEFT COLUMN: `ГАРДЕРОБ PPL` -> `Основное` (4) + `Аксессуары` (4) + `+ Плащ PNG` / `Снять всё`
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left_rect), |ui| {
        card_frame(Margin::same(14)).show(ui, |ui| {
            let lw = left_w - 28.0;
            ui.set_min_size(Vec2::new(lw, area.height() - 28.0));
            ui.label(RichText::new(lang::t("ГАРДЕРОБ PPL", "PPL WARDROBE")).color(C_MUTED).font(bold_font(11.0)));
            ui.add_space(4.0);

            let list_h = (area.height() - 94.0).max(160.0);
            egui::ScrollArea::vertical()
                .id_salt("wardrobe_slots_scroll")
                .max_height(list_h)
                .show(ui, |ui| {
                    let draw_group = |ui: &mut egui::Ui,
                                      header: &str,
                                      want_main: bool,
                                      sel_idx: &mut usize,
                                      scene: &mut Avatar3DScene| {
                        ui.label(RichText::new(header).color(C_MUTED).size(11.0));
                        ui.add_space(3.0);
                        for (idx, slot) in slots.iter().enumerate() {
                            if slot.is_main != want_main {
                                continue;
                            }
                            let is_sel = idx == *sel_idx;
                            let eq_key = cosmetics::get_selected(slot.key);
                            let eq_item = slot.items.iter().find(|it| it.key == eq_key);
                            let sub_lbl = if eq_key == "NONE" {
                                if slot.key == "CAPES" {
                                    lang::t("Без плаща", "No cape")
                                } else {
                                    lang::t("Пусто", "None")
                                }
                            } else {
                                eq_item.map(|i| i.title()).unwrap_or(eq_key.as_str())
                            };

                            let bg = if is_sel { C_SEL_BG } else { C_ITEM_BG };
                            let border = if is_sel { C_SEL_BORDER } else { C_BORDER };
                            let (r, resp) = ui.allocate_exact_size(Vec2::new(lw, 40.0), Sense::click());
                            let p = ui.painter();
                            let fill = if resp.hovered() && !is_sel { lerp_color(bg, Color32::WHITE, 0.05) } else { bg };
                            p.rect_filled(r, CornerRadius::same(9), fill);
                            p.rect_stroke(r, CornerRadius::same(9), Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);

                            // Original left emerald vertical accent bar on selected slot
                            if is_sel {
                                let bar = Rect::from_min_size(
                                    Pos2::new(r.left() + 8.0, r.top() + 8.0),
                                    Vec2::new(3.0, r.height() - 16.0),
                                );
                                p.rect_filled(bar, CornerRadius::same(2), C_EMERALD);
                            }

                            let tx = r.left() + if is_sel { 19.0 } else { 12.0 };
                            p.text(
                                Pos2::new(tx, r.top() + 13.0),
                                egui::Align2::LEFT_CENTER,
                                slot.title(),
                                bold_font(12.4),
                                C_TEXT,
                            );
                            p.text(
                                Pos2::new(tx, r.top() + 28.0),
                                egui::Align2::LEFT_CENTER,
                                truncate_chars(sub_lbl, 22),
                                egui::FontId::proportional(10.8),
                                if eq_key == "NONE" { C_MUTED } else { C_MINT_BRIGHT },
                            );

                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                *sel_idx = idx;
                                if matches!(slot.key, "CAPES" | "WINGS" | "BACK") {
                                    scene.target_yaw = 198.0;
                                } else {
                                    scene.target_yaw = 18.0;
                                }
                            }
                            ui.add_space(4.0);
                        }
                    };

                    draw_group(
                        ui,
                        lang::t("Основное", "Main"),
                        true,
                        &mut state.selected_slot_idx,
                        wardrobe_scene,
                    );
                    ui.add_space(4.0);
                    draw_group(
                        ui,
                        lang::t("Аксессуары", "Accessories"),
                        false,
                        &mut state.selected_slot_idx,
                        wardrobe_scene,
                    );
                });

            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let half = (lw - 8.0) * 0.5;
                    if action_button(
                        ui,
                        lang::t("+ Плащ PNG", "+ Cape PNG"),
                        C_CARD_SOFT,
                        C_TEXT,
                        C_BORDER,
                        Vec2::new(half, 34.0),
                        9,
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
                    if action_button(
                        ui,
                        lang::t("Снять всё", "Clear all"),
                        C_CANCEL_BG,
                        C_CANCEL_FG,
                        C_CANCEL_BORDER,
                        Vec2::new(half, 34.0),
                        9,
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

    // CENTER COLUMN: Rounded 16px Studio 3D Card + Bottom Centered `Повернуть 180° • Тяни мышкой`
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(center_rect), |ui| {
        paint_vertical_gradient(
            ui.painter(),
            center_rect,
            C_STAGE_TOP,
            C_STAGE_BOT,
            16.0,
            Stroke::new(1.0_f32, C_EMERALD_BORDER),
        );
        paint_stage_center_glow(
            ui.painter(),
            center_rect,
            Pos2::new(center_rect.center().x, center_rect.center().y - 16.0),
        );

        let av_rect = Rect::from_min_max(
            Pos2::new(center_rect.left() + 8.0, center_rect.top() + 8.0),
            Pos2::new(center_rect.right() - 8.0, center_rect.bottom() - 62.0),
        );
        *wardrobe_rect_out = Some(av_rect);

        if let Some(tid) = wardrobe_tex_id {
            ui.painter().image(
                tid,
                av_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        let drag = ui.interact(av_rect, ui.id().with("wardrobe_av_drag"), Sense::drag());
        if drag.dragged() && drag.drag_delta().x.abs() > 0.01 {
            wardrobe_scene.is_dragging = true;
            wardrobe_scene.drag_delta(drag.drag_delta().x);
        } else {
            wardrobe_scene.is_dragging = false;
        }
        if drag.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }

        let btn_w = 228.0f32;
        let btn_rect = Rect::from_center_size(
            Pos2::new(center_rect.center().x, center_rect.bottom() - 32.0),
            Vec2::new(btn_w, 34.0),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(btn_rect), |ui| {
            if action_button(
                ui,
                lang::t("Повернуть 180° • Тяни мышкой", "Turn 180° • Drag to spin"),
                C_CARD_DARK,
                C_TEXT,
                C_BORDER,
                Vec2::new(btn_w, 34.0),
                9,
                12.0,
                false,
            )
            .clicked()
            {
                wardrobe_scene.toggle_flip_180();
            }
        });
    });

    // RIGHT COLUMN: Items inside selected slot (1:1 with original `02_wardrobe.png`)
    let slot = &slots[state.selected_slot_idx];
    let current_key = cosmetics::get_selected(slot.key);

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(right_rect), |ui| {
        card_frame(Margin::same(18)).show(ui, |ui| {
            let rw = right_w - 36.0;
            ui.set_min_size(Vec2::new(rw, area.height() - 36.0));
            ui.label(RichText::new(slot.title()).color(C_TEXT).font(bold_font(19.0)));
            ui.add_space(2.0);
            ui.label(
                RichText::new(lang::t("Локальная косметика PPL", "Local PPL cosmetics"))
                    .color(C_MUTED)
                    .size(11.5),
            );
            ui.add_space(12.0);

            egui::ScrollArea::vertical()
                .id_salt("wardrobe_items_scroll")
                .max_height((area.height() - 104.0).max(160.0))
                .show(ui, |ui| {
                    for it in &slot.items {
                        let is_eq = current_key == it.key;
                        let bg = if is_eq { C_SEL_BG } else { C_ITEM_BG };
                        let border = if is_eq { C_SEL_BORDER } else { C_BORDER };

                        egui::Frame::NONE
                            .fill(bg)
                            .stroke(Stroke::new(1.0_f32, border))
                            .corner_radius(CornerRadius::same(11))
                            .inner_margin(Margin::symmetric(14, 11))
                            .show(ui, |ui| {
                                ui.set_width((rw - 28.0).max(180.0));
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.set_max_width((rw - 140.0).max(110.0));
                                        ui.label(
                                            RichText::new(it.title())
                                                .color(C_TEXT)
                                                .font(bold_font(13.0)),
                                        );
                                        ui.label(
                                            RichText::new(truncate_chars(it.desc(), 30))
                                                .color(C_MUTED)
                                                .size(11.2),
                                        );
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
                                        if action_button(ui, lbl, b_bg, b_fg, b_bd, Vec2::new(92.0, 32.0), 8, 12.0, true)
                                            .clicked()
                                        {
                                            cosmetics::set_selected(slot.key, it.key);
                                            action = HubAction::CosmeticsChanged;
                                        }
                                    });
                                });
                            });
                        ui.add_space(8.0);
                    }
                });
        });
    });

    action
}

// ============================================================================
// 2. Screenshots Tab (`Снимки`) — `28px` margins matching all tabs
// ============================================================================

pub fn draw_screenshots_tab(ui: &mut egui::Ui, ctx: &egui::Context, state: &mut HubState) -> HubAction {
    let mut action = HubAction::None;
    if !state.shots_loaded {
        state.reload_shots();
    }

    let body = ui.available_rect_before_wrap();
    let area = Rect::from_min_max(
        Pos2::new(body.left() + 28.0, body.top() + 20.0),
        Pos2::new(body.right() - 28.0, body.bottom() - 22.0),
    );
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(area), |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(lang::t("Снимки экрана", "Screenshots")).color(C_TEXT).font(bold_font(20.0)));
            ui.add_space(8.0);
            pill_badge(
                ui,
                &format!("{}", state.shots.len()),
                C_MINT,
                Color32::from_rgba_unmultiplied(15, 52, 38, 225),
                C_EMERALD_BORDER,
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if action_button(
                    ui,
                    lang::t("Папка снимков", "Open folder"),
                    C_CARD_SOFT,
                    C_TEXT,
                    C_BORDER,
                    Vec2::new(130.0, 34.0),
                    9,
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
                    Vec2::new(102.0, 34.0),
                    9,
                    12.5,
                    true,
                )
                .clicked()
                {
                    state.reload_shots();
                }
            });
        });

        ui.add_space(14.0);

        if state.shots.is_empty() {
            card_frame(Margin::same(40)).show(ui, |ui| {
                ui.set_min_width(area.width() - 80.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("📷").size(34.0));
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(lang::t("Пока нет скриншотов", "No screenshots yet"))
                            .color(C_TEXT)
                            .font(bold_font(17.5)),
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
        let gap = 14.0f32;
        let card_w = ((area.width() - gap * (cols as f32 - 1.0) - 12.0) / cols as f32).max(220.0);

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
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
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
                                if action_button(ui, lang::t("Открыть", "Open"), C_CARD_SOFT, C_TEXT, C_BORDER, Vec2::new(78.0, 26.0), 6, 11.5, false).clicked() {
                                    win32_util::open_shell_target(&shot.full_path.to_string_lossy());
                                }
                                if action_button(ui, lang::t("Копировать", "Copy"), C_CARD_SOFT, C_MINT, C_EMERALD_BORDER, Vec2::new(88.0, 26.0), 6, 11.5, true).clicked() {
                                    if let Ok(bytes) = fs::read(&shot.full_path) {
                                        if let Some(img) = bbmodel::decode_png_rgba(&bytes) {
                                            if win32_util::clipboard_set_rgba_image(img.width, img.height, &img.data) {
                                                action = HubAction::Toast(lang::t("Снимок скопирован в буфер обмена", "Screenshot copied to clipboard").into());
                                            }
                                        }
                                    }
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if action_button(ui, "×", C_CANCEL_BG, C_CANCEL_FG, C_CANCEL_BORDER, Vec2::new(28.0, 26.0), 6, 13.0, true).clicked() {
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
    let body = ui.available_rect_before_wrap();
    let card_size = Vec2::new(420.0, 176.0);
    let card_rect = Rect::from_center_size(body.center(), card_size);

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(card_rect), |ui| {
        card_frame(Margin::same(32)).show(ui, |ui| {
            ui.set_min_size(card_size - Vec2::splat(64.0));
            ui.vertical_centered(|ui| {
                ui.add_space(16.0);
                ui.label(
                    RichText::new(lang::t("Это в разработке", "Work in progress"))
                        .color(C_TEXT)
                        .font(bold_font(26.0)),
                );
                ui.add_space(10.0);
                ui.label(
                    RichText::new(lang::t(
                        "Общий каталог схем появится позже, когда будет готова серверная часть.",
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
// 4. Advent Calendar Tab (`Адвент`) — 1:1 with original `04_advent.png`
// ============================================================================

pub fn draw_advent_tab(ui: &mut egui::Ui, state: &mut HubState) -> HubAction {
    let mut action = HubAction::None;
    let is_ru = lang::is_ru();
    let gifts = cosmetics::advent_gifts();
    let claimed = cosmetics::advent_claimed_count();
    let unlocked = cosmetics::advent_unlocked_count();
    let is_ny = holiday::is_new_year_celebration();
    let disp_year = holiday::display_year();

    let body = ui.available_rect_before_wrap();
    let outer = Rect::from_min_max(
        Pos2::new(body.left() + 28.0, body.top() + 20.0),
        Pos2::new(body.right() - 28.0, body.bottom() - 22.0),
    );

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(outer), |ui| {
        card_frame(Margin::same(22)).show(ui, |ui| {
            let inner_w = outer.width() - 44.0;
            let inner_h = outer.height() - 44.0;
            ui.set_min_size(Vec2::new(inner_w, inner_h));

            // Flat top header (1:1 with original `04_advent.png`)
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(lang::t("АДВЕНТ-КАЛЕНДАРЬ PPL", "PPL ADVENT CALENDAR"))
                            .color(if is_ny { C_GOLD } else { C_EMERALD })
                            .font(bold_font(15.0)),
                    );
                    ui.add_space(2.0);
                    let sub = if is_ru {
                        format!(
                            "1 дек — 10 янв • по дате • пропущенные дни доступны ({}/{} доступных, всего 41)",
                            claimed, unlocked
                        )
                    } else {
                        format!(
                            "Dec 1 — Jan 10 • date-locked • past days available ({}/{} unlocked, 41 total)",
                            claimed, unlocked
                        )
                    };
                    ui.label(RichText::new(sub).color(C_MUTED).size(11.6));
                    let next_locked = holiday::get_next_locked_advent_day(41);
                    let cd_txt = if next_locked > 0 {
                        let secs = holiday::seconds_until_advent_day(next_locked);
                        let lbl = gifts
                            .iter()
                            .find(|g| g.day == next_locked)
                            .map(|g| g.date_label())
                            .unwrap_or_default();
                        if is_ru {
                            format!("Следующий день ({}) откроется через {}", lbl, holiday::format_countdown(secs, true))
                        } else {
                            format!("Next day ({}) unlocks in {}", lbl, holiday::format_countdown(secs, false))
                        }
                    } else {
                        lang::t("Все 41 день разблокированы!", "All 41 days unlocked!").into()
                    };
                    ui.label(RichText::new(cd_txt).color(C_MINT_BRIGHT).size(11.6));
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(claimed < unlocked, |ui| {
                        if action_button(
                            ui,
                            lang::t("Открыть доступные", "Claim available"),
                            C_CARD_SOFT,
                            C_TEXT,
                            C_BORDER,
                            Vec2::new(166.0, 36.0),
                            9,
                            12.6,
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
                    });
                    ui.add_space(16.0);
                    let yr_col = if is_ny { C_GOLD } else { C_TEXT };
                    ui.label(RichText::new(format!("{}", disp_year)).color(yr_col).font(bold_font(32.0)));
                });
            });

            ui.add_space(12.0);

            // 5-column scrollable grid of 41 day cards
            let bottom_strip_h = 74.0f32;
            let grid_h = (inner_h - 68.0 - bottom_strip_h - 14.0).max(160.0);
            let cols = 5usize;
            let gap = 10.0f32;
            let tile_w = ((inner_w - gap * (cols as f32 - 1.0) - 14.0) / cols as f32).max(150.0);

            egui::ScrollArea::vertical()
                .id_salt("advent_grid_scroll")
                .max_height(grid_h)
                .show(ui, |ui| {
                    for row in gifts.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for g in row {
                                let unlocked_day = cosmetics::is_advent_unlocked(g.day);
                                let claimed_day = cosmetics::is_advent_claimed(g.day);
                                let is_today = cosmetics::is_advent_today(g.day);
                                let is_sel = state.selected_advent_day == g.day;

                                let bg = if is_sel {
                                    C_SEL_BG
                                } else if claimed_day {
                                    Color32::from_rgba_unmultiplied(18, 46, 36, 225)
                                } else if unlocked_day {
                                    C_ITEM_BG
                                } else {
                                    Color32::from_rgba_unmultiplied(14, 21, 26, 185)
                                };
                                let border = if is_sel {
                                    C_EMERALD
                                } else if is_today {
                                    C_EMERALD_BORDER
                                } else {
                                    C_BORDER
                                };

                                let (r, resp) = ui.allocate_exact_size(Vec2::new(tile_w, 66.0), Sense::click());
                                let p = ui.painter();
                                let fill = if resp.hovered() { lerp_color(bg, Color32::WHITE, 0.05) } else { bg };
                                p.rect_filled(r, CornerRadius::same(10), fill);
                                p.rect_stroke(
                                    r,
                                    CornerRadius::same(10),
                                    Stroke::new(if is_sel { 1.5_f32 } else { 1.0_f32 }, border),
                                    egui::StrokeKind::Inside,
                                );

                                let date_lbl = g.date_label();
                                p.text(
                                    Pos2::new(r.left() + 12.0, r.top() + 19.0),
                                    egui::Align2::LEFT_CENTER,
                                    &date_lbl,
                                    bold_font(12.8),
                                    if is_sel || claimed_day { C_MINT_BRIGHT } else if unlocked_day { C_TEXT } else { C_MUTED },
                                );

                                let right_lbl = if claimed_day {
                                    "✓"
                                } else if unlocked_day {
                                    lang::t("Доступно", "Open")
                                } else {
                                    "🔒"
                                };
                                let right_col = if claimed_day {
                                    C_EMERALD
                                } else if unlocked_day {
                                    C_MINT_BRIGHT
                                } else {
                                    C_MUTED
                                };
                                p.text(
                                    Pos2::new(r.right() - 12.0, r.top() + 19.0),
                                    egui::Align2::RIGHT_CENTER,
                                    right_lbl,
                                    egui::FontId::proportional(11.0),
                                    right_col,
                                );

                                let bottom_txt = if unlocked_day {
                                    truncate_chars(g.title(), 22)
                                } else if is_ru {
                                    format!("Откроется {}", date_lbl)
                                } else {
                                    format!("Unlocks {}", date_lbl)
                                };
                                p.text(
                                    Pos2::new(r.left() + 12.0, r.bottom() - 17.0),
                                    egui::Align2::LEFT_CENTER,
                                    &bottom_txt,
                                    egui::FontId::proportional(11.2),
                                    if is_sel { C_TEXT } else { C_MUTED },
                                );

                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    state.selected_advent_day = g.day;
                                    if unlocked_day && !claimed_day {
                                        let _ = cosmetics::claim_advent(g.day);
                                        action = HubAction::Toast(if is_ru {
                                            format!("Открыт подарок: {}", g.title())
                                        } else {
                                            format!("Claimed: {}", g.title())
                                        });
                                    }
                                }
                            }
                        });
                        ui.add_space(gap);
                    }
                });

            ui.add_space(10.0);

            // Bottom Selected Gift Bar (1:1 with original `04_advent.png`)
            if let Some(sel_gift) = gifts.iter().find(|g| g.day == state.selected_advent_day) {
                let unlocked_day = cosmetics::is_advent_unlocked(sel_gift.day);
                let claimed_day = cosmetics::is_advent_claimed(sel_gift.day);
                dark_card_frame(Margin::symmetric(16, 12)).show(ui, |ui| {
                    ui.set_width((inner_w - 32.0).max(200.0));
                    ui.horizontal(|ui| {
                        pill_badge(
                            ui,
                            &sel_gift.date_label(),
                            C_MINT_BRIGHT,
                            Color32::from_rgba_unmultiplied(15, 52, 38, 225),
                            C_EMERALD_BORDER,
                        );
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            let hdr = if unlocked_day {
                                format!("{}: {}", sel_gift.date_label(), sel_gift.title())
                            } else {
                                format!("{}: {}", sel_gift.date_label(), lang::t("Секретный подарок", "Locked Gift"))
                            };
                            ui.label(RichText::new(hdr).color(C_TEXT).font(bold_font(13.5)));
                            let desc = if unlocked_day {
                                sel_gift.desc().to_string()
                            } else {
                                let secs = holiday::seconds_until_advent_day(sel_gift.day);
                                format!("{} {}", lang::t("Откроется через", "Unlocks in"), holiday::format_countdown(secs, is_ru))
                            };
                            ui.label(RichText::new(desc).color(C_MUTED).size(11.5));
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if claimed_day {
                                if action_button(
                                    ui,
                                    lang::t("Надеть подарок", "Equip gift"),
                                    C_EMERALD,
                                    C_EMERALD_FG,
                                    C_EMERALD_BORDER,
                                    Vec2::new(172.0, 36.0),
                                    9,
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
                                    Vec2::new(172.0, 36.0),
                                    9,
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
                                pill_badge(ui, lang::t("🔒 Ещё закрыто", "🔒 Locked"), C_MUTED, C_CARD_SOFT, C_BORDER);
                            }
                        });
                    });
                });
            }
        });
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
