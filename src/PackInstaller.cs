using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Net;
using System.Net.Http;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace PplLauncher
{
    public static class PackInstaller
    {
        private static readonly HttpClient Http = new HttpClient();

        static PackInstaller()
        {
            NetCompat.ConfigureNetwork();
            Http.Timeout = TimeSpan.FromSeconds(45);
        }

        public static string LauncherDir
        {
            get { return LauncherBootstrap.ContentDir; }
        }

        public static string InstanceDir
        {
            get { return Path.Combine(LauncherDir, "instance"); }
        }

        public static string FindMrpackPath()
        {
            string packDir = Path.Combine(LauncherDir, "pack");
            string local = Path.Combine(packDir, "PPL-26.3-fabric.mrpack");
            if (File.Exists(local)) return local;
            try
            {
                if (Directory.Exists(packDir))
                {
                    string[] mrpacks = Directory.GetFiles(packDir, "*.mrpack");
                    if (mrpacks.Length > 0)
                    {
                        Array.Sort(mrpacks, StringComparer.OrdinalIgnoreCase);
                        return mrpacks[mrpacks.Length - 1];
                    }
                }
            }
            catch { }
            string modrinth = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "ModrinthApp", "PPL-26.3-fabric.mrpack");
            if (File.Exists(modrinth)) return modrinth;
            return null;
        }

        public static string ReadPackVersion(string mrpackPath)
        {
            try
            {
                IDictionary<string, object> o = ReadIndexDict(mrpackPath);
                return JsonUtil.GetStr(o, "versionId", "");
            }
            catch { }
            return "";
        }

        internal static string ReadPackFabricVersionId(string mrpackPath)
        {
            try
            {
                IDictionary<string, object> o = ReadIndexDict(mrpackPath);
                if (o == null || !o.ContainsKey("dependencies")) return "";
                IDictionary<string, object> deps = JsonUtil.AsDict(o["dependencies"]);
                if (deps == null) return "";
                string mc = JsonUtil.GetStr(deps, "minecraft", "");
                string loader = JsonUtil.GetStr(deps, "fabric-loader", "");
                if (!string.IsNullOrEmpty(mc) && !string.IsNullOrEmpty(loader))
                {
                    return mc + "-" + loader;
                }
            }
            catch { }
            return "";
        }

        public static bool IsInstanceComplete(string mrpackPath)
        {
            try
            {
                if (string.IsNullOrEmpty(mrpackPath) || !File.Exists(mrpackPath)) return false;
                string modsDir = Path.Combine(InstanceDir, "mods");
                if (!Directory.Exists(modsDir)) return false;

                List<string> expectedSha1s = new List<string>();
                List<string> expectedPaths = new List<string>();
                HashSet<string> seenPaths = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

                using (ZipArchive zip = ZipFile.OpenRead(mrpackPath))
                {
                    ZipArchiveEntry idxEntry = zip.GetEntry("modrinth.index.json");
                    if (idxEntry == null) return false;

                    string idxJson;
                    using (StreamReader sr = new StreamReader(idxEntry.Open(), Encoding.UTF8))
                    {
                        idxJson = sr.ReadToEnd();
                    }

                    IDictionary<string, object> idx = JsonUtil.ParseDict(idxJson);
                    if (idx == null || !idx.ContainsKey("files")) return false;
                    IList files = JsonUtil.AsList(idx["files"]);
                    if (files == null || files.Count == 0) return false;

                    for (int i = 0; i < files.Count; i++)
                    {
                        IDictionary<string, object> fo = JsonUtil.AsDict(files[i]);
                        if (!IsClientSupported(fo)) continue;
                        string rel = JsonUtil.GetStr(fo, "path", "");
                        if (string.IsNullOrEmpty(rel)) continue;
                        string norm = rel.Replace('\\', '/').TrimStart('/');
                        if (norm.StartsWith("mods/", StringComparison.OrdinalIgnoreCase))
                        {
                            string fn = Path.GetFileName(norm);
                            if (string.IsNullOrEmpty(fn)) continue;
                            string modPath = Path.Combine(modsDir, fn);
                            if (!seenPaths.Add(modPath)) continue;

                            string sha1 = "";
                            if (fo.ContainsKey("hashes"))
                            {
                                IDictionary<string, object> h = JsonUtil.AsDict(fo["hashes"]);
                                sha1 = JsonUtil.GetStr(h, "sha1", "").ToLowerInvariant();
                            }
                            expectedSha1s.Add(sha1);
                            expectedPaths.Add(modPath);
                        }
                    }

                    foreach (ZipArchiveEntry e in zip.Entries)
                    {
                        if (e.FullName.EndsWith("/") || e.FullName.EndsWith("\\") || string.IsNullOrEmpty(e.Name)) continue;
                        if (e.FullName.StartsWith("overrides/mods/", StringComparison.OrdinalIgnoreCase) ||
                            e.FullName.StartsWith("client-overrides/mods/", StringComparison.OrdinalIgnoreCase))
                        {
                            string fn = Path.GetFileName(e.FullName);
                            if (string.IsNullOrEmpty(fn)) continue;
                            string modPath = Path.Combine(modsDir, fn);
                            if (!seenPaths.Add(modPath)) continue;
                            expectedSha1s.Add("");
                            expectedPaths.Add(modPath);
                        }
                    }
                }

                if (expectedPaths.Count == 0) return false;

                // Parallel multi-threaded Rust SHA-1 verification across all mod jars
                bool[] validFlags = NativeCore.VerifySha1Batch(expectedSha1s, expectedPaths);
                for (int i = 0; i < validFlags.Length; i++)
                {
                    if (!validFlags[i]) return false;
                }

                return true;
            }
            catch
            {
                return false;
            }
        }

        internal static string SelfTestParseMrpack(string mrpackPath)
        {
            if (string.IsNullOrEmpty(mrpackPath) || !File.Exists(mrpackPath))
            {
                return "FAIL mrpack not found: " + (mrpackPath ?? "<null>");
            }

            using (ZipArchive zip = ZipFile.OpenRead(mrpackPath))
            {
                ZipArchiveEntry idxEntry = zip.GetEntry("modrinth.index.json");
                if (idxEntry == null) return "FAIL missing modrinth.index.json";

                string idxJson;
                using (StreamReader sr = new StreamReader(idxEntry.Open(), Encoding.UTF8))
                {
                    idxJson = sr.ReadToEnd();
                }

                IDictionary<string, object> idx = JsonUtil.ParseDict(idxJson);
                if (idx == null || !idx.ContainsKey("files")) return "FAIL failed to parse modrinth.index.json";

                IList files = JsonUtil.AsList(idx["files"]);
                if (files == null) return "FAIL files is not IList";

                string versionId = JsonUtil.GetStr(idx, "versionId", "");
                int total = files.Count;
                int serverOnlySkipped = 0;
                int clientFiles = 0;

                for (int i = 0; i < total; i++)
                {
                    IDictionary<string, object> fo = JsonUtil.AsDict(files[i]);
                    if (!IsClientSupported(fo))
                    {
                        serverOnlySkipped++;
                    }
                    else
                    {
                        clientFiles++;
                    }
                }

                int overrideMods = 0;
                foreach (ZipArchiveEntry e in zip.Entries)
                {
                    if (e.FullName.EndsWith("/")) continue;
                    if (e.FullName.StartsWith("overrides/mods/", StringComparison.OrdinalIgnoreCase) ||
                        e.FullName.StartsWith("client-overrides/mods/", StringComparison.OrdinalIgnoreCase))
                    {
                        overrideMods++;
                    }
                }

                bool ok = (total == 183 && serverOnlySkipped == 4 && clientFiles == 179 && overrideMods == 4);
                return (ok ? "PASS" : "FAIL")
                    + " version=" + versionId
                    + " total=" + total
                    + " serverOnlySkipped=" + serverOnlySkipped
                    + " clientFiles=" + clientFiles
                    + " overrideMods=" + overrideMods
                    + " instanceComplete=" + IsInstanceComplete(mrpackPath);
            }
        }

        public static Task<string> InstallOrUpdateAsync(Action<int, string> onProgress, Action<string> onLog)
        {
            return Task.Run(delegate
            {
                Action<int, string> reportProgress = onProgress ?? delegate(int p, string m) { };
                Action<string> log = onLog ?? delegate(string m) { };

                string mrpack = FindMrpackPath();
                if (string.IsNullOrEmpty(mrpack))
                {
                    throw new FileNotFoundException(Lang.T("Не найден PPL-26.3-fabric.mrpack", "PPL-26.3-fabric.mrpack not found"));
                }

                string inst = InstanceDir;
                if (!Directory.Exists(inst)) Directory.CreateDirectory(inst);
                string modsDir = Path.Combine(inst, "mods");
                if (!Directory.Exists(modsDir)) Directory.CreateDirectory(modsDir);

                log("[Pack] Source: " + mrpack);
                string versionId = "";

                // Index existing local files across Modrinth profiles (READ-ONLY cache for instant installs)
                Dictionary<string, List<string>> localCacheByName = IndexLocalModrinthCacheReadOnly();

                using (ZipArchive zip = ZipFile.OpenRead(mrpack))
                {
                    ZipArchiveEntry idxEntry = zip.GetEntry("modrinth.index.json");
                    if (idxEntry == null) throw new Exception("Missing modrinth.index.json");

                    string idxJson;
                    using (StreamReader sr = new StreamReader(idxEntry.Open(), Encoding.UTF8))
                    {
                        idxJson = sr.ReadToEnd();
                    }

                    IDictionary<string, object> idx = JsonUtil.ParseDict(idxJson);
                    if (idx == null) throw new Exception("Failed to parse modrinth.index.json");

                    versionId = JsonUtil.GetStr(idx, "versionId", "unknown");
                    log("[Pack] Version: " + versionId);

                    // 1. Collect overrides/ and client-overrides/ (overrides first, client-overrides second)
                    List<OverrideItem> overrides = new List<OverrideItem>();
                    foreach (ZipArchiveEntry e in zip.Entries)
                    {
                        if (e.FullName.EndsWith("/") || e.FullName.EndsWith("\\") || string.IsNullOrEmpty(e.Name)) continue;
                        if (e.FullName.StartsWith("overrides/", StringComparison.OrdinalIgnoreCase))
                        {
                            overrides.Add(new OverrideItem(e, e.FullName.Substring("overrides/".Length)));
                        }
                    }
                    foreach (ZipArchiveEntry e in zip.Entries)
                    {
                        if (e.FullName.EndsWith("/") || e.FullName.EndsWith("\\") || string.IsNullOrEmpty(e.Name)) continue;
                        if (e.FullName.StartsWith("client-overrides/", StringComparison.OrdinalIgnoreCase))
                        {
                            overrides.Add(new OverrideItem(e, e.FullName.Substring("client-overrides/".Length)));
                        }
                    }

                    HashSet<string> expectedMods = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
                    int preservedOverrides = 0;

                    for (int i = 0; i < overrides.Count; i++)
                    {
                        OverrideItem ovItem = overrides[i];
                        string dst = SafeCombineUnderRoot(inst, ovItem.RelativePath);
                        string parent = Path.GetDirectoryName(dst);
                        if (!string.IsNullOrEmpty(parent) && !Directory.Exists(parent))
                        {
                            Directory.CreateDirectory(parent);
                        }

                        string relSlash = ovItem.RelativePath.Replace('\\', '/').TrimStart('/');
                        if (File.Exists(dst) && ShouldPreserveExistingUserOverride(relSlash))
                        {
                            preservedOverrides++;
                        }
                        else
                        {
                            ExtractEntryAtomically(ovItem.Entry, dst);
                        }

                        if (relSlash.StartsWith("mods/", StringComparison.OrdinalIgnoreCase))
                        {
                            string fn = Path.GetFileName(dst);
                            if (!string.IsNullOrEmpty(fn)) expectedMods.Add(fn);
                        }

                        int pct = 5 + (int)((i + 1) * 20.0 / Math.Max(1, overrides.Count));
                        reportProgress(pct, ovItem.RelativePath);
                    }
                    if (preservedOverrides > 0)
                    {
                        log("[Pack] Preserved " + preservedOverrides + " existing user config/setting files.");
                    }

                    // 2. Verify existing client files in parallel via Rust multi-threaded SHA-1, then reuse/download missing concurrently
                    IList files = idx.ContainsKey("files") ? JsonUtil.AsList(idx["files"]) : null;
                    if (files == null)
                    {
                        throw new Exception("modrinth.index.json missing valid 'files' array");
                    }

                    int total = files.Count;
                    int skippedServerOnly = 0;
                    List<PackFileSpec> clientSpecs = new List<PackFileSpec>();
                    List<string> batchSha1s = new List<string>();
                    List<string> batchPaths = new List<string>();

                    for (int i = 0; i < total; i++)
                    {
                        IDictionary<string, object> fo = JsonUtil.AsDict(files[i]);
                        if (fo == null) continue;

                        if (!IsClientSupported(fo))
                        {
                            skippedServerOnly++;
                            continue;
                        }

                        string relPath = JsonUtil.GetStr(fo, "path", "");
                        if (string.IsNullOrEmpty(relPath)) continue;

                        string dst = SafeCombineUnderRoot(inst, relPath);
                        string fn = Path.GetFileName(dst);

                        string relSlash = relPath.Replace('\\', '/').TrimStart('/');
                        if (relSlash.StartsWith("mods/", StringComparison.OrdinalIgnoreCase) && !string.IsNullOrEmpty(fn))
                        {
                            expectedMods.Add(fn);
                        }

                        string parent = Path.GetDirectoryName(dst);
                        if (!string.IsNullOrEmpty(parent) && !Directory.Exists(parent))
                        {
                            Directory.CreateDirectory(parent);
                        }

                        string sha1 = "";
                        if (fo.ContainsKey("hashes"))
                        {
                            IDictionary<string, object> h = JsonUtil.AsDict(fo["hashes"]);
                            sha1 = JsonUtil.GetStr(h, "sha1", "").ToLowerInvariant();
                        }

                        List<string> urls = new List<string>();
                        if (fo.ContainsKey("downloads"))
                        {
                            IList dlList = JsonUtil.AsList(fo["downloads"]);
                            if (dlList != null)
                            {
                                for (int u = 0; u < dlList.Count; u++)
                                {
                                    if (dlList[u] == null) continue;
                                    string uStr = dlList[u].ToString();
                                    if (IsAllowedHttpUrl(uStr)) urls.Add(uStr);
                                }
                            }
                        }

                        clientSpecs.Add(new PackFileSpec(relPath, dst, fn, sha1, urls));
                        batchSha1s.Add(sha1);
                        batchPaths.Add(dst);
                    }

                    int clientTotal = clientSpecs.Count;
                    reportProgress(27, Lang.T("Проверка целостности файлов (Rust)...", "Verifying file integrity (Rust)..."));
                    bool[] alreadyOkFlags = NativeCore.VerifySha1Batch(batchSha1s, batchPaths);

                    int alreadyValid = 0;
                    int reused = 0;
                    int downloaded = 0;
                    int completedCount = 0;
                    List<PackFileSpec> toDownload = new List<PackFileSpec>();

                    for (int i = 0; i < clientSpecs.Count; i++)
                    {
                        PackFileSpec spec = clientSpecs[i];
                        if (alreadyOkFlags[i])
                        {
                            alreadyValid++;
                            completedCount++;
                            continue;
                        }

                        bool reusedOk = false;
                        if (!string.IsNullOrEmpty(spec.FileName) && localCacheByName.ContainsKey(spec.FileName))
                        {
                            List<string> candidates = localCacheByName[spec.FileName];
                            for (int c = 0; c < candidates.Count; c++)
                            {
                                string cand = candidates[c];
                                try
                                {
                                    if (!File.Exists(cand)) continue;
                                    if (string.IsNullOrEmpty(spec.Sha1) || ComputeSha1(cand) == spec.Sha1)
                                    {
                                        CopyFileAtomically(cand, spec.DestPath);
                                        reusedOk = true;
                                        reused++;
                                        completedCount++;
                                        break;
                                    }
                                }
                                catch { }
                            }
                        }

                        if (!reusedOk)
                        {
                            toDownload.Add(spec);
                        }
                    }

                    if (clientTotal > 0)
                    {
                        int basePct = 28 + (int)(completedCount * 70.0 / clientTotal);
                        reportProgress(basePct, Lang.T("Проверено: ", "Verified: ") + completedCount + "/" + clientTotal);
                    }

                    List<string> failedFiles = new List<string>();
                    object syncObj = new object();

                    if (toDownload.Count > 0)
                    {
                        using (SemaphoreSlim sem = new SemaphoreSlim(6, 6))
                        {
                            List<Task> dlTasks = new List<Task>(toDownload.Count);
                            for (int d = 0; d < toDownload.Count; d++)
                            {
                                PackFileSpec capturedSpec = toDownload[d];
                                dlTasks.Add(DownloadPackFileAsync(capturedSpec, sem, log).ContinueWith(delegate(Task<bool> t)
                                {
                                    bool ok = !t.IsFaulted && !t.IsCanceled && t.Result;
                                    int doneNow;
                                    lock (syncObj)
                                    {
                                        completedCount++;
                                        doneNow = completedCount;
                                        if (ok)
                                        {
                                            downloaded++;
                                        }
                                        else
                                        {
                                            failedFiles.Add(capturedSpec.RelPath);
                                            log("[Pack] FAILED to install: " + capturedSpec.RelPath);
                                        }
                                    }
                                    int pct = 28 + (int)(doneNow * 70.0 / Math.Max(1, clientTotal));
                                    reportProgress(pct, capturedSpec.FileName);
                                }));
                            }
                            Task.WhenAll(dlTasks.ToArray()).GetAwaiter().GetResult();
                        }
                    }

                    if (failedFiles.Count > 0)
                    {
                        int sampleCount = Math.Min(5, failedFiles.Count);
                        string sample = string.Join(", ", failedFiles.GetRange(0, sampleCount).ToArray());
                        throw new Exception(Lang.T(
                            "Не удалось скачать файлы сборки (" + failedFiles.Count + "): " + sample,
                            "Failed to download pack files (" + failedFiles.Count + "): " + sample
                        ));
                    }

                    // Remove stale/removed mods (e.g. server-only mods or removed mods from older versions)
                    foreach (string existing in Directory.GetFiles(modsDir, "*.jar"))
                    {
                        string fn = Path.GetFileName(existing);
                        if (!expectedMods.Contains(fn))
                        {
                            try
                            {
                                File.Delete(existing);
                                log("[Pack] Removed obsolete mod: " + fn);
                            }
                            catch { }
                        }
                    }

                    log("[Pack] Files ready: total=" + total
                        + " client=" + clientTotal
                        + " skippedServer=" + skippedServerOnly
                        + " valid=" + alreadyValid
                        + " reused=" + reused
                        + " downloaded=" + downloaded);
                }

                reportProgress(100, versionId);
                return versionId;
            });
        }

        private class OverrideItem
        {
            public readonly ZipArchiveEntry Entry;
            public readonly string RelativePath;

            public OverrideItem(ZipArchiveEntry entry, string relativePath)
            {
                Entry = entry;
                RelativePath = relativePath;
            }
        }

        private class PackFileSpec
        {
            public readonly string RelPath;
            public readonly string DestPath;
            public readonly string FileName;
            public readonly string Sha1;
            public readonly List<string> Urls;

            public PackFileSpec(string relPath, string destPath, string fileName, string sha1, List<string> urls)
            {
                RelPath = relPath;
                DestPath = destPath;
                FileName = fileName;
                Sha1 = sha1;
                Urls = urls;
            }
        }

        private static async Task<bool> DownloadPackFileAsync(PackFileSpec spec, SemaphoreSlim sem, Action<string> log)
        {
            if (spec == null || spec.Urls == null || spec.Urls.Count == 0) return false;
            const long MaxPackFileBytes = 256L * 1024L * 1024L;

            await sem.WaitAsync().ConfigureAwait(false);
            try
            {
                for (int u = 0; u < spec.Urls.Count; u++)
                {
                    string urlStr = spec.Urls[u];
                    for (int attempt = 0; attempt < 2; attempt++)
                    {
                        if (attempt > 0) await Task.Delay(600).ConfigureAwait(false);
                        string tmp = spec.DestPath + ".tmp." + Guid.NewGuid().ToString("N");
                        try
                        {
                            using (HttpResponseMessage resp = await Http.GetAsync(urlStr, HttpCompletionOption.ResponseHeadersRead).ConfigureAwait(false))
                            {
                                if (!resp.IsSuccessStatusCode) continue;
                                if (resp.Content.Headers.ContentLength.HasValue && resp.Content.Headers.ContentLength.Value > MaxPackFileBytes)
                                {
                                    continue;
                                }
                                using (Stream src = await resp.Content.ReadAsStreamAsync().ConfigureAwait(false))
                                {
                                    await DownloadStreamWithCapAsync(src, tmp, MaxPackFileBytes).ConfigureAwait(false);
                                }
                            }

                            if (!string.IsNullOrEmpty(spec.Sha1))
                            {
                                string actualSha1 = ComputeSha1(tmp);
                                if (!string.Equals(actualSha1, spec.Sha1, StringComparison.OrdinalIgnoreCase))
                                {
                                    log("[Pack] SHA-1 mismatch for " + spec.FileName + " from " + urlStr);
                                    try { File.Delete(tmp); } catch { }
                                    continue;
                                }
                            }

                            MoveTempIntoPlace(tmp, spec.DestPath);
                            tmp = null;
                            return true;
                        }
                        catch
                        {
                            if (!string.IsNullOrEmpty(tmp) && File.Exists(tmp))
                            {
                                try { File.Delete(tmp); } catch { }
                            }
                        }
                    }
                }
                return false;
            }
            finally
            {
                sem.Release();
            }
        }

        private static async Task DownloadStreamWithCapAsync(Stream src, string dstPath, long maxBytes)
        {
            using (FileStream fs = new FileStream(dstPath, FileMode.Create, FileAccess.Write, FileShare.None, 65536, true))
            {
                byte[] buffer = new byte[65536];
                long total = 0;
                int read;
                while ((read = await src.ReadAsync(buffer, 0, buffer.Length).ConfigureAwait(false)) > 0)
                {
                    total += read;
                    if (total > maxBytes)
                    {
                        throw new IOException("Downloaded file exceeded size limit (" + maxBytes + " bytes)");
                    }
                    await fs.WriteAsync(buffer, 0, read).ConfigureAwait(false);
                }
            }
        }

        private static IDictionary<string, object> ReadIndexDict(string mrpackPath)
        {
            if (string.IsNullOrEmpty(mrpackPath) || !File.Exists(mrpackPath)) return null;
            using (ZipArchive zip = ZipFile.OpenRead(mrpackPath))
            {
                ZipArchiveEntry idx = zip.GetEntry("modrinth.index.json");
                if (idx == null) return null;
                using (StreamReader sr = new StreamReader(idx.Open(), Encoding.UTF8))
                {
                    return JsonUtil.ParseDict(sr.ReadToEnd());
                }
            }
        }

        private static bool IsClientSupported(IDictionary<string, object> fo)
        {
            if (fo == null) return false;
            if (fo.ContainsKey("env"))
            {
                IDictionary<string, object> env = JsonUtil.AsDict(fo["env"]);
                if (env != null)
                {
                    string clientEnv = JsonUtil.GetStr(env, "client", "");
                    if (string.Equals(clientEnv, "unsupported", StringComparison.OrdinalIgnoreCase))
                    {
                        return false;
                    }
                }
            }
            return true;
        }

        private static bool ShouldPreserveExistingUserOverride(string relSlash)
        {
            if (string.IsNullOrEmpty(relSlash)) return false;
            string n = relSlash.Replace('\\', '/').TrimStart('/');
            if (string.Equals(n, "options.txt", StringComparison.OrdinalIgnoreCase)
                || string.Equals(n, "servers.dat", StringComparison.OrdinalIgnoreCase)
                || string.Equals(n, "config/spotify_controller.json", StringComparison.OrdinalIgnoreCase)
                || string.Equals(n, "config/sodium-options.json", StringComparison.OrdinalIgnoreCase)
                || string.Equals(n, "config/sodium-extra-options.json", StringComparison.OrdinalIgnoreCase)
                || string.Equals(n, "config/iris.properties", StringComparison.OrdinalIgnoreCase))
            {
                return true;
            }
            if (n.StartsWith("config/ppl-cosmetics/", StringComparison.OrdinalIgnoreCase)
                || n.StartsWith("config/ppl-music/", StringComparison.OrdinalIgnoreCase)
                || n.StartsWith("config/ppl-schematics/", StringComparison.OrdinalIgnoreCase)
                || n.StartsWith("config/voicechat/", StringComparison.OrdinalIgnoreCase))
            {
                return true;
            }
            return false;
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
            if (string.IsNullOrWhiteSpace(relPath))
            {
                throw new InvalidOperationException("Empty path in mrpack");
            }
            string cleanRel = relPath.Replace('/', Path.DirectorySeparatorChar).TrimStart(Path.DirectorySeparatorChar);
            if (Path.IsPathRooted(cleanRel))
            {
                throw new InvalidOperationException("Blocked rooted path in mrpack: " + relPath);
            }

            string rootFull = Path.GetFullPath(rootDir);
            if (!rootFull.EndsWith(Path.DirectorySeparatorChar.ToString()))
            {
                rootFull = rootFull + Path.DirectorySeparatorChar;
            }

            string dstFull = Path.GetFullPath(Path.Combine(rootDir, cleanRel));
            if (!dstFull.StartsWith(rootFull, StringComparison.OrdinalIgnoreCase))
            {
                throw new InvalidOperationException("Blocked Zip Slip traversal in mrpack: " + relPath);
            }
            return dstFull;
        }

        private static Dictionary<string, List<string>> IndexLocalModrinthCacheReadOnly()
        {
            Dictionary<string, List<string>> cache = new Dictionary<string, List<string>>(StringComparer.OrdinalIgnoreCase);
            try
            {
                string profilesRoot = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "ModrinthApp", "profiles");
                if (!Directory.Exists(profilesRoot)) return cache;

                // Fast native Rust multi-profile cache indexer
                string rustTsv = NativeCore.IndexModrinthCacheTsv(profilesRoot);
                if (rustTsv != null)
                {
                    if (rustTsv.Length == 0) return cache;
                    string[] lines = rustTsv.Split(new char[] { '\n' }, StringSplitOptions.RemoveEmptyEntries);
                    for (int i = 0; i < lines.Length; i++)
                    {
                        int tab = lines[i].IndexOf('\t');
                        if (tab <= 0 || tab + 1 >= lines[i].Length) continue;
                        string fn = lines[i].Substring(0, tab);
                        string fp = lines[i].Substring(tab + 1);
                        List<string> list;
                        if (!cache.TryGetValue(fn, out list))
                        {
                            list = new List<string>();
                            cache[fn] = list;
                        }
                        list.Add(fp);
                    }
                    return cache;
                }

                string[] subDirs = new string[] { "mods", "shaderpacks", "resourcepacks" };
                string[] patterns = new string[] { "*.jar", "*.zip", "*.zip" };

                foreach (string pDir in Directory.GetDirectories(profilesRoot))
                {
                    for (int s = 0; s < subDirs.Length; s++)
                    {
                        string folder = Path.Combine(pDir, subDirs[s]);
                        if (!Directory.Exists(folder)) continue;
                        string[] found;
                        try
                        {
                            found = Directory.GetFiles(folder, patterns[s]);
                        }
                        catch
                        {
                            continue;
                        }
                        for (int f = 0; f < found.Length; f++)
                        {
                            string fn = Path.GetFileName(found[f]);
                            if (string.IsNullOrEmpty(fn)) continue;
                            List<string> list;
                            if (!cache.TryGetValue(fn, out list))
                            {
                                list = new List<string>();
                                cache[fn] = list;
                            }
                            list.Add(found[f]);
                        }
                    }
                }
            }
            catch { }
            return cache;
        }

        private static void ExtractEntryAtomically(ZipArchiveEntry entry, string dst)
        {
            string tmp = dst + ".tmp." + Guid.NewGuid().ToString("N");
            try
            {
                entry.ExtractToFile(tmp, true);
                MoveTempIntoPlace(tmp, dst);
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

        private static void CopyFileAtomically(string src, string dst)
        {
            string tmp = dst + ".tmp." + Guid.NewGuid().ToString("N");
            try
            {
                File.Copy(src, tmp, true);
                MoveTempIntoPlace(tmp, dst);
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

        private static void MoveTempIntoPlace(string tmp, string dst)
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

        private static string ComputeSha1(string filePath)
        {
            return NativeCore.Sha1FileHex(filePath);
        }
    }
}
