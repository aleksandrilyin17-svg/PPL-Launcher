namespace PplLauncher
{
    public static class Lang
    {
        public static bool IsRu = true;

        public static string T(string ru, string en)
        {
            return IsRu ? ru : en;
        }

        public static string WindowTitle { get { return T("PPL Лаунчер", "PPL Launcher"); } }
        public static string TabPlay { get { return T("Играть", "Play"); } }
        public static string TabWardrobe { get { return T("Гардероб", "Wardrobe"); } }
        public static string TabShots { get { return T("Снимки", "Shots"); } }
        public static string TabSchematics { get { return T("Схемы", "Schematics"); } }
        public static string TabAdvent { get { return T("Адвент", "Advent"); } }
        public static string TabSettings { get { return T("Настройки", "Settings"); } }

        public static string AccountHeader { get { return T("АККАУНТ И ПРОХОДКА", "ACCOUNT & PASS"); } }
        public static string SignInMs { get { return T("Войти через Microsoft", "Sign in with Microsoft"); } }
        public static string SignOut { get { return T("Выйти", "Sign out"); } }
        public static string CheckPass { get { return T("Проверить", "Check"); } }
        public static string OpenCabinet { get { return T("Открыть pepeland.net", "Open pepeland.net"); } }

        public static string PackInstall { get { return T("Установить / Обновить", "Install / Update"); } }
        public static string PlayBtn { get { return T("ИГРАТЬ", "PLAY"); } }
        public static string PlayOfflineBtn { get { return T("ЗАПУСТИТЬ ЛОКАЛЬНО", "LAUNCH LOCALLY"); } }
        public static string StopBtn { get { return T("СТОП", "STOP"); } }
        public static string StopCompactBtn { get { return T("Стоп", "Stop"); } }

        public static string SettingsHeader { get { return T("ПАРАМЕТРЫ ЗАПУСКА", "LAUNCH SETTINGS"); } }
        public static string RamLabel { get { return T("Оперативная память (RAM)", "Memory (RAM)"); } }
        public static string JavaLabel { get { return T("Путь к Java 25", "Java 25 Path"); } }
        public static string AutoDetect { get { return T("Автопоиск", "Auto"); } }
        public static string AutoJoinLabel { get { return T("Сразу подключаться к ru.play.pepeland.net", "Auto-join ru.play.pepeland.net"); } }
        public static string LocalModeLabel { get { return T("Локальный тестовый режим (без входа Microsoft)", "Local test mode (skip Microsoft login)"); } }
        public static string LocalNickLabel { get { return T("Ник для локального теста", "Local test nickname"); } }
        public static string LogsHeader { get { return T("ЛОГИ ЗАПУСКА", "LAUNCH LOGS"); } }

        public static string NotLoggedIn { get { return T("Не выполнен вход", "Not signed in"); } }
        public static string PassShortNote { get { return T("Для игры нужна лицензия Minecraft Java. Проходку проверяйте на pepeland.net.", "Requires a Minecraft Java license. Confirm your pass on pepeland.net."); } }
        public static string DeviceCodeHint { get { return T("Введите код на microsoft.com/link (скопирован):", "Enter code at microsoft.com/link (copied):"); } }
        public static string CopyCode { get { return T("Скопировать", "Copy"); } }
        public static string OpenLink { get { return T("Открыть сайт", "Open site"); } }
        public static string CancelLogin { get { return T("Отмена", "Cancel"); } }
    }
}
