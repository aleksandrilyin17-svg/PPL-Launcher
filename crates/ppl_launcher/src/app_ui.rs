//! Main Application Controller (`PplApp`):
//! - Custom frameless chrome (`pepe_mark_64.png`, 6 centered tabs with emerald underline,
//!   auto-update pill, live online chip, RU/EN toggle, window `-` `□` `×` buttons)
//! - Play Stage 1:1 with `docs/screenshots/01_play.png` (3 columns: Hero + Holiday card |
//!   Live GPU 3D Avatar + PLAY/STOP CTA | Multi-Account & Pass card with 2D mini-heads & Device Code banner)
//! - Integrates Wardrobe, Screenshots, Schematics, Advent, Settings, Setup modal, Update modal,
//!   New Year Fireworks, Discord Rich Presence, and async background worker tasks.

use crate::avatar3d::Avatar3DScene;
use crate::fireworks_ui::FireworksUi;
use crate::hub_ui::{self, HubAction, HubState};
use crate::settings_ui::{self, SettingsAction, SettingsViewContext};
use crate::setup_ui::{SetupOutcome, SetupUi};
use crate::skin_loader::{self, SkinData};
use crate::theme::{self, *};
use crate::update_ui::{UpdateAction, UpdateUi};
use egui::{Color32, CornerRadius, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use ppl_core_lib::auth::{self, AuthAccount, AuthAccountStore, DeviceCodeInfo};
use ppl_core_lib::bootstrap;
use ppl_core_lib::config::LauncherConfig;
use ppl_core_lib::cosmetics;
use ppl_core_lib::discord_rpc::DiscordRpcService;
use ppl_core_lib::holiday;
use ppl_core_lib::lang;
use ppl_core_lib::launcher;
use ppl_core_lib::optimizer;
use ppl_core_lib::pack;
use ppl_core_lib::pepeland::{self, PassCheckResult, PassState, ServerPingResult};
use ppl_core_lib::runtime;
use ppl_core_lib::sysinfo::{self, HardwareInfo};
use ppl_core_lib::updater::{self, UpdateCheckResult, UpdateManifest};
use ppl_core_lib::vulkan_probe::{self, VulkanDetails};
use ppl_core_lib::win32_util;
use std::collections::HashMap;
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Play,
    Wardrobe,
    Screenshots,
    Schematics,
    Advent,
    Settings,
}

impl ActiveTab {
    pub fn as_str(self) -> &'static str {
        match self {
            ActiveTab::Play => "play",
            ActiveTab::Wardrobe => "wardrobe",
            ActiveTab::Screenshots => "shots",
            ActiveTab::Schematics => "schematics",
            ActiveTab::Advent => "advent",
            ActiveTab::Settings => "settings",
        }
    }

    pub fn from_arg(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "wardrobe" | "cosmetics" | "avatar" => ActiveTab::Wardrobe,
            "shots" | "screenshots" => ActiveTab::Screenshots,
            "schematics" | "litematica" => ActiveTab::Schematics,
            "advent" | "calendar" => ActiveTab::Advent,
            "settings" | "options" => ActiveTab::Settings,
            _ => ActiveTab::Play,
        }
    }
}

pub enum AppEvent {
    PingDone(ServerPingResult),
    PassDone(PassCheckResult),
    DeviceCodeReady(Result<DeviceCodeInfo, String>),
    AuthFinished(Result<AuthAccount, String>),
    SkinLoaded(String, SkinData),
    PackProgress(i32, String),
    PackDone(Result<String, String>),
    LaunchProgress(i32, String),
    LaunchStarted(Child),
    LaunchFailed(String),
    GameLog(String),
    GameExited(i32),
    UpdateChecked(UpdateCheckResult, bool),
}

pub struct WindowRequests {
    pub drag: bool,
    pub minimize: bool,
    pub toggle_maximize: bool,
    pub close: bool,
}

pub struct PplApp {
    pub cfg: LauncherConfig,
    pub active_tab: ActiveTab,
    pub account_store: AuthAccountStore,
    pub server_ping: Option<ServerPingResult>,
    pub pass_result: Option<PassCheckResult>,
    pub pass_checking: bool,

    // Device Code OAuth
    pub signing_in: bool,
    pub device_code: Option<DeviceCodeInfo>,
    oauth_cancel: Arc<AtomicBool>,

    // Pack & Game Launch
    pub hw: HardwareInfo,
    pub vk: VulkanDetails,
    pub pack_version_label: String,
    pub pack_status_text: String,
    pub pack_progress_pct: i32,
    pub pack_installing: bool,
    pub launching: bool,
    pub launch_progress_pct: i32,
    pub launch_status_text: String,
    pub game_running: bool,
    game_child: Option<Child>,
    pub logs: Vec<String>,

    // Auto-Update & Optimizer
    pub checking_updates: bool,
    pub update_status_text: String,
    pub pending_update: Option<UpdateManifest>,
    pub update_modal: Option<UpdateUi>,
    pub setup_modal: Option<SetupUi>,
    pub optimize_summary: String,
    pub has_optimize_backup: bool,

    // 3D Avatars, Hub, Fireworks, Textures
    pub play_scene: Avatar3DScene,
    pub wardrobe_scene: Avatar3DScene,
    pub play_avatar_rect: Option<Rect>,
    pub wardrobe_avatar_rect: Option<Rect>,
    pub hub: HubState,
    pub fireworks: FireworksUi,
    pub logo_tex: Option<egui::TextureHandle>,
    pub mini_heads: HashMap<String, egui::TextureHandle>,

    // Toast, Timers, Discord RPC
    pub toast_text: String,
    pub toast_until: Option<Instant>,
    last_ping_at: Instant,
    last_frame_at: Instant,
    pub preview_mode: bool,
    discord: Option<DiscordRpcService>,

    tx: Sender<AppEvent>,
    rx: Receiver<AppEvent>,
    pub win_req: WindowRequests,
}

impl PplApp {
    pub fn new(preview_mode: bool, initial_banner: Option<String>) -> Self {
        let (tx, rx) = mpsc::channel();
        let cfg = LauncherConfig::load();
        lang::set_is_ru(!cfg.lang.eq_ignore_ascii_case("en"));
        cosmetics::load();
        cosmetics::sync_game_language(lang::is_ru());

        let account_store = auth::load_store();
        let hw = sysinfo::probe_hardware();
        let vk = vulkan_probe::probe_vulkan_details();
        let has_backup = optimizer::has_backup();

        let mrpack = pack::find_mrpack_path();
        let pack_ver = mrpack
            .as_deref()
            .map(pack::read_pack_version)
            .unwrap_or_default();
        let pack_ready = mrpack.as_deref().map(pack::is_instance_complete).unwrap_or(false);
        let pack_status = if pack_ready {
            if pack_ver.is_empty() {
                lang::t("Сборка готова", "Modpack ready").into()
            } else if lang::is_ru() {
                format!("Сборка готова • {}", pack_ver)
            } else {
                format!("Modpack ready • {}", pack_ver)
            }
        } else {
            lang::t("Сборка будет установлена при запуске", "Modpack will install on launch").into()
        };

        let discord = if preview_mode {
            None
        } else {
            Some(DiscordRpcService::start(cfg.enable_discord_rpc, "play", lang::is_ru()))
        };

        let mut app = Self {
            cfg,
            active_tab: ActiveTab::Play,
            account_store,
            server_ping: None,
            pass_result: None,
            pass_checking: false,
            signing_in: false,
            device_code: None,
            oauth_cancel: Arc::new(AtomicBool::new(false)),
            hw,
            vk,
            pack_version_label: pack_ver,
            pack_status_text: pack_status,
            pack_progress_pct: if pack_ready { 100 } else { 0 },
            pack_installing: false,
            launching: false,
            launch_progress_pct: 0,
            launch_status_text: String::new(),
            game_running: false,
            game_child: None,
            logs: Vec::new(),
            checking_updates: false,
            update_status_text: String::new(),
            pending_update: None,
            update_modal: None,
            setup_modal: None,
            optimize_summary: String::new(),
            has_optimize_backup: has_backup,
            play_scene: Avatar3DScene::new(false),
            wardrobe_scene: Avatar3DScene::new(true),
            play_avatar_rect: None,
            wardrobe_avatar_rect: None,
            hub: HubState::new(),
            fireworks: FireworksUi::new(),
            logo_tex: None,
            mini_heads: HashMap::new(),
            toast_text: String::new(),
            toast_until: None,
            last_ping_at: Instant::now() - Duration::from_secs(60),
            last_frame_at: Instant::now(),
            preview_mode,
            discord,
            tx,
            rx,
            win_req: WindowRequests {
                drag: false,
                minimize: false,
                toggle_maximize: false,
                close: false,
            },
        };

        app.push_log(format!(
            "[PPL] Rust Native Launcher v{} ready | CPU={} RAM={}MB | GPU={} Vk {}.{}",
            updater::APP_VERSION,
            app.hw.logical_cores,
            app.hw.total_ram_mb,
            if app.vk.available != 0 { app.vk.name_str() } else { "OpenGL".into() },
            app.vk.api_major,
            app.vk.api_minor
        ));

        if let Some(msg) = initial_banner {
            app.show_toast(msg);
        }

        app.sync_avatar_skin();
        app.sync_fireworks_state();

        if !preview_mode {
            app.trigger_server_ping();
            if app.cfg.auto_check_updates {
                app.trigger_update_check(false);
            }
            if app.active_account().is_some() {
                app.trigger_pass_check();
            }
        }

        app
    }

