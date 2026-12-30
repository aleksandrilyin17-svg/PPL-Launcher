//! Settings Tab (`Настройки`) — 1:1 with original `05_settings.png` (`28px` side margins,
//! `20px` top, `22px` bottom, `14px` card gap, pixel-identical full-width cards):
//! Card 1: `СБОРКА PPL` (emerald-tinted card + compact auto-update row)
//! Card 2: `ПАРАМЕТРЫ ЗАПУСКА` (RAM slider, Java 25, Data folder, Graphics API + Threads,
//!         Auto-join, Discord Rich Presence, Local test mode)
//! Card 3: `ОПТИМИЗАЦИЯ ПОД ТВОЙ ПК` (Rust hardware summary + presets + rollback)
//! Card 4: `ЛОГИ ЗАПУСКА` (Consolas emerald log viewer + Stop button)

use crate::theme::{self, *};
use egui::{Color32, CornerRadius, Margin, Pos2, Rect, RichText, Stroke, Vec2};
use ppl_core_lib::config::LauncherConfig;
use ppl_core_lib::lang;
use ppl_core_lib::launcher;
use ppl_core_lib::optimizer;
use ppl_core_lib::pack;
use ppl_core_lib::sysinfo::HardwareInfo;
use ppl_core_lib::updater::{self, UpdateManifest};
use ppl_core_lib::vulkan_probe::VulkanDetails;

pub enum SettingsAction {
    None,
    InstallOrUpdatePack,
    CheckUpdatesNow,
    OpenUpdateDialog,
    ApplyOptimizeProfile(String),
    RollbackOptimize,
    OpenDataFolder,
    ChangeDataFolder,
    AutoDetectJava,
    StopGame,
    ConfigChanged,
    DiscordToggled(bool),
}

pub struct SettingsViewContext<'a> {
    pub cfg: &'a mut LauncherConfig,
    pub hw: HardwareInfo,
    pub vk: &'a VulkanDetails,
    pub pack_version_label: &'a str,
    pub pack_status_text: &'a str,
    pub pack_progress_pct: i32,
    pub pack_installing: bool,
    pub checking_updates: bool,
    pub update_status_text: &'a str,
    pub pending_update: Option<&'a UpdateManifest>,
    pub optimize_summary: &'a str,
    pub has_optimize_backup: bool,
    pub game_running: bool,
    pub logs: &'a [String],
}

