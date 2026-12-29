using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Net;
using System.Net.Http;
using System.Security.Cryptography;
using System.Text;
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

                HashSet<string> expectedMods = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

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
                            if (!string.IsNullOrEmpty(fn)) expectedMods.Add(fn);
                        }
                    }

                    foreach (ZipArchiveEntry e in zip.Entries)
                    {
                        if (e.FullName.EndsWith("/") || e.FullName.EndsWith("\\") || string.IsNullOrEmpty(e.Name)) continue;
                        if (e.FullName.StartsWith("overrides/mods/", StringComparison.OrdinalIgnoreCase) ||
                            e.FullName.StartsWith("client-overrides/mods/", StringComparison.OrdinalIgnoreCase))
                        {
                            string fn = Path.GetFileName(e.FullName);
                            if (!string.IsNullOrEmpty(fn)) expectedMods.Add(fn);
                        }
                    }
                }

                if (expectedMods.Count == 0) return false;

                foreach (string fn in expectedMods)
                {
                    string modPath = Path.Combine(modsDir, fn);
                    if (!File.Exists(modPath)) return false;
                    FileInfo fi = new FileInfo(modPath);
                    if (fi.Length <= 0) return false;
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

                bool ok = (total == 182 && serverOnlySkipped == 4 && clientFiles == 178);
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

                    // 2. Download or copy client files from modrinth.index.json
                    IList files = idx.ContainsKey("files") ? JsonUtil.AsList(idx["files"]) : null;
                    if (files == null)
                    {
                        throw new Exception("modrinth.index.json missing valid 'files' array");
                    }

                    int total = files.Count;
                    int skippedServerOnly = 0;
                    int clientTotal = 0;
                    int alreadyValid = 0;
                    int reused = 0;
                    int downloaded = 0;
                    List<string> failedFiles = new List<string>();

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

                        clientTotal++;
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

                        bool ok = File.Exists(dst) && (string.IsNullOrEmpty(sha1) || ComputeSha1(dst) == sha1);
                        if (ok)
                        {
                            alreadyValid++;
                        }

                        if (!ok && !string.IsNullOrEmpty(fn) && localCacheByName.ContainsKey(fn))
                        {
                            List<string> candidates = localCacheByName[fn];
                            for (int c = 0; c < candidates.Count; c++)
                            {
                                string cand = candidates[c];
                                try
                                {
                                    if (!File.Exists(cand)) continue;
                                    if (string.IsNullOrEmpty(sha1) || ComputeSha1(cand) == sha1)
                                    {
                                        CopyFileAtomically(cand, dst);
                                        ok = true;
                                        reused++;
                                        break;
                                    }
                                }
                                catch { }
                            }
                        }

                        if (!ok && fo.ContainsKey("downloads"))
                        {
                            IList urls = JsonUtil.AsList(fo["downloads"]);
                            if (urls != null)
                            {
                                for (int u = 0; u < urls.Count && !ok; u++)
                                {
                                    if (urls[u] == null) continue;
                                    string urlStr = urls[u].ToString();
                                    if (!IsAllowedHttpUrl(urlStr)) continue;

                                    for (int attempt = 0; attempt < 2 && !ok; attempt++)
                                    {
                                        if (attempt > 0) System.Threading.Thread.Sleep(600);
                                        string tmp = dst + ".tmp." + Guid.NewGuid().ToString("N");
                                        try
                                        {
                                            using (HttpResponseMessage resp = Http.GetAsync(urlStr, HttpCompletionOption.ResponseHeadersRead).Result)
                                            {
                                                if (!resp.IsSuccessStatusCode)
                                                {
                                                    continue;
                                                }
                                                DownloadStreamWithCap(resp.Content.ReadAsStreamAsync().Result, tmp, 256L * 1024L * 1024L);
                                            }

                                            if (!string.IsNullOrEmpty(sha1))
                                            {
                                                string actualSha1 = ComputeSha1(tmp);
                                                if (!string.Equals(actualSha1, sha1, StringComparison.OrdinalIgnoreCase))
                                                {
                                                    log("[Pack] SHA-1 mismatch for " + fn + " from " + urlStr);
                                                    try { File.Delete(tmp); } catch { }
                                                    continue;
                                                }
                                            }

                                            MoveTempIntoPlace(tmp, dst);
                                            tmp = null;
                                            ok = true;
                                            downloaded++;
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
                            }
                        }

                        if (!ok)
                        {
                            failedFiles.Add(relPath);
                            log("[Pack] FAILED to install: " + relPath);
                        }

                        int pct = 25 + (int)((i + 1) * 73.0 / Math.Max(1, total));
                        reportProgress(pct, fn);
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

        private static void DownloadStreamWithCap(Stream src, string dstPath, long maxBytes)
        {
            using (src)
            using (FileStream fs = new FileStream(dstPath, FileMode.Create, FileAccess.Write, FileShare.None))
            {
                byte[] buffer = new byte[65536];
                long total = 0;
                int read;
                while ((read = src.Read(buffer, 0, buffer.Length)) > 0)
                {
                    total += read;
                    if (total > maxBytes)
                    {
                        throw new IOException("Downloaded file exceeded size limit (" + maxBytes + " bytes)");
                    }
                    fs.Write(buffer, 0, read);
                }
            }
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
            using (FileStream fs = File.OpenRead(filePath))
            using (SHA1 sha = SHA1.Create())
            {
                byte[] hash = sha.ComputeHash(fs);
                StringBuilder sb = new StringBuilder(hash.Length * 2);
                for (int i = 0; i < hash.Length; i++)
                {
                    sb.Append(hash[i].ToString("x2"));
                }
                return sb.ToString();
            }
        }
    }
}
