//! Frameless Emerald Auto-Update Dialog (`UpdateUi`), 1:1 with `UpdateWindow.cs`.
//! Supports both modal overlay inside the main window and standalone `--render-update-preview`.

use crate::theme::{self, *};
use egui::{Color32, CornerRadius, Margin, Rect, RichText, Sense, Stroke, Vec2};
use ppl_core_lib::lang;
use ppl_core_lib::updater::{self, UpdateDownloadProgress, UpdateManifest, UpdateStageResult};
use ppl_core_lib::win32_util;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;

#[derive(Debug, Clone)]
pub enum UpdateUiEvent {
    Progress(UpdateDownloadProgress),
    Log(String),
    Finished(Result<UpdateStageResult, String>),
}

#[derive(Debug, Clone)]
pub enum UpdateAction {
    None,
    CloseLater,
    SkipVersion(String),
    ApplyAndExit(UpdateStageResult),
}

pub struct UpdateUi {
    pub manifest: UpdateManifest,
    pub game_running: bool,
    pub downloading: bool,
    pub progress: UpdateDownloadProgress,
    pub error_message: String,
    pub status_message: String,
    cancel_flag: Arc<AtomicBool>,
    rx: Receiver<UpdateUiEvent>,
    tx: Sender<UpdateUiEvent>,
}

impl UpdateUi {
    pub fn new(manifest: UpdateManifest, game_running: bool, preview_downloading: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let mut progress = UpdateDownloadProgress::default();
        if preview_downloading {
            progress.percent = 64;
            progress.bytes_downloaded = 4_750_000;
            progress.total_bytes = manifest.launcher.size_bytes.max(7_420_000);
            progress.bytes_per_sec = 4_200_000.0;
            progress.stage = lang::t("Скачивание обновления...", "Downloading update...").into();
        }
        Self {
            manifest,
            game_running,
            downloading: preview_downloading,
            progress,
            error_message: String::new(),
            status_message: String::new(),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            rx,
            tx,
        }
    }

    pub fn cancel_download(&mut self) {
        self.cancel_flag.store(true, Ordering::Relaxed);
    }

    fn start_download(&mut self) {
        if self.downloading {
            return;
        }
        if self.game_running || updater::is_external_minecraft_running_in_instance() {
            self.game_running = true;
            self.error_message = lang::t(
                "Сначала закрой игру Minecraft, затем повтори обновление.",
                "Close Minecraft first, then retry the update.",
            )
            .into();
            return;
        }
        let target_exe = win32_util::current_exe_path();
        if let Err(e) = updater::can_write_target_directory(&target_exe) {
            self.error_message = e;
            return;
        }
        self.error_message.clear();
        self.downloading = true;
        self.cancel_flag.store(false, Ordering::Relaxed);
        self.progress = UpdateDownloadProgress {
            percent: 3,
            stage: lang::t("Подключение по HTTPS...", "Connecting over HTTPS...").into(),
            ..Default::default()
        };

        let manifest = self.manifest.clone();
        let cancel = self.cancel_flag.clone();
        let tx = self.tx.clone();
        thread::Builder::new()
            .name("PPL-UpdateDownload".into())
            .spawn(move || {
                let tx_p = tx.clone();
                let tx_l = tx.clone();
                let res = updater::download_and_verify_update(
                    &manifest,
                    &cancel,
                    move |p| {
                        let _ = tx_p.send(UpdateUiEvent::Progress(p));
                    },
                    move |l| {
                        let _ = tx_l.send(UpdateUiEvent::Log(l.to_string()));
                    },
                );
                let _ = tx.send(UpdateUiEvent::Finished(res));
            })
            .ok();
    }

