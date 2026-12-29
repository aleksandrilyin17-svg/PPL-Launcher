using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Net;
using System.Net.Http;
using System.Text;
using System.Threading.Tasks;

namespace PplLauncher
{
    public class SchematicEntry
    {
        public string Id;
        public string Name;
        public string FileName;
        public string Repo;
        public string Branch;
        public string Category;
        public long Size;
        public string Url;
        public string IssueUrl;
        public bool LocalOnly;
    }

    public static class HubSchematics
    {
        private const string BundledJarName = "ppl-theme-1.5.1+mc26.3.jar";
        private const string CatalogResourcePath = "assets/ppl_theme/schematics_catalog.json";

        private static readonly object Sync = new object();
        private static readonly HttpClient Http = CreateHttpClient();

        public static List<SchematicEntry> Catalog = new List<SchematicEntry>();
        public static List<SchematicEntry> Locals = new List<SchematicEntry>();
        public static HashSet<string> LikedIds = new HashSet<string>();
        public static HashSet<string> FavoriteIds = new HashSet<string>();
        public static HashSet<string> DownloadedFiles = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        public static List<string> CustomRepos = new List<string>();

        static HubSchematics()
        {
            NetCompat.ConfigureNetwork();
        }

        private static HttpClient CreateHttpClient()
        {
            NetCompat.ConfigureNetwork();
            HttpClient client = new HttpClient();
            client.Timeout = TimeSpan.FromSeconds(30);
            client.DefaultRequestHeaders.TryAddWithoutValidation("User-Agent", "PPL-Launcher");
            return client;
        }

        public static string SchematicsDir
        {
            get
            {
                string dir = Path.Combine(PackInstaller.InstanceDir, "schematics");
                try
                {
                    if (!Directory.Exists(dir)) Directory.CreateDirectory(dir);
                }
                catch { }
                return dir;
            }
        }

        private static string ConfigDir
        {
            get { return Path.Combine(PackInstaller.InstanceDir, "config", "ppl-schematics"); }
        }

        private static string StateJsonPath
        {
            get { return Path.Combine(ConfigDir, "state.json"); }
        }

        private static string ReportsJsonPath
        {
            get { return Path.Combine(ConfigDir, "reports.json"); }
        }

        public static void Load()
        {
            lock (Sync)
            {
                LoadStateLocked();

                List<SchematicEntry> loadedCatalog = ReadBundledCatalogEntries();
                Catalog.Clear();
                for (int i = 0; i < loadedCatalog.Count; i++)
                {
                    Catalog.Add(loadedCatalog[i]);
                }

                RefreshLocalsLocked();
            }
        }

        public static List<SchematicEntry> GetCatalogSnapshot()
        {
            lock (Sync) { return new List<SchematicEntry>(Catalog); }
        }

        public static List<SchematicEntry> GetLocalsSnapshot()
        {
            lock (Sync) { return new List<SchematicEntry>(Locals); }
        }

        public static HashSet<string> GetLikedIdsSnapshot()
        {
            lock (Sync) { return new HashSet<string>(LikedIds, StringComparer.Ordinal); }
        }

        public static HashSet<string> GetFavoriteIdsSnapshot()
        {
            lock (Sync) { return new HashSet<string>(FavoriteIds, StringComparer.Ordinal); }
        }

        public static HashSet<string> GetDownloadedFilesSnapshot()
        {
            lock (Sync) { return new HashSet<string>(DownloadedFiles, StringComparer.OrdinalIgnoreCase); }
        }

        public static List<string> GetCustomReposSnapshot()
        {
            lock (Sync) { return new List<string>(CustomRepos); }
        }

        public static Task<int> LoadCustomReposAsync()
        {
            return Task.Run(delegate
            {
                List<string> repos = GetCustomReposSnapshot();
                int totalAdded = 0;
                for (int i = 0; i < repos.Count; i++)
                {
                    string slug = repos[i];
                    if (string.IsNullOrWhiteSpace(slug)) continue;
                    try
                    {
                        totalAdded += ImportFromUrlOrRepoAsync(slug).Result;
                    }
                    catch { }
                }
                return totalAdded;
            });
        }

