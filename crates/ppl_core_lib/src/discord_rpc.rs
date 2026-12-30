//! Non-blocking background controller for native Rust Discord Rich Presence (`discord_ipc`).

use crate::discord_ipc::{self, ActivityParams};
use crate::pepeland;
use crate::updater::APP_VERSION;
use crate::win32_util;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Discord Application ID from Discord Developer Portal:
/// https://discord.com/developers/applications
/// Replace with your own PepeLand / PPL Launcher Application ID and upload a "ppl_logo"
/// image under Rich Presence -> Art Assets to display the custom launcher icon in Discord.
pub const DISCORD_CLIENT_ID: &str = "1323000000000000000";
pub const LARGE_IMAGE_KEY: &str = "ppl_logo";
pub const PEPELAND_SITE_URL: &str = "https://pepeland.net/";
pub const LAUNCHER_RELEASES_URL: &str = "https://github.com/aleksandrilyin17-svg/PPL-Launcher/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscordPresenceSnapshot {
    pub details: String,
    pub state: String,
    pub start_unix: i64,
    pub large_image_key: String,
    pub large_image_text: String,
    pub button1_label: String,
    pub button1_url: String,
    pub button2_label: String,
    pub button2_url: String,
}

impl DiscordPresenceSnapshot {
    pub fn build(
        tab: &str,
        game_running: bool,
        session_start_unix: i64,
        launcher_start_unix: i64,
        srv_online: bool,
        srv_players: i32,
        ru: bool,
    ) -> Self {
        let online_tag = if srv_online && srv_players >= 0 {
            format!("{}{}", srv_players, if ru { " онлайн" } else { " online" })
        } else {
            String::new()
        };

        let (details, state, start_unix) = if game_running {
            let d = if ru { "Играет на PepeLand 26.3" } else { "Playing on PepeLand 26.3" }.to_string();
            let s = if online_tag.is_empty() {
                pepeland::SERVER_HOST.to_string()
            } else {
                format!("{} • {}", pepeland::SERVER_HOST, online_tag)
            };
            let st = if session_start_unix > 0 { session_start_unix } else { win32_util::utc_now_unix() };
            (d, s, st)
        } else {
            let st = if launcher_start_unix > 0 { launcher_start_unix } else { win32_util::utc_now_unix() };
            match tab.trim().to_ascii_lowercase().as_str() {
                "wardrobe" => (
                    if ru { "Подбирает образ в Гардеробе PPL" } else { "Customizing look in PPL Wardrobe" }.into(),
                    if online_tag.is_empty() { "PepeLand 26.3".into() } else { format!("PepeLand 26.3 • {}", online_tag) },
                    st,
                ),
                "advent" => (
                    if ru { "Открывает Адвент-календарь PPL" } else { "Opening PPL Advent Calendar" }.into(),
                    if online_tag.is_empty() { "PepeLand 26.3".into() } else { format!("PepeLand 26.3 • {}", online_tag) },
                    st,
                ),
                _ => (
                    if ru { "В лаунчере PPL • PepeLand 26.3" } else { "In PPL Launcher • PepeLand 26.3" }.into(),
                    if online_tag.is_empty() {
                        pepeland::SERVER_HOST.to_string()
                    } else {
                        format!("{}{}", if ru { "Сервер: " } else { "Server: " }, online_tag)
                    },
                    st,
                ),
            }
        };

        Self {
            details,
            state,
            start_unix,
            large_image_key: LARGE_IMAGE_KEY.into(),
            large_image_text: format!("PPL Launcher v{}", APP_VERSION),
            button1_label: "PepeLand".into(),
            button1_url: PEPELAND_SITE_URL.into(),
            button2_label: "PPL Launcher".into(),
            button2_url: LAUNCHER_RELEASES_URL.into(),
        }
    }
}

struct SharedState {
    stopping: bool,
    enabled: bool,
    tab: String,
    game_running: bool,
    game_start_unix: i64,
    srv_online: bool,
    srv_players: i32,
    is_ru: bool,
    dirty: bool,
}

