//! First-Run & Reconfigure Setup Window (`SetupUi`), 1:1 with `docs/screenshots/06_setup.png`.

use crate::theme::{self, *};
use egui::{Color32, CornerRadius, FontId, Margin, Rect, RichText, Sense, Stroke, Vec2};
use ppl_core_lib::bootstrap;
use ppl_core_lib::lang;
use ppl_core_lib::win32_util;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

#[derive(Debug, Clone)]
pub enum SetupEvent {
    Progress(i32, String),
    Done(Result<String, String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupOutcome {
    Running,
    Completed,
    Cancelled,
}

pub struct SetupUi {
    pub reconfigure: bool,
    pub target_dir: String,
    pub validation_error: String,
    pub installing: bool,
    pub progress_pct: i32,
    pub progress_text: String,
    pub logo_tex: Option<egui::TextureHandle>,
    pub drag_requested: bool,
    rx: Receiver<SetupEvent>,
    tx: Sender<SetupEvent>,
}

impl SetupUi {
    pub fn new(reconfigure: bool, preview_mode: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let initial_dir = if reconfigure {
            bootstrap::data_dir().to_string_lossy().into_owned()
        } else {
            bootstrap::default_data_dir().to_string_lossy().into_owned()
        };
        let mut s = Self {
            reconfigure,
            target_dir: initial_dir,
            validation_error: String::new(),
            installing: false,
            progress_pct: if preview_mode { 100 } else { 0 },
            progress_text: if preview_mode {
                lang::t("100% • Готово!", "100% • Ready!").to_string()
            } else {
                String::new()
            },
            logo_tex: None,
            drag_requested: false,
            rx,
            tx,
        };
        s.revalidate();
        s
    }

    fn revalidate(&mut self) {
        match bootstrap::validate_target_directory(&self.target_dir) {
            Ok(_) => self.validation_error.clear(),
            Err(e) => self.validation_error = e,
        }
    }

    fn ensure_logo(&mut self, ctx: &egui::Context) {
        if self.logo_tex.is_some() {
            return;
        }
        if let Some(bytes) = bootstrap::load_logo_png_bytes() {
            if let Some(img) = ppl_core_lib::bbmodel::decode_png_rgba(&bytes) {
                let ci = egui::ColorImage::from_rgba_unmultiplied(
                    [img.width as usize, img.height as usize],
                    &img.data,
                );
                self.logo_tex = Some(ctx.load_texture("ppl_setup_logo", ci, egui::TextureOptions::LINEAR));
            }
        }
    }

    fn start_install(&mut self) {
        if self.installing {
            return;
        }
        self.revalidate();
        if !self.validation_error.is_empty() {
            return;
        }
        self.installing = true;
        self.progress_pct = 5;
        self.progress_text = lang::t("Подготовка папки...", "Preparing folder...").to_string();

        let target = self.target_dir.clone();
        let lang_code = if lang::is_ru() { "ru".to_string() } else { "en".to_string() };
        let migrate = self.reconfigure;
        let tx = self.tx.clone();
        thread::Builder::new()
            .name("PPL-Setup".into())
            .spawn(move || {
                let tx_p = tx.clone();
                let res = bootstrap::install_or_update_data_dir(&target, &lang_code, migrate, move |pct, msg: &str| {
                    let _ = tx_p.send(SetupEvent::Progress(pct, msg.to_string()));
                });
                let _ = tx.send(SetupEvent::Done(res.map(|_| target)));
            })
            .ok();
    }

    pub fn poll_events(&mut self) -> SetupOutcome {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                SetupEvent::Progress(pct, msg) => {
                    self.progress_pct = pct.clamp(0, 100);
                    self.progress_text = format!("{}% • {}", self.progress_pct, msg);
                }
                SetupEvent::Done(Ok(_)) => {
                    self.installing = false;
                    self.progress_pct = 100;
                    self.progress_text = lang::t("100% • Готово!", "100% • Done!").to_string();
                    return SetupOutcome::Completed;
                }
                SetupEvent::Done(Err(e)) => {
                    self.installing = false;
                    self.validation_error = e;
                }
            }
        }
        SetupOutcome::Running
    }

