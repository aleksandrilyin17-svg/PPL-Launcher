using System;
using System.IO;
using System.Net;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Threading;

namespace PplLauncher
{
    public static class Program
    {
        [STAThread]
        public static int Main(string[] args)
        {
            // Windows 10/11 TLS 1.2+1.3, connection pool, multi-core JIT & native Rust core
            NetCompat.ConfigureNetwork();
            NetCompat.EnableMultiCoreJit();
            NativeCore.EnsureLoaded();

            string previewPath = null;
            string setupPreviewPath = null;
            string startTab = "play";
            string previewState = "normal";
            bool selfTest = false;
            bool forceSetup = false;
            string selfTestOut = null;

            if (args != null)
            {
                for (int i = 0; i < args.Length; i++)
                {
                    string arg = args[i];
                    if (string.Equals(arg, "--self-test", StringComparison.OrdinalIgnoreCase))
                    {
                        selfTest = true;
                    }
                    else if (string.Equals(arg, "--setup", StringComparison.OrdinalIgnoreCase))
                    {
                        forceSetup = true;
                    }
                    else if (string.Equals(arg, "--self-test-out", StringComparison.OrdinalIgnoreCase) && i + 1 < args.Length)
                    {
                        selfTestOut = args[++i];
                    }
                    else if (string.Equals(arg, "--render-preview", StringComparison.OrdinalIgnoreCase) && i + 1 < args.Length)
                    {
                        previewPath = args[++i];
                    }
                    else if (string.Equals(arg, "--render-setup-preview", StringComparison.OrdinalIgnoreCase) && i + 1 < args.Length)
                    {
                        setupPreviewPath = args[++i];
                    }
                    else if (string.Equals(arg, "--tab", StringComparison.OrdinalIgnoreCase) && i + 1 < args.Length)
                    {
                        startTab = args[++i];
                    }
                    else if (string.Equals(arg, "--preview-state", StringComparison.OrdinalIgnoreCase) && i + 1 < args.Length)
                    {
                        previewState = args[++i];
                    }
                    else if (string.Equals(arg, "--simulate-date", StringComparison.OrdinalIgnoreCase) && i + 1 < args.Length)
                    {
                        HolidayClock.TryParseAndSetSimulatedDate(args[++i]);
                    }
                }
            }

            bool isHeadlessPreview = !string.IsNullOrEmpty(previewPath) || !string.IsNullOrEmpty(setupPreviewPath);
            LauncherBootstrap.Initialize(selfTest || !string.IsNullOrEmpty(previewPath));

            if (selfTest)
            {
                return RunSelfTest(selfTestOut);
            }

            AppDomain.CurrentDomain.UnhandledException += delegate(object s, UnhandledExceptionEventArgs ev)
            {
                WriteCrashLog("AppDomain.UnhandledException", ev != null ? ev.ExceptionObject as Exception : null);
            };
            TaskScheduler.UnobservedTaskException += delegate(object s, UnobservedTaskExceptionEventArgs ev)
            {
                if (ev != null)
                {
                    WriteCrashLog("TaskScheduler.UnobservedTaskException", ev.Exception);
                    ev.SetObserved();
                }
            };

            Application app = new Application();
            app.ShutdownMode = ShutdownMode.OnExplicitShutdown;
            app.DispatcherUnhandledException += delegate(object s, DispatcherUnhandledExceptionEventArgs ev)
            {
                if (ev == null) return;
                WriteCrashLog("DispatcherUnhandledException", ev.Exception);
                if (!isHeadlessPreview)
                {
                    ev.Handled = true;
                    try
                    {
                        MessageBox.Show(
                            Lang.T(
                                "Произошла непредвиденная ошибка интерфейса:\n" + ev.Exception.Message + "\n\nПодробности записаны в " + Path.Combine(LauncherConfig.DataDir, "crash.log"),
                                "An unexpected UI error occurred:\n" + ev.Exception.Message + "\n\nDetails were written to " + Path.Combine(LauncherConfig.DataDir, "crash.log")
                            ),
                            Lang.WindowTitle,
                            MessageBoxButton.OK,
                            MessageBoxImage.Warning
                        );
                    }
                    catch { }
                }
            };

            if (!string.IsNullOrEmpty(setupPreviewPath))
            {
                SetupWindow previewSetup = new SetupWindow(false, false, setupPreviewPath);
                previewSetup.ShowDialog();
                return 0;
            }

            if (string.IsNullOrEmpty(previewPath))
            {
                bool needsFirstSetup = forceSetup || LauncherBootstrap.NeedsFirstRunSetup();
                bool needsAutoRefresh = !needsFirstSetup && LauncherBootstrap.NeedsBundleRefresh();
                if (needsFirstSetup || needsAutoRefresh)
                {
                    SetupWindow setup = new SetupWindow(forceSetup && LauncherBootstrap.IsSetupCompleted, needsAutoRefresh, null);
                    setup.ShowDialog();
                    if (!setup.SetupSucceeded)
                    {
                        return 0;
                    }
                }
            }

            app.ShutdownMode = ShutdownMode.OnMainWindowClose;
            MainWindow win = new MainWindow(previewPath, startTab, previewState);
            return app.Run(win);
        }

