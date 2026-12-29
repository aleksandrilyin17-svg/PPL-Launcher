using System;
using System.IO;
using System.Text;

namespace PplLauncher
{
    public class LauncherConfig
    {
        public const string DefaultMicrosoftClientId = "c36a9fb6-4f2a-41ff-90bd-ae7cc92031eb";

        public string Lang = "ru";
        public int RamMb = 4096;
        public string JavaPath = "";
        public bool AutoJoinPepeland = true;
        public bool LocalMode = false;
        public string LocalUsername = "PPLPlayer";
        public string LastAccountName = "";
        public string LastAccountUuid = "";
        public string MicrosoftClientId = DefaultMicrosoftClientId;
        public string InstalledVersion = "";
        public string GraphicsBackend = "vulkan";
        public int WorkerThreads = 0; // 0 = auto (detected by Rust NativeCore)

        public static string DataDir
        {
            get { return LauncherBootstrap.DataDir; }
        }

        public static string ConfigPath
        {
            get { return Path.Combine(DataDir, "settings.json"); }
        }

        public static LauncherConfig Load()
        {
            try
            {
                if (File.Exists(ConfigPath))
                {
                    string json = File.ReadAllText(ConfigPath, Encoding.UTF8);
                    LauncherConfig cfg = JsonUtil.Deserialize<LauncherConfig>(json);
                    if (cfg != null)
                    {
                        bool migrated = false;
                        if (cfg.RamMb < 2048) { cfg.RamMb = 2048; migrated = true; }
                        if (cfg.RamMb > 12288) { cfg.RamMb = 12288; migrated = true; }
                        if (string.IsNullOrEmpty(cfg.Lang)) { cfg.Lang = "ru"; migrated = true; }
                        if (string.IsNullOrEmpty(cfg.LocalUsername)) { cfg.LocalUsername = "PPLPlayer"; migrated = true; }
                        if (string.IsNullOrWhiteSpace(cfg.MicrosoftClientId) || cfg.MicrosoftClientId.Trim() == "00000000402b5328")
                        {
                            cfg.MicrosoftClientId = DefaultMicrosoftClientId;
                            migrated = true;
                        }
                        string gb = (cfg.GraphicsBackend ?? "").Trim().ToLowerInvariant();
                        if (gb != "vulkan" && gb != "opengl" && gb != "default")
                        {
                            cfg.GraphicsBackend = "vulkan";
                            migrated = true;
                        }
                        else if (cfg.GraphicsBackend != gb)
                        {
                            cfg.GraphicsBackend = gb;
                            migrated = true;
                        }
                        if (cfg.WorkerThreads < 0 || cfg.WorkerThreads > 16)
                        {
                            cfg.WorkerThreads = 0;
                            migrated = true;
                        }
                        if (string.IsNullOrWhiteSpace(cfg.JavaPath) || !File.Exists(cfg.JavaPath))
                        {
                            string detected = GameLauncher.DetectJava25();
                            if (!string.IsNullOrEmpty(detected) && detected != cfg.JavaPath)
                            {
                                cfg.JavaPath = detected;
                                migrated = true;
                            }
                        }
                        if (migrated) cfg.Save();
                        return cfg;
                    }
                }
            }
            catch { }

            LauncherConfig def = new LauncherConfig();
            def.JavaPath = GameLauncher.DetectJava25();
            def.Save();
            return def;
        }

        public void Save()
        {
            string tmp = null;
            try
            {
                string target = ConfigPath;
                string dir = Path.GetDirectoryName(target);
                if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
                {
                    Directory.CreateDirectory(dir);
                }

                string json = JsonUtil.Serialize(this);
                tmp = target + ".tmp." + Guid.NewGuid().ToString("N");
                File.WriteAllText(tmp, json, new UTF8Encoding(false));

                if (File.Exists(target))
                {
                    try
                    {
                        File.Replace(tmp, target, null, true);
                        tmp = null;
                    }
                    catch
                    {
                        File.Copy(tmp, target, true);
                    }
                }
                else
                {
                    File.Move(tmp, target);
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