        public static void RefreshLocals()
        {
            lock (Sync)
            {
                RefreshLocalsLocked();
            }
        }

        private static void RefreshLocalsLocked()
        {
            Locals.Clear();
            DownloadedFiles.Clear();

            try
            {
                string dir = SchematicsDir;
                if (!Directory.Exists(dir)) return;

                List<string> found = new List<string>();
                string[] all = Directory.GetFiles(dir);
                for (int i = 0; i < all.Length; i++)
                {
                    if (IsSchematicFileName(all[i]))
                    {
                        found.Add(all[i]);
                    }
                }

                found.Sort(delegate(string a, string b)
                {
                    return StringComparer.OrdinalIgnoreCase.Compare(Path.GetFileName(a), Path.GetFileName(b));
                });

                for (int i = 0; i < found.Count; i++)
                {
                    string path = found[i];
                    string fn = Path.GetFileName(path);
                    if (string.IsNullOrEmpty(fn)) continue;

                    DownloadedFiles.Add(fn);

                    long size = 0;
                    try
                    {
                        FileInfo fi = new FileInfo(path);
                        size = fi.Length;
                    }
                    catch { }

                    SchematicEntry entry = new SchematicEntry();
                    entry.Id = "local:" + fn;
                    entry.Name = Path.GetFileNameWithoutExtension(fn);
                    entry.FileName = fn;
                    entry.Repo = Lang.T("Локальная папка", "Local folder");
                    entry.Branch = "";
                    entry.Category = Lang.T("Локальные", "Local");
                    entry.Size = size;
                    entry.Url = "";
                    entry.IssueUrl = "";
                    entry.LocalOnly = true;
                    Locals.Add(entry);
                }
            }
            catch { }
        }

        private static void LoadStateLocked()
        {
            LikedIds.Clear();
            FavoriteIds.Clear();
            CustomRepos.Clear();

            try
            {
                if (!File.Exists(StateJsonPath)) return;
                string json = File.ReadAllText(StateJsonPath, Encoding.UTF8);
                IDictionary<string, object> d = JsonUtil.ParseDict(json);
                if (d == null) return;

                if (d.ContainsKey("likes"))
                {
                    IList likes = JsonUtil.AsList(d["likes"]);
                    if (likes != null)
                    {
                        for (int i = 0; i < likes.Count; i++)
                        {
                            if (likes[i] == null) continue;
                            string s = likes[i].ToString().Trim();
                            if (!string.IsNullOrEmpty(s)) LikedIds.Add(s);
                        }
                    }
                }

                if (d.ContainsKey("favorites"))
                {
                    IList favs = JsonUtil.AsList(d["favorites"]);
                    if (favs != null)
                    {
                        for (int i = 0; i < favs.Count; i++)
                        {
                            if (favs[i] == null) continue;
                            string s = favs[i].ToString().Trim();
                            if (!string.IsNullOrEmpty(s)) FavoriteIds.Add(s);
                        }
                    }
                }

                if (d.ContainsKey("customRepos"))
                {
                    IList repos = JsonUtil.AsList(d["customRepos"]);
                    if (repos != null)
                    {
                        HashSet<string> seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
                        for (int i = 0; i < repos.Count; i++)
                        {
                            if (repos[i] == null) continue;
                            string s = repos[i].ToString().Trim();
                            if (!string.IsNullOrEmpty(s) && seen.Add(s))
                            {
                                CustomRepos.Add(s);
                            }
                        }
                    }
                }
            }
            catch { }
        }

        private static void SaveStateLocked()
        {
            List<string> likes = new List<string>(LikedIds);
            likes.Sort(StringComparer.Ordinal);
            List<string> favs = new List<string>(FavoriteIds);
            favs.Sort(StringComparer.Ordinal);

            Dictionary<string, object> o = new Dictionary<string, object>();
            o["likes"] = likes;
            o["favorites"] = favs;
            o["customRepos"] = new List<string>(CustomRepos);

            WriteTextAtomically(StateJsonPath, JsonUtil.Serialize(o));
        }

        public static void ToggleLike(string id)
        {
            if (string.IsNullOrWhiteSpace(id)) return;
            lock (Sync)
            {
                if (!LikedIds.Remove(id))
                {
                    LikedIds.Add(id);
                }
                SaveStateLocked();
            }
        }

