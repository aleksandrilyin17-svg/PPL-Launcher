using System;
using System.IO;
using System.Net;
using System.Runtime;

namespace PplLauncher
{
    /// <summary>
    /// Windows 10 (1607-22H2) and Windows 11 (21H2-25H2) runtime & networking optimizations.
    /// </summary>
    public static class NetCompat
    {
        private static readonly object Sync = new object();
        private static bool configured;

        public static void ConfigureNetwork()
        {
            if (configured) return;
            lock (Sync)
            {
                if (configured) return;
                configured = true;

                try
                {
                    // .NET Framework 4.x defaults to 2 concurrent connections per host; raise to 16
                    // for fast Modrinth pack downloads, skin loading, and schematic browsing.
                    if (ServicePointManager.DefaultConnectionLimit < 16)
                    {
                        ServicePointManager.DefaultConnectionLimit = 16;
                    }
                    ServicePointManager.Expect100Continue = false;
                }
                catch { }

                try
                {
                    // On .NET 4.7+ (Win10 1703+ & Win11), SystemDefault (0) lets Schannel negotiate
                    // both TLS 1.2 and TLS 1.3 natively. Do NOT clobber SystemDefault to Tls12-only.
                    // On older .NET 4.6.x (stock Win10 1607), default is Ssl3|Tls, so add Tls12 (+ Tls13 if supported).
                    SecurityProtocolType current = ServicePointManager.SecurityProtocol;
                    if (current != (SecurityProtocolType)0)
                    {
                        SecurityProtocolType updated = current | SecurityProtocolType.Tls12;
                        try
                        {
                            // SecurityProtocolType.Tls13 == 12288 on .NET 4.8+ / Win11
                            ServicePointManager.SecurityProtocol = updated | (SecurityProtocolType)12288;
                        }
                        catch
                        {
                            ServicePointManager.SecurityProtocol = updated;
                        }
                    }
                }
                catch
                {
                    try { ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12; } catch { }
                }
            }
        }

        public static void EnableMultiCoreJit()
        {
            try
            {
                string dir = LauncherBootstrap.BootstrapConfigDir;
                if (!Directory.Exists(dir)) Directory.CreateDirectory(dir);
                ProfileOptimization.SetProfileRoot(dir);
                ProfileOptimization.StartProfile("ppl_launcher.prof");
            }
            catch { }
        }
    }
}
