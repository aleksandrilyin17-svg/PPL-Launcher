using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Media.Imaging;

namespace PplLauncher
{
    /// <summary>
    /// Manages standalone single-EXE bootstrap configuration, chosen DataDir resolution,
    /// and extraction of embedded assets/models/mrpack into the user's selected folder
    /// so PPL-Launcher.exe can live anywhere without any companion folder.
    /// </summary>
    public static class LauncherBootstrap
    {
        public const string ResBundleZip = "PplLauncher.bundle.zip";
        public const string ResPackMrpack = "PplLauncher.pack.mrpack";
        public const string ResLogoPng = "PplLauncher.logo.png";

        private static readonly object Sync = new object();
        private static bool initialized;
        private static bool setupCompleted;
        private static string configuredDataDir = "";
        private static string installedBundleSig = "";
        private static string cachedEmbeddedSig = "";
        private static string cachedEmbeddedPackSha256 = "";
        private static string savedLang = "ru";
        private static bool devFallbackMode;

        public static string BootstrapConfigDir
        {
            get
            {
                return Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                    "PPL-Launcher"
                );
            }
        }

        public static string BootstrapConfigPath
        {
            get { return Path.Combine(BootstrapConfigDir, "bootstrap.json"); }
        }

        public static string DefaultDataDir
        {
            get
            {
                return Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
                    "PPL-Launcher"
                );
            }
        }

        public static string DocumentsDataDir
        {
            get
            {
                return Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments),
                    "PPL-Launcher"
                );
            }
        }

        public static string ExeBaseDir
        {
            get { return AppDomain.CurrentDomain.BaseDirectory.TrimEnd('\\'); }
        }

        public static bool IsSetupCompleted
        {
            get
            {
                EnsureInitialized();
                return setupCompleted;
            }
        }

        public static string SavedLanguage
        {
            get
            {
                EnsureInitialized();
                return string.IsNullOrEmpty(savedLang) ? "ru" : savedLang;
            }
        }

        public static string DataDir
        {
            get
            {
                EnsureInitialized();
                string dir = !string.IsNullOrWhiteSpace(configuredDataDir) ? configuredDataDir : DefaultDataDir;
                try
                {
                    if (!Directory.Exists(dir)) Directory.CreateDirectory(dir);
                }
                catch { }
                return dir;
            }
        }

        /// <summary>
        /// Root directory containing assets/, models/, pack/, and instance/.
        /// In standalone mode this equals DataDir so zero files are ever created next to the .exe.
        /// In headless self-test/dev mode (before setup), falls back to ExeBaseDir if local assets exist.
        /// </summary>
        public static string ContentDir
        {
            get
            {
                EnsureInitialized();
                if (devFallbackMode)
                {
                    return ExeBaseDir;
                }
                return DataDir;
            }
        }

        public static void Initialize(bool allowDevFallback)
        {
            lock (Sync)
            {
                initialized = true;
                setupCompleted = false;
                configuredDataDir = "";
                installedBundleSig = "";
                savedLang = "ru";
                devFallbackMode = false;

                try
                {
                    if (File.Exists(BootstrapConfigPath))
                    {
                        string json = File.ReadAllText(BootstrapConfigPath, Encoding.UTF8);
                        IDictionary<string, object> d = JsonUtil.ParseDict(json);
                        if (d != null)
                        {
                            string dir = JsonUtil.GetStr(d, "dataDir", "").Trim();
                            bool done = JsonUtil.GetBool(d, "setupCompleted", false);
                            string sig = JsonUtil.GetStr(d, "bundleSignature", "").Trim();
                            string lang = JsonUtil.GetStr(d, "lang", "ru").Trim();

                            if (!string.IsNullOrWhiteSpace(dir))
                            {
                                configuredDataDir = NormalizeDirectoryPath(dir);
                            }
                            setupCompleted = done && !string.IsNullOrWhiteSpace(configuredDataDir);
                            installedBundleSig = sig;
                            savedLang = (lang == "en") ? "en" : "ru";
                        }
                    }
                }
                catch { }

                if (!setupCompleted && allowDevFallback && HasLocalLooseAssets(ExeBaseDir))
                {
                    devFallbackMode = true;
                }
            }
        }

        private static void EnsureInitialized()
        {
            if (!initialized)
            {
                Initialize(false);
            }
        }

        public static bool HasEmbeddedBundle()
        {
            Assembly asm = Assembly.GetExecutingAssembly();
            return asm.GetManifestResourceInfo(ResBundleZip) != null;
        }

        public static bool HasEmbeddedPack()
        {
            Assembly asm = Assembly.GetExecutingAssembly();
            return asm.GetManifestResourceInfo(ResPackMrpack) != null;
        }

        public static string GetEmbeddedBundleSignature()
        {
            if (!string.IsNullOrEmpty(cachedEmbeddedSig)) return cachedEmbeddedSig;
            try
            {
                Assembly asm = Assembly.GetExecutingAssembly();
                string bundleHash = ComputeEmbeddedResourceSha256(asm, ResBundleZip);
                string packHash = ComputeEmbeddedResourceSha256(asm, ResPackMrpack);
                string dllHash = ComputeEmbeddedResourceSha256(asm, NativeCore.EmbeddedDllResource);
                cachedEmbeddedPackSha256 = packHash;

                if (!string.IsNullOrEmpty(bundleHash) || !string.IsNullOrEmpty(packHash))
                {
                    string b16 = bundleHash.Length >= 16 ? bundleHash.Substring(0, 16) : bundleHash;
                    string p16 = packHash.Length >= 16 ? packHash.Substring(0, 16) : packHash;
                    string d12 = dllHash.Length >= 12 ? dllHash.Substring(0, 12) : dllHash;
                    cachedEmbeddedSig = "emb2:" + b16 + ":" + p16 + ":" + d12;
                    return cachedEmbeddedSig;
                }
            }
            catch { }
            return "loose:v2";
        }

        private static string ComputeEmbeddedResourceSha256(Assembly asm, string resourceName)
        {
            try
            {
                using (Stream s = asm.GetManifestResourceStream(resourceName))
                {
                    if (s == null) return "";
                    using (System.Security.Cryptography.SHA256 sha = System.Security.Cryptography.SHA256.Create())
                    {
                        byte[] hash = sha.ComputeHash(s);
                        StringBuilder sb = new StringBuilder(64);
                        for (int i = 0; i < hash.Length; i++) sb.Append(hash[i].ToString("x2"));
                        return sb.ToString();
                    }
                }
            }
            catch
            {
                return "";
            }
        }

        public static bool NeedsFirstRunSetup()
        {
            EnsureInitialized();
            if (!setupCompleted || string.IsNullOrWhiteSpace(configuredDataDir))
            {
                return true;
            }
            if (!Directory.Exists(configuredDataDir))
            {
                return true;
            }
            return false;
        }

        public static bool NeedsBundleRefresh()
        {
            EnsureInitialized();
            if (NeedsFirstRunSetup()) return true;

            string dir = configuredDataDir;
            bool hasLogo = File.Exists(Path.Combine(dir, "assets", "pepe_mark_64.png"));
            bool hasModels = Directory.Exists(Path.Combine(dir, "models"))
                && Directory.GetFiles(Path.Combine(dir, "models"), "*.bbmodel").Length >= 15;
            bool hasPack = Directory.Exists(Path.Combine(dir, "pack"))
                && Directory.GetFiles(Path.Combine(dir, "pack"), "*.mrpack").Length > 0;

            if (!hasLogo || !hasModels)
            {
                return HasEmbeddedBundle() || HasLocalLooseAssets(ExeBaseDir);
            }
            if (!hasPack && (HasEmbeddedPack() || File.Exists(Path.Combine(ExeBaseDir, "pack", "PPL-26.3-fabric.mrpack"))))
            {
                return true;
            }

            string currentSig = GetEmbeddedBundleSignature();
            if (HasEmbeddedBundle() && !string.Equals(installedBundleSig, currentSig, StringComparison.Ordinal))
            {
                return true;
            }

            return false;
        }

        public static bool HasLocalLooseAssets(string baseDir)
        {
            if (string.IsNullOrWhiteSpace(baseDir)) return false;
            return File.Exists(Path.Combine(baseDir, "assets", "pepe_mark_64.png"))
                && Directory.Exists(Path.Combine(baseDir, "models"));
        }

        public static string NormalizeDirectoryPath(string rawPath)
        {
            if (string.IsNullOrWhiteSpace(rawPath)) return "";
            string trimmed = rawPath.Trim().Trim('"');
            try
            {
                string full = Path.GetFullPath(trimmed);
                if (full.Length > 3) full = full.TrimEnd('\\', '/');
                return full;
            }
            catch
            {
                return trimmed;
            }
        }

        public static bool ValidateTargetDirectory(string rawPath, out string normalizedPath, out string errorMessage)
        {
            normalizedPath = NormalizeDirectoryPath(rawPath);
            errorMessage = "";

            if (string.IsNullOrWhiteSpace(normalizedPath))
            {
                errorMessage = Lang.T("Укажите папку для хранения данных лаунчера.", "Please select a folder for launcher data.");
                return false;
            }

            try
            {
                if (!Path.IsPathRooted(normalizedPath))
                {
                    errorMessage = Lang.T("Путь должен быть абсолютным (например, C:\\Users\\...\\PPL-Launcher).", "Path must be absolute (e.g. C:\\Users\\...\\PPL-Launcher).");
                    return false;
                }

                string root = Path.GetPathRoot(normalizedPath);
                if (string.Equals(normalizedPath.TrimEnd('\\'), root.TrimEnd('\\'), StringComparison.OrdinalIgnoreCase))
                {
                    errorMessage = Lang.T("Нельзя выбрать корень диска — создайте подпапку, например " + root + "PPL-Launcher.", "Cannot use the drive root directly — pick a subfolder such as " + root + "PPL-Launcher.");
                    return false;
                }

                string desktop = Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
                if (!string.IsNullOrEmpty(desktop)
                    && string.Equals(normalizedPath.TrimEnd('\\'), desktop.TrimEnd('\\'), StringComparison.OrdinalIgnoreCase))
                {
                    errorMessage = Lang.T("Не выбирайте сам Рабочий стол — выберите отдельную папку (например, AppData\\Roaming\\PPL-Launcher).", "Do not select the Desktop itself — choose a dedicated folder (e.g. AppData\\Roaming\\PPL-Launcher).");
                    return false;
                }

                if (File.Exists(normalizedPath))
                {
                    errorMessage = Lang.T("По указанному пути находится файл, а не папка.", "A file already exists at this path.");
                    return false;
                }
            }
            catch (Exception ex)
            {
                errorMessage = Lang.T("Некорректный путь: ", "Invalid path: ") + ex.Message;
                return false;
            }

            return true;
        }

        public static long GetFreeDiskBytes(string dirPath)
        {
            try
            {
                string norm = NormalizeDirectoryPath(dirPath);
                if (string.IsNullOrEmpty(norm)) return -1;
                string root = Path.GetPathRoot(norm);
                if (string.IsNullOrEmpty(root)) return -1;
                DriveInfo di = new DriveInfo(root);
                if (di.IsReady) return di.AvailableFreeSpace;
            }
            catch { }
            return -1;
        }

        public static Task InstallOrUpdateDataDirAsync(
            string targetDir,
            string langCode,
            bool migrateSettingsFromPrevious,
            Action<int, string> onProgress)
        {
            return Task.Run(delegate
            {
                Action<int, string> report = onProgress ?? delegate(int p, string m) { };
                string normDir;
                string err;
                if (!ValidateTargetDirectory(targetDir, out normDir, out err))
                {
                    throw new ArgumentException(err);
                }

                string previousDir = configuredDataDir;
                if (string.IsNullOrWhiteSpace(previousDir))
                {
                    previousDir = DefaultDataDir;
                }

                report(3, Lang.T("Проверка прав записи в папку...", "Checking folder write permissions..."));
                Directory.CreateDirectory(normDir);
                string probe = Path.Combine(normDir, ".ppl_write_test_" + Guid.NewGuid().ToString("N"));
                try
                {
                    File.WriteAllText(probe, "ok", Encoding.ASCII);
                }
                finally
                {
                    try { if (File.Exists(probe)) File.Delete(probe); } catch { }
                }

                // Optionally carry over existing settings.json & auth.dat when switching to a new folder
                if (migrateSettingsFromPrevious
                    && !string.IsNullOrWhiteSpace(previousDir)
                    && !string.Equals(previousDir, normDir, StringComparison.OrdinalIgnoreCase)
                    && Directory.Exists(previousDir))
                {
                    report(6, Lang.T("Перенос настроек и аккаунта...", "Migrating settings and account..."));
                    CopyIfSourceExistsAndDestMissing(Path.Combine(previousDir, "settings.json"), Path.Combine(normDir, "settings.json"));
                    CopyIfSourceExistsAndDestMissing(Path.Combine(previousDir, "auth.dat"), Path.Combine(normDir, "auth.dat"));
                }

                Assembly asm = Assembly.GetExecutingAssembly();

                // 1. Extract assets/ and models/ (progress 10% -> 45%)
                Stream bundleStream = asm.GetManifestResourceStream(ResBundleZip);
                if (bundleStream != null)
                {
                    using (bundleStream)
                    using (ZipArchive zip = new ZipArchive(bundleStream, ZipArchiveMode.Read))
                    {
                        List<ZipArchiveEntry> entries = new List<ZipArchiveEntry>();
                        foreach (ZipArchiveEntry e in zip.Entries)
                        {
                            if (!string.IsNullOrEmpty(e.Name) && !e.FullName.EndsWith("/") && !e.FullName.EndsWith("\\"))
                            {
                                entries.Add(e);
                            }
                        }

                        for (int i = 0; i < entries.Count; i++)
                        {
                            ZipArchiveEntry entry = entries[i];
                            string dst = SafeCombineUnderRoot(normDir, entry.FullName);
                            string parent = Path.GetDirectoryName(dst);
                            if (!string.IsNullOrEmpty(parent) && !Directory.Exists(parent))
                            {
                                Directory.CreateDirectory(parent);
                            }
                            ExtractZipEntryAtomically(entry, dst);
                            int pct = 10 + (int)((i + 1) * 35.0 / Math.Max(1, entries.Count));
                            report(pct, Lang.T("Распаковка ресурсов: ", "Extracting assets: ") + entry.Name);
                        }
                    }
                }
                else if (HasLocalLooseAssets(ExeBaseDir)
                    && !string.Equals(ExeBaseDir, normDir, StringComparison.OrdinalIgnoreCase))
                {
                    report(15, Lang.T("Копирование ресурсов и 3D-моделей...", "Copying assets and 3D models..."));
                    CopyDirectoryTree(Path.Combine(ExeBaseDir, "assets"), Path.Combine(normDir, "assets"));
                    report(30, Lang.T("Копирование 3D-моделей...", "Copying 3D models..."));
                    CopyDirectoryTree(Path.Combine(ExeBaseDir, "models"), Path.Combine(normDir, "models"));
                }

                // 2. Extract pack/PPL-26.3-fabric.mrpack (progress 45% -> 94%)
                string packDstDir = Path.Combine(normDir, "pack");
                Directory.CreateDirectory(packDstDir);
                string packDstPath = Path.Combine(packDstDir, "PPL-26.3-fabric.mrpack");

                Stream packStream = asm.GetManifestResourceStream(ResPackMrpack);
                if (packStream != null)
                {
                    using (packStream)
                    {
                        bool alreadyUpToDate = false;
                        try
                        {
                            if (File.Exists(packDstPath))
                            {
                                FileInfo fi = new FileInfo(packDstPath);
                                if (fi.Length == packStream.Length && fi.Length > 1024 * 1024)
                                {
                                    GetEmbeddedBundleSignature();
                                    string expectedSha = cachedEmbeddedPackSha256;
                                    if (!string.IsNullOrEmpty(expectedSha))
                                    {
                                        string existingSha = NativeCore.Sha256FileHex(packDstPath);
                                        if (string.Equals(existingSha, expectedSha, StringComparison.OrdinalIgnoreCase))
                                        {
                                            alreadyUpToDate = true;
                                        }
                                    }
                                }
                            }
                        }
                        catch { }

                        if (!alreadyUpToDate)
                        {
                            CopyStreamAtomicallyWithProgress(packStream, packDstPath, 45, 94, report);
                        }
                        else
                        {
                            report(94, Lang.T("Сборка PPL-26.3-fabric.mrpack уже актуальна", "PPL-26.3-fabric.mrpack already up to date"));
                        }
                    }
                }
                else
                {
                    string loosePack = Path.Combine(ExeBaseDir, "pack", "PPL-26.3-fabric.mrpack");
                    if (File.Exists(loosePack) && !string.Equals(Path.GetFullPath(loosePack), Path.GetFullPath(packDstPath), StringComparison.OrdinalIgnoreCase))
                    {
                        using (FileStream fs = File.OpenRead(loosePack))
                        {
                            CopyStreamAtomicallyWithProgress(fs, packDstPath, 45, 94, report);
                        }
                    }
                }

                // 2.5. If an existing instance is already installed, keep bundled ppl-theme mod and music READMEs in sync
                if (File.Exists(packDstPath))
                {
                    report(95, Lang.T("Обновление модуля синхронизации PPL Theme...", "Syncing PPL Theme mod..."));
                    SyncBundledPplThemeIntoInstance(packDstPath, Path.Combine(normDir, "instance"));
                }

                // 3. Save bootstrap pointer and default settings
                report(96, Lang.T("Сохранение конфигурации...", "Saving configuration..."));
                string cleanLang = (langCode == "en") ? "en" : "ru";
                string sig = GetEmbeddedBundleSignature();

                lock (Sync)
                {
                    configuredDataDir = normDir;
                    setupCompleted = true;
                    installedBundleSig = sig;
                    savedLang = cleanLang;
                    devFallbackMode = false;
                    initialized = true;
                }

                SaveBootstrapConfig(normDir, sig, cleanLang);

                // Ensure settings.json reflects selected language on fresh install
                string settingsPath = Path.Combine(normDir, "settings.json");
                if (!File.Exists(settingsPath))
                {
                    LauncherConfig cfg = new LauncherConfig();
                    cfg.Lang = cleanLang;
                    cfg.JavaPath = GameLauncher.DetectJava25();
                    cfg.Save();
                }
                else
                {
                    LauncherConfig existing = LauncherConfig.Load();
                    if (existing != null && existing.Lang != cleanLang)
                    {
                        existing.Lang = cleanLang;
                        existing.Save();
                    }
                }

                report(100, Lang.T("Готово!", "Done!"));
            });
        }

        public static void SyncBundledPplThemeIntoInstance(string mrpackPath, string instanceDir)
        {
            try
            {
                if (string.IsNullOrWhiteSpace(mrpackPath) || !File.Exists(mrpackPath)) return;
                if (string.IsNullOrWhiteSpace(instanceDir) || !Directory.Exists(Path.Combine(instanceDir, "mods"))) return;

                using (ZipArchive zip = ZipFile.OpenRead(mrpackPath))
                {
                    foreach (ZipArchiveEntry entry in zip.Entries)
                    {
                        if (string.IsNullOrEmpty(entry.Name) || entry.FullName.EndsWith("/") || entry.FullName.EndsWith("\\")) continue;
                        string norm = entry.FullName.Replace('\\', '/');
                        string rel = null;
                        if (norm.StartsWith("overrides/", StringComparison.OrdinalIgnoreCase))
                        {
                            rel = norm.Substring("overrides/".Length);
                        }
                        else if (norm.StartsWith("client-overrides/", StringComparison.OrdinalIgnoreCase))
                        {
                            rel = norm.Substring("client-overrides/".Length);
                        }
                        if (string.IsNullOrEmpty(rel)) continue;

                        bool isThemeMod = rel.StartsWith("mods/ppl-theme-", StringComparison.OrdinalIgnoreCase)
                            && rel.EndsWith(".jar", StringComparison.OrdinalIgnoreCase);
                        bool isMusicReadme = string.Equals(rel, "ppl-music/README.txt", StringComparison.OrdinalIgnoreCase)
                            || string.Equals(rel, "resourcepacks/PPL-Music/README_POTOP.txt", StringComparison.OrdinalIgnoreCase);

                        if (!isThemeMod && !isMusicReadme) continue;

                        string dst = SafeCombineUnderRoot(instanceDir, rel);
                        string parent = Path.GetDirectoryName(dst);
                        if (!string.IsNullOrEmpty(parent) && !Directory.Exists(parent))
                        {
                            Directory.CreateDirectory(parent);
                        }

                        byte[] entryBytes;
                        using (MemoryStream ms = new MemoryStream())
                        using (Stream es = entry.Open())
                        {
                            es.CopyTo(ms);
                            entryBytes = ms.ToArray();
                        }

                        bool needsCopy = !File.Exists(dst);
                        if (!needsCopy)
                        {
                            try
                            {
                                FileInfo fi = new FileInfo(dst);
                                if (fi.Length != entryBytes.Length)
                                {
                                    needsCopy = true;
                                }
                                else
                                {
                                    string expectedSha = NativeCore.Sha256BytesHex(entryBytes);
                                    string existingSha = NativeCore.Sha256FileHex(dst);
                                    if (!string.Equals(expectedSha, existingSha, StringComparison.OrdinalIgnoreCase))
                                    {
                                        needsCopy = true;
                                    }
                                }
                            }
                            catch { needsCopy = true; }
                        }

                        if (needsCopy)
                        {
                            string tmp = dst + ".tmp." + Guid.NewGuid().ToString("N");
                            try
                            {
                                File.WriteAllBytes(tmp, entryBytes);
                                MoveIntoPlace(tmp, dst);
                                tmp = null;
                            }
                            catch { }
                            finally
                            {
                                if (!string.IsNullOrEmpty(tmp) && File.Exists(tmp))
                                {
                                    try { File.Delete(tmp); } catch { }
                                }
                            }
                        }
                    }
                }
            }
            catch { }
        }

        public static BitmapImage LoadLogoBitmap()
        {
            // 1. Try extracted assets in ContentDir first
            try
            {
                string filePath = Path.Combine(ContentDir, "assets", "pepe_mark_64.png");
                if (File.Exists(filePath))
                {
                    byte[] bytes = File.ReadAllBytes(filePath);
                    return DecodeBitmapFromBytes(bytes);
                }
            }
            catch { }

            // 2. Fallback to embedded resource so SetupWindow & standalone exe always have the logo
            try
            {
                Assembly asm = Assembly.GetExecutingAssembly();
                using (Stream s = asm.GetManifestResourceStream(ResLogoPng))
                {
                    if (s != null)
                    {
                        using (MemoryStream ms = new MemoryStream())
                        {
                            s.CopyTo(ms);
                            return DecodeBitmapFromBytes(ms.ToArray());
                        }
                    }
                }
            }
            catch { }

            return null;
        }

        private static BitmapImage DecodeBitmapFromBytes(byte[] bytes)
        {
            if (bytes == null || bytes.Length == 0) return null;
            using (MemoryStream ms = new MemoryStream(bytes))
            {
                BitmapImage bi = new BitmapImage();
                bi.BeginInit();
                bi.StreamSource = ms;
                bi.CacheOption = BitmapCacheOption.OnLoad;
                bi.EndInit();
                bi.Freeze();
                return bi;
            }
        }

        private static void SaveBootstrapConfig(string dataDir, string bundleSig, string lang)
        {
            Dictionary<string, object> o = new Dictionary<string, object>();
            o["dataDir"] = dataDir;
            o["setupCompleted"] = true;
            o["bundleSignature"] = bundleSig;
            o["lang"] = lang;

            string target = BootstrapConfigPath;
            string dir = Path.GetDirectoryName(target);
            if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
            {
                Directory.CreateDirectory(dir);
            }

            string tmp = target + ".tmp." + Guid.NewGuid().ToString("N");
            try
            {
                File.WriteAllText(tmp, JsonUtil.Serialize(o), new UTF8Encoding(false));
                MoveIntoPlace(tmp, target);
                tmp = null;
            }
            finally
            {
                if (!string.IsNullOrEmpty(tmp) && File.Exists(tmp))
                {
                    try { File.Delete(tmp); } catch { }
                }
            }
        }

        private static void CopyStreamAtomicallyWithProgress(Stream src, string dst, int startPct, int endPct, Action<int, string> report)
        {
            string tmp = dst + ".tmp." + Guid.NewGuid().ToString("N");
            try
            {
                long totalLen = 0;
                try { totalLen = src.Length; } catch { }
                long copied = 0;
                int lastReported = -1;
                byte[] buf = new byte[131072];

                using (FileStream fs = new FileStream(tmp, FileMode.Create, FileAccess.Write, FileShare.None))
                {
                    int read;
                    while ((read = src.Read(buf, 0, buf.Length)) > 0)
                    {
                        fs.Write(buf, 0, read);
                        copied += read;
                        if (totalLen > 0)
                        {
                            int pct = startPct + (int)(copied * (double)(endPct - startPct) / totalLen);
                            if (pct != lastReported)
                            {
                                lastReported = pct;
                                double mbDone = copied / (1024.0 * 1024.0);
                                double mbTot = totalLen / (1024.0 * 1024.0);
                                report(pct, Lang.T(
                                    "Распаковка сборки PPL (" + mbDone.ToString("0.0") + " / " + mbTot.ToString("0.0") + " МБ)...",
                                    "Extracting PPL modpack (" + mbDone.ToString("0.0") + " / " + mbTot.ToString("0.0") + " MB)..."
                                ));
                            }
                        }
                    }
                }

                MoveIntoPlace(tmp, dst);
                tmp = null;
            }
            finally
            {
                if (!string.IsNullOrEmpty(tmp) && File.Exists(tmp))
                {
                    try { File.Delete(tmp); } catch { }
                }
            }
        }

        private static void ExtractZipEntryAtomically(ZipArchiveEntry entry, string dst)
        {
            string tmp = dst + ".tmp." + Guid.NewGuid().ToString("N");
            try
            {
                entry.ExtractToFile(tmp, true);
                MoveIntoPlace(tmp, dst);
                tmp = null;
            }
            finally
            {
                if (!string.IsNullOrEmpty(tmp) && File.Exists(tmp))
                {
                    try { File.Delete(tmp); } catch { }
                }
            }
        }

        private static void CopyDirectoryTree(string srcDir, string dstDir)
        {
            if (!Directory.Exists(srcDir)) return;
            Directory.CreateDirectory(dstDir);
            foreach (string file in Directory.GetFiles(srcDir))
            {
                string dst = Path.Combine(dstDir, Path.GetFileName(file));
                File.Copy(file, dst, true);
            }
            foreach (string sub in Directory.GetDirectories(srcDir))
            {
                CopyDirectoryTree(sub, Path.Combine(dstDir, Path.GetFileName(sub)));
            }
        }

        private static void CopyIfSourceExistsAndDestMissing(string src, string dst)
        {
            try
            {
                if (File.Exists(src) && !File.Exists(dst))
                {
                    File.Copy(src, dst, false);
                }
            }
            catch { }
        }

        private static void MoveIntoPlace(string tmp, string dst)
        {
            if (File.Exists(dst))
            {
                try
                {
                    File.Replace(tmp, dst, null, true);
                    return;
                }
                catch
                {
                    File.Copy(tmp, dst, true);
                    try { File.Delete(tmp); } catch { }
                    return;
                }
            }
            File.Move(tmp, dst);
        }

        private static string SafeCombineUnderRoot(string rootDir, string relPath)
        {
            string cleanRel = (relPath ?? "").Replace('/', Path.DirectorySeparatorChar).TrimStart(Path.DirectorySeparatorChar);
            if (string.IsNullOrWhiteSpace(cleanRel) || Path.IsPathRooted(cleanRel))
            {
                throw new InvalidOperationException("Blocked invalid bundle path: " + relPath);
            }
            string rootFull = Path.GetFullPath(rootDir);
            if (!rootFull.EndsWith(Path.DirectorySeparatorChar.ToString()))
            {
                rootFull = rootFull + Path.DirectorySeparatorChar;
            }
            string dstFull = Path.GetFullPath(Path.Combine(rootDir, cleanRel));
            if (!dstFull.StartsWith(rootFull, StringComparison.OrdinalIgnoreCase))
            {
                throw new InvalidOperationException("Blocked path traversal in bundle: " + relPath);
            }
            return dstFull;
        }
    }
}