    pub fn poll_events(&mut self, logs: &mut Vec<String>) -> UpdateAction {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                UpdateUiEvent::Progress(p) => self.progress = p,
                UpdateUiEvent::Log(line) => logs.push(line),
                UpdateUiEvent::Finished(Ok(stage)) => {
                    self.downloading = false;
                    self.progress.percent = 100;
                    self.status_message = lang::t(
                        "SHA-256 проверен (Rust)! Перезапуск лаунчера...",
                        "SHA-256 verified (Rust)! Restarting launcher...",
                    )
                    .into();
                    return UpdateAction::ApplyAndExit(stage);
                }
                UpdateUiEvent::Finished(Err(e)) => {
                    self.downloading = false;
                    self.error_message = e;
                }
            }
        }
        UpdateAction::None
    }

    /// Draws the Update Dialog card inside `rect` (works both as modal popup and standalone preview).
    pub fn draw_in_rect(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        logo_tex: Option<&egui::TextureHandle>,
    ) -> UpdateAction {
        let mut action = UpdateAction::None;
        let is_ru = lang::is_ru();

        paint_vertical_gradient(
            ui.painter(),
            rect,
            C_BG_TOP,
            C_BG_BOT,
            14.0,
            Stroke::new(1.2_f32, C_EMERALD_BORDER),
        );

        // Title bar (48px)
        let title_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 48.0));
        ui.painter().rect_filled(
            title_rect,
            CornerRadius { nw: 14, ne: 14, sw: 0, se: 0 },
            C_NAV_BG,
        );
        ui.painter().line_segment(
            [
                egui::Pos2::new(title_rect.left(), title_rect.bottom()),
                egui::Pos2::new(title_rect.right(), title_rect.bottom()),
            ],
            Stroke::new(1.0_f32, C_BORDER),
        );

        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(title_rect.shrink2(Vec2::new(16.0, 8.0))), |ui| {
            ui.horizontal_centered(|ui| {
                if let Some(tex) = logo_tex {
                    ui.image(egui::load::SizedTexture::new(tex.id(), Vec2::splat(24.0)));
                    ui.add_space(4.0);
                }
                ui.label(
                    RichText::new(lang::t("Доступно обновление PPL Launcher", "PPL Launcher Update Available"))
                        .color(C_TEXT)
                        .font(bold_font(14.5)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !self.downloading
                        && action_button(ui, "×", C_CARD_SOFT, C_TEXT, C_BORDER, Vec2::new(30.0, 26.0), 7, 14.0, true)
                            .clicked()
                    {
                        action = UpdateAction::CloseLater;
                    }
                });
            });
        });

        let body = Rect::from_min_max(
            egui::Pos2::new(rect.left() + 20.0, title_rect.bottom() + 14.0),
            egui::Pos2::new(rect.right() - 20.0, rect.bottom() - 18.0),
        );

        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body), |ui| {
            // Version badges row
            ui.horizontal(|ui| {
                pill_badge(
                    ui,
                    &format!("v{}", updater::APP_VERSION),
                    C_MUTED,
                    C_CARD_SOFT,
                    C_BORDER,
                );
                ui.label(RichText::new("→").color(C_MINT_BRIGHT).font(bold_font(15.0)));
                pill_badge(
                    ui,
                    &format!("v{}", self.manifest.version),
                    C_MINT,
                    Color32::from_rgba_unmultiplied(34, 197, 94, 48),
                    C_EMERALD_BORDER,
                );
                if self.manifest.launcher.is_thin_binary {
                    pill_badge(
                        ui,
                        lang::t("Тонкий патч", "Thin patch"),
                        C_SKY,
                        Color32::from_rgba_unmultiplied(56, 189, 248, 30),
                        Color32::from_rgba_unmultiplied(56, 189, 248, 110),
                    );
                }
                if self.manifest.mandatory {
                    pill_badge(
                        ui,
                        lang::t("Обязательное", "Mandatory"),
                        C_CANCEL_FG,
                        C_CANCEL_BG,
                        C_CANCEL_BORDER,
                    );
                }
            });

            ui.add_space(10.0);

            // Metadata row (size, SHA-256 verification status, provider)
            ui.horizontal_wrapped(|ui| {
                let sz = updater::format_size(self.manifest.launcher.size_bytes, is_ru);
                let sz_txt = if is_ru { format!("Размер: {}", sz) } else { format!("Size: {}", sz) };
                pill_badge(ui, &sz_txt, C_TEXT, C_CARD_DARK, C_BORDER);

                let has_sha = !updater::normalize_sha256(&self.manifest.launcher.sha256).is_empty();
                let sha_lbl = if has_sha {
                    lang::t("✓ Rust SHA-256 проверен", "✓ Rust SHA-256 verified")
                } else {
                    lang::t("HTTPS + PE64 проверка", "HTTPS + PE64 verified")
                };
                pill_badge(
                    ui,
                    sha_lbl,
                    if has_sha { C_MINT } else { C_MUTED },
                    Color32::from_rgba_unmultiplied(16, 40, 35, 220),
                    C_EMERALD_BORDER,
                );

                if let Some(mp) = &self.manifest.modpack {
                    let cached = updater::get_pack_cache_file_path(&mp.sha256)
                        .map(|p| p.exists())
                        .unwrap_or(false);
                    let mp_lbl = if cached {
                        lang::t("Сборка в кэше", "Modpack cached")
                    } else if !mp.pack_version.is_empty() {
                        mp.pack_version.as_str()
                    } else {
                        lang::t("+ Обновление сборки", "+ Modpack update")
                    };
                    pill_badge(ui, mp_lbl, C_GOLD_SOFT, C_CARD_DARK, C_BORDER);
                }
            });

            ui.add_space(12.0);

            // Game-running amber alert
            if self.game_running {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(68, 42, 12, 215))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(245, 158, 11, 150)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(lang::t(
                                "⚠ Сначала закрой игру Minecraft — обновлять лаунчер во время запущенной игры запрещено.",
                                "⚠ Close Minecraft first — updating while the game is running is disabled.",
                            ))
                            .color(C_GOLD_SOFT)
                            .font(bold_font(12.0)),
                        );
                    });
                ui.add_space(10.0);
            }

            // Release Notes scrollable box
            let footer_reserve = if self.downloading { 120.0 } else { 72.0 };
            let notes_h = (ui.available_height() - footer_reserve).clamp(110.0, 270.0);
            dark_card_frame(Margin::same(14)).show(ui, |ui| {
                ui.set_min_height(notes_h);
                ui.label(
                    RichText::new(lang::t("ЧТО НОВОГО", "RELEASE NOTES"))
                        .color(C_MINT_BRIGHT)
                        .font(bold_font(11.0)),
                );
                ui.add_space(6.0);
                let notes_raw = self.manifest.localized_notes(is_ru);
                let formatted = updater::format_release_notes_for_display(notes_raw);
                egui::ScrollArea::vertical()
                    .id_salt("update_notes_scroll")
                    .max_height((notes_h - 32.0).max(60.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&formatted).color(C_TEXT).size(12.6));
                    });
            });

            if !self.error_message.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new(&self.error_message).color(C_ERR).size(12.0));
            } else if !self.status_message.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new(&self.status_message).color(C_MINT).size(12.0));
            }

            // Footer pinned to bottom
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.horizontal(|ui| {
                    if !self.downloading && !self.manifest.mandatory {
                        let skip_lbl = if is_ru {
                            format!("Пропустить v{}", self.manifest.version)
                        } else {
                            format!("Skip v{}", self.manifest.version)
                        };
                        let resp = ui.add(
                            egui::Label::new(RichText::new(skip_lbl).color(C_MUTED).size(12.0))
                                .sense(Sense::click()),
                        );
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            action = UpdateAction::SkipVersion(self.manifest.version.clone());
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.downloading {
                            if action_button(
                                ui,
                                lang::t("Отменить", "Cancel"),
                                C_CANCEL_BG,
                                C_CANCEL_FG,
                                C_CANCEL_BORDER,
                                Vec2::new(136.0, 36.0),
                                9,
                                13.0,
                                true,
                            )
                            .clicked()
                            {
                                self.cancel_download();
                            }
                        } else {
                            ui.add_enabled_ui(!self.game_running, |ui| {
                                if action_button(
                                    ui,
                                    lang::t("Обновить сейчас", "Update now"),
                                    C_EMERALD,
                                    C_EMERALD_FG,
                                    C_EMERALD_BORDER,
                                    Vec2::new(168.0, 36.0),
                                    9,
                                    13.5,
                                    true,
                                )
                                .clicked()
                                {
                                    self.start_download();
                                }
                            });
                            ui.add_space(8.0);
                            if action_button(
                                ui,
                                lang::t("Позже", "Later"),
                                C_CARD_SOFT,
                                C_TEXT,
                                C_BORDER,
                                Vec2::new(98.0, 36.0),
                                9,
                                13.0,
                                false,
                            )
                            .clicked()
                            {
                                action = UpdateAction::CloseLater;
                            }
                        }
                    });
                });

                if self.downloading {
                    ui.add_space(10.0);
                    let speed_str = if self.progress.bytes_per_sec > 1024.0 {
                        format!(
                            " • {}/{}",
                            updater::format_size(self.progress.bytes_per_sec as u64, is_ru),
                            if is_ru { "с" } else { "s" }
                        )
                    } else {
                        String::new()
                    };
                    let dl_line = format!(
                        "{}% • {}{}",
                        self.progress.percent, self.progress.stage, speed_str
                    );
                    ui.label(RichText::new(dl_line).color(C_MINT_BRIGHT).size(12.0));
                    ui.add_space(4.0);
                    theme::progress_bar(ui, self.progress.percent as f32, 7.0);
                }
            });
        });

        action
    }
}
