using System;
using System.Collections.Generic;
using System.IO;

namespace PplLauncher
{
    public class ShotEntry
    {
        public string FileName;
        public string FullPath;
        public long SizeBytes;
        public DateTime Modified;
    }

    public static class HubScreenshots
    {
        public static string ShotsDir
        {
            get
            {
                string dir = Path.Combine(PackInstaller.InstanceDir, "screenshots");
                try
                {
                    if (!Directory.Exists(dir)) Directory.CreateDirectory(dir);
                }
                catch { }
                return dir;
            }
        }

        public static List<ShotEntry> LoadShots()
        {
            List<ShotEntry> list = new List<ShotEntry>();
            try
            {
                string dir = ShotsDir;
                if (!Directory.Exists(dir)) return list;

                string[] files = Directory.GetFiles(dir, "*.png");
                for (int i = 0; i < files.Length; i++)
                {
                    try
                    {
                        FileInfo fi = new FileInfo(files[i]);
                        if (!fi.Exists) continue;

                        ShotEntry entry = new ShotEntry();
                        entry.FileName = fi.Name;
                        entry.FullPath = fi.FullName;
                        entry.SizeBytes = fi.Length;
                        entry.Modified = fi.LastWriteTime;
                        list.Add(entry);
                    }
                    catch { }
                }

                list.Sort(delegate(ShotEntry a, ShotEntry b)
                {
                    return b.Modified.CompareTo(a.Modified);
                });
            }
            catch { }

            return list;
        }

        public static bool DeleteShot(string fullPath)
        {
            if (string.IsNullOrWhiteSpace(fullPath)) return false;
            try
            {
                string rootFull = Path.GetFullPath(ShotsDir);
                if (!rootFull.EndsWith(Path.DirectorySeparatorChar.ToString()))
                {
                    rootFull = rootFull + Path.DirectorySeparatorChar;
                }
                string targetFull = Path.GetFullPath(fullPath);
                if (!targetFull.StartsWith(rootFull, StringComparison.OrdinalIgnoreCase))
                {
                    return false;
                }
                if (!File.Exists(targetFull)) return false;
                File.Delete(targetFull);
                return true;
            }
            catch
            {
                return false;
            }
        }
    }
}