    pub fn draw(&mut self, ctx: &egui::Context) -> SetupOutcome {
        self.drag_requested = false;
        self.ensure_logo(ctx);
        let polled = self.poll_events();
        if polled != SetupOutcome::Running {
            return polled;
        }

        let mut outcome = SetupOutcome::Running;

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let full_rect = ui.max_rect();
                paint_vertical_gradient(
                    ui.painter(),
                    full_rect,
                    C_BG_TOP,
                    C_BG_BOT,
                    12.0,
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(48, 88, 78, 170)),
                );

                // Custom frameless title bar (46px)
                let title_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 48.0));
                ui.painter().rect_filled(
                    title_rect,
                    CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 },
                    C_NAV_BG,
                );
                ui.painter().line_segment(
                    [
                        egui::Pos2::new(title_rect.left(), title_rect.bottom()),
                        egui::Pos2::new(title_rect.right(), title_rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, C_BORDER),
                );

                let header_drag = ui.interact(
                    Rect::from_min_size(title_rect.min, Vec2::new((title_rect.width() - 110.0).max(40.0), 48.0)),
                    ui.id().with("setup_drag"),
                    Sense::click_and_drag(),
                );
                if header_drag.drag_started() {
                    self.drag_requested = true;
                }

                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(title_rect.shrink2(Vec2::new(16.0, 8.0))), |ui| {
                    ui.horizontal_centered(|ui| {
                        if let Some(tex) = &self.logo_tex {
                            ui.image(egui::load::SizedTexture::new(tex.id(), Vec2::splat(26.0)));
                            ui.add_space(4.0);
                        }
                        let hdr_title = if self.reconfigure {
                            lang::t("PPL Лаунчер • Папка данных", "PPL Launcher • Data Folder")
                        } else {
                            lang::t("PPL Лаунчер • Первый запуск", "PPL Launcher • First Run")
                        };
                        ui.label(RichText::new(hdr_title).color(C_TEXT).font(bold_font(14.5)));

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if action_button(
                                ui,
                                "×",
                                C_CARD_SOFT,
                                C_TEXT,
                                C_BORDER,
                                Vec2::new(32.0, 28.0),
                                7,
                                15.0,
                                true,
                            )
                            .clicked()
                                && !self.installing
                            {
                                outcome = SetupOutcome::Cancelled;
                            }
                            ui.add_space(6.0);
                            let lang_lbl = if lang::is_ru() { "RU" } else { "EN" };
                            if action_button(
                                ui,
                                lang_lbl,
                                C_CARD_SOFT,
                                C_TEXT,
                                C_BORDER,
                                Vec2::new(42.0, 28.0),
                                7,
                                12.0,
                                true,
                            )
                            .clicked()
                                && !self.installing
                            {
                                lang::set_is_ru(!lang::is_ru());
                                self.revalidate();
                            }
                        });
                    });
                });

                // Body content
                let body_rect = Rect::from_min_max(
                    egui::Pos2::new(full_rect.left() + 24.0, title_rect.bottom() + 10.0),
                    egui::Pos2::new(full_rect.right() - 24.0, full_rect.bottom() - 18.0),
                );
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body_rect), |ui| {
                    let is_refresh = !self.reconfigure && bootstrap::is_setup_completed();
                    let main_title = if self.reconfigure {
                        lang::t("Изменение папки настроек", "Change Data & Settings Folder")
                    } else if is_refresh {
                        lang::t("Обновление ресурсов лаунчера", "Updating Launcher Resources")
                    } else {
                        lang::t("Добро пожаловать в PPL Launcher", "Welcome to PPL Launcher")
                    };
                    let subtitle = if self.reconfigure {
                        lang::t(
                            "Выбери новую папку для настроек, кэша скинов и сборки PPL 26.3.",
                            "Choose a new folder for settings, skin cache and the PPL 26.3 modpack.",
                        )
                    } else if is_refresh {
                        lang::t(
                            "Обнаружена новая версия PPL-Launcher.exe — обновляем ресурсы и сборку в выбранной папке данных.",
                            "New PPL-Launcher.exe version detected — updating resources and modpack in your data folder.",
                        )
                    } else {
                        lang::t(
                            "Выбери папку, где будут храниться настройки, аккаунт, скины и сборка PepeLand 26.3.",
                            "Choose where settings, account, skins, and the PepeLand 26.3 modpack will be stored.",
                        )
                    };

                    ui.label(RichText::new(main_title).color(C_TEXT).font(bold_font(20.0)));
                    ui.add_space(2.0);
                    ui.label(RichText::new(subtitle).color(C_MUTED).size(11.6));
                    ui.add_space(10.0);

                    // Card 1: Folder Picker
                    let card_inner_w = body_rect.width() - 28.0;
                    card_frame(Margin::symmetric(14, 11)).show(ui, |ui| {
                        ui.set_width(card_inner_w);
                        ui.label(
                            RichText::new(lang::t("ПАПКА НАСТРОЕК И ДАННЫХ", "SETTINGS & DATA FOLDER"))
                                .color(C_MINT_BRIGHT)
                                .font(bold_font(11.0)),
                        );
                        ui.add_space(6.0);

                        ui.horizontal(|ui| {
                            let input_w = (card_inner_w - 138.0).max(200.0);
                            let resp = ui.add_enabled(
                                !self.installing,
                                egui::TextEdit::singleline(&mut self.target_dir)
                                    .desired_width(input_w)
                                    .min_size(Vec2::new(input_w, 34.0))
                                    .font(FontId::proportional(13.0))
                                    .margin(Margin::symmetric(10, 8)),
                            );
                            if resp.changed() {
                                self.revalidate();
                            }
                            ui.add_space(8.0);
                            if action_button(
                                ui,
                                lang::t("Обзор...", "Browse..."),
                                C_CARD_SOFT,
                                C_TEXT,
                                C_BORDER,
                                Vec2::new(104.0, 34.0),
                                8,
                                13.0,
                                false,
                            )
                            .clicked()
                                && !self.installing
                            {
                                let cur = PathBuf::from(&self.target_dir);
                                if let Some(picked) = win32_util::pick_folder_dialog(
                                    lang::t("Выбери папку для данных PPL Launcher", "Choose PPL Launcher data folder"),
                                    Some(&cur),
                                ) {
                                    self.target_dir = picked.to_string_lossy().into_owned();
                                    self.revalidate();
                                }
                            }
                        });

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if action_button(
                                ui,
                                lang::t("По умолчанию (AppData)", "Default (AppData)"),
                                C_CARD_SOFT,
                                C_MUTED,
                                C_BORDER,
                                Vec2::new(166.0, 28.0),
                                7,
                                12.0,
                                false,
                            )
                            .clicked()
                                && !self.installing
                            {
                                self.target_dir = bootstrap::default_data_dir().to_string_lossy().into_owned();
                                self.revalidate();
                            }
                            ui.add_space(6.0);
                            if action_button(
                                ui,
                                lang::t("Документы", "Documents"),
                                C_CARD_SOFT,
                                C_MUTED,
                                C_BORDER,
                                Vec2::new(98.0, 28.0),
                                7,
                                12.0,
                                false,
                            )
                            .clicked()
                                && !self.installing
                            {
                                self.target_dir = bootstrap::documents_data_dir().to_string_lossy().into_owned();
                                self.revalidate();
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let disk_txt = free_disk_label(&self.target_dir);
                                ui.label(RichText::new(disk_txt).color(C_MUTED).size(12.0));
                            });
                        });

                        if !self.validation_error.is_empty() {
                            ui.add_space(8.0);
                            ui.label(RichText::new(&self.validation_error).color(C_ERR).size(12.0));
                        }
                    });

                    ui.add_space(8.0);

                    // Card 2: Standalone Guarantee
                    emerald_card_frame(Margin::symmetric(14, 11)).show(ui, |ui| {
                        ui.set_width(card_inner_w);
                        ui.label(
                            RichText::new(lang::t(
                                "✓ Сам файл PPL-Launcher.exe работает отдельно — его можно держать прямо на Рабочем столе без папки рядом.",
                                "✓ PPL-Launcher.exe works completely standalone — you can keep it right on your Desktop with no side folder.",
                            ))
                            .color(C_MINT)
                            .font(bold_font(12.2)),
                        );
                        ui.add_space(5.0);
                        ui.label(
                            RichText::new(lang::t("ЧТО БУДЕТ В ВЫБРАННОЙ ПАПКЕ:", "WHAT WILL BE STORED THERE:"))
                                .color(C_MUTED)
                                .font(bold_font(10.6)),
                        );
                        ui.add_space(4.0);
                        for line in [
                            lang::t(
                                "• settings.json, auth.dat, skins\\ — настройки, аккаунты и кеш скинов",
                                "• settings.json, auth.dat, skins\\ — settings, accounts, and skin cache",
                            ),
                            lang::t(
                                "• assets\\, models\\, pack\\ — иконки, 3D-косметика и сборка PPL 26.3",
                                "• assets\\, models\\, pack\\ — icons, 3D cosmetics, and PPL 26.3 modpack",
                            ),
                            lang::t(
                                "• instance\\ — моды, миры, скриншоты и схемы Litematica",
                                "• instance\\ — mods, worlds, screenshots, and Litematica schematics",
                            ),
                        ] {
                            ui.label(RichText::new(line).color(C_TEXT).size(12.2));
                        }
                    });

                    // Footer pinned cleanly to bottom (`body_rect.bottom()` = 18px above window edge)
                    let footer_h = 80.0_f32;
                    let footer_rect = Rect::from_min_max(
                        egui::Pos2::new(body_rect.left(), (body_rect.bottom() - footer_h).max(ui.cursor().top() + 8.0)),
                        body_rect.max,
                    );
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(footer_rect), |ui| {
                        theme::progress_bar(ui, self.progress_pct as f32, 7.0);
                        ui.add_space(5.0);
                        let p_txt = if self.progress_text.is_empty() {
                            " ".to_string()
                        } else {
                            self.progress_text.clone()
                        };
                        ui.label(RichText::new(p_txt).color(C_MUTED).size(12.0));
                        ui.add_space(10.0);

                        ui.horizontal(|ui| {
                            let cancel_lbl = if self.reconfigure {
                                lang::t("Отмена", "Cancel")
                            } else {
                                lang::t("Выход", "Exit")
                            };
                            if action_button(
                                ui,
                                cancel_lbl,
                                C_CARD_SOFT,
                                C_TEXT,
                                C_BORDER,
                                Vec2::new(112.0, 38.0),
                                9,
                                13.5,
                                false,
                            )
                            .clicked()
                                && !self.installing
                            {
                                outcome = SetupOutcome::Cancelled;
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let ok_lbl = if self.installing {
                                    lang::t("Установка...", "Installing...")
                                } else if self.reconfigure {
                                    lang::t("Сохранить и применить", "Save & Apply")
                                } else {
                                    lang::t("Установить и открыть", "Install & Open")
                                };
                                let can_go = !self.installing && self.validation_error.is_empty();
                                ui.add_enabled_ui(can_go, |ui| {
                                    if action_button(
                                        ui,
                                        ok_lbl,
                                        C_EMERALD,
                                        C_EMERALD_FG,
                                        C_EMERALD_BORDER,
                                        Vec2::new(224.0, 38.0),
                                        9,
                                        14.0,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        self.start_install();
                                    }
                                });
                            });
                        });
                    });
                });
            });

        outcome
    }
}

fn free_disk_label(path: &str) -> String {
    let root = bootstrap::path_drive_root(path).unwrap_or_else(|| r"C:\".into());
    if let Some(free) = win32_util::get_free_disk_bytes(std::path::Path::new(path)) {
        let gb = free as f64 / (1024.0 * 1024.0 * 1024.0);
        if lang::is_ru() {
            format!("Свободно на {} {:.1} ГБ", root, gb).replace('.', ",")
        } else {
            format!("Free on {} {:.1} GB", root, gb)
        }
    } else {
        String::new()
    }
}