        public static void ToggleFavorite(string id)
        {
            if (string.IsNullOrWhiteSpace(id)) return;
            lock (Sync)
            {
                if (!FavoriteIds.Remove(id))
                {
                    FavoriteIds.Add(id);
                }
                SaveStateLocked();
            }
        }

        public static void ReportSchematic(SchematicEntry item, string reason)
        {
            lock (Sync)
            {
                List<object> list = new List<object>();
                try
                {
                    if (File.Exists(ReportsJsonPath))
                    {
                        object parsed = JsonUtil.ParseAny(File.ReadAllText(ReportsJsonPath, Encoding.UTF8));
                        IDictionary<string, object> dict = JsonUtil.AsDict(parsed);
                        IList existing = null;
                        if (dict != null && dict.ContainsKey("reports"))
                        {
                            existing = JsonUtil.AsList(dict["reports"]);
                        }
                        else if (dict == null)
                        {
                            existing = JsonUtil.AsList(parsed);
                        }

                        if (existing != null)
                        {
                            for (int i = 0; i < existing.Count; i++)
                            {
                                if (existing[i] != null) list.Add(existing[i]);
                            }
                        }
                    }
                }
                catch { }

                long ts = (long)(DateTime.UtcNow - new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc)).TotalMilliseconds;
                Dictionary<string, object> rec = new Dictionary<string, object>();
                rec["id"] = item != null ? (item.Id ?? "") : "";
                rec["name"] = item != null ? (item.Name ?? "") : "";
                rec["repo"] = item != null ? (item.Repo ?? "") : "";
                rec["reason"] = (reason ?? "").Trim();
                rec["timestamp"] = ts;
                list.Add(rec);

                Dictionary<string, object> wrapper = new Dictionary<string, object>();
                wrapper["reports"] = list;

                WriteTextAtomically(ReportsJsonPath, JsonUtil.Serialize(wrapper));
            }
        }

        public static Task<bool> DownloadAsync(SchematicEntry item)
        {
            return Task.Run(delegate
            {
                if (item == null || !IsAllowedHttpUrl(item.Url))
                {
                    return false;
                }

                const long MaxSchematicBytes = 50L * 1024L * 1024L;
                string tmp = null;
                try
                {
                    string safeName = SanitizeFileName(item.FileName);
                    if (string.IsNullOrEmpty(safeName))
                    {
                        safeName = ExtractFileNameFromUrl(item.Url);
                    }
                    if (string.IsNullOrEmpty(safeName))
                    {
                        safeName = "schematic.litematic";
                    }

                    string dir = SchematicsDir;
                    string dst = Path.Combine(dir, safeName);
                    tmp = dst + ".tmp." + Guid.NewGuid().ToString("N");

                    using (HttpResponseMessage resp = Http.GetAsync(item.Url, HttpCompletionOption.ResponseHeadersRead).Result)
                    {
                        if (!resp.IsSuccessStatusCode)
                        {
                            return false;
                        }
                        if (resp.Content.Headers.ContentLength.HasValue && resp.Content.Headers.ContentLength.Value > MaxSchematicBytes)
                        {
                            return false;
                        }
                        long written = 0;
                        using (Stream src = resp.Content.ReadAsStreamAsync().Result)
                        using (FileStream fs = new FileStream(tmp, FileMode.Create, FileAccess.Write, FileShare.None))
                        {
                            byte[] buf = new byte[65536];
                            int read;
                            while ((read = src.Read(buf, 0, buf.Length)) > 0)
                            {
                                written += read;
                                if (written > MaxSchematicBytes)
                                {
                                    return false;
                                }
                                fs.Write(buf, 0, read);
                            }
                        }
                        if (written <= 0)
                        {
                            return false;
                        }
                    }

                    if (File.Exists(dst))
                    {
                        try
                        {
                            File.Replace(tmp, dst, null, true);
                            tmp = null;
                        }
                        catch
                        {
                            File.Copy(tmp, dst, true);
                        }
                    }
                    else
                    {
                        File.Move(tmp, dst);
                        tmp = null;
                    }

                    RefreshLocals();
                    return true;
                }
                catch
                {
                    return false;
                }
                finally
                {
                    if (!string.IsNullOrEmpty(tmp) && File.Exists(tmp))
                    {
                        try { File.Delete(tmp); } catch { }
                    }
                }
            });
        }

