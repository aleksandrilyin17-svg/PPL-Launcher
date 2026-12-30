//! Main Application Controller (`PplApp`):
//! 1:1 original PPL Launcher layout & symmetry:
//! - 3-column symmetric `60px` Navbar (`28px` margins | strictly centered 6 tabs with emerald bar |
//!   emerald `● 159 онлайн` pill, `RU`, `30×30` rounded `—`/`□`/`×` controls)
//! - Single outer rounded `18px` Play `stageCard` (`28px` sides, `20px` top, `22px` bottom) with
//!   3 balanced columns: Left (`PPL Client • 26.3` + compact `2026` New Year card + subtle hint) |
//!   Center (comfortably framed 3D GPU avatar + wide glowing emerald `ИГРАТЬ` CTA) |
//!   Right (compact vertically-centered `АККАУНТ И ПРОХОДКА` card with zero nick duplication,
//!   synced pass check, and clean compact multi-account support)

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
            "[PPL] Ready. Pack: {}",
            mrpack
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "embedded".into())
        ));

        if let Some(msg) = initial_banner {
            app.show_toast(msg);
        }

        app.sync_avatar_skin();
        app.sync_fireworks_state();

        if !preview_mode {
            // Ping first; once PingDone arrives online, pass check runs automatically with that ping!
            app.trigger_server_ping();
            if app.cfg.auto_check_updates {
                app.trigger_update_check(false);
            }
        }

        app
    }

    /// Configures deterministic preview fixtures for `--render-preview`.
    pub fn apply_preview_state(&mut self, tab: ActiveTab, state: &str) {
        self.active_tab = tab;
        self.server_ping = Some(ServerPingResult {
            online: true,
            players_online: 159,
            players_max: 500,
            ping_ms: 48,
            version_name: "PepeLand 26.3".into(),
            motd: "PepeLand".into(),
            error: String::new(),
        });

        match state.trim().to_ascii_lowercase().as_str() {
            "multiaccount" | "multi" => {
                self.cfg.local_mode = false;
                let primary_name = self
                    .active_account()
                    .map(|a| a.username.clone())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| "MineFines1832".into());
                let primary_uuid = self
                    .active_account()
                    .map(|a| a.uuid.clone())
                    .filter(|u| !u.is_empty())
                    .unwrap_or_else(|| "cc5d7ce7e23249bd92f8ab114f5d24cf".into());
                self.account_store = AuthAccountStore {
                    schema_version: 2,
                    active_uuid: primary_uuid.clone(),
                    accounts: vec![
                        AuthAccount {
                            username: primary_name,
                            uuid: primary_uuid,
                            has_java_license: true,
                            ..Default::default()
                        },
                        AuthAccount {
                            username: "PepeBuilder".into(),
                            uuid: "11223344556677889900aabbccddeeff".into(),
                            has_java_license: true,
                            ..Default::default()
                        },
                    ],
                };
                self.pass_result = None;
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
                self.fireworks.prewarm(1064.0, 578.0);
                self.pending_update = Some(updater::create_preview_manifest());
            }
            _ => {
                if self.account_store.accounts.is_empty() {
                    self.account_store = AuthAccountStore {
                        schema_version: 2,
                        active_uuid: "cc5d7ce7e23249bd92f8ab114f5d24cf".into(),
                        accounts: vec![AuthAccount {
                            username: "MineFines1832".into(),
                            uuid: "cc5d7ce7e23249bd92f8ab114f5d24cf".into(),
                            has_java_license: true,
                            ..Default::default()
                        }],
                    };
                }
                self.pass_result = None;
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
        let existing_ping = self.server_ping.clone().filter(|p| p.online);
        let tx = self.tx.clone();
        thread::Builder::new()
            .name("PPL-PassCheck".into())
            .spawn(move || {
                let live_ping = match existing_ping {
                    Some(p) => p,
                    None => {
                        let p = pepeland::ping_server();
                        let _ = tx.send(AppEvent::PingDone(p.clone()));
                        p
                    }
                };
                let res = pepeland::verify_pass(acc.as_ref(), Some(&live_ping));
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

        let mut update_action = UpdateAction::None;
        if let Some(modal) = &mut self.update_modal {
            modal.game_running = self.game_running;
            update_action = modal.poll_events(&mut self.logs);
        }
        self.handle_update_action(update_action);

        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                AppEvent::PingDone(res) => {
                    let was_online = res.online;
                    if res.online {
                        self.push_log(format!(
                            "[Ping] Pepeland online: {} ({} ms)",
                            res.players_online, res.ping_ms
                        ));
                    }
                    self.server_ping = Some(res);
                    self.sync_discord();
                    // Sync pass status if server is now online and previous pass check was missing/offline
                    if was_online && !self.cfg.local_mode && self.active_account().is_some() {
                        let need_sync = match &self.pass_result {
                            None => false, // keep clean default card until user clicks Check, OR clear stale offline error
                            Some(pr) => matches!(pr.state, PassState::ServerOffline | PassState::Unknown),
                        };
                        if need_sync {
                            self.pass_result = None;
                            self.trigger_pass_check();
                        }
                    }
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
                    self.pass_result = None;
                    self.mini_heads.clear();
                    self.sync_avatar_skin();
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
                                format!("Актуальна v{}", updater::APP_VERSION)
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
                paint_vertical_gradient(
                    ui.painter(),
                    full_rect,
                    C_BG_TOP,
                    C_BG_BOT,
                    12.0,
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(46, 86, 76, 175)),
                );

                // 1. Strict 3-Column Symmetric Top Navbar (60px tall, 28px side margins)
                let nav_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 60.0));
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

    // ========================================================================
    // 1:1 Original 3-Column Symmetric Navbar (`60px` tall, `28px` margins)
    // ========================================================================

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

        let drag_resp = ui.interact(nav_rect, ui.id().with("nav_drag"), Sense::click_and_drag());
        if drag_resp.drag_started() {
            self.win_req.drag = true;
        }
        if drag_resp.double_clicked() {
            self.win_req.toggle_maximize = true;
        }

        // LEFT COLUMN (`x = 28px`): Brand Logo + PPL (+ optional compact Update pill so center tabs NEVER shift!)
        let left_r = Rect::from_min_size(Pos2::new(nav_rect.left() + 28.0, nav_rect.top()), Vec2::new(230.0, 60.0));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left_r), |ui| {
            ui.horizontal_centered(|ui| {
                if let Some(tex) = &self.logo_tex {
                    ui.image(egui::load::SizedTexture::new(tex.id(), Vec2::splat(30.0)));
                    ui.add_space(6.0);
                }
                ui.label(RichText::new("PPL").color(C_TEXT).font(bold_font(17.5)));

                if let Some(man) = self.pending_update.clone() {
                    ui.add_space(10.0);
                    let lbl = format!("⬆ v{}", man.version);
                    if action_button(
                        ui,
                        &lbl,
                        Color32::from_rgba_unmultiplied(16, 62, 42, 230),
                        C_MINT,
                        C_EMERALD_BORDER,
                        Vec2::new(72.0, 26.0),
                        8,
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

        // CENTER COLUMN: 6 Tabs STRICTLY centered horizontally across the entire window!
        let tabs = [
            (ActiveTab::Play, lang::t("Играть", "Play")),
            (ActiveTab::Wardrobe, lang::t("Гардероб", "Wardrobe")),
            (ActiveTab::Screenshots, lang::t("Снимки", "Shots")),
            (ActiveTab::Schematics, lang::t("Схемы", "Schematics")),
            (ActiveTab::Advent, lang::t("Адвент", "Advent")),
            (ActiveTab::Settings, lang::t("Настройки", "Settings")),
        ];
        let tab_widths: Vec<f32> = tabs
            .iter()
            .map(|(_, l)| (l.chars().count() as f32 * 7.8 + 26.0).max(68.0))
            .collect();
        let tab_gap = 6.0f32;
        let total_tabs_w: f32 = tab_widths.iter().sum::<f32>() + tab_gap * (tabs.len() as f32 - 1.0);
        // Clamp center slightly only on narrow windows so it never collides with right controls (262px + 28px = 290px)
        let right_edge_limit = nav_rect.right() - 294.0;
        let left_edge_limit = nav_rect.left() + 196.0;
        let ideal_left = nav_rect.center().x - total_tabs_w * 0.5;
        let start_x = ideal_left.min(right_edge_limit - total_tabs_w).max(left_edge_limit);

        let mut cur_x = start_x;
        for (i, (tab_id, label)) in tabs.iter().enumerate() {
            let w = tab_widths[i];
            let tr = Rect::from_min_size(Pos2::new(cur_x, nav_rect.top() + 8.0), Vec2::new(w, 44.0));
            let resp = ui.interact(tr, ui.id().with(("nav_tab", i)), Sense::click());
            let is_act = self.active_tab == *tab_id;
            let col = if is_act {
                C_TEXT
            } else if resp.hovered() {
                Color32::from_rgb(220, 232, 238)
            } else {
                C_MUTED
            };
            ui.painter().text(
                Pos2::new(tr.center().x, nav_rect.center().y - 1.0),
                egui::Align2::CENTER_CENTER,
                *label,
                if is_act { bold_font(13.5) } else { egui::FontId::proportional(13.5) },
                col,
            );
            if is_act {
                let bar_w = (w - 22.0).max(34.0);
                let bar = Rect::from_center_size(
                    Pos2::new(tr.center().x, nav_rect.center().y + 15.5),
                    Vec2::new(bar_w, 3.0),
                );
                ui.painter().rect_filled(bar, CornerRadius::same(2), C_EMERALD);
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() && self.active_tab != *tab_id {
                self.active_tab = *tab_id;
                if *tab_id == ActiveTab::Screenshots {
                    self.hub.reload_shots();
                }
                self.sync_fireworks_state();
                self.sync_discord();
            }
            cur_x += w + tab_gap;
        }

        // RIGHT COLUMN (`28px` right margin): emerald `● 159 онлайн` | `RU` | `30×30` `—` `□` `×`
        let right_r = Rect::from_min_max(
            Pos2::new(nav_rect.right() - 310.0, nav_rect.top()),
            Pos2::new(nav_rect.right() - 28.0, nav_rect.bottom()),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(right_r), |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                if window_ctrl_button(ui, WinBtnKind::Close).clicked() {
                    self.win_req.close = true;
                }
                if window_ctrl_button(ui, WinBtnKind::Maximize).clicked() {
                    self.win_req.toggle_maximize = true;
                }
                if window_ctrl_button(ui, WinBtnKind::Minimize).clicked() {
                    self.win_req.minimize = true;
                }

                ui.add_space(2.0);
                let lang_lbl = if lang::is_ru() { "RU" } else { "EN" };
                if action_button(ui, lang_lbl, C_CARD_SOFT, C_TEXT, C_BORDER, Vec2::new(42.0, 30.0), 8, 12.2, true).clicked() {
                    let next_ru = !lang::is_ru();
                    lang::set_is_ru(next_ru);
                    self.cfg.lang = if next_ru { "ru".into() } else { "en".into() };
                    self.cfg.save();
                    cosmetics::sync_game_language(next_ru);
                    self.sync_discord();
                }

                ui.add_space(2.0);
                let (dot_col, on_txt, pill_bg, pill_bd, txt_col) = match &self.server_ping {
                    Some(sp) if sp.online => (
                        C_EMERALD,
                        if lang::is_ru() {
                            format!("{} онлайн", sp.players_online)
                        } else {
                            format!("{} online", sp.players_online)
                        },
                        Color32::from_rgba_unmultiplied(15, 48, 36, 232),
                        Color32::from_rgba_unmultiplied(34, 197, 94, 115),
                        C_MINT,
                    ),
                    Some(_) => (
                        C_ERR,
                        lang::t("Оффлайн", "Offline").into(),
                        C_CANCEL_BG,
                        C_CANCEL_BORDER,
                        C_CANCEL_FG,
                    ),
                    None => (
                        C_WARN,
                        lang::t("Пинг...", "Ping...").into(),
                        C_CARD_SOFT,
                        C_BORDER,
                        C_MUTED,
                    ),
                };
                let on_w = (on_txt.chars().count() as f32 * 6.8 + 34.0).clamp(88.0, 134.0);
                let (pr, _) = ui.allocate_exact_size(Vec2::new(on_w, 30.0), Sense::hover());
                ui.painter().rect_filled(pr, CornerRadius::same(8), pill_bg);
                ui.painter().rect_stroke(pr, CornerRadius::same(8), Stroke::new(1.0_f32, pill_bd), egui::StrokeKind::Inside);
                ui.painter().circle_filled(Pos2::new(pr.left() + 14.0, pr.center().y), 3.5, dot_col);
                ui.painter().text(
                    Pos2::new(pr.left() + 24.0, pr.center().y),
                    egui::Align2::LEFT_CENTER,
                    &on_txt,
                    bold_font(12.0),
                    txt_col,
                );
            });
        });
    }

    // ========================================================================
    // Play Tab — 1:1 Original Single Outer `stageCard` + Balanced 3 Columns
    // ========================================================================

    fn draw_play_tab(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        play_avatar_tex: Option<egui::TextureId>,
        dt: f64,
    ) {
        let body = ui.available_rect_before_wrap();
        // Single outer rounded `stageCard` (28px left/right, 20px top, 22px bottom, radius 18px)
        let stage_rect = Rect::from_min_max(
            Pos2::new(body.left() + 28.0, body.top() + 20.0),
            Pos2::new(body.right() - 28.0, body.bottom() - 22.0),
        );

        paint_vertical_gradient(
            ui.painter(),
            stage_rect,
            C_STAGE_TOP,
            C_STAGE_BOT,
            18.0,
            Stroke::new(1.0_f32, C_BORDER),
        );
        paint_stage_center_glow(
            ui.painter(),
            stage_rect,
            Pos2::new(stage_rect.center().x, stage_rect.center().y - 16.0),
        );

        // New Year Fireworks Overlay cleanly clipped inside stageCard
        if self.fireworks.is_active() {
            self.fireworks.step_and_paint(
                ui.painter(),
                stage_rect.shrink(4.0),
                if self.preview_mode { 0.0 } else { dt },
            );
        }

        let inner = Rect::from_min_max(
            Pos2::new(stage_rect.left() + 26.0, stage_rect.top() + 24.0),
            Pos2::new(stage_rect.right() - 26.0, stage_rect.bottom() - 22.0),
        );
        let left_w = 266.0f32;
        let right_w = 256.0f32;
        let gap = 16.0f32;
        let center_w = (inner.width() - left_w - right_w - gap * 2.0).max(260.0);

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

        // ---------------- LEFT COLUMN (1:1 with orig `01_play.png`) ----------------
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left_rect), |ui| {
            // Top block: Title, Subtitle, Server pill
            ui.label(RichText::new("PPL Client • 26.3").color(C_TEXT).font(bold_font(22.0)));
            ui.add_space(4.0);

            let sub_txt = if self.game_running {
                lang::t("Игра запущена", "Game is running").to_string()
            } else if self.launching {
                self.launch_status_text.clone()
            } else if self.cfg.local_mode {
                lang::t("Локальный тестовый режим", "Local test mode").to_string()
            } else if !self.pack_version_label.is_empty() {
                if is_ru {
                    format!("Готов к запуску • {}", self.pack_version_label)
                } else {
                    format!("Ready to launch • {}", self.pack_version_label)
                }
            } else {
                lang::t("Готов к запуску", "Ready to launch").to_string()
            };
            ui.label(RichText::new(sub_txt).color(C_MINT_BRIGHT).size(12.2));
            ui.add_space(12.0);

            // Compact `ru.play.pepeland.net` pill (exact match to original)
            egui::Frame::NONE
                .fill(C_CARD_DARK)
                .stroke(Stroke::new(1.0_f32, C_BORDER))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.label(RichText::new(pepeland::SERVER_HOST).color(C_TEXT).size(12.0));
                });

            // Vertically centered compact Holiday Card (`ПЕПЕЛЕНД • НОВЫЙ ГОД`, huge `2026`, countdown underneath)
            let is_ny = holiday::is_new_year_celebration();
            let disp_year = holiday::display_year();
            let ny_card_h = 136.0f32;
            let ny_rect = Rect::from_min_size(
                Pos2::new(left_rect.left(), left_rect.center().y - ny_card_h * 0.5 + 14.0),
                Vec2::new(250.0, ny_card_h),
            );
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(ny_rect), |ui| {
                let ny_resp = ui.interact(ny_rect, ui.id().with("ny_card_click"), Sense::click());
                dark_card_frame(Margin::symmetric(18, 16)).show(ui, |ui| {
                    ui.set_min_size(Vec2::new(214.0, ny_card_h - 32.0));
                    ui.label(
                        RichText::new(lang::t("ПЕПЕЛЕНД • НОВЫЙ ГОД", "PEPELAND • NEW YEAR"))
                            .color(if is_ny { C_GOLD } else { C_MUTED })
                            .font(bold_font(10.5)),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("{}", disp_year))
                            .color(if is_ny { C_GOLD } else { C_TEXT })
                            .font(bold_font(48.0)),
                    );
                    ui.add_space(6.0);
                    let cd_line = if is_ny {
                        lang::t("С Новым годом! 🎉", "Happy New Year! 🎉").to_string()
                    } else {
                        format!(
                            "{} {}: {}",
                            lang::t("До", "Until"),
                            holiday::next_year_target(),
                            holiday::format_countdown(holiday::seconds_until_new_year(), is_ru)
                        )
                    };
                    ui.label(
                        RichText::new(cd_line)
                            .color(if is_ny { C_GOLD_SOFT } else { C_MINT_BRIGHT })
                            .font(bold_font(12.2)),
                    );
                });
                if ny_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if ny_resp.clicked() {
                    self.active_tab = ActiveTab::Advent;
                    self.sync_fireworks_state();
                    self.sync_discord();
                }
            });

            // Bottom-left subtle hint ONLY (exact match to original `01_play.png`)
            ui.painter().text(
                Pos2::new(left_rect.left(), left_rect.bottom() - 4.0),
                egui::Align2::LEFT_BOTTOM,
                lang::t("Тяни скин мышкой • 3D физика", "Drag skin to spin • 3D physics"),
                egui::FontId::proportional(11.5),
                Color32::from_rgb(112, 132, 146),
            );
        });

        // ---------------- CENTER COLUMN: 3D Avatar + Wide Glowing `ИГРАТЬ` CTA ----------------
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(center_rect), |ui| {
            let cta_h = 48.0f32;
            let bottom_reserve = if self.launching || self.pack_installing { 82.0 } else { 64.0 };
            let av_rect = Rect::from_min_max(
                Pos2::new(center_rect.left(), center_rect.top() + 6.0),
                Pos2::new(center_rect.right(), (center_rect.bottom() - bottom_reserve).max(center_rect.top() + 180.0)),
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
            if drag.dragged() && drag.drag_delta().x.abs() > 0.01 {
                self.play_scene.is_dragging = true;
                self.play_scene.drag_delta(drag.drag_delta().x);
            } else {
                self.play_scene.is_dragging = false;
            }
            if drag.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }

            // Wide bright emerald `ИГРАТЬ` button centered under avatar (276×48, no triangle!)
            let cta_w = 276.0f32.min(center_rect.width() - 12.0);
            let cta_cy = center_rect.bottom() - if self.launching || self.pack_installing { 46.0 } else { 26.0 };
            let cta_rect = Rect::from_center_size(Pos2::new(center_rect.center().x, cta_cy), Vec2::new(cta_w, cta_h));

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cta_rect), |ui| {
                let (lbl, bg, fg, bd, glow) = if self.game_running {
                    (lang::t("СТОП", "STOP"), C_CANCEL_BG, C_CANCEL_FG, C_CANCEL_BORDER, None)
                } else if self.launching || self.pack_installing {
                    (lang::t("ЗАПУСК...", "LAUNCHING..."), Color32::from_rgb(24, 134, 70), C_TEXT, C_EMERALD_BORDER, None)
                } else if self.cfg.local_mode {
                    (lang::t("ЗАПУСТИТЬ ЛОКАЛЬНО", "LAUNCH LOCALLY"), C_EMERALD, C_EMERALD_FG, C_EMERALD_BORDER, Some(C_EMERALD))
                } else {
                    (lang::t("ИГРАТЬ", "PLAY"), C_EMERALD, C_EMERALD_FG, C_EMERALD_BORDER, Some(C_EMERALD))
                };
                if play_cta_button(ui, lbl, bg, fg, bd, glow, Vec2::new(cta_w, cta_h)).clicked() {
                    self.trigger_play();
                }
            });

            if self.launching || self.pack_installing {
                let bar_rect = Rect::from_center_size(
                    Pos2::new(center_rect.center().x, center_rect.bottom() - 9.0),
                    Vec2::new(cta_w + 18.0, 12.0),
                );
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(bar_rect), |ui| {
                    let pct = if self.launching { self.launch_progress_pct } else { self.pack_progress_pct };
                    theme::progress_bar(ui, pct as f32, 6.0);
                });
            }
        });

        // ---------------- RIGHT COLUMN: Compact Vertically-Centered `АККАУНТ И ПРОХОДКА` Card ----------------
        let extra_accounts = self.account_store.accounts.len().saturating_sub(1);
        let mut est_card_h = 286.0f32;
        if extra_accounts > 0 && !self.cfg.local_mode {
            est_card_h += (extra_accounts.min(3) as f32) * 32.0 + 18.0;
        }
        if self.signing_in {
            est_card_h += 92.0;
        }
        let card_h = est_card_h.min(inner.height() - 16.0);
        let card_top = (right_rect.center().y - card_h * 0.5).max(right_rect.top() + 8.0);
        let card_bounds = Rect::from_min_size(
            Pos2::new(right_rect.left(), card_top),
            Vec2::new(right_w, right_rect.bottom() - card_top),
        );

        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(card_bounds), |ui| {
            dark_card_frame(Margin::same(18)).show(ui, |ui| {
                let cw = right_w - 36.0;
                ui.set_width(cw);

                // Card Header
                ui.horizontal(|ui| {
                    section_header(ui, lang::t("АККАУНТ И ПРОХОДКА", "ACCOUNT & PASS"));
                    if self.account_store.accounts.len() > 1 && !self.cfg.local_mode {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let badge = if is_ru {
                                format!("{} акк.", self.account_store.accounts.len())
                            } else {
                                format!("{} accs", self.account_store.accounts.len())
                            };
                            ui.label(RichText::new(badge).color(C_MINT_BRIGHT).font(bold_font(10.8)));
                        });
                    }
                });
                ui.add_space(6.0);

                // Active Player Nick ONCE (zero duplication!) + License Badge
                if self.cfg.local_mode {
                    ui.label(RichText::new(&self.cfg.local_username).color(C_TEXT).font(bold_font(18.5)));
                    ui.add_space(6.0);
                    pill_badge(
                        ui,
                        lang::t("Локальный тест", "Local test mode"),
                        C_GOLD_SOFT,
                        Color32::from_rgba_unmultiplied(64, 44, 14, 210),
                        Color32::from_rgba_unmultiplied(245, 158, 11, 130),
                    );
                } else if let Some(active) = self.active_account().cloned() {
                    ui.label(RichText::new(&active.username).color(C_TEXT).font(bold_font(18.5)));
                    ui.add_space(6.0);
                    if active.has_java_license {
                        pill_badge(
                            ui,
                            lang::t("Лицензия Java ✓", "Java License ✓"),
                            C_MINT,
                            Color32::from_rgba_unmultiplied(15, 56, 38, 225),
                            C_EMERALD_BORDER,
                        );
                    } else {
                        pill_badge(
                            ui,
                            lang::t("Нет лицензии Java", "No Java License"),
                            C_CANCEL_FG,
                            C_CANCEL_BG,
                            C_CANCEL_BORDER,
                        );
                    }
                } else {
                    ui.label(
                        RichText::new(lang::t("Не выполнен вход", "Not signed in"))
                            .color(C_TEXT)
                            .font(bold_font(17.0)),
                    );
                }

                ui.add_space(10.0);

                // Pass Status / Short Guidance Note (1:1 with orig `01_play.png`)
                if self.pass_checking {
                    ui.label(
                        RichText::new(lang::t("Проверка статуса проходки...", "Checking pass status..."))
                            .color(C_MINT_BRIGHT)
                            .size(11.8),
                    );
                } else if let Some(pr) = &self.pass_result {
                    let col = match pr.state {
                        PassState::LicenseVerifiedCheckCabinet => C_MINT_BRIGHT,
                        PassState::NoLicense | PassState::RejectedByServer => C_ERR,
                        _ => C_WARN,
                    };
                    ui.label(RichText::new(&pr.title).color(col).font(bold_font(12.0)));
                    if !pr.detail.is_empty() {
                        ui.label(RichText::new(&pr.detail).color(C_MUTED).size(11.2));
                    }
                } else {
                    ui.label(
                        RichText::new(lang::t(
                            "Для игры нужна лицензия Minecraft Java. Проходку проверяйте на pepeland.net.",
                            "Minecraft Java license required. Check your season pass at pepeland.net.",
                        ))
                        .color(C_MUTED)
                        .size(11.8),
                    );
                }

                // Compact Multi-Account Switcher (ONLY shown when 2+ accounts exist — zero duplication!)
                if !self.cfg.local_mode && self.account_store.accounts.len() > 1 {
                    ui.add_space(10.0);
                    let active_key = self
                        .active_account()
                        .map(auth::get_account_key)
                        .unwrap_or_default();
                    let others: Vec<AuthAccount> = self
                        .account_store
                        .accounts
                        .iter()
                        .filter(|a| auth::get_account_key(a) != active_key)
                        .cloned()
                        .collect();
                    let mut switch_to: Option<String> = None;
                    let mut remove_uuid: Option<String> = None;

                    ui.label(
                        RichText::new(lang::t("Другие профили:", "Other profiles:"))
                            .color(C_MUTED)
                            .size(10.8),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("play_other_accounts")
                        .max_height(88.0)
                        .show(ui, |ui| {
                            for acc in &others {
                                let head_id = self.ensure_mini_head(ctx, &acc.username, &acc.uuid);
                                egui::Frame::NONE
                                    .fill(C_ITEM_BG)
                                    .stroke(Stroke::new(1.0_f32, C_BORDER))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(8, 5))
                                    .show(ui, |ui| {
                                        ui.set_width((cw - 18.0).max(120.0));
                                        ui.horizontal(|ui| {
                                            ui.image(egui::load::SizedTexture::new(head_id, Vec2::splat(16.0)));
                                            let r = ui.add(
                                                egui::Label::new(RichText::new(&acc.username).color(C_TEXT).size(12.0))
                                                    .sense(Sense::click()),
                                            );
                                            if r.hovered() {
                                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                            }
                                            if r.clicked() {
                                                switch_to = Some(acc.uuid.clone());
                                            }
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if action_button(
                                                    ui,
                                                    "×",
                                                    Color32::TRANSPARENT,
                                                    C_MUTED,
                                                    Color32::TRANSPARENT,
                                                    Vec2::new(20.0, 18.0),
                                                    4,
                                                    12.0,
                                                    true,
                                                )
                                                .clicked()
                                                {
                                                    remove_uuid = Some(acc.uuid.clone());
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
                    }
                }

                // Inline Microsoft Device Code Banner (only while signing in)
                if self.signing_in {
                    ui.add_space(10.0);
                    emerald_card_frame(Margin::same(10)).show(ui, |ui| {
                        ui.set_width((cw - 20.0).max(120.0));
                        ui.label(
                            RichText::new(lang::t("КОД ВХОДА MICROSOFT", "MICROSOFT DEVICE CODE"))
                                .color(C_MINT_BRIGHT)
                                .font(bold_font(10.5)),
                        );
                        ui.add_space(3.0);
                        if let Some(dc) = self.device_code.clone() {
                            ui.label(RichText::new(&dc.user_code).color(C_GOLD).font(mono_font(18.0)));
                            ui.add_space(5.0);
                            ui.horizontal(|ui| {
                                let bw = (cw - 28.0) * 0.5;
                                if action_button(ui, lang::t("Копировать", "Copy"), C_EMERALD, C_EMERALD_FG, C_EMERALD_BORDER, Vec2::new(bw, 26.0), 7, 11.2, true).clicked() {
                                    let _ = win32_util::clipboard_set_text(&dc.user_code);
                                    self.show_toast(lang::t("Код скопирован", "Code copied").into());
                                }
                                if action_button(ui, lang::t("Сайт", "Open"), C_CARD_SOFT, C_TEXT, C_BORDER, Vec2::new(bw, 26.0), 7, 11.2, false).clicked() {
                                    win32_util::open_shell_target(&dc.verification_uri);
                                }
                            });
                        } else {
                            ui.label(RichText::new(lang::t("Запрос кода...", "Requesting code...")).color(C_MUTED).size(11.5));
                        }
                    });
                }

                ui.add_space(14.0);

                // Stacked Equal-Width Action Buttons (1:1 with original `01_play.png`)
                if self.signing_in {
                    if action_button(ui, lang::t("Отменить вход", "Cancel sign-in"), C_CANCEL_BG, C_CANCEL_FG, C_CANCEL_BORDER, Vec2::new(cw, 36.0), 9, 12.8, true).clicked() {
                        self.cancel_microsoft_login();
                    }
                } else if self.active_account().is_some() && !self.cfg.local_mode {
                    // Compact split row: `Выйти` + `+ Аккаунт` (exact same 36px height as original)
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let half = (cw - 8.0) * 0.5;
                        if action_button(ui, lang::t("Выйти", "Sign out"), C_CARD_SOFT, C_TEXT, C_BORDER, Vec2::new(half, 36.0), 9, 12.6, true).clicked() {
                            if let Some(cur) = self.active_account().cloned() {
                                let _ = auth::remove_account(&cur.uuid);
                                self.account_store = auth::load_store();
                                self.pass_result = None;
                                self.sync_avatar_skin();
                            }
                        }
                        if action_button(ui, lang::t("+ Аккаунт", "+ Account"), C_CARD_SOFT, C_MINT, C_EMERALD_BORDER, Vec2::new(half, 36.0), 9, 12.4, true).clicked() {
                            self.trigger_microsoft_login();
                        }
                    });
                } else {
                    if action_button(ui, lang::t("Войти через Microsoft", "Sign in with Microsoft"), C_EMERALD, C_EMERALD_FG, C_EMERALD_BORDER, Vec2::new(cw, 36.0), 9, 12.8, true).clicked() {
                        self.trigger_microsoft_login();
                    }
                }

                ui.add_space(8.0);
                if action_button(ui, lang::t("Проверить", "Check pass"), C_CARD_SOFT, C_TEXT, C_BORDER, Vec2::new(cw, 36.0), 9, 12.6, true).clicked() {
                    self.trigger_pass_check();
                }

                ui.add_space(8.0);
                if action_button(ui, lang::t("Открыть pepeland.net", "Open pepeland.net"), C_CARD_SOFT, C_TEXT, C_BORDER, Vec2::new(cw, 36.0), 9, 12.6, true).clicked() {
                    win32_util::open_shell_target("https://pepeland.net/");
                }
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
