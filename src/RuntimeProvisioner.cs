using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Net.Http;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace PplLauncher
{
    /// <summary>
    /// Standalone Minecraft + Fabric Loader + Libraries + Assets + Java 25 provisioner.
    /// Eliminates any dependency on ModrinthApp or preinstalled Java 25 on clean Windows 10/11 PCs.
    /// Reuses existing ModrinthApp meta when already present and complete.
    /// </summary>
    public static class RuntimeProvisioner
    {
        private const string MojangManifestUrl = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
        private const string FabricMetaProfileFormat = "https://meta.fabricmc.net/v2/versions/loader/{0}/{1}/profile/json";
        private const string AdoptiumJava25Url = "https://api.adoptium.net/v3/assets/latest/25/hotspot?architecture=x64&image_type=jre&os=windows&vendor=eclipse";
        private const string AzulJava25Url = "https://api.azul.com/metadata/v1/zulu/packages/?java_version=25&os=windows&arch=x64&archive_type=zip&java_package_type=jre&latest=true&release_status=ga&javafx_bundled=false";
        private const string AssetsBaseUrl = "https://resources.download.minecraft.net/";

        private static readonly HttpClient Http = CreateHttpClient();

        private static HttpClient CreateHttpClient()
        {
            NetCompat.ConfigureNetwork();
            HttpClient c = new HttpClient();
            c.Timeout = TimeSpan.FromSeconds(120);
            try { c.DefaultRequestHeaders.TryAddWithoutValidation("User-Agent", "PPL-Launcher/1.0.3"); } catch { }
            return c;
        }

        public static string LauncherMetaDir
        {
            get { return Path.Combine(LauncherBootstrap.ContentDir, "meta"); }
        }

        public static string LauncherJavaDir
        {
            get { return Path.Combine(LauncherBootstrap.ContentDir, "runtime", "java25"); }
        }

        /// <summary>
        /// Checks whether a meta directory (ModrinthApp/meta or DataDir/meta) already has
        /// the version JSON, client JAR, and all Windows x64 libraries present.
        /// </summary>
        public static bool IsMetaCompleteForVersion(string metaDir, string verId)
        {
            if (string.IsNullOrEmpty(metaDir) || string.IsNullOrEmpty(verId)) return false;
            try
            {
                string verDir = Path.Combine(metaDir, "versions", verId);
                string verJson = Path.Combine(verDir, verId + ".json");
                string verJar = Path.Combine(verDir, verId + ".jar");
                if (!File.Exists(verJson) || !File.Exists(verJar)) return false;
                if (new FileInfo(verJar).Length < 1024 * 1024) return false;

                IDictionary<string, object> verObj = JsonUtil.ParseDict(File.ReadAllText(verJson, Encoding.UTF8));
                if (verObj == null) return false;

                string libsRoot = Path.Combine(metaDir, "libraries");
                IList libs = verObj.ContainsKey("libraries") ? JsonUtil.AsList(verObj["libraries"]) : null;
                if (libs == null || libs.Count < 30) return false;

                for (int i = 0; i < libs.Count; i++)
                {
                    IDictionary<string, object> lib = JsonUtil.AsDict(libs[i]);
                    if (lib == null) continue;
                    if (lib.ContainsKey("include_in_classpath") && !JsonUtil.GetBool(lib, "include_in_classpath", true)) continue;
                    if (!GameLauncher.IsRuleAllowedWindowsX64(lib)) continue;

                    string name = JsonUtil.GetStr(lib, "name", "");
                    string rel = GameLauncher.ResolveLibraryRelativePath(lib, name);
                    if (string.IsNullOrEmpty(rel)) continue;
                    if (GameLauncher.IsDisallowedWindowsNativeArch(name) || GameLauncher.IsDisallowedWindowsNativeArch(rel)) continue;

                    string full = Path.Combine(libsRoot, rel.Replace('/', Path.DirectorySeparatorChar));
                    if (!File.Exists(full) || new FileInfo(full).Length <= 0) return false;
                }

                // Check asset index exists and spot-check assets
                string assetIndexId = "34";
                if (verObj.ContainsKey("assetIndex"))
                {
                    IDictionary<string, object> ai = JsonUtil.AsDict(verObj["assetIndex"]);
                    string id = JsonUtil.GetStr(ai, "id", "");
                    if (!string.IsNullOrEmpty(id)) assetIndexId = id;
                }
                string idxPath = Path.Combine(metaDir, "assets", "indexes", assetIndexId + ".json");
                if (!File.Exists(idxPath)) return false;

                // Fast verification of asset objects count/presence
                IDictionary<string, object> idxObj = JsonUtil.ParseDict(File.ReadAllText(idxPath, Encoding.UTF8));
                if (idxObj == null || !idxObj.ContainsKey("objects")) return false;
                IDictionary<string, object> objects = JsonUtil.AsDict(idxObj["objects"]);
                if (objects == null || objects.Count == 0) return false;

                string objectsRoot = Path.Combine(metaDir, "assets", "objects");
                List<long> assetSizes = new List<long>(objects.Count);
                List<string> assetPaths = new List<string>(objects.Count);
                foreach (KeyValuePair<string, object> kv in objects)
                {
                    IDictionary<string, object> item = JsonUtil.AsDict(kv.Value);
                    string hash = JsonUtil.GetStr(item, "hash", "");
                    long sz = JsonUtil.GetLong(item, "size", 0);
                    if (hash.Length < 4) continue;
                    assetSizes.Add(sz);
                    assetPaths.Add(Path.Combine(objectsRoot, hash.Substring(0, 2), hash));
                }
                bool[] okFlags = NativeCore.VerifySizeBatch(assetSizes, assetPaths);
                for (int i = 0; i < okFlags.Length; i++)
                {
                    if (!okFlags[i]) return false;
                }

                return true;
            }
            catch
            {
                return false;
            }
        }

        public static string FindInstalledLauncherJava25()
        {
            string root = LauncherJavaDir;
            if (!Directory.Exists(root)) return null;
            string direct = Path.Combine(root, "bin", "javaw.exe");
            if (File.Exists(direct)) return direct;
            try
            {
                string[] dirs = Directory.GetDirectories(root);
                Array.Sort(dirs, StringComparer.OrdinalIgnoreCase);
                for (int i = dirs.Length - 1; i >= 0; i--)
                {
                    string cand = Path.Combine(dirs[i], "bin", "javaw.exe");
                    if (File.Exists(cand)) return cand;
                }
            }
            catch { }
            return null;
        }

        public static bool NeedsRuntimeProvision(LauncherConfig cfg)
        {
            string javaExe = (cfg != null && !string.IsNullOrWhiteSpace(cfg.JavaPath)) ? cfg.JavaPath.Trim() : "";
            if (string.IsNullOrEmpty(javaExe) || !File.Exists(javaExe))
            {
                string detected = GameLauncher.DetectJava25();
                if (string.IsNullOrEmpty(detected) || !File.Exists(detected))
                {
                    return true;
                }
            }

            string mcVer, fabricVer;
            ResolveTargetVersions(out mcVer, out fabricVer);
            string verId = mcVer + "-" + fabricVer;

            if (IsMetaCompleteForVersion(GameLauncher.ModrinthMetaDir, verId)) return false;
            if (IsMetaCompleteForVersion(LauncherMetaDir, verId)) return false;
            return true;
        }

        public static void ResolveTargetVersions(out string mcVersion, out string fabricLoaderVersion)
        {
            mcVersion = "26.3";
            fabricLoaderVersion = "0.20.1";
            try
            {
                string mrp = PackInstaller.FindMrpackPath();
                string combined = PackInstaller.ReadPackFabricVersionId(mrp);
                if (!string.IsNullOrEmpty(combined))
                {
                    int dash = combined.IndexOf('-');
                    if (dash > 0 && dash + 1 < combined.Length)
                    {
                        mcVersion = combined.Substring(0, dash);
                        fabricLoaderVersion = combined.Substring(dash + 1);
                    }
                }
            }
            catch { }
        }

        /// <summary>
        /// Ensures Java 25, Minecraft client JAR, Fabric Loader profile, all Windows x64 libraries,
        /// log4j config, and game assets are installed and verified locally.
        /// </summary>
        public static Task EnsureRuntimeReadyAsync(
            LauncherConfig cfg,
            Action<int, string> onProgress,
            Action<string> onLog)
        {
            return Task.Run(delegate
            {
                EnsureRuntimeReadyCoreAsync(cfg, onProgress, onLog).GetAwaiter().GetResult();
            });
        }

        private static async Task EnsureRuntimeReadyCoreAsync(
            LauncherConfig cfg,
            Action<int, string> onProgress,
            Action<string> onLog)
        {
            Action<int, string> report = onProgress ?? delegate(int p, string m) { };
            Action<string> log = onLog ?? delegate(string m) { };

            // 1. Ensure Java 25 exists (0% -> 28%)
            string javaExe = (cfg != null && !string.IsNullOrWhiteSpace(cfg.JavaPath)) ? cfg.JavaPath.Trim() : "";
            if (string.IsNullOrEmpty(javaExe) || !File.Exists(javaExe))
            {
                string detected = GameLauncher.DetectJava25();
                if (!string.IsNullOrEmpty(detected) && File.Exists(detected))
                {
                    javaExe = detected;
                    if (cfg != null)
                    {
                        cfg.JavaPath = javaExe;
                        cfg.Save();
                    }
                }
                else
                {
                    report(2, Lang.T("Java 25 не найдена — скачиваем автоматически...", "Java 25 not found — downloading automatically..."));
                    log("[Runtime] Java 25 not found on PC. Downloading standalone Java 25 JRE...");
                    javaExe = await DownloadAndInstallJava25Async(report, log).ConfigureAwait(false);
                    if (cfg != null)
                    {
                        cfg.JavaPath = javaExe;
                        cfg.Save();
                    }
                    log("[Runtime] Installed Java 25: " + javaExe);
                }
            }

            // 2. Check if ModrinthApp or LauncherMetaDir already has complete MC + Fabric meta
            string mcVer, fabricVer;
            ResolveTargetVersions(out mcVer, out fabricVer);
            string verId = mcVer + "-" + fabricVer;

            if (IsMetaCompleteForVersion(GameLauncher.ModrinthMetaDir, verId))
            {
                log("[Runtime] Using existing complete ModrinthApp meta (" + verId + ").");
                report(100, Lang.T("Компоненты Minecraft готовы", "Minecraft runtime ready"));
                return;
            }
            if (IsMetaCompleteForVersion(LauncherMetaDir, verId))
            {
                log("[Runtime] Using existing complete PPL-Launcher meta (" + verId + ").");
                report(100, Lang.T("Компоненты Minecraft готовы", "Minecraft runtime ready"));
                return;
            }

            string metaDir = LauncherMetaDir;
            Directory.CreateDirectory(metaDir);
            string verDir = Path.Combine(metaDir, "versions", verId);
            Directory.CreateDirectory(verDir);
            string verJsonPath = Path.Combine(verDir, verId + ".json");
            string verJarPath = Path.Combine(verDir, verId + ".jar");

            // 3. Build merged Minecraft + Fabric version JSON (28% -> 34%)
            report(29, Lang.T("Загрузка метаданных Minecraft " + mcVer + " + Fabric...", "Fetching Minecraft " + mcVer + " + Fabric metadata..."));
            IDictionary<string, object> mergedVer = null;
            if (File.Exists(verJsonPath))
            {
                try
                {
                    IDictionary<string, object> existing = JsonUtil.ParseDict(File.ReadAllText(verJsonPath, Encoding.UTF8));
                    if (existing != null && existing.ContainsKey("libraries") && existing.ContainsKey("downloads") && existing.ContainsKey("assetIndex"))
                    {
                        mergedVer = existing;
                    }
                }
                catch { }
            }

            if (mergedVer == null)
            {
                log("[Runtime] Fetching Mojang " + mcVer + " + Fabric " + fabricVer + " profiles...");
                mergedVer = await FetchAndMergeVersionJsonAsync(mcVer, fabricVer, verId).ConfigureAwait(false);
                WriteTextAtomically(verJsonPath, JsonUtil.Serialize(mergedVer));
                log("[Runtime] Saved version metadata: " + verJsonPath);
            }

            // 4. Download client JAR & log4j XML (34% -> 46%)
            IDictionary<string, object> downloads = mergedVer.ContainsKey("downloads") ? JsonUtil.AsDict(mergedVer["downloads"]) : null;
            IDictionary<string, object> clientDl = (downloads != null && downloads.ContainsKey("client")) ? JsonUtil.AsDict(downloads["client"]) : null;
            string clientUrl = JsonUtil.GetStr(clientDl, "url", "");
            string clientSha1 = JsonUtil.GetStr(clientDl, "sha1", "").ToLowerInvariant();
            if (string.IsNullOrEmpty(clientUrl))
            {
                throw new Exception(Lang.T("Не найден URL клиента Minecraft " + mcVer, "Minecraft " + mcVer + " client URL not found"));
            }

            bool clientOk = File.Exists(verJarPath) && (string.IsNullOrEmpty(clientSha1) || string.Equals(NativeCore.Sha1FileHex(verJarPath), clientSha1, StringComparison.OrdinalIgnoreCase));
            if (!clientOk)
            {
                report(35, Lang.T("Скачивание клиента Minecraft " + mcVer + "...", "Downloading Minecraft " + mcVer + " client..."));
                log("[Runtime] Downloading client jar: " + clientUrl);
                await DownloadFileWithSha1Async(clientUrl, verJarPath, clientSha1, 256L * 1024L * 1024L).ConfigureAwait(false);
            }

            // Log4j XML config
            if (mergedVer.ContainsKey("logging"))
            {
                IDictionary<string, object> logging = JsonUtil.AsDict(mergedVer["logging"]);
                IDictionary<string, object> logClient = (logging != null && logging.ContainsKey("client")) ? JsonUtil.AsDict(logging["client"]) : null;
                IDictionary<string, object> logFile = (logClient != null && logClient.ContainsKey("file")) ? JsonUtil.AsDict(logClient["file"]) : null;
                string logId = JsonUtil.GetStr(logFile, "id", "");
                string logUrl = JsonUtil.GetStr(logFile, "url", "");
                string logSha1 = JsonUtil.GetStr(logFile, "sha1", "").ToLowerInvariant();
                if (!string.IsNullOrEmpty(logId) && !string.IsNullOrEmpty(logUrl))
                {
                    string logDst = Path.Combine(metaDir, "log_configs", logId);
                    bool logOk = File.Exists(logDst) && (string.IsNullOrEmpty(logSha1) || string.Equals(NativeCore.Sha1FileHex(logDst), logSha1, StringComparison.OrdinalIgnoreCase));
                    if (!logOk)
                    {
                        try { await DownloadFileWithSha1Async(logUrl, logDst, logSha1, 2L * 1024L * 1024L).ConfigureAwait(false); } catch { }
                    }
                }
            }

            // 5. Verify & download all Windows x64 libraries in parallel (46% -> 68%)
            report(46, Lang.T("Проверка библиотек Minecraft и Fabric (Rust)...", "Verifying Minecraft & Fabric libraries (Rust)..."));
            string libsRoot = Path.Combine(metaDir, "libraries");
            Directory.CreateDirectory(libsRoot);

            List<DownloadSpec> libSpecs = CollectWindowsX64LibrarySpecs(mergedVer, libsRoot);
            List<string> libSha1s = new List<string>(libSpecs.Count);
            List<string> libPaths = new List<string>(libSpecs.Count);
            for (int i = 0; i < libSpecs.Count; i++)
            {
                libSha1s.Add(libSpecs[i].Sha1);
                libPaths.Add(libSpecs[i].DestPath);
            }

            bool[] libValid = NativeCore.VerifySha1Batch(libSha1s, libPaths);
            List<DownloadSpec> missingLibs = new List<DownloadSpec>();
            for (int i = 0; i < libSpecs.Count; i++)
            {
                if (!libValid[i]) missingLibs.Add(libSpecs[i]);
            }

            if (missingLibs.Count > 0)
            {
                log("[Runtime] Downloading " + missingLibs.Count + " Minecraft/Fabric libraries...");
                await DownloadBatchParallelAsync(
                    missingLibs,
                    6,
                    47,
                    68,
                    Lang.T("Библиотеки: ", "Libraries: "),
                    report,
                    log
                ).ConfigureAwait(false);
            }

            // 6. Download asset index & missing Minecraft assets (68% -> 99%)
            IDictionary<string, object> assetIndex = mergedVer.ContainsKey("assetIndex") ? JsonUtil.AsDict(mergedVer["assetIndex"]) : null;
            string assetId = JsonUtil.GetStr(assetIndex, "id", "34");
            string assetUrl = JsonUtil.GetStr(assetIndex, "url", "");
            string assetSha1 = JsonUtil.GetStr(assetIndex, "sha1", "").ToLowerInvariant();
            if (!string.IsNullOrEmpty(assetUrl))
            {
                string idxPath = Path.Combine(metaDir, "assets", "indexes", assetId + ".json");
                bool idxOk = File.Exists(idxPath) && (string.IsNullOrEmpty(assetSha1) || string.Equals(NativeCore.Sha1FileHex(idxPath), assetSha1, StringComparison.OrdinalIgnoreCase));
                if (!idxOk)
                {
                    report(69, Lang.T("Загрузка индекса ресурсов Minecraft...", "Downloading Minecraft asset index..."));
                    await DownloadFileWithSha1Async(assetUrl, idxPath, assetSha1, 32L * 1024L * 1024L).ConfigureAwait(false);
                }

                IDictionary<string, object> idxObj = JsonUtil.ParseDict(File.ReadAllText(idxPath, Encoding.UTF8));
                IDictionary<string, object> objects = (idxObj != null && idxObj.ContainsKey("objects")) ? JsonUtil.AsDict(idxObj["objects"]) : null;
                if (objects != null && objects.Count > 0)
                {
                    string objectsRoot = Path.Combine(metaDir, "assets", "objects");
                    string modrinthObjectsRoot = Path.Combine(GameLauncher.ModrinthMetaDir, "assets", "objects");
                    bool hasModrinthObjects = Directory.Exists(modrinthObjectsRoot);

                    List<DownloadSpec> missingAssets = new List<DownloadSpec>();
                    HashSet<string> seenHashes = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

                    foreach (KeyValuePair<string, object> kv in objects)
                    {
                        IDictionary<string, object> item = JsonUtil.AsDict(kv.Value);
                        string hash = JsonUtil.GetStr(item, "hash", "").ToLowerInvariant();
                        long size = JsonUtil.GetLong(item, "size", 0);
                        if (hash.Length < 4 || !seenHashes.Add(hash)) continue;

                        string sub = hash.Substring(0, 2);
                        string dst = Path.Combine(objectsRoot, sub, hash);
                        if (File.Exists(dst))
                        {
                            try
                            {
                                if (size <= 0 || new FileInfo(dst).Length == size) continue;
                            }
                            catch { }
                        }

                        // Reuse from ModrinthApp assets if available locally
                        if (hasModrinthObjects)
                        {
                            string mrSrc = Path.Combine(modrinthObjectsRoot, sub, hash);
                            if (File.Exists(mrSrc))
                            {
                                try
                                {
                                    string parent = Path.GetDirectoryName(dst);
                                    if (!string.IsNullOrEmpty(parent) && !Directory.Exists(parent)) Directory.CreateDirectory(parent);
                                    File.Copy(mrSrc, dst, true);
                                    continue;
                                }
                                catch { }
                            }
                        }

                        string url = AssetsBaseUrl + sub + "/" + hash;
                        missingAssets.Add(new DownloadSpec(hash.Substring(0, 8), url, dst, hash, 64L * 1024L * 1024L));
                    }

                    if (missingAssets.Count > 0)
                    {
                        log("[Runtime] Downloading " + missingAssets.Count + " Minecraft game assets...");
                        await DownloadBatchParallelAsync(
                            missingAssets,
                            10,
                            70,
                            99,
                            Lang.T("Ресурсы игры: ", "Game assets: "),
                            report,
                            log
                        ).ConfigureAwait(false);
                    }
                }
            }

            report(100, Lang.T("Minecraft " + mcVer + " и Java 25 готовы!", "Minecraft " + mcVer + " & Java 25 ready!"));
            log("[Runtime] Standalone Minecraft " + verId + " runtime ready in " + metaDir);
        }

        private static async Task<string> DownloadAndInstallJava25Async(Action<int, string> report, Action<string> log)
        {
            string downloadUrl = null;
            string expectedSha256 = "";
            string pkgName = "Java 25";

            // 1. Try official Adoptium Temurin 25 JRE API (includes SHA-256)
            try
            {
                string json = await Http.GetStringAsync(AdoptiumJava25Url).ConfigureAwait(false);
                IList arr = JsonUtil.AsList(JsonUtil.ParseAny(json));
                if (arr != null && arr.Count > 0)
                {
                    IDictionary<string, object> first = JsonUtil.AsDict(arr[0]);
                    IDictionary<string, object> bin = (first != null && first.ContainsKey("binary")) ? JsonUtil.AsDict(first["binary"]) : null;
                    IDictionary<string, object> pkg = (bin != null && bin.ContainsKey("package")) ? JsonUtil.AsDict(bin["package"]) : null;
                    string link = JsonUtil.GetStr(pkg, "link", "");
                    if (IsAllowedHttpUrl(link))
                    {
                        downloadUrl = link;
                        expectedSha256 = JsonUtil.GetStr(pkg, "checksum", "").ToLowerInvariant();
                        pkgName = JsonUtil.GetStr(pkg, "name", "Temurin 25 JRE");
                    }
                }
            }
            catch (Exception ex)
            {
                log("[Runtime] Adoptium API fallback: " + ex.Message);
            }

            // 2. Fallback: official Azul Zulu 25 JRE API
            if (string.IsNullOrEmpty(downloadUrl))
            {
                try
                {
                    string json = await Http.GetStringAsync(AzulJava25Url).ConfigureAwait(false);
                    IList arr = JsonUtil.AsList(JsonUtil.ParseAny(json));
                    if (arr != null && arr.Count > 0)
                    {
                        IDictionary<string, object> first = JsonUtil.AsDict(arr[0]);
                        string link = JsonUtil.GetStr(first, "download_url", "");
                        if (IsAllowedHttpUrl(link))
                        {
                            downloadUrl = link;
                            pkgName = JsonUtil.GetStr(first, "name", "Zulu 25 JRE");
                        }
                    }
                }
                catch (Exception ex)
                {
                    log("[Runtime] Azul API error: " + ex.Message);
                }
            }

            if (string.IsNullOrEmpty(downloadUrl))
            {
                throw new Exception(Lang.T(
                    "Не удалось получить ссылку на Java 25. Проверьте интернет или установите Java 25 вручную.",
                    "Could not fetch Java 25 download link. Check your internet connection or install Java 25 manually."
                ));
            }

            string javaRoot = LauncherJavaDir;
            Directory.CreateDirectory(javaRoot);
            string tmpZip = Path.Combine(javaRoot, "java25_download_" + Guid.NewGuid().ToString("N") + ".zip");

            try
            {
                log("[Runtime] Downloading " + pkgName + " from " + downloadUrl);
                using (HttpResponseMessage resp = await Http.GetAsync(downloadUrl, HttpCompletionOption.ResponseHeadersRead).ConfigureAwait(false))
                {
                    if (!resp.IsSuccessStatusCode)
                    {
                        throw new Exception("HTTP " + (int)resp.StatusCode + " downloading Java 25");
                    }
                    long totalBytes = resp.Content.Headers.ContentLength ?? 0;
                    const long MaxJavaZipBytes = 350L * 1024L * 1024L;
                    if (totalBytes > MaxJavaZipBytes)
                    {
                        throw new IOException("Java archive exceeds size limit");
                    }

                    using (Stream src = await resp.Content.ReadAsStreamAsync().ConfigureAwait(false))
                    using (FileStream fs = new FileStream(tmpZip, FileMode.Create, FileAccess.Write, FileShare.None, 131072, true))
                    {
                        byte[] buf = new byte[131072];
                        long copied = 0;
                        int lastPct = -1;
                        int read;
                        while ((read = await src.ReadAsync(buf, 0, buf.Length).ConfigureAwait(false)) > 0)
                        {
                            copied += read;
                            if (copied > MaxJavaZipBytes) throw new IOException("Java archive exceeded size limit");
                            await fs.WriteAsync(buf, 0, read).ConfigureAwait(false);
                            if (totalBytes > 0)
                            {
                                int pct = 3 + (int)(copied * 19.0 / totalBytes);
                                if (pct != lastPct)
                                {
                                    lastPct = pct;
                                    double mbDone = copied / (1024.0 * 1024.0);
                                    double mbTot = totalBytes / (1024.0 * 1024.0);
                                    report(pct, Lang.T(
                                        "Скачивание Java 25 (" + mbDone.ToString("0.0") + " / " + mbTot.ToString("0.0") + " МБ)...",
                                        "Downloading Java 25 (" + mbDone.ToString("0.0") + " / " + mbTot.ToString("0.0") + " MB)..."
                                    ));
                                }
                            }
                        }
                    }
                }

                if (!string.IsNullOrEmpty(expectedSha256))
                {
                    report(23, Lang.T("Проверка SHA-256 архива Java 25 (Rust)...", "Verifying Java 25 SHA-256 (Rust)..."));
                    string actualSha256 = NativeCore.Sha256FileHex(tmpZip);
                    if (!string.Equals(actualSha256, expectedSha256, StringComparison.OrdinalIgnoreCase))
                    {
                        throw new Exception(Lang.T("Контрольная сумма Java 25 не совпала.", "Java 25 SHA-256 checksum mismatch."));
                    }
                }

                report(24, Lang.T("Распаковка Java 25...", "Extracting Java 25..."));
                using (ZipArchive zip = ZipFile.OpenRead(tmpZip))
                {
                    int totalEntries = Math.Max(1, zip.Entries.Count);
                    int idx = 0;
                    foreach (ZipArchiveEntry e in zip.Entries)
                    {
                        idx++;
                        if (string.IsNullOrEmpty(e.Name) || e.FullName.EndsWith("/") || e.FullName.EndsWith("\\")) continue;
                        string dst = SafeCombineUnderRoot(javaRoot, e.FullName);
                        string parent = Path.GetDirectoryName(dst);
                        if (!string.IsNullOrEmpty(parent) && !Directory.Exists(parent)) Directory.CreateDirectory(parent);
                        e.ExtractToFile(dst, true);
                        if (idx % 40 == 0)
                        {
                            int pct = 24 + (int)(idx * 4.0 / totalEntries);
                            report(pct, Lang.T("Распаковка Java 25...", "Extracting Java 25..."));
                        }
                    }
                }

                string installedExe = FindInstalledLauncherJava25();
                if (string.IsNullOrEmpty(installedExe) || !File.Exists(installedExe))
                {
                    throw new Exception(Lang.T("Не найден bin\\javaw.exe после распаковки Java 25.", "bin\\javaw.exe not found after extracting Java 25."));
                }
                return installedExe;
            }
            finally
            {
                if (File.Exists(tmpZip))
                {
                    try { File.Delete(tmpZip); } catch { }
                }
            }
        }

        private static async Task<IDictionary<string, object>> FetchAndMergeVersionJsonAsync(string mcVer, string fabricVer, string verId)
        {
            // 1. Mojang version manifest -> version JSON URL
            string manifestJson = await Http.GetStringAsync(MojangManifestUrl).ConfigureAwait(false);
            IDictionary<string, object> manifest = JsonUtil.ParseDict(manifestJson);
            IList versions = (manifest != null && manifest.ContainsKey("versions")) ? JsonUtil.AsList(manifest["versions"]) : null;
            string mcJsonUrl = "";
            if (versions != null)
            {
                for (int i = 0; i < versions.Count; i++)
                {
                    IDictionary<string, object> v = JsonUtil.AsDict(versions[i]);
                    if (string.Equals(JsonUtil.GetStr(v, "id", ""), mcVer, StringComparison.OrdinalIgnoreCase))
                    {
                        mcJsonUrl = JsonUtil.GetStr(v, "url", "");
                        break;
                    }
                }
            }
            if (string.IsNullOrEmpty(mcJsonUrl) || !IsAllowedHttpUrl(mcJsonUrl))
            {
                throw new Exception(Lang.T("Версия Minecraft " + mcVer + " не найдена на серверах Mojang.", "Minecraft " + mcVer + " not found in Mojang manifest."));
            }

            string mojangJson = await Http.GetStringAsync(mcJsonUrl).ConfigureAwait(false);
            IDictionary<string, object> mj = JsonUtil.ParseDict(mojangJson);
            if (mj == null) throw new Exception("Failed to parse Mojang version JSON");

            // 2. Fabric Meta profile JSON
            string fabricUrl = string.Format(FabricMetaProfileFormat, Uri.EscapeDataString(mcVer), Uri.EscapeDataString(fabricVer));
            string fabricJson = await Http.GetStringAsync(fabricUrl).ConfigureAwait(false);
            IDictionary<string, object> fb = JsonUtil.ParseDict(fabricJson);
            if (fb == null) throw new Exception("Failed to parse Fabric profile JSON");

            // 3. Merge into unified version JSON compatible with GameLauncher.cs
            List<object> mergedLibs = new List<object>();
            IList mjLibs = mj.ContainsKey("libraries") ? JsonUtil.AsList(mj["libraries"]) : null;
            if (mjLibs != null)
            {
                for (int i = 0; i < mjLibs.Count; i++)
                {
                    if (mjLibs[i] != null) mergedLibs.Add(mjLibs[i]);
                }
            }

            IList fbLibs = fb.ContainsKey("libraries") ? JsonUtil.AsList(fb["libraries"]) : null;
            if (fbLibs != null)
            {
                for (int i = 0; i < fbLibs.Count; i++)
                {
                    IDictionary<string, object> fl = JsonUtil.AsDict(fbLibs[i]);
                    if (fl == null) continue;
                    string name = JsonUtil.GetStr(fl, "name", "");
                    string rel = GameLauncher.MavenToRelativeSlashPath(name);
                    if (string.IsNullOrEmpty(rel)) continue;

                    string repoBase = JsonUtil.GetStr(fl, "url", "https://maven.fabricmc.net/");
                    if (!repoBase.EndsWith("/")) repoBase += "/";
                    string sha1 = JsonUtil.GetStr(fl, "sha1", "").ToLowerInvariant();

                    Dictionary<string, object> art = new Dictionary<string, object>();
                    art["path"] = rel;
                    art["url"] = repoBase + rel;
                    if (!string.IsNullOrEmpty(sha1)) art["sha1"] = sha1;

                    Dictionary<string, object> dls = new Dictionary<string, object>();
                    dls["artifact"] = art;

                    Dictionary<string, object> normLib = new Dictionary<string, object>();
                    normLib["name"] = name;
                    normLib["url"] = repoBase;
                    normLib["downloads"] = dls;
                    mergedLibs.Add(normLib);
                }
            }

            Dictionary<string, object> merged = new Dictionary<string, object>();
            merged["id"] = verId;
            merged["inheritsFrom"] = mcVer;
            merged["type"] = "release";
            merged["mainClass"] = JsonUtil.GetStr(fb, "mainClass", "net.fabricmc.loader.impl.launch.knot.KnotClient");
            if (mj.ContainsKey("assetIndex")) merged["assetIndex"] = mj["assetIndex"];
            if (mj.ContainsKey("downloads")) merged["downloads"] = mj["downloads"];
            if (mj.ContainsKey("logging")) merged["logging"] = mj["logging"];
            merged["libraries"] = mergedLibs;
            return merged;
        }

        private class DownloadSpec
        {
            public readonly string Label;
            public readonly string Url;
            public readonly string DestPath;
            public readonly string Sha1;
            public readonly long MaxBytes;

            public DownloadSpec(string label, string url, string destPath, string sha1, long maxBytes)
            {
                Label = label;
                Url = url;
                DestPath = destPath;
                Sha1 = sha1 ?? "";
                MaxBytes = maxBytes;
            }
        }

        private static List<DownloadSpec> CollectWindowsX64LibrarySpecs(IDictionary<string, object> verObj, string libsRoot)
        {
            List<DownloadSpec> specs = new List<DownloadSpec>();
            HashSet<string> seenDest = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            IList libs = verObj.ContainsKey("libraries") ? JsonUtil.AsList(verObj["libraries"]) : null;
            if (libs == null) return specs;

            for (int i = 0; i < libs.Count; i++)
            {
                IDictionary<string, object> lib = JsonUtil.AsDict(libs[i]);
                if (lib == null) continue;
                if (lib.ContainsKey("include_in_classpath") && !JsonUtil.GetBool(lib, "include_in_classpath", true)) continue;
                if (!GameLauncher.IsRuleAllowedWindowsX64(lib)) continue;

                string name = JsonUtil.GetStr(lib, "name", "");
                string rel = GameLauncher.ResolveLibraryRelativePath(lib, name);
                if (string.IsNullOrEmpty(rel)) continue;
                if (GameLauncher.IsDisallowedWindowsNativeArch(name) || GameLauncher.IsDisallowedWindowsNativeArch(rel)) continue;

                string url = "";
                string sha1 = "";
                if (lib.ContainsKey("downloads"))
                {
                    IDictionary<string, object> dls = JsonUtil.AsDict(lib["downloads"]);
                    IDictionary<string, object> art = (dls != null && dls.ContainsKey("artifact")) ? JsonUtil.AsDict(dls["artifact"]) : null;
                    url = JsonUtil.GetStr(art, "url", "");
                    sha1 = JsonUtil.GetStr(art, "sha1", "").ToLowerInvariant();
                }
                if (string.IsNullOrEmpty(url))
                {
                    string repo = JsonUtil.GetStr(lib, "url", "https://libraries.minecraft.net/");
                    if (!repo.EndsWith("/")) repo += "/";
                    url = repo + rel.Replace('\\', '/').TrimStart('/');
                }
                if (!IsAllowedHttpUrl(url)) continue;

                string dst = SafeCombineUnderRoot(libsRoot, rel);
                if (!seenDest.Add(dst)) continue;
                specs.Add(new DownloadSpec(Path.GetFileName(dst), url, dst, sha1, 64L * 1024L * 1024L));
            }
            return specs;
        }

        private static async Task DownloadBatchParallelAsync(
            List<DownloadSpec> specs,
            int maxConcurrency,
            int startPct,
            int endPct,
            string labelPrefix,
            Action<int, string> report,
            Action<string> log)
        {
            int total = specs.Count;
            if (total == 0) return;

            int done = 0;
            List<string> failed = new List<string>();
            object sync = new object();

            using (SemaphoreSlim sem = new SemaphoreSlim(maxConcurrency, maxConcurrency))
            {
                List<Task> tasks = new List<Task>(total);
                for (int i = 0; i < total; i++)
                {
                    DownloadSpec item = specs[i];
                    tasks.Add(Task.Run(async delegate
                    {
                        await sem.WaitAsync().ConfigureAwait(false);
                        try
                        {
                            await DownloadFileWithSha1Async(item.Url, item.DestPath, item.Sha1, item.MaxBytes).ConfigureAwait(false);
                        }
                        catch (Exception ex)
                        {
                            lock (sync)
                            {
                                failed.Add(item.Label);
                                if (failed.Count <= 5) log("[Runtime] Failed " + item.Label + ": " + ex.Message);
                            }
                        }
                        finally
                        {
                            sem.Release();
                            int nowDone = Interlocked.Increment(ref done);
                            if (nowDone == total || nowDone % 5 == 0 || total <= 30)
                            {
                                int pct = startPct + (int)(nowDone * (double)(endPct - startPct) / total);
                                report(pct, labelPrefix + nowDone + "/" + total);
                            }
                        }
                    }));
                }
                await Task.WhenAll(tasks.ToArray()).ConfigureAwait(false);
            }

            if (failed.Count > 0)
            {
                int sampleCount = Math.Min(4, failed.Count);
                string sample = string.Join(", ", failed.GetRange(0, sampleCount).ToArray());
                throw new Exception(Lang.T(
                    "Не удалось скачать компоненты Minecraft (" + failed.Count + "): " + sample,
                    "Failed to download Minecraft components (" + failed.Count + "): " + sample
                ));
            }
        }

        private static async Task DownloadFileWithSha1Async(string url, string dstPath, string expectedSha1, long maxBytes)
        {
            if (!IsAllowedHttpUrl(url)) throw new InvalidOperationException("Invalid URL: " + url);
            string dir = Path.GetDirectoryName(dstPath);
            if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir)) Directory.CreateDirectory(dir);

            Exception lastErr = null;
            for (int attempt = 0; attempt < 3; attempt++)
            {
                if (attempt > 0) await Task.Delay(500 * attempt).ConfigureAwait(false);
                string tmp = dstPath + ".tmp." + Guid.NewGuid().ToString("N");
                try
                {
                    using (HttpResponseMessage resp = await Http.GetAsync(url, HttpCompletionOption.ResponseHeadersRead).ConfigureAwait(false))
                    {
                        if (!resp.IsSuccessStatusCode)
                        {
                            lastErr = new Exception("HTTP " + (int)resp.StatusCode);
                            continue;
                        }
                        if (resp.Content.Headers.ContentLength.HasValue && resp.Content.Headers.ContentLength.Value > maxBytes)
                        {
                            throw new IOException("File exceeded max size");
                        }
                        using (Stream src = await resp.Content.ReadAsStreamAsync().ConfigureAwait(false))
                        using (FileStream fs = new FileStream(tmp, FileMode.Create, FileAccess.Write, FileShare.None, 65536, true))
                        {
                            byte[] buf = new byte[65536];
                            long total = 0;
                            int read;
                            while ((read = await src.ReadAsync(buf, 0, buf.Length).ConfigureAwait(false)) > 0)
                            {
                                total += read;
                                if (total > maxBytes) throw new IOException("File exceeded max size");
                                await fs.WriteAsync(buf, 0, read).ConfigureAwait(false);
                            }
                        }
                    }

                    if (!string.IsNullOrEmpty(expectedSha1))
                    {
                        string actual = NativeCore.Sha1FileHex(tmp);
                        if (!string.Equals(actual, expectedSha1, StringComparison.OrdinalIgnoreCase))
                        {
                            lastErr = new Exception("SHA-1 mismatch");
                            try { File.Delete(tmp); } catch { }
                            continue;
                        }
                    }

                    MoveIntoPlace(tmp, dstPath);
                    tmp = null;
                    return;
                }
                catch (Exception ex)
                {
                    lastErr = ex;
                    if (!string.IsNullOrEmpty(tmp) && File.Exists(tmp))
                    {
                        try { File.Delete(tmp); } catch { }
                    }
                }
            }

            throw lastErr ?? new Exception("Download failed: " + url);
        }

        private static bool IsAllowedHttpUrl(string url)
        {
            if (string.IsNullOrWhiteSpace(url)) return false;
            Uri uri;
            if (!Uri.TryCreate(url.Trim(), UriKind.Absolute, out uri)) return false;
            return string.Equals(uri.Scheme, Uri.UriSchemeHttp, StringComparison.OrdinalIgnoreCase)
                || string.Equals(uri.Scheme, Uri.UriSchemeHttps, StringComparison.OrdinalIgnoreCase);
        }

        private static string SafeCombineUnderRoot(string rootDir, string relPath)
        {
            string cleanRel = (relPath ?? "").Replace('/', Path.DirectorySeparatorChar).TrimStart(Path.DirectorySeparatorChar);
            if (string.IsNullOrWhiteSpace(cleanRel) || Path.IsPathRooted(cleanRel))
            {
                throw new InvalidOperationException("Blocked invalid path: " + relPath);
            }
            string rootFull = Path.GetFullPath(rootDir);
            if (!rootFull.EndsWith(Path.DirectorySeparatorChar.ToString())) rootFull += Path.DirectorySeparatorChar;
            string dstFull = Path.GetFullPath(Path.Combine(rootDir, cleanRel));
            if (!dstFull.StartsWith(rootFull, StringComparison.OrdinalIgnoreCase))
            {
                throw new InvalidOperationException("Blocked path traversal: " + relPath);
            }
            return dstFull;
        }

        private static void WriteTextAtomically(string targetPath, string content)
        {
            string dir = Path.GetDirectoryName(targetPath);
            if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir)) Directory.CreateDirectory(dir);
            string tmp = targetPath + ".tmp." + Guid.NewGuid().ToString("N");
            try
            {
                File.WriteAllText(tmp, content, new UTF8Encoding(false));
                MoveIntoPlace(tmp, targetPath);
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

        private static void MoveIntoPlace(string tmp, string dst)
        {
            if (File.Exists(dst))
            {
                try { File.Replace(tmp, dst, null, true); return; }
                catch
                {
                    File.Copy(tmp, dst, true);
                    try { File.Delete(tmp); } catch { }
                    return;
                }
            }
            File.Move(tmp, dst);
        }
    }
}