    /// Configures deterministic preview fixtures for `--render-preview`.
    pub fn apply_preview_state(&mut self, tab: ActiveTab, state: &str) {
        self.active_tab = tab;
        self.server_ping = Some(ServerPingResult {
            online: true,
            players_online: 142,
            players_max: 500,
            ping_ms: 28,
            version_name: "PepeLand 26.3".into(),
            motd: "PepeLand".into(),
            error: String::new(),
        });

        match state.trim().to_ascii_lowercase().as_str() {
            "multiaccount" | "multi" => {
                self.cfg.local_mode = false;
                self.account_store = AuthAccountStore {
                    schema_version: 2,
                    active_uuid: "cc5d7ce7e23249bd92f8ab114f5d24cf".into(),
                    accounts: vec![
                        AuthAccount {
                            username: "PWGood".into(),
                            uuid: "cc5d7ce7e23249bd92f8ab114f5d24cf".into(),
                            has_java_license: true,
                            ..Default::default()
                        },
                        AuthAccount {
                            username: "PepeBuilder".into(),
                            uuid: "11223344556677889900aabbccddeeff".into(),
                            has_java_license: true,
                            ..Default::default()
                        },
                        AuthAccount {
                            username: "AltCraft".into(),
                            uuid: "ffeeddccbbaa00998877665544332211".into(),
                            has_java_license: false,
                            ..Default::default()
                        },
                    ],
                };
                self.pass_result = Some(PassCheckResult {
                    state: PassState::LicenseVerifiedCheckCabinet,
                    title: lang::t("Лицензия подтверждена", "Java license verified").into(),
                    detail: lang::t("Проходка проверяется на pepeland.net", "Pass verified via pepeland.net").into(),
                });
            }
            "devicecode" | "oauth" => {
                self.cfg.local_mode = false;
                self.signing_in = true;
                self.device_code = Some(DeviceCodeInfo {
                    user_code: "PPL7-K9XM".into(),
                    device_code: "preview".into(),
                    verification_uri: "https://www.microsoft.com/link".into(),
                    interval_sec: 5,
                    expires_in_sec: 900,
                });
            }
            "update" => {
                let man = updater::create_preview_manifest();
                self.pending_update = Some(man.clone());
                self.update_modal = Some(UpdateUi::new(man, false, true));
            }
            "ny2027" | "fireworks" => {
                holiday::try_parse_and_set_simulated_date("2027-01-01 00:00:05");
                self.fireworks.prewarm(1120.0, 628.0);
                self.pending_update = Some(updater::create_preview_manifest());
            }
            _ => {
                if self.account_store.accounts.is_empty() {
                    self.account_store = AuthAccountStore {
                        schema_version: 2,
                        active_uuid: "cc5d7ce7e23249bd92f8ab114f5d24cf".into(),
                        accounts: vec![AuthAccount {
                            username: "PWGood".into(),
                            uuid: "cc5d7ce7e23249bd92f8ab114f5d24cf".into(),
                            has_java_license: true,
                            ..Default::default()
                        }],
                    };
                    self.pass_result = Some(PassCheckResult {
                        state: PassState::LicenseVerifiedCheckCabinet,
                        title: lang::t("Лицензия подтверждена", "Java license verified").into(),
                        detail: lang::t("Готово к входу на ru.play.pepeland.net", "Ready for ru.play.pepeland.net").into(),
                    });
                }
            }
        }

        if tab == ActiveTab::Settings {
            let plan = optimizer::compute_plan("auto", self.hw, &self.vk);
            self.optimize_summary = plan.format_short_summary(lang::is_ru());
            self.pending_update = Some(updater::create_preview_manifest());
            self.update_status_text = lang::t("Доступна v1.4.0", "v1.4.0 available").into();
        }
        self.sync_avatar_skin();
        self.sync_fireworks_state();
    }

    pub fn active_account(&self) -> Option<&AuthAccount> {
        auth::get_active_from_store(&self.account_store)
    }

    pub fn push_log(&mut self, msg: String) {
        let now = win32_util::local_now();
        self.logs.push(format!("{:02}:{:02}:{:02} {}", now.hour, now.minute, now.second, msg));
        if self.logs.len() > 600 {
            let drain = self.logs.len() - 400;
            self.logs.drain(0..drain);
        }
    }

    pub fn show_toast(&mut self, msg: String) {
        self.toast_text = msg;
        self.toast_until = Some(Instant::now() + Duration::from_secs(4));
    }

    fn sync_discord(&self) {
        if let Some(d) = &self.discord {
            let (online, players) = self
                .server_ping
                .as_ref()
                .map(|p| (p.online, p.players_online))
                .unwrap_or((false, 0));
            d.update_context(self.active_tab.as_str(), self.game_running, online, players, lang::is_ru());
        }
    }

    fn sync_fireworks_state(&mut self) {
        let want = holiday::is_new_year_celebration() && self.active_tab == ActiveTab::Play;
        self.fireworks.set_active(want);
    }