pub fn draw_settings_tab(ui: &mut egui::Ui, ctx: &mut SettingsViewContext<'_>) -> SettingsAction {
    let mut action = SettingsAction::None;
    let is_ru = lang::is_ru();

    let body = ui.available_rect_before_wrap();
    let area = Rect::from_min_max(
        Pos2::new(body.left() + 28.0, body.top() + 20.0),
        Pos2::new(body.right() - 28.0, body.bottom() - 22.0),
    );

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(area), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("settings_main_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Reserve 12px for vertical scrollbar so ALL 4 cards share identical left/right edges!
                let card_outer_w = (area.width() - 12.0).max(560.0);
                let pad_x = 20.0f32;
                let inner_w = card_outer_w - pad_x * 2.0;

                // ============================================================
                // CARD 1: `СБОРКА PPL` (subtle emerald tint 1:1 with `05_settings.png`)
                // ============================================================
                emerald_card_frame(Margin::symmetric(20, 16)).show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(lang::t("СБОРКА PPL", "PPL MODPACK"))
                                .color(C_MINT_BRIGHT)
                                .font(bold_font(11.0)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let ver_txt = if !ctx.pack_version_label.is_empty() {
                                if is_ru {
                                    format!("Пакет: {} • установлен {}", ctx.pack_version_label, ctx.pack_version_label)
                                } else {
                                    format!("Pack: {} • installed {}", ctx.pack_version_label, ctx.pack_version_label)
                                }
                            } else {
                                lang::t("Пакет PPL 26.3 Fabric", "PPL 26.3 Fabric Pack").into()
                            };
                            ui.label(RichText::new(ver_txt).color(C_MUTED).size(11.5));
                        });
                    });
                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!ctx.pack_installing && !ctx.game_running, |ui| {
                            if action_button(
                                ui,
                                if ctx.pack_installing {
                                    lang::t("Установка...", "Installing...")
                                } else {
                                    lang::t("Установить / Обновить", "Install / Update")
                                },
                                C_CARD_SOFT,
                                C_TEXT,
                                C_BORDER_STRONG,
                                Vec2::new(192.0, 36.0),
                                9,
                                13.0,
                                true,
                            )
                            .clicked()
                            {
                                action = SettingsAction::InstallOrUpdatePack;
                            }
                        });
                        ui.add_space(14.0);
                        ui.vertical(|ui| {
                            ui.set_width((inner_w - 214.0).max(200.0));
                            ui.add_space(4.0);
                            theme::progress_bar(ui, ctx.pack_progress_pct as f32, 7.0);
                            ui.add_space(5.0);
                            ui.label(RichText::new(ctx.pack_status_text).color(C_MINT_BRIGHT).size(11.8));
                        });
                    });

                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(8.0);

                    ui.horizontal(|ui| {
                        let prev_auto = ctx.cfg.auto_check_updates;
                        ui.checkbox(
                            &mut ctx.cfg.auto_check_updates,
                            RichText::new(lang::t(
                                "Проверять обновления лаунчера при старте",
                                "Check for launcher updates on startup",
                            ))
                            .color(C_TEXT)
                            .size(12.2),
                        );
                        if ctx.cfg.auto_check_updates != prev_auto {
                            action = SettingsAction::ConfigChanged;
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(man) = ctx.pending_update {
                                let lbl = if is_ru {
                                    format!("Обновить v{}", man.version)
                                } else {
                                    format!("Update v{}", man.version)
                                };
                                if action_button(ui, &lbl, C_EMERALD, C_EMERALD_FG, C_EMERALD_BORDER, Vec2::new(124.0, 28.0), 8, 12.0, true).clicked() {
                                    action = SettingsAction::OpenUpdateDialog;
                                }
                                ui.add_space(6.0);
                            }
                            ui.add_enabled_ui(!ctx.checking_updates, |ui| {
                                if action_button(
                                    ui,
                                    if ctx.checking_updates {
                                        lang::t("Проверка...", "Checking...")
                                    } else {
                                        lang::t("Проверить обновления", "Check updates")
                                    },
                                    C_CARD_SOFT,
                                    C_TEXT,
                                    C_BORDER,
                                    Vec2::new(158.0, 28.0),
                                    8,
                                    11.8,
                                    false,
                                )
                                .clicked()
                                {
                                    action = SettingsAction::CheckUpdatesNow;
                                }
                            });
                            ui.add_space(8.0);
                            let st_lbl = if !ctx.update_status_text.is_empty() {
                                ctx.update_status_text.to_string()
                            } else {
                                format!("v{}", updater::APP_VERSION)
                            };
                            ui.label(RichText::new(st_lbl).color(C_MUTED).size(11.5));
                        });
                    });
                });

                ui.add_space(14.0);

                // ============================================================
                // CARD 2: `ПАРАМЕТРЫ ЗАПУСКА` (1:1 order & layout with `05_settings.png`)
                // ============================================================
                card_frame(Margin::symmetric(20, 16)).show(ui, |ui| {
                    ui.set_width(inner_w);
                    section_header(ui, lang::t("ПАРАМЕТРЫ ЗАПУСКА", "LAUNCH SETTINGS"));
                    ui.add_space(10.0);

                    // RAM Slider
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(lang::t("Оперативная память (RAM)", "Memory (RAM)")).color(C_TEXT).size(13.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let gb = ctx.cfg.ram_mb as f32 / 1024.0;
                            let ram_txt = if is_ru {
                                format!("{:.1} GB ({} MB)", gb, ctx.cfg.ram_mb).replace('.', ",")
                            } else {
                                format!("{:.1} GB ({} MB)", gb, ctx.cfg.ram_mb)
                            };
                            ui.label(RichText::new(ram_txt).color(C_MINT_BRIGHT).font(bold_font(12.6)));
                        });
                    });
                    let prev_ram = ctx.cfg.ram_mb;
                    ui.spacing_mut().slider_width = (inner_w - 8.0).max(200.0);
                    ui.add(
                        egui::Slider::new(&mut ctx.cfg.ram_mb, 2048..=12288)
                            .step_by(512.0)
                            .show_value(false),
                    );
                    if ctx.cfg.ram_mb != prev_ram {
                        action = SettingsAction::ConfigChanged;
                    }

                    ui.add_space(10.0);

                    // Java 25 Path (`TextEdit` adds 20px horizontal margin around `desired_width`)
                    ui.label(RichText::new(lang::t("Путь к Java 25", "Java 25 Path")).color(C_MUTED).size(12.0));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let w = (inner_w - 140.0).max(200.0);
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut ctx.cfg.java_path)
                                .desired_width(w)
                                .min_size(Vec2::new(w, 34.0))
                                .margin(Margin::symmetric(10, 8)),
                        );
                        if r.changed() {
                            action = SettingsAction::ConfigChanged;
                        }
                        if action_button(ui, lang::t("Автопоиск", "Auto-detect"), C_CARD_SOFT, C_TEXT, C_BORDER, Vec2::new(112.0, 34.0), 9, 12.5, true).clicked() {
                            action = SettingsAction::AutoDetectJava;
                        }
                    });

                    ui.add_space(10.0);

                    // Data Folder
                    ui.label(
                        RichText::new(lang::t("Папка данных и настроек лаунчера", "Launcher Data & Settings Folder"))
                            .color(C_MUTED)
                            .size(12.0),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let mut data_str = LauncherConfig::data_dir().to_string_lossy().into_owned();
                        let w = (inner_w - 236.0).max(180.0);
                        ui.add_enabled(
                            false,
                            egui::TextEdit::singleline(&mut data_str)
                                .desired_width(w)
                                .min_size(Vec2::new(w, 34.0))
                                .margin(Margin::symmetric(10, 8)),
                        );
                        if action_button(ui, lang::t("Открыть", "Open"), C_CARD_SOFT, C_TEXT, C_BORDER, Vec2::new(94.0, 34.0), 9, 12.5, true).clicked() {
                            action = SettingsAction::OpenDataFolder;
                        }
                        if action_button(ui, lang::t("Изменить...", "Change..."), C_CARD_SOFT, C_TEXT, C_BORDER, Vec2::new(106.0, 34.0), 9, 12.5, true).clicked() {
                            action = SettingsAction::ChangeDataFolder;
                        }
                    });

                    ui.add_space(12.0);

                    // Graphics API (Vulkan / OpenGL / Auto) + Worker Threads + GPU badge
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(RichText::new(lang::t("Графика:", "Graphics:")).color(C_MUTED).size(12.2));
                        let cur_gb = launcher::normalize_graphics_backend(&ctx.cfg.graphics_backend);
                        for (key, lbl) in [
                            ("vulkan", "Vulkan"),
                            ("opengl", "OpenGL"),
                            ("default", lang::t("Авто", "Auto")),
                        ] {
                            let active = cur_gb == key;
                            let bg = if active { C_SEL_BG } else { C_CARD_SOFT };
                            let fg = if active { C_MINT } else { C_TEXT };
                            let bd = if active { C_EMERALD } else { C_BORDER };
                            if action_button(ui, lbl, bg, fg, bd, Vec2::new(72.0, 28.0), 7, 11.8, active).clicked() {
                                ctx.cfg.graphics_backend = key.to_string();
                                action = SettingsAction::ConfigChanged;
                            }
                        }

                        ui.add_space(8.0);
                        let eff_threads = launcher::resolve_worker_threads(ctx.cfg, ctx.hw);
                        let thr_lbl = if ctx.cfg.worker_threads == 0 {
                            if is_ru {
                                format!("Потоки: Авто ({})", eff_threads)
                            } else {
                                format!("Threads: Auto ({})", eff_threads)
                            }
                        } else if is_ru {
                            format!("Потоки: {}", ctx.cfg.worker_threads)
                        } else {
                            format!("Threads: {}", ctx.cfg.worker_threads)
                        };
                        if action_button(ui, &thr_lbl, C_CARD_SOFT, C_SKY, C_BORDER, Vec2::new(136.0, 28.0), 7, 11.8, true).clicked() {
                            ctx.cfg.worker_threads = match ctx.cfg.worker_threads {
                                0 => 2,
                                2 => 4,
                                4 => 6,
                                6 => 8,
                                8 => 12,
                                _ => 0,
                            };
                            action = SettingsAction::ConfigChanged;
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let gpu_txt = if ctx.vk.available != 0 {
                                format!("{} • Vk {}.{}", ctx.vk.name_str(), ctx.vk.api_major, ctx.vk.api_minor)
                            } else {
                                lang::t("Vulkan не обнаружен", "Vulkan unavailable").into()
                            };
                            pill_badge(
                                ui,
                                &gpu_txt,
                                if ctx.vk.renderpearl_ready != 0 { C_MINT } else { C_GOLD_SOFT },
                                C_CARD_DARK,
                                C_BORDER,
                            );
                        });
                    });

                    ui.add_space(10.0);

                    // Clean Switches
                    let prev_join = ctx.cfg.auto_join_pepeland;
                    ui.checkbox(
                        &mut ctx.cfg.auto_join_pepeland,
                        RichText::new(lang::t(
                            "Сразу подключаться к ru.play.pepeland.net",
                            "Auto-connect to ru.play.pepeland.net on launch",
                        ))
                        .color(C_TEXT)
                        .size(12.6),
                    );
                    if ctx.cfg.auto_join_pepeland != prev_join {
                        action = SettingsAction::ConfigChanged;
                    }

                    let prev_rpc = ctx.cfg.enable_discord_rpc;
                    ui.checkbox(
                        &mut ctx.cfg.enable_discord_rpc,
                        RichText::new(lang::t(
                            "Discord Rich Presence (показывать статус в Discord)",
                            "Discord Rich Presence (show live status in Discord)",
                        ))
                        .color(C_TEXT)
                        .size(12.6),
                    );
                    if ctx.cfg.enable_discord_rpc != prev_rpc {
                        action = SettingsAction::DiscordToggled(ctx.cfg.enable_discord_rpc);
                    }

                    ui.horizontal(|ui| {
                        let prev_loc = ctx.cfg.local_mode;
                        ui.checkbox(
                            &mut ctx.cfg.local_mode,
                            RichText::new(lang::t(
                                "Локальный тестовый режим (без входа Microsoft)",
                                "Local test mode (offline without Microsoft login)",
                            ))
                            .color(C_TEXT)
                            .size(12.6),
                        );
                        if ctx.cfg.local_mode != prev_loc {
                            action = SettingsAction::ConfigChanged;
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut ctx.cfg.local_username)
                                    .desired_width(156.0)
                                    .min_size(Vec2::new(156.0, 28.0))
                                    .margin(Margin::symmetric(8, 5)),
                            );
                            if r.changed() {
                                action = SettingsAction::ConfigChanged;
                            }
                            ui.label(RichText::new(lang::t("Ник:", "Nick:")).color(C_MUTED).size(12.0));
                        });
                    });
                });

                ui.add_space(14.0);

                // ============================================================
                // CARD 3: `ОПТИМИЗАЦИЯ ПОД ТВОЙ ПК`
                // ============================================================
                card_frame(Margin::symmetric(20, 16)).show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.horizontal(|ui| {
                        section_header(ui, lang::t("ОПТИМИЗАЦИЯ ПОД ТВОЙ ПК", "AUTO-OPTIMIZE FOR YOUR PC"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let hw_summary = optimizer::format_hardware_summary(ctx.hw, ctx.vk, is_ru);
                            ui.label(RichText::new(hw_summary).color(C_MINT_BRIGHT).size(11.5));
                        });
                    });
                    ui.add_space(8.0);

                    let auto_plan = optimizer::compute_plan("auto", ctx.hw, ctx.vk);
                    if auto_plan.needs_driver_update_for_vulkan {
                        let warn = if is_ru {
                            &auto_plan.driver_warning_ru
                        } else {
                            &auto_plan.driver_warning_en
                        };
                        egui::Frame::NONE
                            .fill(Color32::from_rgba_unmultiplied(64, 40, 12, 200))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(245, 158, 11, 140)))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(12, 7))
                            .show(ui, |ui| {
                                ui.set_width((inner_w - 24.0).max(200.0));
                                ui.label(RichText::new(format!("⚠ {}", warn)).color(C_GOLD_SOFT).size(11.8));
                            });
                        ui.add_space(8.0);
                    }

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if action_button(
                            ui,
                            lang::t("⚡ Оптимизировать под мой ПК", "⚡ Auto-optimize for my PC"),
                            C_EMERALD,
                            C_EMERALD_FG,
                            C_EMERALD_BORDER,
                            Vec2::new(224.0, 34.0),
                            9,
                            12.6,
                            true,
                        )
                        .clicked()
                        {
                            action = SettingsAction::ApplyOptimizeProfile("auto".into());
                        }

                        let cur_prof = ctx.cfg.optimization_profile.as_str();
                        for (key, lbl_ru, lbl_en) in [
                            ("fps", "Макс. FPS", "Max FPS"),
                            ("balanced", "Баланс", "Balanced"),
                            ("ultra", "Ультра", "Ultra"),
                        ] {
                            let active = cur_prof == key;
                            let bg = if active { C_SEL_BG } else { C_CARD_SOFT };
                            let fg = if active { C_MINT } else { C_TEXT };
                            let bd = if active { C_EMERALD } else { C_BORDER };
                            if action_button(ui, if is_ru { lbl_ru } else { lbl_en }, bg, fg, bd, Vec2::new(90.0, 34.0), 9, 12.2, active).clicked() {
                                action = SettingsAction::ApplyOptimizeProfile(key.into());
                            }
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_enabled_ui(ctx.has_optimize_backup, |ui| {
                                if action_button(
                                    ui,
                                    lang::t("Откатить", "Rollback"),
                                    C_CARD_SOFT,
                                    C_CANCEL_FG,
                                    C_CANCEL_BORDER,
                                    Vec2::new(98.0, 34.0),
                                    9,
                                    12.2,
                                    false,
                                )
                                .clicked()
                                {
                                    action = SettingsAction::RollbackOptimize;
                                }
                            });
                        });
                    });

                    if !ctx.optimize_summary.is_empty() {
                        ui.add_space(6.0);
                        ui.label(RichText::new(ctx.optimize_summary).color(C_MINT).size(11.6));
                    }
                });

                ui.add_space(14.0);

                // ============================================================
                // CARD 4: `ЛОГИ ЗАПУСКА` (1:1 with original `05_settings.png`)
                // ============================================================
                card_frame(Margin::symmetric(20, 16)).show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.horizontal(|ui| {
                        section_header(ui, lang::t("ЛОГИ ЗАПУСКА", "LAUNCH LOGS"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ctx.game_running
                                && action_button(
                                    ui,
                                    lang::t("Остановить игру", "Stop game"),
                                    C_CANCEL_BG,
                                    C_CANCEL_FG,
                                    C_CANCEL_BORDER,
                                    Vec2::new(136.0, 26.0),
                                    7,
                                    12.0,
                                    true,
                                )
                                .clicked()
                            {
                                action = SettingsAction::StopGame;
                            }
                        });
                    });
                    ui.add_space(8.0);

                    egui::Frame::NONE
                        .fill(C_LOG_BG)
                        .stroke(Stroke::new(1.0_f32, C_BORDER))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width((inner_w - 24.0).max(200.0));
                            ui.set_min_height(120.0);
                            egui::ScrollArea::vertical()
                                .id_salt("settings_logs_scroll")
                                .max_height(145.0)
                                .stick_to_bottom(true)
                                .show(ui, |ui| {
                                    if ctx.logs.is_empty() {
                                        let ready_msg = format!(
                                            "[PPL] Ready. Pack: {}",
                                            pack::find_mrpack_path()
                                                .map(|p| p.display().to_string())
                                                .unwrap_or_else(|| "embedded".into())
                                        );
                                        ui.label(RichText::new(ready_msg).color(C_LOG_TEXT).font(mono_font(11.5)));
                                    } else {
                                        for line in ctx.logs.iter().rev().take(200).rev() {
                                            ui.label(RichText::new(line).color(C_LOG_TEXT).font(mono_font(11.5)));
                                        }
                                    }
                                });
                        });
                });

                ui.add_space(6.0);
            });
    });

    action
}