        private static void WriteCrashLog(string source, Exception ex)
        {
            try
            {
                string path = Path.Combine(LauncherConfig.DataDir, "crash.log");
                string entry = "[" + DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss") + "] " + source + Environment.NewLine
                    + (ex != null ? ex.ToString() : "<null exception>") + Environment.NewLine + Environment.NewLine;
                File.AppendAllText(path, entry, new UTF8Encoding(false));
            }
            catch { }
        }

        private static int RunSelfTest(string outFile)
        {
            StringBuilder report = new StringBuilder();
            bool allPass = true;
            bool savedIsRu = Lang.IsRu;

            report.AppendLine("=== PPL-Launcher Headless Self-Test ===");

            // 1. MicrosoftAuth XBL JSON parsing + XSTS 2148916233 localization
            try
            {
                string sampleXbl = "{\"Token\":\"t\",\"DisplayClaims\":{\"xui\":[{\"uhs\":\"12345\"}]}}";
                string uhs = MicrosoftAuth.ParseXblUhsFromJson(sampleXbl);

                string sampleXsts = "{\"Identity\":\"0\",\"XErr\":2148916233,\"Message\":\"\",\"Redirect\":\"https://start.ui.xboxlive.com/CreateAccount\"}";
                Lang.IsRu = true;
                string xstsRu = MicrosoftAuth.FormatXstsError(sampleXsts);
                Lang.IsRu = false;
                string xstsEn = MicrosoftAuth.FormatXstsError(sampleXsts);
                Lang.IsRu = savedIsRu;

                bool ok1 = (uhs == "12345")
                    && !string.IsNullOrEmpty(xstsRu) && xstsRu.IndexOf("Xbox", StringComparison.OrdinalIgnoreCase) >= 0
                    && !string.IsNullOrEmpty(xstsEn) && xstsEn.IndexOf("Xbox", StringComparison.OrdinalIgnoreCase) >= 0;
                if (!ok1) allPass = false;

                report.AppendLine("[1] MicrosoftAuth XBL/XSTS: " + (ok1 ? "PASS" : "FAIL"));
                report.AppendLine("    uhs=" + uhs);
                report.AppendLine("    xsts2148916233(ru)=" + xstsRu);
                report.AppendLine("    xsts2148916233(en)=" + xstsEn);
            }
            catch (Exception ex)
            {
                Lang.IsRu = savedIsRu;
                allPass = false;
                report.AppendLine("[1] MicrosoftAuth XBL/XSTS: FAIL (" + ex.Message + ")");
            }

            // 2. PackInstaller mrpack parsing via IList
            try
            {
                string mrpack = PackInstaller.FindMrpackPath();
                string packRes = PackInstaller.SelfTestParseMrpack(mrpack);
                bool ok2 = packRes.StartsWith("PASS", StringComparison.Ordinal)
                    && packRes.IndexOf("total=183", StringComparison.Ordinal) >= 0
                    && packRes.IndexOf("serverOnlySkipped=4", StringComparison.Ordinal) >= 0
                    && packRes.IndexOf("clientFiles=179", StringComparison.Ordinal) >= 0
                    && packRes.IndexOf("overrideMods=4", StringComparison.Ordinal) >= 0;
                if (!ok2) allPass = false;

                report.AppendLine("[2] PackInstaller mrpack: " + (ok2 ? "PASS" : "FAIL"));
                report.AppendLine("    " + packRes);
            }
            catch (Exception ex)
            {
                allPass = false;
                report.AppendLine("[2] PackInstaller mrpack: FAIL (" + ex.Message + ")");
            }

            // 3. GameLauncher dry-run launch plan
            try
            {
                LauncherConfig cfg = LauncherConfig.Load();
                string dryRun = GameLauncher.BuildLaunchDryRunReport(cfg);
                bool ok3 = dryRun.StartsWith("PASS", StringComparison.Ordinal);
                if (!ok3) allPass = false;

                report.AppendLine("[3] GameLauncher dry-run: " + (ok3 ? "PASS" : "FAIL"));
                string[] lines = dryRun.Split(new string[] { "\r\n", "\n" }, StringSplitOptions.None);
                for (int i = 0; i < lines.Length; i++)
                {
                    report.AppendLine("    " + lines[i]);
                }
            }
            catch (Exception ex)
            {
                allPass = false;
                report.AppendLine("[3] GameLauncher dry-run: FAIL (" + ex.Message + ")");
            }

            // 4. Live PepelandChecker SLP ping
            try
            {
                ServerPingResult ping = PepelandChecker.PingAsync().Result;
                bool motdClean = ping != null
                    && (ping.Motd == null
                        || (ping.Motd.IndexOf("System.Collections.ArrayList", StringComparison.Ordinal) < 0
                            && ping.Motd.IndexOf("System.Object[]", StringComparison.Ordinal) < 0));
                bool ok4 = (ping != null && ping.Online && motdClean);
                if (!ok4) allPass = false;

                report.AppendLine("[4] PepelandChecker live ping: " + (ok4 ? "PASS" : "FAIL"));
                if (ping != null)
                {
                    report.AppendLine("    host=" + PepelandChecker.ServerHost
                        + " online=" + ping.Online
                        + " players=" + ping.PlayersOnline + "/" + ping.PlayersMax
                        + " pingMs=" + ping.PingMs
                        + " version=" + ping.VersionName
                        + (string.IsNullOrEmpty(ping.Error) ? "" : (" error=" + ping.Error)));
                }
            }
            catch (Exception ex)
            {
                allPass = false;
                report.AppendLine("[4] PepelandChecker live ping: FAIL (" + ex.Message + ")");
            }

            // 5. HubCosmetics & Advent self-test
            try
            {
                string cosRes = HubCosmetics.SelfTest();
                bool ok5 = cosRes != null && cosRes.StartsWith("PASS", StringComparison.Ordinal);
                if (!ok5) allPass = false;
                report.AppendLine("[5] HubCosmetics & Advent: " + (ok5 ? "PASS" : "FAIL"));
                report.AppendLine("    " + cosRes);
            }
            catch (Exception ex)
            {
                allPass = false;
                report.AppendLine("[5] HubCosmetics & Advent: FAIL (" + ex.Message + ")");
            }

            // 6. HubSchematics bundled catalog self-test
            try
            {
                string schRes = HubSchematics.SelfTest();
                bool ok6 = schRes != null && schRes.StartsWith("PASS", StringComparison.Ordinal);
                if (!ok6) allPass = false;
                report.AppendLine("[6] HubSchematics catalog: " + (ok6 ? "PASS" : "FAIL"));
                report.AppendLine("    " + schRes);
            }
            catch (Exception ex)
            {
                allPass = false;
                report.AppendLine("[6] HubSchematics catalog: FAIL (" + ex.Message + ")");
            }

            // 7. Native Rust Core (ppl_core.dll) FFI self-test
            try
            {
                string rustRes = NativeCore.SelfTest();
                bool ok7 = rustRes != null && rustRes.StartsWith("PASS", StringComparison.Ordinal);
                if (!ok7) allPass = false;
                report.AppendLine("[7] Rust Native Core: " + (ok7 ? "PASS" : "FAIL"));
                report.AppendLine("    " + rustRes);
            }
            catch (Exception ex)
            {
                allPass = false;
                report.AppendLine("[7] Rust Native Core: FAIL (" + ex.Message + ")");
            }

            report.AppendLine("OVERALL: " + (allPass ? "PASS (7/7)" : "FAIL"));
            string output = report.ToString();

            try
            {
                Console.WriteLine(output);
            }
            catch { }

            if (!string.IsNullOrEmpty(outFile))
            {
                try
                {
                    string dir = Path.GetDirectoryName(outFile);
                    if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
                    {
                        Directory.CreateDirectory(dir);
                    }
                    File.WriteAllText(outFile, output, new UTF8Encoding(false));
                }
                catch { }
            }

            return allPass ? 0 : 1;
        }
    }
}