pub struct DiscordRpcService {
    inner: Arc<(Mutex<SharedState>, Condvar)>,
    worker: Option<JoinHandle<()>>,
}

impl DiscordRpcService {
    pub fn start(initial_enabled: bool, tab: &str, is_ru: bool) -> Self {
        let launcher_start = win32_util::utc_now_unix();
        let inner = Arc::new((
            Mutex::new(SharedState {
                stopping: false,
                enabled: initial_enabled,
                tab: tab.to_string(),
                game_running: false,
                game_start_unix: 0,
                srv_online: false,
                srv_players: 0,
                is_ru,
                dirty: true,
            }),
            Condvar::new(),
        ));
        let inner_bg = inner.clone();
        let worker = thread::Builder::new()
            .name("PPL-DiscordRPC".into())
            .spawn(move || worker_loop(inner_bg, launcher_start))
            .ok();
        Self { inner, worker }
    }

    pub fn set_enabled(&self, enabled: bool) {
        let (lock, cv) = &*self.inner;
        if let Ok(mut st) = lock.lock() {
            if st.enabled != enabled {
                st.enabled = enabled;
                st.dirty = true;
                cv.notify_one();
            }
        }
    }

    pub fn update_context(&self, tab: &str, game_running: bool, srv_online: bool, srv_players: i32, is_ru: bool) {
        let (lock, cv) = &*self.inner;
        if let Ok(mut st) = lock.lock() {
            let norm = if tab.is_empty() { "play".to_string() } else { tab.trim().to_ascii_lowercase() };
            if game_running && !st.game_running {
                st.game_start_unix = win32_util::utc_now_unix();
            } else if !game_running {
                st.game_start_unix = 0;
            }
            if st.tab == norm
                && st.game_running == game_running
                && st.srv_online == srv_online
                && st.srv_players == srv_players
                && st.is_ru == is_ru
            {
                return;
            }
            st.tab = norm;
            st.game_running = game_running;
            st.srv_online = srv_online;
            st.srv_players = srv_players;
            st.is_ru = is_ru;
            st.dirty = true;
            cv.notify_one();
        }
    }

    pub fn shutdown(&mut self) {
        let (lock, cv) = &*self.inner;
        if let Ok(mut st) = lock.lock() {
            st.stopping = true;
            st.enabled = false;
            cv.notify_one();
        }
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
        let _ = discord_ipc::clear_activity();
        let _ = discord_ipc::disconnect();
    }
}

impl Drop for DiscordRpcService {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn worker_loop(inner: Arc<(Mutex<SharedState>, Condvar)>, launcher_start: i64) {
    let mut connected = false;
    let mut last_sent: Option<DiscordPresenceSnapshot> = None;
    let mut next_reconnect = Instant::now();
    let mut last_push = Instant::now() - Duration::from_secs(60);