    pub fn sync_avatar_skin(&mut self) {
        let (nick, uuid) = if self.cfg.local_mode {
            (self.cfg.local_username.clone(), String::new())
        } else if let Some(acc) = self.active_account() {
            (acc.username.clone(), acc.uuid.clone())
        } else {
            (String::new(), String::new())
        };

        if nick.is_empty() && uuid.is_empty() {
            let def = SkinData {
                image: skin_loader::default_pepeland_skin().clone(),
                is_slim: false,
            };
            self.play_scene.set_skin(def.clone());
            self.wardrobe_scene.set_skin(def);
            return;
        }

        if let Some(cached) = skin_loader::load_cached_skin(&nick, &uuid) {
            self.play_scene.set_skin(cached.clone());
            self.wardrobe_scene.set_skin(cached);
        }

        if !self.preview_mode && skin_loader::needs_session_refresh(&nick, &uuid) {
            let tx = self.tx.clone();
            let key = if !uuid.is_empty() { uuid.clone() } else { nick.clone() };
            thread::Builder::new()
                .name("PPL-SkinFetch".into())
                .spawn(move || {
                    if let Some(skin) = skin_loader::fetch_skin_online(&nick, &uuid) {
                        let _ = tx.send(AppEvent::SkinLoaded(key, skin));
                    }
                })
                .ok();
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
                self.logo_tex = Some(ctx.load_texture("ppl_logo_main", ci, egui::TextureOptions::LINEAR));
            }
        }
    }

    fn ensure_mini_head(&mut self, ctx: &egui::Context, username: &str, uuid: &str) -> egui::TextureId {
        let key = format!("head_{}_{}", username.to_ascii_lowercase(), auth::normalize_uuid_key(uuid));
        if let Some(h) = self.mini_heads.get(&key) {
            return h.id();
        }
        let skin_img = skin_loader::load_cached_skin(username, uuid)
            .map(|s| s.image)
            .unwrap_or_else(|| skin_loader::default_pepeland_skin().clone());
        let head = skin_loader::render_mini_head_rgba(&skin_img, 24);
        let ci = egui::ColorImage::from_rgba_unmultiplied([head.width as usize, head.height as usize], &head.data);
        let h = ctx.load_texture(&key, ci, egui::TextureOptions::NEAREST);
        let id = h.id();
        self.mini_heads.insert(key, h);
        id
    }

    // ========================================================================
    // Background Worker Triggers
    // ========================================================================

    pub fn trigger_server_ping(&mut self) {
        self.last_ping_at = Instant::now();
        let tx = self.tx.clone();
        thread::Builder::new()
            .name("PPL-Ping".into())
            .spawn(move || {
                let res = pepeland::ping_server();
                let _ = tx.send(AppEvent::PingDone(res));
            })
            .ok();
    }

    pub fn trigger_pass_check(&mut self) {
        if self.pass_checking {
            return;
        }
        self.pass_checking = true;
        let acc = self.active_account().cloned();
        let ping = self.server_ping.clone();
        let tx = self.tx.clone();
        thread::Builder::new()
            .name("PPL-PassCheck".into())
            .spawn(move || {
                let res = pepeland::verify_pass(acc.as_ref(), ping.as_ref());
                let _ = tx.send(AppEvent::PassDone(res));
            })
            .ok();
    }

    pub fn trigger_microsoft_login(&mut self) {
        if self.signing_in {
            return;
        }
        self.signing_in = true;
        self.device_code = None;
        self.oauth_cancel.store(false, Ordering::Relaxed);

        let cid = self.cfg.microsoft_client_id.clone();
        let cancel = self.oauth_cancel.clone();
        let tx = self.tx.clone();
        thread::Builder::new()
            .name("PPL-OAuth".into())
            .spawn(move || {
                let dc = match auth::request_device_code(&cid) {
                    Ok(d) => d,
                    Err(e) => {
                        let _ = tx.send(AppEvent::DeviceCodeReady(Err(e)));
                        return;
                    }
                };
                let _ = tx.send(AppEvent::DeviceCodeReady(Ok(dc.clone())));
                let res = auth::poll_device_code(&cid, &dc, &cancel);
                let _ = tx.send(AppEvent::AuthFinished(res));
            })
            .ok();
    }

    pub fn cancel_microsoft_login(&mut self) {
        self.oauth_cancel.store(true, Ordering::Relaxed);
        self.signing_in = false;
        self.device_code = None;
    }

    pub fn trigger_pack_install(&mut self) {
        if self.pack_installing || self.game_running {
            return;
        }
        self.pack_installing = true;
        self.pack_progress_pct = 2;
        self.pack_status_text = lang::t("Установка сборки...", "Installing modpack...").into();
        let tx = self.tx.clone();
        thread::Builder::new()
            .name("PPL-PackInstall".into())
            .spawn(move || {
                let tx_p = tx.clone();
                let tx_l = tx.clone();
                let res = pack::install_or_update(
                    move |pct, msg| {
                        let _ = tx_p.send(AppEvent::PackProgress(pct, msg.to_string()));
                    },
                    move |l| {
                        let _ = tx_l.send(AppEvent::GameLog(l.to_string()));
                    },
                );
                let _ = tx.send(AppEvent::PackDone(res));
            })
            .ok();
    }

    pub fn trigger_play(&mut self) {
        if self.game_running {
            self.stop_game();
            return;
        }
        if self.launching || self.pack_installing {
            return;
        }
        if !self.cfg.local_mode && self.active_account().is_none() {
            self.show_toast(
                lang::t(
                    "Сначала войди в Microsoft-аккаунт (или включи Локальный режим в Настройках)",
                    "Sign in with Microsoft first (or enable Local test mode in Settings)",
                )
                .into(),
            );
            return;
        }

        self.launching = true;
        self.launch_progress_pct = 5;
        self.launch_status_text = lang::t("Подготовка к запуску...", "Preparing launch...").into();

        let mut cfg = self.cfg.clone();
        let mut acc = if cfg.local_mode { None } else { self.active_account().cloned() };
        let tx = self.tx.clone();

        thread::Builder::new()
            .name("PPL-Launch".into())
            .spawn(move || {
                // 1. Refresh expired Microsoft token if needed
                if let Some(ref a) = acc {
                    if auth::is_expired(a) && !a.refresh_token.is_empty() {
                        let _ = tx.send(AppEvent::LaunchProgress(
                            8,
                            lang::t("Обновление токена Microsoft...", "Refreshing Microsoft token...").into(),
                        ));
                        match auth::refresh_account(&cfg.microsoft_client_id, a) {
                            Ok(fresh) => {
                                auth::add_or_update_account(fresh.clone());
                                acc = Some(fresh);
                            }
                            Err(e) => {
                                let _ = tx.send(AppEvent::LaunchFailed(format!(
                                    "{}: {}",
                                    lang::t("Не удалось обновить токен", "Failed to refresh token"),
                                    e
                                )));
                                return;
                            }
                        }
                    }
                }

                // 2. Install/verify modpack if incomplete
                if let Some(mrpack) = pack::find_mrpack_path() {
                    if !pack::is_instance_complete(&mrpack) {
                        let tx_p = tx.clone();
                        let tx_l = tx.clone();
                        if let Err(e) = pack::install_or_update(
                            move |pct, msg| {
                                let _ = tx_p.send(AppEvent::LaunchProgress(10 + (pct * 35) / 100, msg.to_string()));
                            },
                            move |l| {
                                let _ = tx_l.send(AppEvent::GameLog(l.to_string()));
                            },
                        ) {
                            let _ = tx.send(AppEvent::LaunchFailed(e));
                            return;
                        }
                    }
                }

                // 3. Provision Java 25 + Minecraft 26.3 + Fabric runtime if missing
                if runtime::needs_runtime_provision(&cfg) {
                    let tx_p = tx.clone();
                    let tx_l = tx.clone();
                    if let Err(e) = runtime::ensure_runtime_ready(
                        &mut cfg,
                        move |pct, msg| {
                            let _ = tx_p.send(AppEvent::LaunchProgress(45 + (pct * 45) / 100, msg.to_string()));
                        },
                        move |l| {
                            let _ = tx_l.send(AppEvent::GameLog(l.to_string()));
                        },
                    ) {
                        let _ = tx.send(AppEvent::LaunchFailed(e));
                        return;
                    }
                }

                // 4. Launch Minecraft 26.3 Fabric with Horizon Rust FFM agent & Vulkan backend
                let _ = tx.send(AppEvent::LaunchProgress(
                    95,
                    lang::t("Запуск Minecraft 26.3...", "Starting Minecraft 26.3...").into(),
                ));
                let tx_log = tx.clone();
                let tx_exit = tx.clone();
                match launcher::launch_game(
                    &cfg,
                    acc.as_ref(),
                    move |line| {
                        let _ = tx_log.send(AppEvent::GameLog(line));
                    },
                    move |code| {
                        let _ = tx_exit.send(AppEvent::GameExited(code));
                    },
                ) {
                    Ok(child) => {
                        let _ = tx.send(AppEvent::LaunchStarted(child));
                    }
                    Err(e) => {
                        let _ = tx.send(AppEvent::LaunchFailed(e));
                    }
                }
            })
            .ok();
    }

    pub fn stop_game(&mut self) {
        if let Some(mut ch) = self.game_child.take() {
            let _ = ch.kill();
        }
        self.game_running = false;
        self.launching = false;
        self.push_log("[Launch] Stopped by user.".into());
        self.sync_discord();
    }

    pub fn trigger_update_check(&mut self, force_manual: bool) {
        if self.checking_updates {
            return;
        }
        self.checking_updates = true;
        if force_manual {
            self.update_status_text = lang::t("Проверка обновлений...", "Checking updates...").into();
        }
        let cfg = self.cfg.clone();
        let tx = self.tx.clone();
        thread::Builder::new()
            .name("PPL-UpdateCheck".into())
            .spawn(move || {
                let tx_l = tx.clone();
                let res = updater::check_for_updates(&cfg, force_manual, move |l| {
                    let _ = tx_l.send(AppEvent::GameLog(l.to_string()));
                });
                let _ = tx.send(AppEvent::UpdateChecked(res, force_manual));
            })
            .ok();
    }

    // ========================================================================
    // Event Polling & Animation Step
    // ========================================================================

    pub fn poll_and_step(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame_at).as_secs_f64().clamp(0.004, 0.05);
        self.last_frame_at = now;

        if !self.preview_mode {
            if self.active_tab == ActiveTab::Play {
                self.play_scene.step_physics(dt);
            } else if self.active_tab == ActiveTab::Wardrobe {
                self.wardrobe_scene.step_physics(dt);
            }
            if now.duration_since(self.last_ping_at) >= Duration::from_secs(30) {
                self.trigger_server_ping();
            }
        }

        if let Some(until) = self.toast_until {
            if now >= until {
                self.toast_until = None;
                self.toast_text.clear();
            }
        }

        // Poll Update Modal if open
        let mut update_action = UpdateAction::None;
        if let Some(modal) = &mut self.update_modal {
            modal.game_running = self.game_running;
            update_action = modal.poll_events(&mut self.logs);
        }
        self.handle_update_action(update_action);

        // Drain async worker channel
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                AppEvent::PingDone(res) => {
                    if res.online {
                        self.push_log(format!(
                            "[Ping] Pepeland online: {} ({} ms)",
                            res.players_online, res.ping_ms
                        ));
                    }
                    self.server_ping = Some(res);
                    self.sync_discord();
                }
                AppEvent::PassDone(res) => {
                    self.pass_checking = false;
                    self.pass_result = Some(res);
                }
                AppEvent::DeviceCodeReady(Ok(dc)) => {
                    let _ = win32_util::clipboard_set_text(&dc.user_code);
                    win32_util::open_shell_target(&dc.verification_uri);
                    self.device_code = Some(dc);
                    self.show_toast(
                        lang::t(
                            "Код скопирован! Вставь его в открывшемся окне Microsoft.",
                            "Code copied! Paste it in the Microsoft browser page.",
                        )
                        .into(),
                    );
                }
                AppEvent::DeviceCodeReady(Err(e)) => {
                    self.signing_in = false;
                    self.device_code = None;
                    self.show_toast(e);
                }
                AppEvent::AuthFinished(Ok(acc)) => {
                    self.signing_in = false;
                    self.device_code = None;
                    let nick = acc.username.clone();
                    self.account_store = auth::add_or_update_account(acc);
                    self.cfg.last_account_name = nick.clone();
                    self.cfg.local_mode = false;
                    self.cfg.save();
                    self.mini_heads.clear();
                    self.sync_avatar_skin();
                    self.trigger_pass_check();
                    self.show_toast(if lang::is_ru() {
                        format!("Выполнен вход как {}", nick)
                    } else {
                        format!("Signed in as {}", nick)
                    });
                }
                AppEvent::AuthFinished(Err(e)) => {
                    self.signing_in = false;
                    self.device_code = None;
                    self.show_toast(e);
                }
                AppEvent::SkinLoaded(_key, skin) => {
                    self.play_scene.set_skin(skin.clone());
                    self.wardrobe_scene.set_skin(skin);
                    self.mini_heads.clear();
                }
                AppEvent::PackProgress(pct, msg) => {
                    self.pack_progress_pct = pct.clamp(0, 100);
                    self.pack_status_text = msg;
                }
                AppEvent::PackDone(Ok(ver)) => {
                    self.pack_installing = false;
                    self.pack_progress_pct = 100;
                    self.pack_version_label = ver.clone();
                    self.cfg.installed_version = ver.clone();
                    self.cfg.save();
                    self.pack_status_text = if lang::is_ru() {
                        format!("Сборка готова • {}", ver)
                    } else {
                        format!("Modpack ready • {}", ver)
                    };
                    self.show_toast(self.pack_status_text.clone());
                }
                AppEvent::PackDone(Err(e)) => {
                    self.pack_installing = false;
                    self.pack_status_text = e.clone();
                    self.push_log(format!("[Pack] Error: {}", e));
                    self.show_toast(e);
                }
                AppEvent::LaunchProgress(pct, msg) => {
                    self.launch_progress_pct = pct.clamp(0, 100);
                    self.launch_status_text = msg;
                }
                AppEvent::LaunchStarted(child) => {
                    self.launching = false;
                    self.game_running = true;
                    self.launch_progress_pct = 100;
                    self.launch_status_text = lang::t("Minecraft 26.3 запущен!", "Minecraft 26.3 is running!").into();
                    self.game_child = Some(child);
                    self.sync_discord();
                }
                AppEvent::LaunchFailed(e) => {
                    self.launching = false;
                    self.game_running = false;
                    self.launch_status_text = e.clone();
                    self.push_log(format!("[Play] Error: {}", e));
                    self.show_toast(e);
                }
                AppEvent::GameLog(line) => {
                    self.push_log(line);
                }
                AppEvent::GameExited(code) => {
                    self.game_running = false;
                    self.launching = false;
                    self.game_child = None;
                    self.launch_status_text.clear();
                    self.push_log(format!("[Launch] Minecraft exited with code {}", code));
                    self.sync_discord();
                }
                AppEvent::UpdateChecked(res, manual) => {
                    self.checking_updates = false;
                    if res.success {
                        if res.update_available {
                            if let Some(man) = res.manifest {
                                let ver = man.version.clone();
                                self.update_status_text = if lang::is_ru() {
                                    format!("Доступна v{}", ver)
                                } else {
                                    format!("v{} available", ver)
                                };
                                self.pending_update = Some(man.clone());
                                if manual || man.mandatory {
                                    self.update_modal = Some(UpdateUi::new(man, self.game_running, false));
                                }
                            }
                        } else {
                            self.pending_update = None;
                            self.update_status_text = if lang::is_ru() {
                                format!("Установлена актуальная v{}", updater::APP_VERSION)
                            } else {
                                format!("Up to date (v{})", updater::APP_VERSION)
                            };
                            if manual {
                                self.show_toast(self.update_status_text.clone());
                            }
                        }
                    } else if manual {
                        self.update_status_text = res.error.clone();
                        self.show_toast(res.error);
                    }
                }
            }
        }
    }

    fn handle_update_action(&mut self, act: UpdateAction) {
        match act {
            UpdateAction::None => {}
            UpdateAction::CloseLater => {
                self.update_modal = None;
            }
            UpdateAction::SkipVersion(ver) => {
                self.cfg.skipped_update_version = ver.clone();
                self.cfg.save();
                self.update_modal = None;
                self.pending_update = None;
                self.show_toast(if lang::is_ru() {
                    format!("Версия v{} пропущена", ver)
                } else {
                    format!("Skipped version v{}", ver)
                });
            }
            UpdateAction::ApplyAndExit(stage) => {
                let target_exe = win32_util::current_exe_path();
                let new_ver = self
                    .update_modal
                    .as_ref()
                    .map(|m| m.manifest.version.clone())
                    .unwrap_or_default();
                let exp_sha = self
                    .update_modal
                    .as_ref()
                    .map(|m| m.manifest.launcher.sha256.clone())
                    .unwrap_or_default();
                if let Err(e) = updater::launch_staged_self_apply(
                    &stage.staged_exe_path,
                    &target_exe,
                    updater::APP_VERSION,
                    &new_ver,
                    &exp_sha,
                ) {
                    if let Some(m) = &mut self.update_modal {
                        m.error_message = e;
                    }
                } else {
                    self.win_req.close = true;
                }
            }
        }
    }

    // ========================================================================
    // Top-Level UI Render (`egui::Context`)
    // ========================================================================

    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        play_avatar_tex: Option<egui::TextureId>,
        wardrobe_avatar_tex: Option<egui::TextureId>,
        dt: f64,
    ) {
        self.win_req = WindowRequests {
            drag: false,
            minimize: false,
            toggle_maximize: false,
            close: false,
        };
        self.ensure_logo(ctx);
        self.play_avatar_rect = None;
        self.wardrobe_avatar_rect = None;

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let full_rect = ui.max_rect();
                // Outer Dark Emerald Frosted-Glass Window Background
                paint_vertical_gradient(
                    ui.painter(),
                    full_rect,
                    C_BG_TOP,
                    C_BG_BOT,
                    12.0,
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(46, 86, 76, 175)),
                );

                // 1. Custom Top Navigation Bar (52px)
                let nav_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 52.0));
                self.draw_top_navbar(ui, nav_rect);

                // 2. Main Tab Body
                let body_rect = Rect::from_min_max(
                    Pos2::new(full_rect.left(), nav_rect.bottom()),
                    full_rect.max,
                );
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body_rect), |ui| {
                    match self.active_tab {
                        ActiveTab::Play => self.draw_play_tab(ui, ctx, play_avatar_tex, dt),
                        ActiveTab::Wardrobe => {
                            let act = hub_ui::draw_wardrobe_tab(
                                ui,
                                &mut self.hub,
                                &mut self.wardrobe_scene,
                                wardrobe_avatar_tex,
                                &mut self.wardrobe_avatar_rect,
                            );
                            self.handle_hub_action(act);
                        }
                        ActiveTab::Screenshots => {
                            let act = hub_ui::draw_screenshots_tab(ui, ctx, &mut self.hub);
                            self.handle_hub_action(act);
                        }
                        ActiveTab::Schematics => hub_ui::draw_schematics_tab(ui),
                        ActiveTab::Advent => {
                            let act = hub_ui::draw_advent_tab(ui, &mut self.hub);
                            self.handle_hub_action(act);
                        }
                        ActiveTab::Settings => self.draw_settings_tab_wrapper(ui),
                    }
                });

                // 3. Toast Notification Overlay
                if !self.toast_text.is_empty() {
                    let tw = (self.toast_text.chars().count() as f32 * 7.2 + 38.0).clamp(220.0, 560.0);
                    let tr = Rect::from_center_size(
                        Pos2::new(full_rect.center().x, full_rect.bottom() - 34.0),
                        Vec2::new(tw, 36.0),
                    );
                    ui.painter().rect_filled(tr, CornerRadius::same(18), Color32::from_rgba_unmultiplied(12, 36, 28, 242));
                    ui.painter().rect_stroke(tr, CornerRadius::same(18), Stroke::new(1.0_f32, C_EMERALD), egui::StrokeKind::Inside);
                    ui.painter().text(tr.center(), egui::Align2::CENTER_CENTER, &self.toast_text, bold_font(12.5), C_MINT);
                }

                // 4. Modal Update Dialog Overlay
                if self.update_modal.is_some() {
                    ui.painter().rect_filled(full_rect, CornerRadius::same(12), Color32::from_rgba_unmultiplied(4, 8, 10, 185));
                    // Swallow clicks behind modal
                    let _ = ui.interact(full_rect, ui.id().with("upd_backdrop"), Sense::click());
                    let m_rect = Rect::from_center_size(full_rect.center(), Vec2::new(620.0, 548.0));
                    let logo_ref = self.logo_tex.clone();
                    let act = if let Some(m) = &mut self.update_modal {
                        m.draw_in_rect(ui, m_rect, logo_ref.as_ref())
                    } else {
                        UpdateAction::None
                    };
                    self.handle_update_action(act);
                }

                // 5. Modal Reconfigure Data Folder Overlay
                if self.setup_modal.is_some() {
                    ui.painter().rect_filled(full_rect, CornerRadius::same(12), Color32::from_rgba_unmultiplied(4, 8, 10, 185));
                    let _ = ui.interact(full_rect, ui.id().with("setup_backdrop"), Sense::click());
                    let s_rect = Rect::from_center_size(full_rect.center(), Vec2::new(660.0, 568.0));
                    let mut out = SetupOutcome::Running;
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(s_rect), |ui| {
                        if let Some(su) = &mut self.setup_modal {
                            out = su.draw(ui.ctx());
                        }
                    });
                    if out == SetupOutcome::Completed {
                        self.setup_modal = None;
                        self.cfg = LauncherConfig::load();
                        self.show_toast(lang::t("Папка данных обновлена!", "Data folder updated!").into());
                    } else if out == SetupOutcome::Cancelled {
                        self.setup_modal = None;
                    }
                }
            });
    }

    fn handle_hub_action(&mut self, act: HubAction) {
        match act {
            HubAction::None => {}
            HubAction::CosmeticsChanged => {
                self.play_scene.refresh_cosmetics();
                self.wardrobe_scene.refresh_cosmetics();
            }
            HubAction::Toast(msg) => self.show_toast(msg),
        }
    }

    fn draw_top_navbar(&mut self, ui: &mut egui::Ui, nav_rect: Rect) {
        let p = ui.painter();
        p.rect_filled(
            nav_rect,
            CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 },
            C_NAV_BG,
        );
        p.line_segment(
            [Pos2::new(nav_rect.left(), nav_rect.bottom()), Pos2::new(nav_rect.right(), nav_rect.bottom())],
            Stroke::new(1.0_f32, C_BORDER),
        );

        // Background drag area (excluding interactive widgets)
        let drag_resp = ui.interact(nav_rect, ui.id().with("nav_drag"), Sense::click_and_drag());
        if drag_resp.drag_started() {
            self.win_req.drag = true;
        }
        if drag_resp.double_clicked() {
            self.win_req.toggle_maximize = true;
        }

        // Left: Brand Logo + PPL
        let left_r = Rect::from_min_size(Pos2::new(nav_rect.left() + 14.0, nav_rect.top()), Vec2::new(120.0, 52.0));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left_r), |ui| {
            ui.horizontal_centered(|ui| {
                if let Some(tex) = &self.logo_tex {
                    ui.image(egui::load::SizedTexture::new(tex.id(), Vec2::splat(26.0)));
                    ui.add_space(4.0);
                }
                ui.label(RichText::new("PPL").color(C_TEXT).font(bold_font(16.0)));
            });
        });

        // Center: 6 Navigation Tabs with emerald active underline (leaves generous room on right for Update pill + Online chip)
        let tabs = [
            (ActiveTab::Play, lang::t("Играть", "Play")),
            (ActiveTab::Wardrobe, lang::t("Гардероб", "Wardrobe")),
            (ActiveTab::Screenshots, lang::t("Снимки", "Shots")),
            (ActiveTab::Schematics, lang::t("Схемы", "Schematics")),
            (ActiveTab::Advent, lang::t("Адвент", "Advent")),
            (ActiveTab::Settings, lang::t("Настройки", "Settings")),
        ];
        let tabs_r = Rect::from_min_size(Pos2::new(nav_rect.left() + 124.0, nav_rect.top()), Vec2::new(500.0, 52.0));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(tabs_r), |ui| {
            ui.horizontal_centered(|ui| {
                for (tab_id, label) in tabs {
                    let is_act = self.active_tab == tab_id;
                    let item_w = (label.chars().count() as f32 * 7.8 + 20.0).max(62.0);
                    let (tr, resp) = ui.allocate_exact_size(Vec2::new(item_w, 48.0), Sense::click());
                    let col = if is_act {
                        C_MINT
                    } else if resp.hovered() {
                        C_TEXT
                    } else {
                        C_MUTED
                    };
                    ui.painter().text(
                        tr.center(),
                        egui::Align2::CENTER_CENTER,
                        label,
                        if is_act { bold_font(13.2) } else { egui::FontId::proportional(13.0) },
                        col,
                    );
                    if is_act {
                        let bar = Rect::from_min_max(
                            Pos2::new(tr.left() + 8.0, nav_rect.bottom() - 3.0),
                            Pos2::new(tr.right() - 8.0, nav_rect.bottom()),
                        );
                        ui.painter().rect_filled(bar, CornerRadius::same(2), C_EMERALD);
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() && self.active_tab != tab_id {
                        self.active_tab = tab_id;
                        if tab_id == ActiveTab::Screenshots {
                            self.hub.reload_shots();
                        }
                        self.sync_fireworks_state();
                        self.sync_discord();
                    }
                }
            });
        });

        // Right: Update pill (optional) + Online chip + RU/EN + Min/Max/Close
        let right_r = Rect::from_min_max(
            Pos2::new(nav_rect.right() - 380.0, nav_rect.top()),
            Pos2::new(nav_rect.right() - 12.0, nav_rect.bottom()),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(right_r), |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Window Controls
                if action_button(ui, "×", Color32::TRANSPARENT, C_MUTED, Color32::TRANSPARENT, Vec2::new(28.0, 26.0), 6, 15.0, true).clicked() {
                    self.win_req.close = true;
                }
                if action_button(ui, "□", Color32::TRANSPARENT, C_MUTED, Color32::TRANSPARENT, Vec2::new(28.0, 26.0), 6, 12.5, false).clicked() {
                    self.win_req.toggle_maximize = true;
                }
                if action_button(ui, "—", Color32::TRANSPARENT, C_MUTED, Color32::TRANSPARENT, Vec2::new(28.0, 26.0), 6, 11.0, false).clicked() {
                    self.win_req.minimize = true;
                }

                ui.add_space(4.0);
                // Language toggle
                let lang_lbl = if lang::is_ru() { "RU" } else { "EN" };
                if action_button(ui, lang_lbl, C_CARD_SOFT, C_TEXT, C_BORDER, Vec2::new(36.0, 26.0), 7, 11.5, true).clicked() {
                    let next_ru = !lang::is_ru();
                    lang::set_is_ru(next_ru);
                    self.cfg.lang = if next_ru { "ru".into() } else { "en".into() };
                    self.cfg.save();
                    cosmetics::sync_game_language(next_ru);
                    self.sync_discord();
                }

                ui.add_space(6.0);
                // Live Online Chip
                let (dot_col, on_txt) = match &self.server_ping {
                    Some(sp) if sp.online => (
                        C_EMERALD,
                        if lang::is_ru() {
                            format!("Онлайн: {}", sp.players_online)
                        } else {
                            format!("Online: {}", sp.players_online)
                        },
                    ),
                    Some(_) => (C_ERR, lang::t("Оффлайн", "Offline").into()),
                    None => (C_WARN, lang::t("Пинг...", "Ping...").into()),
                };
                let on_w = (on_txt.chars().count() as f32 * 6.8 + 34.0).clamp(88.0, 146.0);
                let (pr, _) = ui.allocate_exact_size(Vec2::new(on_w, 26.0), Sense::hover());
                ui.painter().rect_filled(pr, CornerRadius::same(13), C_CARD_DARK);
                ui.painter().rect_stroke(pr, CornerRadius::same(13), Stroke::new(1.0_f32, C_BORDER), egui::StrokeKind::Inside);
                ui.painter().circle_filled(Pos2::new(pr.left() + 13.0, pr.center().y), 3.6, dot_col);
                ui.painter().text(
                    Pos2::new(pr.left() + 23.0, pr.center().y),
                    egui::Align2::LEFT_CENTER,
                    &on_txt,
                    bold_font(11.5),
                    C_TEXT,
                );

                // Optional Auto-Update Pill ("Доступна v1.4.0")
                if let Some(man) = self.pending_update.clone() {
                    ui.add_space(6.0);
                    let lbl = if lang::is_ru() {
                        format!("⬆ v{}", man.version)
                    } else {
                        format!("⬆ v{}", man.version)
                    };
                    if action_button(
                        ui,
                        &lbl,
                        Color32::from_rgba_unmultiplied(34, 197, 94, 54),
                        C_MINT,
                        C_EMERALD,
                        Vec2::new(78.0, 26.0),
                        13,
                        11.5,
                        true,
                    )
                    .clicked()
                    {
                        self.update_modal = Some(UpdateUi::new(man, self.game_running, false));
                    }
                }
            });
        });
    }

    // ========================================================================
    // Play Tab — 3-Column Stage (1:1 with `docs/screenshots/01_play.png`)
    // ========================================================================

    fn draw_play_tab(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        play_avatar_tex: Option<egui::TextureId>,
        dt: f64,
    ) {
        let stage_rect = ui.available_rect_before_wrap();
        // Rich stage gradient
        paint_vertical_gradient(ui.painter(), stage_rect, C_STAGE_TOP, C_STAGE_BOT, 0.0, Stroke::NONE);

        // New Year Fireworks Overlay behind cards on Play Stage!
        if self.fireworks.is_active() {
            self.fireworks.step_and_paint(ui.painter(), stage_rect, if self.preview_mode { 0.0 } else { dt });
        }

        let inner = stage_rect.shrink2(Vec2::new(22.0, 18.0));
        let left_w = 296.0f32;
        let right_w = 318.0f32;
        let gap = 16.0f32;
        let center_w = (inner.width() - left_w - right_w - gap * 2.0).max(240.0);

        let left_rect = Rect::from_min_size(inner.min, Vec2::new(left_w, inner.height()));
        let center_rect = Rect::from_min_size(
            Pos2::new(left_rect.right() + gap, inner.top()),
            Vec2::new(center_w, inner.height()),
        );
        let right_rect = Rect::from_min_size(
            Pos2::new(center_rect.right() + gap, inner.top()),
            Vec2::new(right_w, inner.height()),
        );

        let is_ru = lang::is_ru();

        // ---------------- LEFT COLUMN: Title, Status, Holiday Card ----------------
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left_rect), |ui| {
            ui.add_space(10.0);
            ui.label(RichText::new("PepeLand 26.3").color(C_TEXT).font(bold_font(30.0)));
            ui.add_space(4.0);

            let status_txt = if self.game_running {
                lang::t("Игра запущена", "Game running")
            } else if self.launching {
                &self.launch_status_text
            } else if self.cfg.local_mode {
                lang::t("Локальный тестовый режим", "Local test mode")
            } else {
                lang::t("Готово к игре • Fabric + Vulkan", "Ready to play • Fabric + Vulkan")
            };
            ui.horizontal(|ui| {
                let (dr, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                let dot = if self.game_running { C_EMERALD } else { C_MINT_BRIGHT };
                ui.painter().circle_filled(dr.center(), 4.2, dot);
                ui.label(RichText::new(status_txt).color(C_MINT_BRIGHT).size(12.8));
            });

            ui.add_space(10.0);
            let ping_txt = match &self.server_ping {
                Some(sp) if sp.online => format!("{} • {} ms", pepeland::SERVER_HOST, sp.ping_ms),
                _ => pepeland::SERVER_HOST.to_string(),
            };
            pill_badge(ui, &ping_txt, C_TEXT, C_CARD_DARK, C_BORDER);

            ui.add_space(18.0);

            // Holiday / New Year Card (`ПЕПЕЛЕНД • НОВЫЙ ГОД`)
            let is_ny = holiday::is_new_year_celebration();
            let disp_year = holiday::display_year();
            emerald_card_frame(Margin::same(16)).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new(lang::t("ПЕПЕЛЕНД • НОВЫЙ ГОД", "PEPELAND • NEW YEAR"))
                        .color(if is_ny { C_GOLD } else { C_MINT_BRIGHT })
                        .font(bold_font(10.8)),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{}", disp_year))
                            .color(if is_ny { C_GOLD } else { C_TEXT })
                            .font(bold_font(42.0)),
                    );
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.add_space(6.0);
                        let line1 = if is_ny {
                            lang::t("С Новым годом!", "Happy New Year!")
                        } else {
                            lang::t("До Нового года:", "Until New Year:")
                        };
                        ui.label(RichText::new(line1).color(C_MINT).font(bold_font(12.5)));
                        let line2 = if is_ny {
                            lang::t("Салют на Пепеленде 🎉", "PepeLand fireworks 🎉").into()
                        } else {
                            holiday::format_countdown(holiday::seconds_until_new_year(), is_ru)
                        };
                        ui.label(RichText::new(line2).color(C_GOLD_SOFT).font(mono_font(13.0)));
                    });
                });
                ui.add_space(8.0);
                let claimed = cosmetics::advent_claimed_count();
                let adv_lbl = if is_ru {
                    format!("🎁 Адвент-календарь ({}/41)", claimed)
                } else {
                    format!("🎁 Advent Calendar ({}/41)", claimed)
                };
                if action_button(
                    ui,
                    &adv_lbl,
                    C_CARD_DARK,
                    C_MINT,
                    C_EMERALD_BORDER,
                    Vec2::new(ui.available_width(), 32.0),
                    8,
                    12.2,
                    true,
                )
                .clicked()
                {
                    self.active_tab = ActiveTab::Advent;
                    self.sync_fireworks_state();
                    self.sync_discord();
                }
            });

            // Bottom subtle hint
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.label(
                    RichText::new(lang::t(
                        "↻ Потяни за персонажа, чтобы повернуть",
                        "↻ Drag the character to rotate",
                    ))
                    .color(C_MUTED)
                    .size(11.5),
                );
                let vk_badge = if self.vk.renderpearl_ready != 0 {
                    format!("Vulkan {}.{} • Rust Native", self.vk.api_major, self.vk.api_minor)
                } else {
                    "Rust Native • Horizon 8-Kernel".into()
                };
                ui.label(RichText::new(vk_badge).color(Color32::from_rgba_unmultiplied(134, 239, 172, 160)).size(11.0));
            });
        });

        // ---------------- CENTER COLUMN: Live GPU 3D Avatar + PLAY CTA ----------------
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(center_rect), |ui| {
            let bottom_h = if self.launching || self.pack_installing { 98.0 } else { 72.0 };
            let av_rect = Rect::from_min_max(
                center_rect.min,
                Pos2::new(center_rect.right(), (center_rect.bottom() - bottom_h).max(center_rect.top() + 140.0)),
            );
            self.play_avatar_rect = Some(av_rect);

            if let Some(tid) = play_avatar_tex {
                ui.painter().image(
                    tid,
                    av_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }

            let drag = ui.interact(av_rect, ui.id().with("play_av_drag"), Sense::drag());
            if drag.dragged() {
                self.play_scene.is_dragging = true;
                self.play_scene.drag_delta(drag.drag_delta().x);
            } else {
                self.play_scene.is_dragging = false;
            }
            if drag.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }

            // Big Emerald PLAY / Red STOP Button centered under avatar
            let cta_w = 248.0f32.min(center_rect.width() - 16.0);
            let cta_y = center_rect.bottom() - if self.launching || self.pack_installing { 58.0 } else { 34.0 };
            let cta_rect = Rect::from_center_size(Pos2::new(center_rect.center().x, cta_y), Vec2::new(cta_w, 48.0));

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cta_rect), |ui| {
                let (lbl, bg, fg, bd) = if self.game_running {
                    (lang::t("■ ОСТАНОВИТЬ", "■ STOP GAME"), C_CANCEL_BG, C_CANCEL_FG, C_CANCEL_BORDER)
                } else if self.launching || self.pack_installing {
                    (lang::t("ЗАПУСК...", "LAUNCHING..."), Color32::from_rgb(24, 130, 68), C_TEXT, C_EMERALD_BORDER)
                } else {
                    (lang::t("▶ ИГРАТЬ", "▶ PLAY"), C_EMERALD, C_EMERALD_FG, C_EMERALD_BORDER)
                };
                if action_button(ui, lbl, bg, fg, bd, Vec2::new(cta_w, 48.0), 12, 16.5, true).clicked() {
                    self.trigger_play();
                }
            });

            if self.launching || self.pack_installing {
                let bar_rect = Rect::from_center_size(
                    Pos2::new(center_rect.center().x, center_rect.bottom() - 14.0),
                    Vec2::new(cta_w + 30.0, 22.0),
                );
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(bar_rect), |ui| {
                    let pct = if self.launching { self.launch_progress_pct } else { self.pack_progress_pct };
                    theme::progress_bar(ui, pct as f32, 6.0);
                });
            }
        });

        // ---------------- RIGHT COLUMN: Account & Pass Card (Multi-Account 1-Click Switcher) ----------------
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(right_rect), |ui| {
            card_frame(Margin::same(16)).show(ui, |ui| {
                ui.set_min_size(Vec2::new(right_w - 32.0, inner.height() - 32.0));

                // Header + account count badge
                ui.horizontal(|ui| {
                    section_header(ui, lang::t("АККАУНТ И ПРОХОДКА", "ACCOUNT & PASS"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let cnt = self.account_store.accounts.len();
                        if cnt > 1 {
                            let badge = if is_ru {
                                format!("{} акк.", cnt)
                            } else {
                                format!("{} accs", cnt)
                            };
                            pill_badge(
                                ui,
                                &badge,
                                C_MINT,
                                Color32::from_rgba_unmultiplied(34, 197, 94, 40),
                                C_EMERALD_BORDER,
                            );
                        }
                    });
                });
                ui.add_space(10.0);

                // Active Profile Banner
                if self.cfg.local_mode {
                    let nick = self.cfg.local_username.clone();
                    let head_id = self.ensure_mini_head(ctx, &nick, "");
                    dark_card_frame(Margin::same(10)).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.image(egui::load::SizedTexture::new(head_id, Vec2::splat(30.0)));
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&nick).color(C_TEXT).font(bold_font(15.0)));
                                ui.label(
                                    RichText::new(lang::t("Локальный тестовый режим", "Local offline test mode"))
                                        .color(C_GOLD_SOFT)
                                        .size(11.5),
                                );
                            });
                        });
                    });
                } else if let Some(active) = self.active_account().cloned() {
                    let head_id = self.ensure_mini_head(ctx, &active.username, &active.uuid);
                    dark_card_frame(Margin::same(10)).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.image(egui::load::SizedTexture::new(head_id, Vec2::splat(30.0)));
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&active.username).color(C_TEXT).font(bold_font(15.0)));
                                let sub = if active.has_java_license {
                                    lang::t("✓ Лицензия Minecraft Java", "✓ Minecraft Java License")
                                } else {
                                    lang::t("⚠ Нет лицензии Java", "⚠ No Java License")
                                };
                                ui.label(
                                    RichText::new(sub)
                                        .color(if active.has_java_license { C_MINT_BRIGHT } else { C_WARN })
                                        .size(11.5),
                                );
                            });
                        });
                    });
                } else {
                    dark_card_frame(Margin::same(12)).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(
                            RichText::new(lang::t("Аккаунт не подключён", "Not signed in"))
                                .color(C_TEXT)
                                .font(bold_font(14.0)),
                        );
                        ui.label(
                            RichText::new(lang::t(
                                "Войди через Microsoft, чтобы играть на PepeLand.",
                                "Sign in with Microsoft to join PepeLand.",
                            ))
                            .color(C_MUTED)
                            .size(11.5),
                        );
                    });
                }

                // Multi-Account 1-Click Switcher List
                if !self.account_store.accounts.is_empty() {
                    ui.add_space(10.0);
                    let active_key = self
                        .active_account()
                        .map(auth::get_account_key)
                        .unwrap_or_default();
                    let accounts_snap = self.account_store.accounts.clone();
                    let mut switch_to: Option<String> = None;
                    let mut remove_uuid: Option<String> = None;

                    egui::ScrollArea::vertical()
                        .id_salt("play_multi_accounts")
                        .max_height(132.0)
                        .show(ui, |ui| {
                        for acc in &accounts_snap {
                            let key = auth::get_account_key(acc);
                            let is_cur = !self.cfg.local_mode && key == active_key;
                            let head_id = self.ensure_mini_head(ctx, &acc.username, &acc.uuid);

                            let bg = if is_cur { C_SEL_BG } else { C_ITEM_BG };
                            let bd = if is_cur { C_EMERALD } else { C_BORDER };
                            egui::Frame::NONE
                                .fill(bg)
                                .stroke(Stroke::new(1.0_f32, bd))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(8, 6))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.image(egui::load::SizedTexture::new(head_id, Vec2::splat(20.0)));
                                        let name_resp = ui.add(
                                            egui::Label::new(
                                                RichText::new(&acc.username)
                                                    .color(if is_cur { C_MINT } else { C_TEXT })
                                                    .font(if is_cur { bold_font(12.5) } else { egui::FontId::proportional(12.5) }),
                                            )
                                            .sense(Sense::click()),
                                        );
                                        if name_resp.hovered() {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if name_resp.clicked() && !is_cur {
                                            switch_to = Some(acc.uuid.clone());
                                        }

                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if action_button(
                                                ui,
                                                "×",
                                                Color32::TRANSPARENT,
                                                C_MUTED,
                                                Color32::TRANSPARENT,
                                                Vec2::new(22.0, 20.0),
                                                5,
                                                12.5,
                                                true,
                                            )
                                            .clicked()
                                            {
                                                remove_uuid = Some(acc.uuid.clone());
                                            }
                                            if is_cur {
                                                ui.label(RichText::new("●").color(C_EMERALD).size(10.0));
                                            } else if action_button(
                                                ui,
                                                lang::t("Выбрать", "Use"),
                                                C_CARD_SOFT,
                                                C_TEXT,
                                                C_BORDER,
                                                Vec2::new(62.0, 22.0),
                                                6,
                                                10.8,
                                                false,
                                            )
                                            .clicked()
                                            {
                                                switch_to = Some(acc.uuid.clone());
                                            }
                                        });
                                    });
                                });
                            ui.add_space(4.0);
                        }
                    });

                    if let Some(u) = switch_to {
                        if let Some(switched) = auth::set_active_account(&u) {
                            self.account_store = auth::load_store();
                            self.cfg.local_mode = false;
                            self.cfg.last_account_name = switched.username.clone();
                            self.cfg.save();
                            self.pass_result = None;
                            self.sync_avatar_skin();
                            self.trigger_pass_check();
                            self.show_toast(if is_ru {
                                format!("Активный профиль: {}", switched.username)
                            } else {
                                format!("Switched to {}", switched.username)
                            });
                        }
                    }
                    if let Some(u) = remove_uuid {
                        let _ = auth::remove_account(&u);
                        self.account_store = auth::load_store();
                        self.pass_result = None;
                        self.sync_avatar_skin();
                        if self.active_account().is_some() {
                            self.trigger_pass_check();
                        }
                    }
                }

                // Inline Microsoft Device Code Banner
                if self.signing_in {
                    ui.add_space(10.0);
                    emerald_card_frame(Margin::same(12)).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(
                            RichText::new(lang::t("ВХОД ЧЕРЕЗ MICROSOFT", "MICROSOFT SIGN-IN"))
                                .color(C_MINT_BRIGHT)
                                .font(bold_font(10.8)),
                        );
                        ui.add_space(4.0);
                        if let Some(dc) = self.device_code.clone() {
                            ui.label(RichText::new(&dc.user_code).color(C_GOLD).font(mono_font(20.0)));
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if action_button(
                                    ui,
                                    lang::t("Копировать", "Copy code"),
                                    C_EMERALD,
                                    C_EMERALD_FG,
                                    C_EMERALD_BORDER,
                                    Vec2::new(106.0, 26.0),
                                    7,
                                    11.5,
                                    true,
                                )
                                .clicked()
                                {
                                    let _ = win32_util::clipboard_set_text(&dc.user_code);
                                    self.show_toast(lang::t("Код скопирован", "Code copied").into());
                                }
                                if action_button(
                                    ui,
                                    lang::t("Открыть сайт", "Open link"),
                                    C_CARD_SOFT,
                                    C_TEXT,
                                    C_BORDER,
                                    Vec2::new(98.0, 26.0),
                                    7,
                                    11.5,
                                    false,
                                )
                                .clicked()
                                {
                                    win32_util::open_shell_target(&dc.verification_uri);
                                }
                            });
                        } else {
                            ui.label(
                                RichText::new(lang::t("Запрос кода у Microsoft...", "Requesting device code..."))
                                    .color(C_MUTED)
                                    .size(12.0),
                            );
                        }
                    });
                }

                // Pass Status Box
                if let Some(pr) = &self.pass_result {
                    ui.add_space(10.0);
                    let col = match pr.state {
                        PassState::LicenseVerifiedCheckCabinet => C_MINT_BRIGHT,
                        PassState::NoLicense | PassState::RejectedByServer => C_ERR,
                        _ => C_WARN,
                    };
                    dark_card_frame(Margin::symmetric(10, 8)).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new(&pr.title).color(col).font(bold_font(12.0)));
                        if !pr.detail.is_empty() {
                            ui.label(RichText::new(&pr.detail).color(C_MUTED).size(11.0));
                        }
                    });
                }

                // Bottom Account Action Buttons
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.horizontal(|ui| {
                        let half = (ui.available_width() - 6.0) * 0.5;
                        if action_button(
                            ui,
                            lang::t("Проверить проходку", "Check pass"),
                            C_CARD_SOFT,
                            C_TEXT,
                            C_BORDER,
                            Vec2::new(half, 32.0),
                            8,
                            11.5,
                            false,
                        )
                        .clicked()
                        {
                            self.trigger_pass_check();
                        }
                        ui.add_space(6.0);
                        if action_button(
                            ui,
                            "pepeland.net",
                            C_CARD_SOFT,
                            C_MINT_BRIGHT,
                            C_EMERALD_BORDER,
                            Vec2::new(half, 32.0),
                            8,
                            11.5,
                            true,
                        )
                        .clicked()
                        {
                            win32_util::open_shell_target("https://pepeland.net/");
                        }
                    });

                    ui.add_space(6.0);

                    if self.signing_in {
                        if action_button(
                            ui,
                            lang::t("Отменить вход", "Cancel sign-in"),
                            C_CANCEL_BG,
                            C_CANCEL_FG,
                            C_CANCEL_BORDER,
                            Vec2::new(ui.available_width(), 34.0),
                            8,
                            12.5,
                            true,
                        )
                        .clicked()
                        {
                            self.cancel_microsoft_login();
                        }
                    } else if self.account_store.accounts.is_empty() {
                        if action_button(
                            ui,
                            lang::t("Войти через Microsoft", "Sign in with Microsoft"),
                            C_EMERALD,
                            C_EMERALD_FG,
                            C_EMERALD_BORDER,
                            Vec2::new(ui.available_width(), 36.0),
                            8,
                            13.0,
                            true,
                        )
                        .clicked()
                        {
                            self.trigger_microsoft_login();
                        }
                    } else {
                        if action_button(
                            ui,
                            lang::t("+ Добавить аккаунт", "+ Add account"),
                            C_CARD_SOFT,
                            C_MINT,
                            C_EMERALD_BORDER,
                            Vec2::new(ui.available_width(), 34.0),
                            8,
                            12.5,
                            true,
                        )
                        .clicked()
                        {
                            self.trigger_microsoft_login();
                        }
                    }
                });
            });
        });
    }

    fn draw_settings_tab_wrapper(&mut self, ui: &mut egui::Ui) {
        let pending_ref = self.pending_update.clone();
        let mut vctx = SettingsViewContext {
            cfg: &mut self.cfg,
            hw: self.hw,
            vk: &self.vk,
            pack_version_label: &self.pack_version_label,
            pack_status_text: &self.pack_status_text,
            pack_progress_pct: self.pack_progress_pct,
            pack_installing: self.pack_installing,
            checking_updates: self.checking_updates,
            update_status_text: &self.update_status_text,
            pending_update: pending_ref.as_ref(),
            optimize_summary: &self.optimize_summary,
            has_optimize_backup: self.has_optimize_backup,
            game_running: self.game_running,
            logs: &self.logs,
        };
        let act = settings_ui::draw_settings_tab(ui, &mut vctx);
        match act {
            SettingsAction::None => {}
            SettingsAction::ConfigChanged => {
                self.cfg.save();
                self.sync_avatar_skin();
            }
            SettingsAction::DiscordToggled(en) => {
                self.cfg.save();
                if let Some(d) = &self.discord {
                    d.set_enabled(en);
                }
            }
            SettingsAction::InstallOrUpdatePack => self.trigger_pack_install(),
            SettingsAction::CheckUpdatesNow => self.trigger_update_check(true),
            SettingsAction::OpenUpdateDialog => {
                if let Some(man) = self.pending_update.clone() {
                    self.update_modal = Some(UpdateUi::new(man, self.game_running, false));
                }
            }
            SettingsAction::ApplyOptimizeProfile(profile) => {
                let log_buf = std::cell::RefCell::new(Vec::new());
                let res = optimizer::apply_profile(&mut self.cfg, &profile, |l| {
                    log_buf.borrow_mut().push(l.to_string());
                });
                for l in log_buf.into_inner() {
                    self.push_log(l);
                }
                self.has_optimize_backup = optimizer::has_backup();
                let sum = if lang::is_ru() { res.summary_ru } else { res.summary_en };
                self.optimize_summary = sum.clone();
                self.show_toast(sum);
            }
            SettingsAction::RollbackOptimize => {
                let log_buf = std::cell::RefCell::new(Vec::new());
                let ok = optimizer::rollback_to_backup(&mut self.cfg, |l| {
                    log_buf.borrow_mut().push(l.to_string());
                });
                for l in log_buf.into_inner() {
                    self.push_log(l);
                }
                if ok {
                    self.optimize_summary = lang::t("Настройки восстановлены из резервной копии.", "Settings restored from backup.").into();
                    self.show_toast(self.optimize_summary.clone());
                } else {
                    self.show_toast(lang::t("Резервная копия не найдена.", "No backup found.").into());
                }
            }
            SettingsAction::OpenDataFolder => {
                let dir = LauncherConfig::data_dir();
                win32_util::open_shell_target(&dir.to_string_lossy());
            }
            SettingsAction::ChangeDataFolder => {
                self.setup_modal = Some(SetupUi::new(true, false));
            }
            SettingsAction::AutoDetectJava => {
                let det = launcher::detect_java25();
                if !det.is_empty() {
                    self.cfg.java_path = det.clone();
                    self.cfg.save();
                    self.show_toast(if lang::is_ru() {
                        format!("Найдена Java 25: {}", det)
                    } else {
                        format!("Found Java 25: {}", det)
                    });
                } else {
                    self.show_toast(
                        lang::t(
                            "Java 25 не найдена на ПК — лаунчер скачает её автоматически при запуске.",
                            "Java 25 not found locally — it will download automatically on launch.",
                        )
                        .into(),
                    );
                }
            }
            SettingsAction::StopGame => self.stop_game(),
        }
    }
}