        public static Task<int> ImportFromUrlOrRepoAsync(string input)
        {
            return Task.Run(delegate
            {
                if (string.IsNullOrWhiteSpace(input)) return 0;
                string trimmed = input.Trim();

                // Case 1: Direct URL to .litematic / .schem / .schematic
                if (trimmed.StartsWith("http://", StringComparison.OrdinalIgnoreCase) ||
                    trimmed.StartsWith("https://", StringComparison.OrdinalIgnoreCase))
                {
                    string pathNoQuery = StripQueryAndFragment(trimmed);
                    if (IsSchematicFileName(pathNoQuery))
                    {
                        string fn = ExtractFileNameFromUrl(trimmed);
                        SchematicEntry direct = new SchematicEntry();
                        direct.Id = "url:" + trimmed;
                        direct.Name = Path.GetFileNameWithoutExtension(fn);
                        direct.FileName = fn;
                        direct.Repo = "Custom URL";
                        direct.Branch = "";
                        direct.Category = Lang.T("Постройки", "Builds");
                        direct.Url = trimmed;
                        direct.IssueUrl = "";
                        direct.LocalOnly = false;

                        bool ok = DownloadAsync(direct).Result;
                        return ok ? 1 : 0;
                    }
                }

                // Case 2: GitHub owner/repo (or https://github.com/owner/repo)
                string repoSlug = ParseGithubRepoSlug(trimmed);
                if (string.IsNullOrEmpty(repoSlug))
                {
                    return 0;
                }

                try
                {
                    string apiUrl = "https://api.github.com/repos/" + repoSlug + "/git/trees/HEAD?recursive=1";
                    using (HttpRequestMessage req = new HttpRequestMessage(HttpMethod.Get, apiUrl))
                    {
                        req.Headers.TryAddWithoutValidation("User-Agent", "PPL-Launcher");
                        req.Headers.TryAddWithoutValidation("Accept", "application/vnd.github+json");

                        using (HttpResponseMessage resp = Http.SendAsync(req).Result)
                        {
                            if (!resp.IsSuccessStatusCode)
                            {
                                return 0;
                            }
                            string json = resp.Content.ReadAsStringAsync().Result;
                            IDictionary<string, object> root = JsonUtil.ParseDict(json);
                            if (root == null || !root.ContainsKey("tree")) return 0;

                            IList tree = JsonUtil.AsList(root["tree"]);
                            if (tree == null) return 0;

                            List<SchematicEntry> newEntries = new List<SchematicEntry>();
                            for (int i = 0; i < tree.Count; i++)
                            {
                                IDictionary<string, object> item = JsonUtil.AsDict(tree[i]);
                                if (item == null) continue;
                                string type = JsonUtil.GetStr(item, "type", "");
                                if (!string.Equals(type, "blob", StringComparison.OrdinalIgnoreCase)) continue;

                                string relPath = JsonUtil.GetStr(item, "path", "");
                                if (string.IsNullOrEmpty(relPath) || !IsSchematicFileName(relPath)) continue;

                                string fn = relPath;
                                int slash = relPath.LastIndexOf('/');
                                if (slash >= 0 && slash + 1 < relPath.Length)
                                {
                                    fn = relPath.Substring(slash + 1);
                                }

                                string id = repoSlug + ":" + relPath;
                                string rawUrl = "https://raw.githubusercontent.com/" + repoSlug + "/HEAD/" + EncodeUrlPath(relPath);
                                string issueUrl = "https://github.com/" + repoSlug + "/issues/new";

                                SchematicEntry se = new SchematicEntry();
                                se.Id = id;
                                se.Name = Path.GetFileNameWithoutExtension(fn);
                                se.FileName = fn;
                                se.Repo = repoSlug;
                                se.Branch = "HEAD";
                                se.Category = "Open-source";
                                se.Size = JsonUtil.GetLong(item, "size", 0);
                                se.Url = rawUrl;
                                se.IssueUrl = issueUrl;
                                se.LocalOnly = false;
                                newEntries.Add(se);
                            }

                            int added = 0;
                            lock (Sync)
                            {
                                HashSet<string> existingIds = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
                                for (int i = 0; i < Catalog.Count; i++)
                                {
                                    if (!string.IsNullOrEmpty(Catalog[i].Id))
                                    {
                                        existingIds.Add(Catalog[i].Id);
                                    }
                                }

                                for (int i = 0; i < newEntries.Count; i++)
                                {
                                    if (existingIds.Add(newEntries[i].Id))
                                    {
                                        Catalog.Add(newEntries[i]);
                                        added++;
                                    }
                                }

                                bool repoKnown = false;
                                for (int i = 0; i < CustomRepos.Count; i++)
                                {
                                    if (string.Equals(CustomRepos[i], repoSlug, StringComparison.OrdinalIgnoreCase))
                                    {
                                        repoKnown = true;
                                        break;
                                    }
                                }
                                if (!repoKnown && newEntries.Count > 0)
                                {
                                    CustomRepos.Add(repoSlug);
                                }
                                if (added > 0 || (!repoKnown && newEntries.Count > 0))
                                {
                                    SaveStateLocked();
                                }
                            }

                            return added;
                        }
                    }
                }
                catch
                {
                    return 0;
                }
            });
        }

