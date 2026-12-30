use std::sync::atomic::{AtomicBool, Ordering};

static IS_RU: AtomicBool = AtomicBool::new(true);

pub fn is_ru() -> bool {
    IS_RU.load(Ordering::Relaxed)
}

pub fn set_is_ru(ru: bool) {
    IS_RU.store(ru, Ordering::Relaxed);
}

#[inline]
pub fn t<'a>(ru: &'a str, en: &'a str) -> &'a str {
    if is_ru() { ru } else { en }
}

pub fn window_title() -> &'static str { t("PPL Лаунчер", "PPL Launcher") }
pub fn tab_play() -> &'static str { t("Играть", "Play") }
pub fn tab_wardrobe() -> &'static str { t("Гардероб", "Wardrobe") }
pub fn tab_shots() -> &'static str { t("Снимки", "Shots") }
pub fn tab_schematics() -> &'static str { t("Схемы", "Schematics") }
pub fn tab_advent() -> &'static str { t("Адвент", "Advent") }
pub fn tab_settings() -> &'static str { t("Настройки", "Settings") }

pub fn account_header() -> &'static str { t("АККАУНТ И ПРОХОДКА", "ACCOUNT & PASS") }
pub fn sign_in_ms() -> &'static str { t("Войти через Microsoft", "Sign in with Microsoft") }
pub fn sign_out() -> &'static str { t("Выйти", "Sign out") }
pub fn check_pass() -> &'static str { t("Проверить", "Check") }
pub fn open_cabinet() -> &'static str { t("Открыть pepeland.net", "Open pepeland.net") }

pub fn pack_install() -> &'static str { t("Установить / Обновить", "Install / Update") }
pub fn play_btn() -> &'static str { t("ИГРАТЬ", "PLAY") }
pub fn play_offline_btn() -> &'static str { t("ЗАПУСТИТЬ ЛОКАЛЬНО", "LAUNCH LOCALLY") }
pub fn stop_btn() -> &'static str { t("СТОП", "STOP") }
pub fn stop_compact_btn() -> &'static str { t("Стоп", "Stop") }

pub fn settings_header() -> &'static str { t("ПАРАМЕТРЫ ЗАПУСКА", "LAUNCH SETTINGS") }
pub fn ram_label() -> &'static str { t("Оперативная память (RAM)", "Memory (RAM)") }
pub fn java_label() -> &'static str { t("Путь к Java 25", "Java 25 Path") }
pub fn auto_detect() -> &'static str { t("Автопоиск", "Auto") }
pub fn auto_join_label() -> &'static str { t("Сразу подключаться к ru.play.pepeland.net", "Auto-join ru.play.pepeland.net") }
pub fn discord_rpc_label() -> &'static str { t("Discord Rich Presence", "Discord Rich Presence") }
pub fn local_mode_label() -> &'static str { t("Локальный тестовый режим (без входа Microsoft)", "Local test mode (skip Microsoft login)") }
pub fn local_nick_label() -> &'static str { t("Ник для локального теста", "Local test nickname") }
pub fn logs_header() -> &'static str { t("ЛОГИ ЗАПУСКА", "LAUNCH LOGS") }

pub fn not_logged_in() -> &'static str { t("Не выполнен вход", "Not signed in") }
pub fn pass_short_note() -> &'static str {
    t(
        "Для игры нужна лицензия Minecraft Java. Проходку проверяйте на pepeland.net.",
        "Requires a Minecraft Java license. Confirm your pass on pepeland.net.",
    )
}
pub fn device_code_hint() -> &'static str {
    t("Введите код на microsoft.com/link (скопирован):", "Enter code at microsoft.com/link (copied):")
}
pub fn copy_code() -> &'static str { t("Скопировать", "Copy") }
pub fn open_link() -> &'static str { t("Открыть сайт", "Open site") }
pub fn cancel_login() -> &'static str { t("Отмена", "Cancel") }
