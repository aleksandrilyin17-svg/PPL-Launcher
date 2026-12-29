using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using Microsoft.Win32;

namespace PplLauncher
{
    public static class GameLauncher
    {
        public static string ModrinthMetaDir
        {
            get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "ModrinthApp", "meta"); }
        }

        private static bool IsJava25FolderName(string name)
        {
            if (string.IsNullOrEmpty(name)) return false;
            string lower = name.ToLowerInvariant();
            return lower.Contains("jre25")
                || lower.Contains("jre-25")
                || lower.Contains("jdk25")
                || lower.Contains("jdk-25")
                || lower.Contains("zulu25")
                || lower.Contains("zulu-25")
                || lower.Contains("temurin-25")
                || lower.Contains("java-25")
                || lower.Contains("corretto-25")
                || lower.Contains("liberica-25")
                || lower.Contains("-25.")
                || lower.StartsWith("25.", StringComparison.Ordinal);
        }

        private static string ScanJava25Subdirs(string rootDir)
        {
            if (string.IsNullOrEmpty(rootDir) || !Directory.Exists(rootDir)) return null;
            try
            {
                string[] dirs = Directory.GetDirectories(rootDir);
                Array.Sort(dirs, StringComparer.OrdinalIgnoreCase);
                for (int i = dirs.Length - 1; i >= 0; i--)
                {
                    string folderName = Path.GetFileName(dirs[i]);
                    if (IsJava25FolderName(folderName))
                    {
                        string cand = Path.Combine(dirs[i], "bin", "javaw.exe");
                        if (File.Exists(cand)) return cand;
                    }
                }
            }
            catch { }
            return null;
        }

        private static string DetectJava25FromRegistry()
        {
            string[] regPaths = new string[]
            {
                @"SOFTWARE\JavaSoft\JDK",
                @"SOFTWARE\Eclipse Adoptium\JDK",
                @"SOFTWARE\Azul Systems\Zulu",
                @"SOFTWARE\Microsoft\JDK",
                @"SOFTWARE\BellSoft\Liberica"
            };
            for (int i = 0; i < regPaths.Length; i++)
            {
                try
                {
                    using (RegistryKey baseKey = Registry.LocalMachine.OpenSubKey(regPaths[i]))
                    {
                        if (baseKey == null) continue;
                        string[] subs = baseKey.GetSubKeyNames();
                        Array.Sort(subs, StringComparer.OrdinalIgnoreCase);
                        for (int j = subs.Length - 1; j >= 0; j--)
                        {
                            if (!IsJava25FolderName(subs[j])) continue;
                            using (RegistryKey sub = baseKey.OpenSubKey(subs[j]))
                            {
                                if (sub == null) continue;
                                object home = sub.GetValue("JavaHome") ?? sub.GetValue("InstallationPath");
                                if (home != null)
                                {
                                    string cand = Path.Combine(home.ToString().Trim(), "bin", "javaw.exe");
                                    if (File.Exists(cand)) return cand;
                                }
                                using (RegistryKey msi = sub.OpenSubKey("hotspot\\MSI"))
                                {
                                    if (msi != null)
                                    {
                                        object pathVal = msi.GetValue("Path");
                                        if (pathVal != null)
                                        {
                                            string cand = Path.Combine(pathVal.ToString().Trim(), "bin", "javaw.exe");
                                            if (File.Exists(cand)) return cand;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                catch { }
            }
            return null;
        }

        public static string DetectJava25()
        {
            string rustJava = NativeCore.DetectJava25(RuntimeProvisioner.LauncherJavaDir);
            if (!string.IsNullOrEmpty(rustJava) && File.Exists(rustJava)) return rustJava;

            string launcherJava = RuntimeProvisioner.FindInstalledLauncherJava25();
            if (!string.IsNullOrEmpty(launcherJava)) return launcherJava;

            string found = ScanJava25Subdirs(Path.Combine(ModrinthMetaDir, "java_versions"));
            if (!string.IsNullOrEmpty(found)) return found;

            string pf = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles);
            string pf86 = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86);
            string localApp = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            string appData = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);

            string[] searchRoots = new string[]
            {
                Path.Combine(pf, "Eclipse Adoptium"),
                Path.Combine(pf, "Zulu"),
                Path.Combine(pf, "Java"),
                Path.Combine(pf, "Microsoft"),
                Path.Combine(pf, "BellSoft"),
                Path.Combine(pf, "Amazon Corretto"),
                Path.Combine(pf, "Semeru"),
                Path.Combine(localApp, "Programs", "Eclipse Adoptium"),
                Path.Combine(localApp, "Programs", "Zulu"),
                Path.Combine(localApp, "Programs", "Java"),
                Path.Combine(appData, "PrismLauncher", "java"),
                Path.Combine(localApp, "Packages", "Microsoft.4297127D64EC6_8wekyb3d8bbwe", "LocalCache", "Local", "runtime"),
                Path.Combine(pf86, "Minecraft Launcher", "runtime")
            };

            for (int r = 0; r < searchRoots.Length; r++)
            {
                found = ScanJava25Subdirs(searchRoots[r]);
                if (!string.IsNullOrEmpty(found)) return found;
            }

            found = DetectJava25FromRegistry();
            if (!string.IsNullOrEmpty(found)) return found;

            string envHome = Environment.GetEnvironmentVariable("JAVA_HOME");
            if (!string.IsNullOrEmpty(envHome) && IsJava25FolderName(envHome))
            {
                string cand = Path.Combine(envHome, "bin", "javaw.exe");
                if (File.Exists(cand)) return cand;
            }

            try
            {
                string pathEnv = Environment.GetEnvironmentVariable("PATH") ?? "";
                string[] parts = pathEnv.Split(';');
                for (int i = 0; i < parts.Length; i++)
                {
                    string dir = parts[i].Trim().Trim('"');
                    if (string.IsNullOrEmpty(dir) || !IsJava25FolderName(dir)) continue;
                    string cand = Path.Combine(dir, "javaw.exe");
                    if (File.Exists(cand)) return cand;
                }
            }
            catch { }

            return "javaw.exe";
        }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern uint GetShortPathName(string lpszLongPath, StringBuilder lpszShortPath, uint cchBuffer);

        public static string ArgsFilePath
        {
            get
            {
                string dataDir = LauncherConfig.DataDir;
                if (IsAsciiOnly(dataDir))
                {
                    return Path.Combine(dataDir, "ppl_launch.args");
                }
                string shortDataDir = TryGetAsciiShortPath(dataDir);
                if (!string.IsNullOrEmpty(shortDataDir))
                {
                    return Path.Combine(shortDataDir, "ppl_launch.args");
                }
                string safeTemp = Path.Combine(Path.GetTempPath(), "PPL-Launcher");
                try { if (!Directory.Exists(safeTemp)) Directory.CreateDirectory(safeTemp); } catch { }
                if (IsAsciiOnly(safeTemp))
                {
                    return Path.Combine(safeTemp, "ppl_launch.args");
                }
                string shortTemp = TryGetAsciiShortPath(safeTemp);
                if (!string.IsNullOrEmpty(shortTemp))
                {
                    return Path.Combine(shortTemp, "ppl_launch.args");
                }
                string pub = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData), "PPL-Launcher");
                try { if (!Directory.Exists(pub)) Directory.CreateDirectory(pub); } catch { }
                return Path.Combine(pub, "ppl_launch.args");
            }
        }

        private static string TryGetAsciiShortPath(string path)
        {
            if (string.IsNullOrEmpty(path)) return null;
            try
            {
                StringBuilder sb = new StringBuilder(1024);
                uint len = GetShortPathName(path, sb, (uint)sb.Capacity);
                if (len > 0 && len < sb.Capacity)
                {
                    string sp = sb.ToString();
                    if (!string.IsNullOrEmpty(sp) && IsAsciiOnly(sp)) return sp;
                }
            }
            catch { }
            return null;
        }

        public static void DeleteLaunchArgsFile()
        {
            try
            {
                string path = ArgsFilePath;
                if (File.Exists(path))
                {
                    File.Delete(path);
                }
            }
            catch { }
        }

        public static Process Launch(LauncherConfig cfg, AuthAccount account, Action<string> onLog)
        {
            return Launch(cfg, account, onLog, (Action<Process, int>)null);
        }

        public static Process Launch(LauncherConfig cfg, AuthAccount account, Action<string> onLog, Action<int> onExited)
        {
            return Launch(cfg, account, onLog, onExited == null ? (Action<Process, int>)null : delegate(Process p, int code) { onExited(code); });
        }

        public static Process Launch(LauncherConfig cfg, AuthAccount account, Action<string> onLog, Action<Process, int> onExited)
        {
            Action<string> log = onLog ?? delegate(string m) { };
            LaunchPlan plan = PrepareLaunch(cfg, account, false);

            // Write non-secret args file in ANSI system codepage (Encoding.Default) to ASCII LauncherConfig.DataDir.
            // AccessToken is NEVER written to disk; it is appended directly to ProcessStartInfo.Arguments.
            WriteArgsFileAtomically(plan.ArgsFilePath, plan.ArgsFileContent);

            log("[Launch] Starting " + plan.VersionId + " as " + plan.Username + " (" + plan.RamMb + " MB RAM)");
            log("[Launch] Java: " + plan.JavaExe);
            if (!string.IsNullOrEmpty(plan.HorizonAgentJar))
            {
                log("[Launch] Horizon Rust FFM Agent: " + plan.HorizonAgentJar);
            }
            log("[Launch] Classpath entries: " + plan.ClasspathCount + " (missing: " + plan.MissingLibraryCount + ")");
            log("[Launch] Args file: " + plan.ArgsFilePath);

            ProcessStartInfo psi = new ProcessStartInfo();
            psi.FileName = plan.JavaExe;
            psi.Arguments = "@\"" + plan.ArgsFilePath + "\" --accessToken " + QuoteCommandLineArg(plan.AccessToken);
            psi.WorkingDirectory = plan.InstanceDir;
            psi.UseShellExecute = false;
            psi.RedirectStandardOutput = true;
            psi.RedirectStandardError = true;
            psi.StandardOutputEncoding = Encoding.UTF8;
            psi.StandardErrorEncoding = Encoding.UTF8;
            psi.CreateNoWindow = true;

            Process proc = new Process();
            proc.StartInfo = psi;
            proc.EnableRaisingEvents = true;
            proc.OutputDataReceived += delegate(object s, DataReceivedEventArgs e)
            {
                if (!string.IsNullOrEmpty(e.Data)) log(e.Data);
            };
            proc.ErrorDataReceived += delegate(object s, DataReceivedEventArgs e)
            {
                if (!string.IsNullOrEmpty(e.Data)) log("[ERR] " + e.Data);
            };
            if (onExited != null)
            {
                proc.Exited += delegate(object s, EventArgs e)
                {
                    int exitCode = -1;
                    try { exitCode = proc.ExitCode; } catch { }
                    try { onExited(proc, exitCode); } catch { }
                };
            }

            proc.Start();
            proc.BeginOutputReadLine();
            proc.BeginErrorReadLine();
            log("[Launch] Game PID = " + proc.Id);
            return proc;
        }

        public static string BuildLaunchDryRunReport(LauncherConfig cfg)
        {
            if (cfg == null) cfg = LauncherConfig.Load();
            LaunchPlan plan = PrepareLaunch(cfg, null, true);

            bool javaExists = File.Exists(plan.JavaExe);
            bool hasEnableNativeAccess = plan.ArgsFileContent.IndexOf("--enable-native-access=ALL-UNNAMED", StringComparison.Ordinal) >= 0;
            bool hasAddExports = plan.ArgsFileContent.IndexOf("--add-exports", StringComparison.Ordinal) >= 0
                && plan.ArgsFileContent.IndexOf("java.base/jdk.internal.misc=ALL-UNNAMED", StringComparison.Ordinal) >= 0;
            bool hasAllFourNatives = Directory.Exists(plan.NativeJavaDir)
                && Directory.Exists(plan.NativeJnaDir)
                && Directory.Exists(plan.NativeLwjglDir)
                && Directory.Exists(plan.NativeNettyDir)
                && plan.ArgsFileContent.IndexOf("-Djava.library.path=", StringComparison.Ordinal) >= 0
                && plan.ArgsFileContent.IndexOf("-Djna.tmpdir=", StringComparison.Ordinal) >= 0
                && plan.ArgsFileContent.IndexOf("-Dorg.lwjgl.system.SharedLibraryExtractPath=", StringComparison.Ordinal) >= 0
                && plan.ArgsFileContent.IndexOf("-Dio.netty.native.workdir=", StringComparison.Ordinal) >= 0;
            bool argsPathAscii = IsAsciiOnly(plan.ArgsFilePath);
            bool usesForwardSlashesOnly = (plan.ArgsFileContent.IndexOf('\\') < 0);
            bool noTokenInArgsFile = (plan.ArgsFileContent.IndexOf("--accessToken", StringComparison.Ordinal) < 0);
            bool x64ArchAllowed = !IsDisallowedWindowsNativeArch("org.lwjgl:lwjgl:3.4.3:natives-windows-x86_64")
                && IsDisallowedWindowsNativeArch("org.lwjgl:lwjgl:3.4.3:natives-windows-x86")
                && IsDisallowedWindowsNativeArch("org.lwjgl:lwjgl:3.4.3:natives-windows-arm64");
            string expectedGameDir = QuoteArg(ToSlash(plan.InstanceDir));
            bool hasAbsGameDir = Path.IsPathRooted(plan.InstanceDir)
                && (plan.ArgsFileContent.IndexOf("--gameDir\r\n" + expectedGameDir, StringComparison.Ordinal) >= 0
                    || plan.ArgsFileContent.IndexOf("--gameDir\n" + expectedGameDir, StringComparison.Ordinal) >= 0);
            bool hasHorizonAgent = !NativeCore.IsAvailable
                || (!string.IsNullOrEmpty(plan.HorizonAgentJar)
                    && File.Exists(plan.HorizonAgentJar)
                    && plan.ArgsFileContent.IndexOf("-javaagent:", StringComparison.Ordinal) >= 0);

            bool ok = javaExists
                && plan.VersionId == "26.3-0.20.1"
                && plan.ClasspathLibraryCount >= 70
                && plan.MissingLibraryCount == 0
                && plan.Arm64OrX86IncludedCount == 0
                && hasAllFourNatives
                && hasEnableNativeAccess
                && hasAddExports
                && argsPathAscii
                && usesForwardSlashesOnly
                && noTokenInArgsFile
                && x64ArchAllowed
                && hasAbsGameDir
                && hasHorizonAgent;

            StringBuilder sb = new StringBuilder();
            sb.AppendLine((ok ? "PASS" : "FAIL") + " LaunchDryRun");
            sb.AppendLine("  versionId=" + plan.VersionId);
            sb.AppendLine("  mainClass=" + plan.MainClass);
            sb.AppendLine("  javaExe=" + plan.JavaExe + " exists=" + javaExists);
            sb.AppendLine("  jsonLibrariesTotal=" + plan.TotalJsonLibraries
                + " windowsX64Libs=" + plan.ClasspathLibraryCount
                + " classpathTotal=" + plan.ClasspathCount
                + " missingLibs=" + plan.MissingLibraryCount
                + " arm64OrX86Skipped=" + plan.Arm64OrX86SkippedCount
                + " arm64OrX86Included=" + plan.Arm64OrX86IncludedCount);
            sb.AppendLine("  nativesSubdirs=java,jna,lwjgl,netty allExistAndPassed=" + hasAllFourNatives);
            sb.AppendLine("  jvmJava25Args: enableNativeAccess=" + hasEnableNativeAccess + " addExports=" + hasAddExports + " horizonRustAgent=" + hasHorizonAgent);
            sb.AppendLine("  log4jConfig=" + (string.IsNullOrEmpty(plan.Log4jConfigPath) ? "<none>" : plan.Log4jConfigPath));
            sb.AppendLine("  argsFilePath=" + plan.ArgsFilePath + " ascii=" + argsPathAscii + " noSecretToken=" + noTokenInArgsFile);
            sb.AppendLine("  argsForwardSlashesOnly=" + usesForwardSlashesOnly + " absGameDir=" + hasAbsGameDir + " x64ArchFilter=" + x64ArchAllowed);
            return sb.ToString().TrimEnd();
        }

        private class LaunchPlan
        {
            public string JavaExe = "";
            public string InstanceDir = "";
            public string VersionId = "";
            public string MainClass = "";
            public string Username = "";
            public string AccessToken = "0";
            public int RamMb;
            public int TotalJsonLibraries;
            public int ClasspathLibraryCount;
            public int ClasspathCount;
            public int MissingLibraryCount;
            public List<string> MissingLibraries = new List<string>();
            public int Arm64OrX86SkippedCount;
            public int Arm64OrX86IncludedCount;
            public string NativeJavaDir = "";
            public string NativeJnaDir = "";
            public string NativeLwjglDir = "";
            public string NativeNettyDir = "";
            public string Log4jConfigPath = "";
            public string HorizonAgentJar = "";
            public string ArgsFilePath = "";
            public string ArgsFileContent = "";
        }

        private static LaunchPlan PrepareLaunch(LauncherConfig cfg, AuthAccount account, bool dryRun)
        {
            string javaExe = (cfg == null || string.IsNullOrWhiteSpace(cfg.JavaPath)) ? DetectJava25() : cfg.JavaPath.Trim();
            if (!File.Exists(javaExe))
            {
                string redetected = DetectJava25();
                if (File.Exists(redetected))
                {
                    javaExe = redetected;
                }
            }
            if (!dryRun && !File.Exists(javaExe))
            {
                string resolvedFromPath = FindExecutableOnPath(javaExe);
                if (!string.IsNullOrEmpty(resolvedFromPath))
                {
                    javaExe = resolvedFromPath;
                }
                else
                {
                    throw new FileNotFoundException(Lang.T(
                        "Java 25 не найдена (" + javaExe + "). Установите Java 25 (Zulu/Temurin) или укажите путь в Настройках.",
                        "Java 25 not found (" + javaExe + "). Install Java 25 (Zulu/Temurin) or set the path in Settings."
                    ));
                }
            }

            string inst = PackInstaller.InstanceDir;
            if (!dryRun && !Directory.Exists(Path.Combine(inst, "mods")))
            {
                throw new DirectoryNotFoundException(Lang.T("Сначала нажмите «Установить / Обновить сборку».", "Click 'Install / Update Pack' first."));
            }

            string metaDir;
            string verDir;
            string verId;
            ResolveVersionFolder(out metaDir, out verDir, out verId);

            string libsRoot = Path.Combine(metaDir, "libraries");
            string nativesDir = Path.Combine(metaDir, "natives", verId);
            string assetsDir = Path.Combine(metaDir, "assets");
            string verJsonPath = Path.Combine(verDir, verId + ".json");
            string verJsonText = File.ReadAllText(verJsonPath, Encoding.UTF8);

            IDictionary<string, object> verObj = JsonUtil.ParseDict(verJsonText);
            if (verObj == null)
            {
                throw new Exception("Failed to parse version metadata JSON: " + verJsonPath);
            }

            string mainClass = JsonUtil.GetStr(verObj, "mainClass", "net.fabricmc.loader.impl.launch.knot.KnotClient");
            string assetIndex = "26.3";
            if (verObj.ContainsKey("assetIndex"))
            {
                IDictionary<string, object> ai = JsonUtil.AsDict(verObj["assetIndex"]);
                string id = JsonUtil.GetStr(ai, "id", "");
                if (!string.IsNullOrEmpty(id)) assetIndex = id;
            }

            // Ensure all 4 native subdirectories exist
            string nativeJava = Path.Combine(nativesDir, "java");
            string nativeJna = Path.Combine(nativesDir, "jna");
            string nativeLwjgl = Path.Combine(nativesDir, "lwjgl");
            string nativeNetty = Path.Combine(nativesDir, "netty");
            Directory.CreateDirectory(nativeJava);
            Directory.CreateDirectory(nativeJna);
            Directory.CreateDirectory(nativeLwjgl);
            Directory.CreateDirectory(nativeNetty);

            // Build Windows x64 classpath from version libraries + client jar
            List<string> cp = new List<string>();
            HashSet<string> cpSeen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            List<string> missingLibNames = new List<string>();
            int totalJsonLibs = 0;
            int missingLibs = 0;
            int arm64OrX86Skipped = 0;
            int arm64OrX86Included = 0;

            IList libraries = verObj.ContainsKey("libraries") ? JsonUtil.AsList(verObj["libraries"]) : null;
            if (libraries != null)
            {
                totalJsonLibs = libraries.Count;
                for (int i = 0; i < libraries.Count; i++)
                {
                    IDictionary<string, object> lib = JsonUtil.AsDict(libraries[i]);
                    if (lib == null) continue;

                    if (lib.ContainsKey("include_in_classpath") && !JsonUtil.GetBool(lib, "include_in_classpath", true))
                    {
                        continue;
                    }

                    if (!IsRuleAllowedWindowsX64(lib))
                    {
                        continue;
                    }

                    string name = JsonUtil.GetStr(lib, "name", "");
                    string rel = ResolveLibraryRelativePath(lib, name);
                    if (string.IsNullOrEmpty(rel)) continue;

                    if (IsDisallowedWindowsNativeArch(name) || IsDisallowedWindowsNativeArch(rel))
                    {
                        arm64OrX86Skipped++;
                        continue;
                    }

                    string full = Path.Combine(libsRoot, rel.Replace('/', Path.DirectorySeparatorChar));
                    if (File.Exists(full))
                    {
                        if (cpSeen.Add(full))
                        {
                            cp.Add(ToSlash(EnsureAnsiSafePath(full)));
                            if (IsDisallowedWindowsNativeArch(full)) arm64OrX86Included++;
                        }
                    }
                    else
                    {
                        missingLibs++;
                        if (missingLibNames.Count < 5)
                        {
                            missingLibNames.Add(!string.IsNullOrEmpty(name) ? name : rel);
                        }
                    }
                }
            }

            if (!dryRun && missingLibs > 0)
            {
                string sample = string.Join(", ", missingLibNames.ToArray());
                throw new FileNotFoundException(Lang.T(
                    "Отсутствуют библиотеки Minecraft (" + missingLibs + "): " + sample + ". Нажмите «Установить / Обновить» в Настройках.",
                    "Missing Minecraft libraries (" + missingLibs + "): " + sample + ". Click 'Install / Update' in Settings."
                ));
            }

            int cpLibCount = cp.Count;
            string clientJar = Path.Combine(verDir, verId + ".jar");
            if (File.Exists(clientJar) && cpSeen.Add(clientJar))
            {
                cp.Add(ToSlash(EnsureAnsiSafePath(clientJar)));
            }

            int ramMb = (cfg != null && cfg.RamMb >= 2048) ? cfg.RamMb : 4096;
            bool localMode = (cfg != null && cfg.LocalMode);
            string localUser = (cfg != null && !string.IsNullOrWhiteSpace(cfg.LocalUsername)) ? cfg.LocalUsername.Trim() : "PPLPlayer";
            string username = localMode ? localUser : ((account != null && !string.IsNullOrEmpty(account.Username)) ? account.Username : "Player");
            string offlineUuid = ComputeOfflineUuid(localUser);
            string uuid = localMode ? offlineUuid : ((account != null && !string.IsNullOrEmpty(account.Uuid)) ? account.Uuid : offlineUuid);
            string token = localMode ? "0" : ((account != null && !string.IsNullOrEmpty(account.AccessToken)) ? account.AccessToken : "0");
            string userType = localMode ? "legacy" : "msa";

            // Resolve log4j config file (prefer client-1.21.2.xml from version JSON or active meta/log_configs)
            string log4jFileName = "client-1.21.2.xml";
            if (verObj.ContainsKey("logging"))
            {
                IDictionary<string, object> logging = JsonUtil.AsDict(verObj["logging"]);
                IDictionary<string, object> logClient = (logging != null && logging.ContainsKey("client")) ? JsonUtil.AsDict(logging["client"]) : null;
                IDictionary<string, object> logFile = (logClient != null && logClient.ContainsKey("file")) ? JsonUtil.AsDict(logClient["file"]) : null;
                string id = JsonUtil.GetStr(logFile, "id", "");
                if (!string.IsNullOrEmpty(id)) log4jFileName = id;
            }
            string log4jPath = Path.Combine(metaDir, "log_configs", log4jFileName);
            if (!File.Exists(log4jPath))
            {
                string fallbackLog4j = Path.Combine(metaDir, "log_configs", "client-1.21.2.xml");
                log4jPath = File.Exists(fallbackLog4j) ? fallbackLog4j : "";
            }

            string safeInst = EnsureAnsiSafePath(inst);
            string safeAssetsDir = EnsureAnsiSafePath(assetsDir);
            string safeNativeJava = EnsureAnsiSafePath(nativeJava);
            string safeNativeJna = EnsureAnsiSafePath(nativeJna);
            string safeNativeLwjgl = EnsureAnsiSafePath(nativeLwjgl);
            string safeNativeNetty = EnsureAnsiSafePath(nativeNetty);

            // Resolve optimal multithreading worker pool & apply Vulkan/Sodium/ImmediatelyFast game config
            NativeCore.HardwareInfo hw = NativeCore.GetHardwareInfo();
            int workers = ResolveWorkerThreads(cfg, hw);
            int concGc = Math.Max(1, Math.Min(4, workers / 2));
            string backend = NormalizeGraphicsBackend(cfg != null ? cfg.GraphicsBackend : "vulkan");
            if (!dryRun)
            {
                ApplyGraphicsAndMultithreadConfigs(inst, backend, workers);
            }

            List<string> args = new List<string>();
            args.Add("-Xmx" + ramMb + "M");
            args.Add("-Xms1024M");
            args.Add("-XX:+UseG1GC");
            args.Add("-XX:+UnlockExperimentalVMOptions");
            args.Add("-XX:G1NewSizePercent=20");
            args.Add("-XX:G1ReservePercent=20");
            args.Add("-XX:MaxGCPauseMillis=25");
            args.Add("-XX:G1HeapRegionSize=32M");
            args.Add("-XX:ParallelGCThreads=" + workers);
            args.Add("-XX:ConcGCThreads=" + concGc);
            args.Add("-Djava.util.concurrent.ForkJoinPool.common.parallelism=" + workers);
            args.Add("-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump");
            args.Add("-XX:StackShadowPages=32");
            args.Add("--enable-native-access=ALL-UNNAMED");
            string horizonAgentJar = "";
            if (NativeCore.IsAvailable)
            {
                string extractedJar = NativeCore.ExtractHorizonAgentJarPath();
                string rustDllPath = NativeCore.LoadedPath;
                if (!string.IsNullOrEmpty(extractedJar) && File.Exists(extractedJar)
                    && !string.IsNullOrEmpty(rustDllPath) && File.Exists(rustDllPath))
                {
                    string safeAgent = EnsureAnsiSafePath(extractedJar);
                    string safeDll = EnsureAnsiSafePath(rustDllPath);
                    if (safeAgent.IndexOf('=') < 0 && CanRepresentInAnsi(safeAgent) && CanRepresentInAnsi(safeDll))
                    {
                        horizonAgentJar = safeAgent;
                        args.Add(QuoteArg("-javaagent:" + ToSlash(safeAgent) + "=" + ToSlash(safeDll)));
                    }
                }
            }
            args.Add("--add-exports");
            args.Add("java.base/jdk.internal.misc=ALL-UNNAMED");
            args.Add("-XX:+UnlockDiagnosticVMOptions");
            args.Add("-XX:-UseBASE64Intrinsics");
            args.Add(QuoteArg("-DFabricMcEmu= net.minecraft.client.main.Main "));
            args.Add(QuoteArg("-Djava.library.path=" + ToSlash(safeNativeJava)));
            args.Add(QuoteArg("-Djna.tmpdir=" + ToSlash(safeNativeJna)));
            args.Add(QuoteArg("-Dorg.lwjgl.system.SharedLibraryExtractPath=" + ToSlash(safeNativeLwjgl)));
            args.Add(QuoteArg("-Dio.netty.native.workdir=" + ToSlash(safeNativeNetty)));
            if (!string.IsNullOrEmpty(log4jPath))
            {
                string log4jUri = FormatFileUri(log4jPath);
                args.Add(QuoteArg("-Dlog4j.configurationFile=" + log4jUri));
            }
            args.Add("-Dstdout.encoding=UTF-8");
            args.Add("-Dstderr.encoding=UTF-8");
            args.Add("-Dminecraft.launcher.brand=PPL-Launcher");
            args.Add("-Dminecraft.launcher.version=1.0.3");
            args.Add("-cp");
            args.Add(QuoteArg(string.Join(";", cp.ToArray())));
            args.Add(mainClass);

            args.Add("--username");
            args.Add(QuoteArg(username));
            args.Add("--version");
            args.Add(QuoteArg(verId));
            args.Add("--gameDir");
            args.Add(QuoteArg(ToSlash(safeInst)));
            args.Add("--assetsDir");
            args.Add(QuoteArg(ToSlash(safeAssetsDir)));
            args.Add("--assetIndex");
            args.Add(QuoteArg(assetIndex));
            args.Add("--uuid");
            args.Add(QuoteArg(uuid));
            args.Add("--userType");
            args.Add(userType);
            args.Add("--versionType");
            args.Add("release");

            if (cfg != null && cfg.AutoJoinPepeland && !localMode)
            {
                args.Add("--quickPlayMultiplayer");
                args.Add(QuoteArg(PepelandChecker.ServerHost));
            }

            StringBuilder ab = new StringBuilder();
            for (int i = 0; i < args.Count; i++)
            {
                ab.AppendLine(args[i]);
            }

            LaunchPlan plan = new LaunchPlan();
            plan.JavaExe = javaExe;
            plan.InstanceDir = safeInst;
            plan.VersionId = verId;
            plan.MainClass = mainClass;
            plan.Username = username;
            plan.AccessToken = token;
            plan.RamMb = ramMb;
            plan.TotalJsonLibraries = totalJsonLibs;
            plan.ClasspathLibraryCount = cpLibCount;
            plan.ClasspathCount = cp.Count;
            plan.MissingLibraryCount = missingLibs;
            plan.MissingLibraries = missingLibNames;
            plan.Arm64OrX86SkippedCount = arm64OrX86Skipped;
            plan.Arm64OrX86IncludedCount = arm64OrX86Included;
            plan.NativeJavaDir = nativeJava;
            plan.NativeJnaDir = nativeJna;
            plan.NativeLwjglDir = nativeLwjgl;
            plan.NativeNettyDir = nativeNetty;
            plan.Log4jConfigPath = log4jPath;
            plan.HorizonAgentJar = horizonAgentJar;
            plan.ArgsFilePath = ArgsFilePath;
            plan.ArgsFileContent = ab.ToString();
            return plan;
        }

        public static string NormalizeGraphicsBackend(string raw)
        {
            string s = (raw ?? "").Trim().ToLowerInvariant();
            if (s == "opengl" || s == "default") return s;
            return "vulkan";
        }

        public static int ResolveWorkerThreads(LauncherConfig cfg, NativeCore.HardwareInfo hw)
        {
            int manual = (cfg != null) ? cfg.WorkerThreads : 0;
            if (manual >= 1 && manual <= 16) return manual;
            int rec = (int)hw.RecommendedWorkers;
            return Math.Max(1, Math.Min(12, rec > 0 ? rec : 2));
        }

        private static void ApplyGraphicsAndMultithreadConfigs(string instanceDir, string backend, int workers)
        {
            try
            {
                // 1. Patch Minecraft 26.3 options.txt via Rust atomic patcher (preferredGraphicsBackend:"vulkan" + async chunk writes)
                string optionsPath = Path.Combine(instanceDir, "options.txt");
                string patches = "preferredGraphicsBackend:\"" + backend + "\"\nsyncChunkWrites:false\n";
                if (!NativeCore.PatchMcOptions(optionsPath, patches))
                {
                    PatchOptionsManagedFallback(optionsPath, backend);
                }

                // 2. Tune Sodium 0.9.4 async chunk builder worker threads & culling in config/sodium-options.json
                string configDir = Path.Combine(instanceDir, "config");
                Directory.CreateDirectory(configDir);
                string sodiumPath = Path.Combine(configDir, "sodium-options.json");
                IDictionary<string, object> sodiumObj = File.Exists(sodiumPath)
                    ? JsonUtil.ParseDict(File.ReadAllText(sodiumPath, Encoding.UTF8))
                    : null;
                if (sodiumObj != null && sodiumObj.ContainsKey("performance"))
                {
                    IDictionary<string, object> perf = JsonUtil.AsDict(sodiumObj["performance"]);
                    if (perf != null)
                    {
                        perf["chunk_builder_threads"] = Math.Max(1, Math.Min(8, workers));
                        perf["chunk_build_defer_mode"] = "ALWAYS";
                        perf["use_entity_culling"] = true;
                        perf["use_block_face_culling"] = true;
                        perf["use_fog_occlusion"] = true;
                        perf["animate_only_visible_textures"] = true;
                        WriteUtf8Atomically(sodiumPath, JsonUtil.Serialize(sodiumObj));
                    }
                }

                // 3. Keep ImmediatelyFast HUD/font/map atlas batching & FBO optimization enabled
                string ifPath = Path.Combine(configDir, "immediatelyfast.json");
                IDictionary<string, object> ifObj = File.Exists(ifPath)
                    ? JsonUtil.ParseDict(File.ReadAllText(ifPath, Encoding.UTF8))
                    : null;
                if (ifObj != null)
                {
                    ifObj["enhanced_batching"] = true;
                    ifObj["font_atlas_resizing"] = true;
                    ifObj["map_atlas_generation"] = true;
                    ifObj["avoid_redundant_framebuffer_switching"] = true;
                    ifObj["batch_animated_item_updates"] = true;
                    ifObj["fast_gui_layer_lookup"] = true;
                    WriteUtf8Atomically(ifPath, JsonUtil.Serialize(ifObj));
                }
            }
            catch { }
        }

        private static void PatchOptionsManagedFallback(string optionsPath, string backend)
        {
            try
            {
                List<string> lines = File.Exists(optionsPath)
                    ? new List<string>(File.ReadAllLines(optionsPath, Encoding.UTF8))
                    : new List<string>();
                bool setBackend = false;
                bool setSync = false;
                for (int i = 0; i < lines.Count; i++)
                {
                    if (lines[i].StartsWith("preferredGraphicsBackend:", StringComparison.Ordinal))
                    {
                        lines[i] = "preferredGraphicsBackend:\"" + backend + "\"";
                        setBackend = true;
                    }
                    else if (lines[i].StartsWith("syncChunkWrites:", StringComparison.Ordinal))
                    {
                        lines[i] = "syncChunkWrites:false";
                        setSync = true;
                    }
                }
                if (!setBackend) lines.Add("preferredGraphicsBackend:\"" + backend + "\"");
                if (!setSync) lines.Add("syncChunkWrites:false");
                WriteUtf8Atomically(optionsPath, string.Join("\n", lines.ToArray()) + "\n");
            }
            catch { }
        }

        private static void WriteUtf8Atomically(string path, string content)
        {
            string tmp = path + ".tmp." + Guid.NewGuid().ToString("N");
            try
            {
                File.WriteAllText(tmp, content, new UTF8Encoding(false));
                if (File.Exists(path))
                {
                    try { File.Replace(tmp, path, null, true); tmp = null; }
                    catch { File.Copy(tmp, path, true); }
                }
                else
                {
                    File.Move(tmp, path);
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

        private static string ComputeOfflineUuid(string username)
        {
            return NativeCore.OfflineUuidV3(username);
        }

        private static void ResolveVersionFolder(out string metaDir, out string verDir, out string verId)
        {
            string preferredId = PackInstaller.ReadPackFabricVersionId(PackInstaller.FindMrpackPath());
            if (string.IsNullOrEmpty(preferredId)) preferredId = "26.3-0.20.1";

            string[] metaRoots = new string[]
            {
                ModrinthMetaDir,
                RuntimeProvisioner.LauncherMetaDir
            };

            // 1. Prefer a meta root that already has the complete version (json + jar + libs + assets)
            for (int m = 0; m < metaRoots.Length; m++)
            {
                string root = metaRoots[m];
                if (RuntimeProvisioner.IsMetaCompleteForVersion(root, preferredId))
                {
                    metaDir = root;
                    verDir = Path.Combine(root, "versions", preferredId);
                    verId = preferredId;
                    return;
                }
            }

            // 2. Fallback: exact preferredId folder with json + jar in either meta root
            for (int m = 0; m < metaRoots.Length; m++)
            {
                string root = metaRoots[m];
                string prefDir = Path.Combine(root, "versions", preferredId);
                string prefJson = Path.Combine(prefDir, preferredId + ".json");
                string prefJar = Path.Combine(prefDir, preferredId + ".jar");
                if (File.Exists(prefJson) && File.Exists(prefJar))
                {
                    metaDir = root;
                    verDir = prefDir;
                    verId = preferredId;
                    return;
                }
            }

            // 3. Fallback: pick highest valid 26.3-* folder across either meta root
            for (int m = 0; m < metaRoots.Length; m++)
            {
                string root = metaRoots[m];
                string versionsRoot = Path.Combine(root, "versions");
                if (!Directory.Exists(versionsRoot)) continue;

                List<string> candidates = new List<string>();
                foreach (string d in Directory.GetDirectories(versionsRoot, "26.3-*"))
                {
                    string name = Path.GetFileName(d);
                    string json = Path.Combine(d, name + ".json");
                    string jar = Path.Combine(d, name + ".jar");
                    if (File.Exists(json) && File.Exists(jar))
                    {
                        candidates.Add(d);
                    }
                }
                if (candidates.Count > 0)
                {
                    candidates.Sort(delegate(string a, string b)
                    {
                        return CompareFabricVersionNames(Path.GetFileName(a), Path.GetFileName(b));
                    });
                    metaDir = root;
                    verDir = candidates[candidates.Count - 1];
                    verId = Path.GetFileName(verDir);
                    return;
                }
            }

            throw new FileNotFoundException(Lang.T(
                "Файлы Minecraft 26.3 Fabric не установлены. Нажмите «Установить / Обновить» или «Играть» при подключённом интернете.",
                "Minecraft 26.3 Fabric runtime is not installed yet. Click 'Install / Update' or 'Play' while online."
            ));
        }

        private static int CompareFabricVersionNames(string a, string b)
        {
            string sa = ExtractLoaderPart(a);
            string sb = ExtractLoaderPart(b);
            string[] pa = sa.Split('.');
            string[] pb = sb.Split('.');
            int max = Math.Max(pa.Length, pb.Length);
            for (int i = 0; i < max; i++)
            {
                int na = 0;
                int nb = 0;
                if (i < pa.Length) int.TryParse(pa[i], out na);
                if (i < pb.Length) int.TryParse(pb[i], out nb);
                if (na != nb) return na.CompareTo(nb);
            }
            return string.Compare(a, b, StringComparison.OrdinalIgnoreCase);
        }

        private static string ExtractLoaderPart(string versionFolderName)
        {
            if (string.IsNullOrEmpty(versionFolderName)) return "";
            int dash = versionFolderName.IndexOf('-');
            return (dash >= 0 && dash + 1 < versionFolderName.Length) ? versionFolderName.Substring(dash + 1) : versionFolderName;
        }

        internal static bool IsRuleAllowedWindowsX64(IDictionary<string, object> lib)
        {
            if (lib == null || !lib.ContainsKey("rules")) return true;
            IList rules = JsonUtil.AsList(lib["rules"]);
            if (rules == null || rules.Count == 0) return true;

            bool allowed = false;
            for (int i = 0; i < rules.Count; i++)
            {
                IDictionary<string, object> r = JsonUtil.AsDict(rules[i]);
                if (r == null) continue;

                string action = JsonUtil.GetStr(r, "action", "allow");
                bool matches = true;

                if (r.ContainsKey("os"))
                {
                    IDictionary<string, object> os = JsonUtil.AsDict(r["os"]);
                    if (os != null)
                    {
                        string osName = JsonUtil.GetStr(os, "name", "");
                        if (!string.IsNullOrEmpty(osName))
                        {
                            bool isWin = string.Equals(osName, "windows", StringComparison.OrdinalIgnoreCase)
                                || string.Equals(osName, "windows-x86_64", StringComparison.OrdinalIgnoreCase)
                                || string.Equals(osName, "windows-x64", StringComparison.OrdinalIgnoreCase);
                            if (!isWin) matches = false;
                        }

                        string osArch = JsonUtil.GetStr(os, "arch", "");
                        if (!string.IsNullOrEmpty(osArch))
                        {
                            bool isX64 = string.Equals(osArch, "x64", StringComparison.OrdinalIgnoreCase)
                                || string.Equals(osArch, "amd64", StringComparison.OrdinalIgnoreCase)
                                || string.Equals(osArch, "x86_64", StringComparison.OrdinalIgnoreCase);
                            if (!isX64) matches = false;
                        }
                    }
                }

                if (matches)
                {
                    allowed = string.Equals(action, "allow", StringComparison.OrdinalIgnoreCase);
                }
            }

            return allowed;
        }

        internal static bool IsDisallowedWindowsNativeArch(string s)
        {
            if (string.IsNullOrEmpty(s)) return false;
            if (s.IndexOf("natives-windows-arm64", StringComparison.OrdinalIgnoreCase) >= 0) return true;
            if (s.IndexOf("natives-windows-32", StringComparison.OrdinalIgnoreCase) >= 0) return true;
            // Match 32-bit natives-windows-x86 without falsely rejecting 64-bit natives-windows-x86_64 / x86-64
            int idx = s.IndexOf("natives-windows-x86", StringComparison.OrdinalIgnoreCase);
            while (idx >= 0)
            {
                int after = idx + "natives-windows-x86".Length;
                bool is64 = (after + 3 <= s.Length
                    && (s[after] == '_' || s[after] == '-')
                    && s[after + 1] == '6'
                    && s[after + 2] == '4')
                    || (after + 2 <= s.Length && s[after] == '6' && s[after + 1] == '4');
                if (!is64) return true;
                idx = s.IndexOf("natives-windows-x86", after, StringComparison.OrdinalIgnoreCase);
            }
            return false;
        }

        internal static string ResolveLibraryRelativePath(IDictionary<string, object> lib, string name)
        {
            if (lib != null && lib.ContainsKey("downloads"))
            {
                IDictionary<string, object> downloads = JsonUtil.AsDict(lib["downloads"]);
                if (downloads != null && downloads.ContainsKey("artifact"))
                {
                    IDictionary<string, object> art = JsonUtil.AsDict(downloads["artifact"]);
                    string path = JsonUtil.GetStr(art, "path", "");
                    if (!string.IsNullOrEmpty(path)) return path;
                }
            }
            return MavenToPath(name);
        }

        internal static string MavenToRelativeSlashPath(string coord)
        {
            string p = MavenToPath(coord);
            return string.IsNullOrEmpty(p) ? null : p.Replace('\\', '/');
        }

        private static string MavenToPath(string coord)
        {
            if (string.IsNullOrEmpty(coord)) return null;
            string ext = "jar";
            int atIdx = coord.IndexOf('@');
            if (atIdx >= 0)
            {
                if (atIdx + 1 < coord.Length) ext = coord.Substring(atIdx + 1);
                coord = coord.Substring(0, atIdx);
            }

            string[] parts = coord.Split(':');
            if (parts.Length < 3) return null;
            string group = parts[0].Replace('.', Path.DirectorySeparatorChar);
            string art = parts[1];
            string ver = parts[2];
            string classifier = (parts.Length >= 4 && !string.IsNullOrEmpty(parts[3])) ? ("-" + parts[3]) : "";
            string file = art + "-" + ver + classifier + "." + ext;
            return Path.Combine(group, art, ver, file);
        }

        private static string FormatFileUri(string path)
        {
            try
            {
                string full = Path.GetFullPath(EnsureAnsiSafePath(path));
                return new Uri(full).AbsoluteUri;
            }
            catch
            {
                return "file:///" + ToSlash(path).Replace(" ", "%20");
            }
        }

        private static bool CanRepresentInAnsi(string s)
        {
            if (string.IsNullOrEmpty(s)) return true;
            try
            {
                byte[] bytes = Encoding.Default.GetBytes(s);
                string roundTrip = Encoding.Default.GetString(bytes);
                return string.Equals(s, roundTrip, StringComparison.Ordinal);
            }
            catch
            {
                return false;
            }
        }

        private static string EnsureAnsiSafePath(string path)
        {
            if (string.IsNullOrEmpty(path) || CanRepresentInAnsi(path))
            {
                return path;
            }
            try
            {
                StringBuilder sb = new StringBuilder(1024);
                uint len = GetShortPathName(path, sb, (uint)sb.Capacity);
                if (len > 0 && len < sb.Capacity)
                {
                    string shortPath = sb.ToString();
                    if (!string.IsNullOrEmpty(shortPath) && CanRepresentInAnsi(shortPath))
                    {
                        return shortPath;
                    }
                }
            }
            catch { }
            return path;
        }

        private static string ToSlash(string path)
        {
            return string.IsNullOrEmpty(path) ? "" : path.Replace('\\', '/');
        }

        private static string QuoteArg(string value)
        {
            if (value == null) return "\"\"";
            string clean = value.Replace("\r", "").Replace("\n", "");
            string escaped = clean.Replace("\\", "\\\\").Replace("\"", "\\\"");
            return "\"" + escaped + "\"";
        }

        private static string QuoteCommandLineArg(string value)
        {
            if (value == null) return "\"\"";
            string clean = value.Replace("\r", "").Replace("\n", "").Replace("\0", "");
            return "\"" + clean.Replace("\\", "\\\\").Replace("\"", "\\\"") + "\"";
        }

        private static string FindExecutableOnPath(string exeName)
        {
            if (string.IsNullOrWhiteSpace(exeName)) return null;
            try
            {
                string pathEnv = Environment.GetEnvironmentVariable("PATH") ?? "";
                string[] parts = pathEnv.Split(';');
                for (int i = 0; i < parts.Length; i++)
                {
                    string dir = parts[i].Trim().Trim('"');
                    if (string.IsNullOrEmpty(dir)) continue;
                    string cand = Path.Combine(dir, exeName);
                    if (File.Exists(cand)) return cand;
                }
            }
            catch { }
            return null;
        }

        private static bool IsAsciiOnly(string s)
        {
            if (string.IsNullOrEmpty(s)) return false;
            for (int i = 0; i < s.Length; i++)
            {
                if (s[i] > 127) return false;
            }
            return true;
        }

        private static void WriteArgsFileAtomically(string path, string content)
        {
            string dir = Path.GetDirectoryName(path);
            if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
            {
                Directory.CreateDirectory(dir);
            }
            string tmp = path + ".tmp." + Guid.NewGuid().ToString("N");
            try
            {
                File.WriteAllText(tmp, content, Encoding.Default);
                if (File.Exists(path))
                {
                    try
                    {
                        File.Replace(tmp, path, null, true);
                        tmp = null;
                    }
                    catch
                    {
                        File.Copy(tmp, path, true);
                    }
                }
                else
                {
                    File.Move(tmp, path);
                    tmp = null;
                }
            }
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