    let (lock, cv) = &*inner;
    loop {
        let (stopping, enabled, tab, running, game_start, srv_online, srv_players, is_ru, was_dirty) = {
            let mut st = match lock.lock() {
                Ok(g) => g,
                Err(_) => break,
            };
            let d = st.dirty;
            st.dirty = false;
            (
                st.stopping,
                st.enabled,
                st.tab.clone(),
                st.game_running,
                st.game_start_unix,
                st.srv_online,
                st.srv_players,
                st.is_ru,
                d,
            )
        };

        if stopping {
            break;
        }

        if !enabled {
            if connected {
                let _ = discord_ipc::clear_activity();
                let _ = discord_ipc::disconnect();
                connected = false;
                last_sent = None;
            }
            if let Ok(st) = lock.lock() {
                if !st.stopping && !st.dirty {
                    let _ = cv.wait_timeout(st, Duration::from_secs(30));
                }
            }
            continue;
        }

        if !connected {
            let now = Instant::now();
            if now < next_reconnect {
                let wait = next_reconnect.saturating_duration_since(now).min(Duration::from_secs(15));
                if let Ok(st) = lock.lock() {
                    if !st.stopping && !st.dirty {
                        let _ = cv.wait_timeout(st, wait);
                    }
                }
                continue;
            }
            if discord_ipc::connect(DISCORD_CLIENT_ID) == 0 {
                connected = true;
                last_sent = None;
            } else {
                next_reconnect = Instant::now() + Duration::from_secs(15);
                if let Ok(st) = lock.lock() {
                    if !st.stopping && !st.dirty {
                        let _ = cv.wait_timeout(st, Duration::from_secs(15));
                    }
                }
                continue;
            }
        }

        let snap = DiscordPresenceSnapshot::build(
            &tab,
            running,
            game_start,
            launcher_start,
            srv_online,
            srv_players,
            is_ru,
        );
        let need_keepalive = last_push.elapsed() >= Duration::from_secs(30);
        if was_dirty || last_sent.as_ref() != Some(&snap) || need_keepalive {
            let rc = discord_ipc::set_activity(&ActivityParams {
                details: &snap.details,
                state: &snap.state,
                start_unix: snap.start_unix,
                large_key: &snap.large_image_key,
                large_text: &snap.large_image_text,
                btn1_label: &snap.button1_label,
                btn1_url: &snap.button1_url,
                btn2_label: &snap.button2_label,
                btn2_url: &snap.button2_url,
            });
            if rc == 0 {
                last_sent = Some(snap);
                last_push = Instant::now();
            } else {
                connected = false;
                last_sent = None;
                next_reconnect = Instant::now() + Duration::from_secs(15);
                continue;
            }
        }

        if let Ok(st) = lock.lock() {
            if !st.stopping && !st.dirty {
                let _ = cv.wait_timeout(st, Duration::from_secs(30));
            }
        }
    }

    if connected {
        let _ = discord_ipc::clear_activity();
        let _ = discord_ipc::disconnect();
    }
}

pub fn self_test() -> String {
    let s_menu = DiscordPresenceSnapshot::build("play", false, 0, 1_700_000_000, true, 265, true);
    let s_ward = DiscordPresenceSnapshot::build("wardrobe", false, 0, 1_700_000_000, true, 265, true);
    let s_adv = DiscordPresenceSnapshot::build("advent", false, 0, 1_700_000_000, false, 0, true);
    let s_play = DiscordPresenceSnapshot::build("play", true, 1_700_001_234, 1_700_000_000, true, 265, true);
    let s_play_en = DiscordPresenceSnapshot::build("play", true, 1_700_001_234, 1_700_000_000, true, 265, false);

    if !s_menu.details.contains("PepeLand 26.3") || !s_menu.state.contains("265") {
        return "FAIL menu presence snapshot mismatch".into();
    }
    if !s_ward.details.contains("Гардероб") {
        return "FAIL wardrobe presence snapshot mismatch".into();
    }
    if !s_adv.details.contains("Адвент") {
        return "FAIL advent presence snapshot mismatch".into();
    }
    if !s_play.details.contains("Играет на PepeLand 26.3")
        || s_play.start_unix != 1_700_001_234
        || s_play.button1_url != PEPELAND_SITE_URL
        || s_play.button2_url != LAUNCHER_RELEASES_URL
        || !s_play_en.details.contains("Playing on PepeLand 26.3")
    {
        return "FAIL playing presence snapshot mismatch".into();
    }

    let bad_conn = discord_ipc::connect("bad");
    let clr = discord_ipc::clear_activity();
    let disc = discord_ipc::disconnect();
    if bad_conn != -1 || clr != 0 || disc != 0 {
        return format!("FAIL Rust Discord IPC mismatch: conn={} clr={} disc={}", bad_conn, clr, disc);
    }

    format!(
        "PASS rustIpcDirect=OK snapshots=5(play/wardrobe/advent/gameRu/gameEn) buttons=2 clientId={}",
        DISCORD_CLIENT_ID
    )
}