        public static string SelfTest()
        {
            try
            {
                List<SchematicEntry> entries = ReadBundledCatalogEntries();
                bool ok = entries.Count > 50;
                string sample = entries.Count > 0 ? entries[0].Name : "<none>";
                return (ok ? "PASS" : "FAIL") + " catalog=" + entries.Count + " sample=" + sample;
            }
            catch (Exception ex)
            {
                return "FAIL " + ex.Message;
            }
        }

        private static List<SchematicEntry> ReadBundledCatalogEntries()
        {
            string json = ReadBundledCatalogJson();
            if (string.IsNullOrWhiteSpace(json))
            {
                return new List<SchematicEntry>();
            }
            return ParseCatalogJson(json);
        }

        private static string ReadBundledCatalogJson()
        {
            // 1. Direct instance\mods\ppl-theme-1.5.1+mc26.3.jar (or any ppl-theme*.jar)
            try
            {
                string modsDir = Path.Combine(PackInstaller.InstanceDir, "mods");
                string primaryJar = Path.Combine(modsDir, BundledJarName);
                if (File.Exists(primaryJar))
                {
                    string json = ReadTextEntryFromZipFile(primaryJar, CatalogResourcePath);
                    if (!string.IsNullOrWhiteSpace(json)) return json;
                }

                if (Directory.Exists(modsDir))
                {
                    string[] jars = Directory.GetFiles(modsDir, "ppl-theme*.jar");
                    for (int i = 0; i < jars.Length; i++)
                    {
                        string json = ReadTextEntryFromZipFile(jars[i], CatalogResourcePath);
                        if (!string.IsNullOrWhiteSpace(json)) return json;
                    }
                }
            }
            catch { }

            // 2. Fallback: nested jar inside PPL-26.3-fabric.mrpack (overrides/mods/ppl-theme*.jar)
            try
            {
                string mrpack = PackInstaller.FindMrpackPath();
                if (!string.IsNullOrEmpty(mrpack) && File.Exists(mrpack))
                {
                    using (ZipArchive mrZip = ZipFile.OpenRead(mrpack))
                    {
                        ZipArchiveEntry jarEntry = mrZip.GetEntry("overrides/mods/" + BundledJarName);
                        if (jarEntry == null)
                        {
                            foreach (ZipArchiveEntry e in mrZip.Entries)
                            {
                                string n = e.FullName.Replace('\\', '/');
                                if ((n.StartsWith("overrides/mods/ppl-theme", StringComparison.OrdinalIgnoreCase) ||
                                     n.StartsWith("client-overrides/mods/ppl-theme", StringComparison.OrdinalIgnoreCase)) &&
                                    n.EndsWith(".jar", StringComparison.OrdinalIgnoreCase))
                                {
                                    jarEntry = e;
                                    break;
                                }
                            }
                        }

                        if (jarEntry != null)
                        {
                            using (MemoryStream ms = new MemoryStream())
                            {
                                using (Stream es = jarEntry.Open())
                                {
                                    es.CopyTo(ms);
                                }
                                ms.Position = 0;
                                using (ZipArchive innerZip = new ZipArchive(ms, ZipArchiveMode.Read))
                                {
                                    ZipArchiveEntry catEntry = FindZipEntryIgnoreCase(innerZip, CatalogResourcePath);
                                    if (catEntry != null)
                                    {
                                        using (StreamReader sr = new StreamReader(catEntry.Open(), Encoding.UTF8))
                                        {
                                            return sr.ReadToEnd();
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            catch { }

            return null;
        }

        private static string ReadTextEntryFromZipFile(string zipPath, string entryPath)
        {
            using (ZipArchive zip = ZipFile.OpenRead(zipPath))
            {
                ZipArchiveEntry e = FindZipEntryIgnoreCase(zip, entryPath);
                if (e == null) return null;
                using (StreamReader sr = new StreamReader(e.Open(), Encoding.UTF8))
                {
                    return sr.ReadToEnd();
                }
            }
        }

        private static ZipArchiveEntry FindZipEntryIgnoreCase(ZipArchive zip, string entryPath)
        {
            ZipArchiveEntry exact = zip.GetEntry(entryPath);
            if (exact != null) return exact;
            foreach (ZipArchiveEntry e in zip.Entries)
            {
                string norm = e.FullName.Replace('\\', '/');
                if (string.Equals(norm, entryPath, StringComparison.OrdinalIgnoreCase))
                {
                    return e;
                }
            }
            return null;
        }

        private static List<SchematicEntry> ParseCatalogJson(string json)
        {
            List<SchematicEntry> list = new List<SchematicEntry>();
            object parsed = JsonUtil.ParseAny(json);
            IList arr = JsonUtil.AsList(parsed);
            if (arr == null) return list;

            for (int i = 0; i < arr.Count; i++)
            {
                IDictionary<string, object> o = JsonUtil.AsDict(arr[i]);
                if (o == null) continue;

                SchematicEntry e = new SchematicEntry();
                e.Id = JsonUtil.GetStr(o, "id", "");
                e.Name = JsonUtil.GetStr(o, "name", "Без названия");
                e.FileName = JsonUtil.GetStr(o, "fileName", "schematic.litematic");
                e.Repo = JsonUtil.GetStr(o, "repo", "open-source");
                e.Branch = JsonUtil.GetStr(o, "branch", "main");
                e.Category = JsonUtil.GetStr(o, "category", "Разное");
                e.Size = JsonUtil.GetLong(o, "size", 0);
                e.Url = JsonUtil.GetStr(o, "url", "");
                e.IssueUrl = JsonUtil.GetStr(o, "issueUrl", "");
                e.LocalOnly = false;

                if (string.IsNullOrEmpty(e.Id))
                {
                    e.Id = e.Repo + ":" + e.FileName;
                }
                list.Add(e);
            }
            return list;
        }

        private static bool IsSchematicFileName(string nameOrPath)
        {
            if (string.IsNullOrWhiteSpace(nameOrPath)) return false;
            return nameOrPath.EndsWith(".litematic", StringComparison.OrdinalIgnoreCase) ||
                   nameOrPath.EndsWith(".schem", StringComparison.OrdinalIgnoreCase) ||
                   nameOrPath.EndsWith(".schematic", StringComparison.OrdinalIgnoreCase);
        }

        private static string StripQueryAndFragment(string url)
        {
            int idx = url.IndexOfAny(new char[] { '?', '#' });
            return idx >= 0 ? url.Substring(0, idx) : url;
        }

        private static string ExtractFileNameFromUrl(string url)
        {
            string clean = StripQueryAndFragment(url);
            int slash = clean.LastIndexOf('/');
            string raw = slash >= 0 && slash + 1 < clean.Length ? clean.Substring(slash + 1) : clean;
            try
            {
                raw = Uri.UnescapeDataString(raw);
            }
            catch { }
            string safe = SanitizeFileName(raw);
            return string.IsNullOrEmpty(safe) ? "custom.litematic" : safe;
        }

        private static string SanitizeFileName(string fileName)
        {
            if (string.IsNullOrWhiteSpace(fileName)) return "";
            string baseName = Path.GetFileName(fileName.Trim());
            if (string.IsNullOrEmpty(baseName)) return "";

            char[] invalid = Path.GetInvalidFileNameChars();
            StringBuilder sb = new StringBuilder(baseName.Length);
            for (int i = 0; i < baseName.Length; i++)
            {
                char c = baseName[i];
                bool bad = (c == '/' || c == '\\');
                if (!bad)
                {
                    for (int j = 0; j < invalid.Length; j++)
                    {
                        if (c == invalid[j])
                        {
                            bad = true;
                            break;
                        }
                    }
                }
                sb.Append(bad ? '_' : c);
            }
            string res = sb.ToString().Trim();
            if (res == "." || res == "..") return "";
            return res;
        }

        private static string ParseGithubRepoSlug(string input)
        {
            string s = input.Trim();
            if (s.StartsWith("https://github.com/", StringComparison.OrdinalIgnoreCase))
            {
                s = s.Substring("https://github.com/".Length);
            }
            else if (s.StartsWith("http://github.com/", StringComparison.OrdinalIgnoreCase))
            {
                s = s.Substring("http://github.com/".Length);
            }
            else if (s.StartsWith("github.com/", StringComparison.OrdinalIgnoreCase))
            {
                s = s.Substring("github.com/".Length);
            }

            s = StripQueryAndFragment(s).Trim('/');
            string[] parts = s.Split(new char[] { '/' }, StringSplitOptions.RemoveEmptyEntries);
            if (parts.Length < 2) return "";

            string owner = parts[0].Trim();
            string repo = parts[1].Trim();
            if (repo.EndsWith(".git", StringComparison.OrdinalIgnoreCase) && repo.Length > 4)
            {
                repo = repo.Substring(0, repo.Length - 4);
            }
            if (string.IsNullOrEmpty(owner) || string.IsNullOrEmpty(repo)) return "";
            if (!IsValidGithubSlugSegment(owner) || !IsValidGithubSlugSegment(repo)) return "";
            return owner + "/" + repo;
        }

        private static bool IsValidGithubSlugSegment(string seg)
        {
            if (string.IsNullOrEmpty(seg) || seg == "." || seg == ".." || seg.Contains("..")) return false;
            for (int i = 0; i < seg.Length; i++)
            {
                char c = seg[i];
                bool ok = (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9')
                    || c == '-' || c == '_' || c == '.';
                if (!ok) return false;
            }
            return true;
        }

        private static bool IsAllowedHttpUrl(string url)
        {
            if (string.IsNullOrWhiteSpace(url)) return false;
            Uri uri;
            if (!Uri.TryCreate(url.Trim(), UriKind.Absolute, out uri)) return false;
            return string.Equals(uri.Scheme, Uri.UriSchemeHttp, StringComparison.OrdinalIgnoreCase)
                || string.Equals(uri.Scheme, Uri.UriSchemeHttps, StringComparison.OrdinalIgnoreCase);
        }

        private static string EncodeUrlPath(string relPath)
        {
            string[] segs = relPath.Split('/');
            StringBuilder sb = new StringBuilder();
            for (int i = 0; i < segs.Length; i++)
            {
                if (i > 0) sb.Append('/');
                sb.Append(Uri.EscapeDataString(segs[i]));
            }
            return sb.ToString();
        }

        private static void WriteTextAtomically(string targetPath, string content)
        {
            string tmp = null;
            try
            {
                string dir = Path.GetDirectoryName(targetPath);
                if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
                {
                    Directory.CreateDirectory(dir);
                }
                tmp = targetPath + ".tmp." + Guid.NewGuid().ToString("N");
                File.WriteAllText(tmp, content, new UTF8Encoding(false));

                if (File.Exists(targetPath))
                {
                    try
                    {
                        File.Replace(tmp, targetPath, null, true);
                        tmp = null;
                    }
                    catch
                    {
                        File.Copy(tmp, targetPath, true);
                    }
                }
                else
                {
                    File.Move(tmp, targetPath);
                    tmp = null;
                }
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
