using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;

namespace PplLauncher
{
    /// <summary>
    /// Embedded native Rust core (ppl_core.dll) loader and P/Invoke bridge.
    /// Extracts ppl_core.dll once into %LOCALAPPDATA%\PPL-Launcher\native\<hash>\ppl_core.dll
    /// (keeping PPL-Launcher.exe 100% single-file standalone with zero companion folders).
    /// </summary>
    public static class NativeCore
    {
        public const string EmbeddedDllResource = "PplLauncher.ppl_core.dll";
        public const string EmbeddedAgentResource = "PplLauncher.ppl_rust_agent.jar";
        public const int PhysicsStateLen = 44;
        public const int PhysicsOutLen = 82;
        public const int FwMaxRockets = 12;
        public const int FwRocketStride = 24;
        public const int FwMaxSparks = 512;
        public const int FwSparkStride = 9;

        private static readonly object InitSync = new object();
        private static readonly object AgentSync = new object();
        private static bool initAttempted;
        private static bool loaded;
        private static uint loadedVersion;
        private static string loadedPath = "";
        private static string loadError = "";
        private static IntPtr moduleHandle = IntPtr.Zero;
        private static bool hwProbed;
        private static HardwareInfo cachedHwInfo;
        private static bool vkProbed;
        private static VulkanGpuInfo cachedVkGpu;
        private static string cachedHorizonAgentPath;

        public class VulkanGpuInfo
        {
            public bool Available;
            public uint ApiMajor;
            public uint ApiMinor;
            public uint ApiPatch;
            public uint DeviceType; // 0=other, 1=integrated, 2=discrete, 3=virtual, 4=cpu
            public uint VramMb;
            public uint DeviceCount;
            public string Name = "";
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct HardwareInfo
        {
            public uint LogicalCores;
            public uint RecommendedWorkers;
            public uint TotalRamMb;
            public uint AvailRamMb;
            public uint VulkanAvailable;
            public uint VulkanMajor;
            public uint VulkanMinor;
            public uint VulkanPatch;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct VoxelFaceSpec
        {
            public double TlX, TlY, TlZ;
            public double TrX, TrY, TrZ;
            public double BlX, BlY, BlZ;
            public double Nx, Ny, Nz;
            public double Depth;
            public double TexW, TexH;
            public double Rx, Ry, Rw, Rh;
            public int Pw, Ph;
        }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr LoadLibraryW(string lpFileName);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern uint ppl_core_version();

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_probe_hardware(out HardwareInfo outInfo);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_probe_vulkan_gpu([Out] byte[] outGpuBytes);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_scan_screenshots_utf8(
            byte[] dirUtf8,
            UIntPtr dirLen,
            [Out] byte[] outBuf,
            UIntPtr outCap,
            out UIntPtr outNeeded
        );

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_detect_java25_utf8(
            byte[] launcherJavaUtf8,
            UIntPtr launcherJavaLen,
            [Out] byte[] outBuf,
            UIntPtr outCap
        );

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_index_modrinth_cache_utf8(
            byte[] profilesUtf8,
            UIntPtr profilesLen,
            [Out] byte[] outBuf,
            UIntPtr outCap,
            out UIntPtr outNeeded
        );

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_mc_cull_aabb_batch(
            float[] planes,
            float[] boxes,
            int boxCount,
            [Out] byte[] outVis
        );

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_mc_step_particles_soa(
            int count,
            [In, Out] float[] x,
            [In, Out] float[] y,
            [In, Out] float[] z,
            [In, Out] float[] vx,
            [In, Out] float[] vy,
            [In, Out] float[] vz,
            [In, Out] int[] age,
            int[] maxAge,
            float gravity,
            float drag,
            float dt
        );

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_mc_pack_chunk_vertices_20b(
            int vertCount,
            float[] inVerts,
            uint[] inLc,
            [Out] byte[] outBytes
        );

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_mc_interpolate_entities_mat4(
            int entityCount,
            float[] prevPose,
            float[] currPose,
            float alpha,
            [Out] float[] outMat4
        );

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern ulong ppl_mc_get_kernel_ops();

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_ring_push(ulong val);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_ring_pop(out ulong outVal);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern uint ppl_ring_len();

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_offline_uuid_v3(byte[] nameUtf8, UIntPtr nameLen, byte[] outUuid, UIntPtr outCap);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_patch_mc_options_utf8(byte[] pathUtf8, UIntPtr pathLen, byte[] patchesUtf8, UIntPtr patchesLen);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_verify_size_batch_utf8(byte[] manifestUtf8, UIntPtr manifestLen, byte[] outFlags, UIntPtr outLen);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern IntPtr ppl_fw_create(ulong seed);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern void ppl_fw_destroy(IntPtr ptr);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern void ppl_fw_reset(IntPtr ptr);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern void ppl_fw_prewarm(IntPtr ptr, double w, double h);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_fw_step_and_pack(
            IntPtr ptr,
            double dt,
            double w,
            double h,
            [Out] double[] rocketsOut,
            int maxRockets,
            [Out] double[] sparksOut,
            int maxSparks,
            out int outRocketCount,
            out int outSparkCount
        );

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_sha1_file_utf8(byte[] pathUtf8, UIntPtr pathLen, byte[] outHex, UIntPtr outCap);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_sha256_file_utf8(byte[] pathUtf8, UIntPtr pathLen, byte[] outHex, UIntPtr outCap);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_sha256_bytes(byte[] data, UIntPtr dataLen, byte[] outHex, UIntPtr outCap);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_verify_sha1_batch_utf8(byte[] manifestUtf8, UIntPtr manifestLen, byte[] outFlags, UIntPtr outLen);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_build_voxel_overlay_face(
            ref VoxelFaceSpec spec,
            byte[] pixels,
            UIntPtr pixelsLen,
            double[] outPositions,
            double[] outNormals,
            double[] outUvs,
            int[] outIndices,
            int maxQuads
        );

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_upscale_nearest_bgra(
            byte[] src,
            UIntPtr srcLen,
            int w,
            int h,
            int scale,
            byte[] dst,
            UIntPtr dstLen
        );

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_make_opaque_skin_bgra(byte[] buf, UIntPtr bufLen);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_detect_slim_skin_bgra(byte[] pixels, UIntPtr pixelsLen, int pw, int ph);

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_physics_step(
            [In, Out] double[] state,
            UIntPtr stateLen,
            double dt,
            int isDragging,
            [Out] double[] outFrame,
            UIntPtr outLen
        );

        [DllImport("ppl_core.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ppl_slp_ping(
            byte[] hostUtf8,
            UIntPtr hostLen,
            ushort port,
            uint timeoutMs,
            int protocolVer,
            byte[] outJson,
            UIntPtr outJsonCap,
            out UIntPtr outJsonLen,
            out int outPingMs
        );

        public static bool IsAvailable
        {
            get
            {
                EnsureLoaded();
                return loaded;
            }
        }

        public static string VersionString
        {
            get
            {
                EnsureLoaded();
                if (!loaded) return "unavailable";
                uint maj = (loadedVersion >> 16) & 0xFFFF;
                uint min = loadedVersion & 0xFFFF;
                return maj + "." + min;
            }
        }

        public static string LoadedPath
        {
            get
            {
                EnsureLoaded();
                return loadedPath;
            }
        }

        public static string LoadError
        {
            get
            {
                EnsureLoaded();
                return loadError;
            }
        }

        public static void EnsureLoaded()
        {
            if (initAttempted) return;
            lock (InitSync)
            {
                if (initAttempted) return;
                initAttempted = true;

                try
                {
                    string dllPath = ResolveOrExtractDllPath();
                    if (string.IsNullOrEmpty(dllPath) || !File.Exists(dllPath))
                    {
                        loadError = "ppl_core.dll not embedded or found";
                        return;
                    }

                    IntPtr h = LoadLibraryW(dllPath);
                    if (h == IntPtr.Zero)
                    {
                        int err = Marshal.GetLastWin32Error();
                        loadError = "LoadLibraryW failed (Win32=" + err + ") for " + dllPath;
                        return;
                    }

                    moduleHandle = h;
                    uint ver = ppl_core_version();
                    if (ver == 0)
                    {
                        loadError = "ppl_core_version returned 0";
                        return;
                    }

                    loadedVersion = ver;
                    loadedPath = dllPath;
                    loaded = true;
                }
                catch (Exception ex)
                {
                    loadError = ex.Message;
                    loaded = false;
                }
            }
        }

        private static string ResolveOrExtractDllPath()
        {
            // 1. Prefer embedded resource so PPL-Launcher.exe stays 100% single-file standalone
            try
            {
                Assembly asm = Assembly.GetExecutingAssembly();
                using (Stream s = asm.GetManifestResourceStream(EmbeddedDllResource))
                {
                    if (s != null)
                    {
                        byte[] dllBytes;
                        using (MemoryStream ms = new MemoryStream())
                        {
                            s.CopyTo(ms);
                            dllBytes = ms.ToArray();
                        }

                        if (dllBytes.Length > 1024)
                        {
                            string shortHash = ComputeManagedSha256Prefix(dllBytes, 12);
                            string nativeDir = Path.Combine(LauncherBootstrap.BootstrapConfigDir, "native", shortHash);
                            if (!Directory.Exists(nativeDir))
                            {
                                Directory.CreateDirectory(nativeDir);
                            }

                            string targetPath = Path.Combine(nativeDir, "ppl_core.dll");
                            bool needWrite = true;
                            if (File.Exists(targetPath))
                            {
                                try
                                {
                                    FileInfo fi = new FileInfo(targetPath);
                                    if (fi.Length == dllBytes.Length)
                                    {
                                        needWrite = false;
                                    }
                                }
                                catch { }
                            }

                            if (needWrite)
                            {
                                string tmp = targetPath + ".tmp." + Guid.NewGuid().ToString("N");
                                try
                                {
                                    File.WriteAllBytes(tmp, dllBytes);
                                    if (File.Exists(targetPath))
                                    {
                                        try { File.Replace(tmp, targetPath, null, true); tmp = null; }
                                        catch { File.Copy(tmp, targetPath, true); }
                                    }
                                    else
                                    {
                                        File.Move(tmp, targetPath);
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

                            return targetPath;
                        }
                    }
                }
            }
            catch { }

            // 2. Dev fallback next to exe or in rust_core build output
            string baseDir = LauncherBootstrap.ExeBaseDir;
            string[] candidates = new string[]
            {
                Path.Combine(baseDir, "ppl_core.dll"),
                Path.Combine(baseDir, "rust_core", "target", "x86_64-pc-windows-gnu", "release", "ppl_core.dll"),
                Path.Combine(baseDir, "rust_core", "target", "release", "ppl_core.dll")
            };
            for (int i = 0; i < candidates.Length; i++)
            {
                if (File.Exists(candidates[i])) return candidates[i];
            }
            return null;
        }

        private static string ComputeManagedSha256Prefix(byte[] bytes, int hexChars)
        {
            using (SHA256 sha = SHA256.Create())
            {
                byte[] h = sha.ComputeHash(bytes);
                StringBuilder sb = new StringBuilder(hexChars);
                for (int i = 0; i < h.Length && sb.Length < hexChars; i++)
                {
                    sb.Append(h[i].ToString("x2"));
                }
                return sb.ToString();
            }
        }

        // =====================================================================
        // High-Level Safe Wrappers with Graceful Fallback
        // =====================================================================

        public static string Sha1FileHex(string filePath)
        {
            if (string.IsNullOrEmpty(filePath) || !File.Exists(filePath)) return "";
            if (IsAvailable)
            {
                try
                {
                    byte[] pBytes = Encoding.UTF8.GetBytes(filePath);
                    byte[] hex = new byte[40];
                    int rc = ppl_sha1_file_utf8(pBytes, (UIntPtr)pBytes.Length, hex, (UIntPtr)hex.Length);
                    if (rc == 40)
                    {
                        return Encoding.ASCII.GetString(hex, 0, 40);
                    }
                }
                catch { }
            }

            using (FileStream fs = File.OpenRead(filePath))
            using (SHA1 sha = SHA1.Create())
            {
                byte[] hash = sha.ComputeHash(fs);
                StringBuilder sb = new StringBuilder(40);
                for (int i = 0; i < hash.Length; i++) sb.Append(hash[i].ToString("x2"));
                return sb.ToString();
            }
        }

        public static string Sha256FileHex(string filePath)
        {
            if (string.IsNullOrEmpty(filePath) || !File.Exists(filePath)) return "";
            if (IsAvailable)
            {
                try
                {
                    byte[] pBytes = Encoding.UTF8.GetBytes(filePath);
                    byte[] hex = new byte[64];
                    int rc = ppl_sha256_file_utf8(pBytes, (UIntPtr)pBytes.Length, hex, (UIntPtr)hex.Length);
                    if (rc == 64)
                    {
                        return Encoding.ASCII.GetString(hex, 0, 64);
                    }
                }
                catch { }
            }

            using (FileStream fs = File.OpenRead(filePath))
            using (SHA256 sha = SHA256.Create())
            {
                byte[] hash = sha.ComputeHash(fs);
                StringBuilder sb = new StringBuilder(64);
                for (int i = 0; i < hash.Length; i++) sb.Append(hash[i].ToString("x2"));
                return sb.ToString();
            }
        }

        public static string Sha256BytesHex(byte[] data)
        {
            if (data == null) data = new byte[0];
            if (IsAvailable)
            {
                try
                {
                    byte[] hex = new byte[64];
                    int rc = ppl_sha256_bytes(data, (UIntPtr)data.Length, hex, (UIntPtr)hex.Length);
                    if (rc == 64)
                    {
                        return Encoding.ASCII.GetString(hex, 0, 64);
                    }
                }
                catch { }
            }

            using (SHA256 sha = SHA256.Create())
            {
                byte[] hash = sha.ComputeHash(data);
                StringBuilder sb = new StringBuilder(64);
                for (int i = 0; i < hash.Length; i++) sb.Append(hash[i].ToString("x2"));
                return sb.ToString();
            }
        }

        /// <summary>
        /// Parallel multi-threaded batch SHA-1 verification via Rust std::thread::scope.
        /// Returns bool[] where [i] is true iff filePaths[i] exists and matches expectedSha1s[i].
        /// </summary>
        public static bool[] VerifySha1Batch(IList<string> expectedSha1s, IList<string> filePaths)
        {
            int count = (filePaths == null) ? 0 : filePaths.Count;
            bool[] result = new bool[count];
            if (count == 0) return result;

            if (IsAvailable)
            {
                try
                {
                    StringBuilder sb = new StringBuilder(count * 96);
                    for (int i = 0; i < count; i++)
                    {
                        string sha = (expectedSha1s != null && i < expectedSha1s.Count && expectedSha1s[i] != null)
                            ? expectedSha1s[i].Trim().ToLowerInvariant()
                            : "";
                        string path = (filePaths[i] ?? "").Replace('\r', ' ').Replace('\n', ' ').Replace('\t', ' ');
                        sb.Append(sha);
                        sb.Append('\t');
                        sb.Append(path);
                        sb.Append('\n');
                    }

                    byte[] manifestBytes = Encoding.UTF8.GetBytes(sb.ToString());
                    byte[] flags = new byte[count];
                    int processed = ppl_verify_sha1_batch_utf8(manifestBytes, (UIntPtr)manifestBytes.Length, flags, (UIntPtr)flags.Length);
                    if (processed == count)
                    {
                        for (int i = 0; i < count; i++) result[i] = (flags[i] == 1);
                        return result;
                    }
                }
                catch { }
            }

            // Managed fallback
            for (int i = 0; i < count; i++)
            {
                try
                {
                    string path = filePaths[i];
                    if (string.IsNullOrEmpty(path) || !File.Exists(path)) continue;
                    string exp = (expectedSha1s != null && i < expectedSha1s.Count) ? (expectedSha1s[i] ?? "").Trim() : "";
                    if (string.IsNullOrEmpty(exp))
                    {
                        result[i] = new FileInfo(path).Length > 0;
                    }
                    else
                    {
                        result[i] = string.Equals(Sha1FileHex(path), exp, StringComparison.OrdinalIgnoreCase);
                    }
                }
                catch { result[i] = false; }
            }
            return result;
        }

        public static int BuildVoxelOverlayFace(
            ref VoxelFaceSpec spec,
            byte[] pixels,
            double[] outPositions,
            double[] outNormals,
            double[] outUvs,
            int[] outIndices,
            int maxQuads)
        {
            if (!IsAvailable || pixels == null) return -100;
            try
            {
                return ppl_build_voxel_overlay_face(
                    ref spec,
                    pixels,
                    (UIntPtr)pixels.Length,
                    outPositions,
                    outNormals,
                    outUvs,
                    outIndices,
                    maxQuads
                );
            }
            catch
            {
                return -100;
            }
        }

        public static bool UpscaleNearestBgra(byte[] src, int w, int h, int scale, byte[] dst)
        {
            if (!IsAvailable || src == null || dst == null) return false;
            try
            {
                return ppl_upscale_nearest_bgra(src, (UIntPtr)src.Length, w, h, scale, dst, (UIntPtr)dst.Length) == 0;
            }
            catch { return false; }
        }

        public static bool MakeOpaqueSkinBgra(byte[] buf)
        {
            if (!IsAvailable || buf == null || buf.Length < 4) return false;
            try
            {
                return ppl_make_opaque_skin_bgra(buf, (UIntPtr)buf.Length) == 0;
            }
            catch { return false; }
        }

        public static bool TryDetectSlimSkinBgra(byte[] pixels, int pw, int ph, out bool isSlim)
        {
            isSlim = false;
            if (!IsAvailable || pixels == null || pw <= 0 || ph <= 0) return false;
            try
            {
                int r = ppl_detect_slim_skin_bgra(pixels, (UIntPtr)pixels.Length, pw, ph);
                isSlim = (r == 1);
                return true;
            }
            catch { return false; }
        }

        public static bool StepAvatarPhysics(double[] state, double dt, bool isDragging, double[] outFrame)
        {
            if (!IsAvailable || state == null || outFrame == null) return false;
            try
            {
                return ppl_physics_step(
                    state,
                    (UIntPtr)state.Length,
                    dt,
                    isDragging ? 1 : 0,
                    outFrame,
                    (UIntPtr)outFrame.Length
                ) == 0;
            }
            catch { return false; }
        }

        public static bool TrySlpPing(
            string host,
            int port,
            int timeoutMs,
            int protocolVer,
            out string jsonOut,
            out int pingMs,
            out int errCode)
        {
            jsonOut = "";
            pingMs = 0;
            errCode = -100;
            if (!IsAvailable || string.IsNullOrEmpty(host)) return false;

            try
            {
                byte[] hostBytes = Encoding.UTF8.GetBytes(host);
                int cap = 131072; // 128 KB initial buffer (grows up to 1 MB if server has large favicon)
                for (int attempt = 0; attempt < 2; attempt++)
                {
                    byte[] buf = new byte[cap];
                    UIntPtr outLen;
                    int ms;
                    int rc = ppl_slp_ping(
                        hostBytes,
                        (UIntPtr)hostBytes.Length,
                        (ushort)port,
                        (uint)Math.Max(500, timeoutMs),
                        protocolVer,
                        buf,
                        (UIntPtr)buf.Length,
                        out outLen,
                        out ms
                    );
                    if (rc == 0)
                    {
                        int n = (int)outLen.ToUInt64();
                        jsonOut = Encoding.UTF8.GetString(buf, 0, Math.Min(n, buf.Length));
                        pingMs = ms;
                        errCode = 0;
                        return true;
                    }
                    if (rc == -5)
                    {
                        int needed = (int)outLen.ToUInt64();
                        if (needed > cap && needed <= 1048576)
                        {
                            cap = needed + 64;
                            continue;
                        }
                    }
                    errCode = rc;
                    return false;
                }
            }
            catch
            {
                errCode = -100;
            }
            return false;
        }

        public static HardwareInfo GetHardwareInfo()
        {
            if (hwProbed) return cachedHwInfo;
            HardwareInfo info = new HardwareInfo();
            info.LogicalCores = (uint)Math.Max(1, Environment.ProcessorCount);
            info.RecommendedWorkers = (uint)(info.LogicalCores <= 2 ? 1 : (info.LogicalCores <= 4 ? 2 : Math.Min(12, info.LogicalCores - 2)));
            info.TotalRamMb = 8192;
            info.AvailRamMb = 4096;

            if (IsAvailable)
            {
                try
                {
                    HardwareInfo rustInfo;
                    if (ppl_probe_hardware(out rustInfo) == 0 && rustInfo.LogicalCores >= 1)
                    {
                        info = rustInfo;
                    }
                }
                catch { }
            }
            cachedHwInfo = info;
            hwProbed = true;
            return info;
        }

        public static bool RingPush(ulong val)
        {
            if (!IsAvailable) return false;
            try { return ppl_ring_push(val) == 1; } catch { return false; }
        }

        public static bool RingPop(out ulong val)
        {
            val = 0;
            if (!IsAvailable) return false;
            try { return ppl_ring_pop(out val) == 1; } catch { return false; }
        }

        public static string OfflineUuidV3(string username)
        {
            string clean = string.IsNullOrWhiteSpace(username) ? "PPLPlayer" : username.Trim();
            if (IsAvailable)
            {
                try
                {
                    byte[] nameBytes = Encoding.UTF8.GetBytes(clean);
                    byte[] outBuf = new byte[36];
                    if (ppl_offline_uuid_v3(nameBytes, (UIntPtr)nameBytes.Length, outBuf, (UIntPtr)outBuf.Length) == 36)
                    {
                        return Encoding.ASCII.GetString(outBuf, 0, 36);
                    }
                }
                catch { }
            }

            try
            {
                using (MD5 md5 = MD5.Create())
                {
                    byte[] h = md5.ComputeHash(Encoding.UTF8.GetBytes("OfflinePlayer:" + clean));
                    h[6] = (byte)((h[6] & 0x0F) | 0x30);
                    h[8] = (byte)((h[8] & 0x3F) | 0x80);
                    StringBuilder sb = new StringBuilder(36);
                    for (int i = 0; i < 16; i++)
                    {
                        if (i == 4 || i == 6 || i == 8 || i == 10) sb.Append('-');
                        sb.Append(h[i].ToString("x2"));
                    }
                    return sb.ToString();
                }
            }
            catch
            {
                return "00000000-0000-3000-8000-000000000001";
            }
        }

        public static bool PatchMcOptions(string optionsPath, string keyValuePatches)
        {
            if (string.IsNullOrEmpty(optionsPath) || string.IsNullOrEmpty(keyValuePatches)) return false;
            if (IsAvailable)
            {
                try
                {
                    byte[] pBytes = Encoding.UTF8.GetBytes(optionsPath);
                    byte[] kvBytes = Encoding.UTF8.GetBytes(keyValuePatches);
                    if (ppl_patch_mc_options_utf8(pBytes, (UIntPtr)pBytes.Length, kvBytes, (UIntPtr)kvBytes.Length) == 0)
                    {
                        return true;
                    }
                }
                catch { }
            }
            return false;
        }

        /// <summary>
        /// Multi-threaded fast asset size/existence check in Rust (4,000+ objects in ~10ms).
        /// </summary>
        public static bool[] VerifySizeBatch(IList<long> expectedSizes, IList<string> filePaths)
        {
            int count = (filePaths == null) ? 0 : filePaths.Count;
            bool[] result = new bool[count];
            if (count == 0) return result;

            if (IsAvailable)
            {
                try
                {
                    StringBuilder sb = new StringBuilder(count * 84);
                    for (int i = 0; i < count; i++)
                    {
                        long sz = (expectedSizes != null && i < expectedSizes.Count && expectedSizes[i] > 0) ? expectedSizes[i] : 0L;
                        string path = (filePaths[i] ?? "").Replace('\r', ' ').Replace('\n', ' ').Replace('\t', ' ');
                        sb.Append(sz);
                        sb.Append('\t');
                        sb.Append(path);
                        sb.Append('\n');
                    }
                    byte[] mBytes = Encoding.UTF8.GetBytes(sb.ToString());
                    byte[] flags = new byte[count];
                    int processed = ppl_verify_size_batch_utf8(mBytes, (UIntPtr)mBytes.Length, flags, (UIntPtr)flags.Length);
                    if (processed == count)
                    {
                        for (int i = 0; i < count; i++) result[i] = (flags[i] == 1);
                        return result;
                    }
                }
                catch { }
            }

            for (int i = 0; i < count; i++)
            {
                try
                {
                    string path = filePaths[i];
                    if (string.IsNullOrEmpty(path) || !File.Exists(path)) continue;
                    long sz = (expectedSizes != null && i < expectedSizes.Count) ? expectedSizes[i] : 0L;
                    result[i] = (sz <= 0 || new FileInfo(path).Length == sz);
                }
                catch { result[i] = false; }
            }
            return result;
        }

        public static IntPtr FwCreate(ulong seed)
        {
            if (!IsAvailable) return IntPtr.Zero;
            try { return ppl_fw_create(seed); } catch { return IntPtr.Zero; }
        }

        public static void FwDestroy(IntPtr ptr)
        {
            if (ptr == IntPtr.Zero || !IsAvailable) return;
            try { ppl_fw_destroy(ptr); } catch { }
        }

        public static void FwReset(IntPtr ptr)
        {
            if (ptr == IntPtr.Zero || !IsAvailable) return;
            try { ppl_fw_reset(ptr); } catch { }
        }

        public static void FwPrewarm(IntPtr ptr, double w, double h)
        {
            if (ptr == IntPtr.Zero || !IsAvailable) return;
            try { ppl_fw_prewarm(ptr, w, h); } catch { }
        }

        public static bool FwStepAndPack(
            IntPtr ptr,
            double dt,
            double w,
            double h,
            double[] rocketsOut,
            double[] sparksOut,
            out int rocketCount,
            out int sparkCount)
        {
            rocketCount = 0;
            sparkCount = 0;
            if (ptr == IntPtr.Zero || !IsAvailable) return false;
            try
            {
                return ppl_fw_step_and_pack(
                    ptr, dt, w, h,
                    rocketsOut, FwMaxRockets,
                    sparksOut, FwMaxSparks,
                    out rocketCount, out sparkCount
                ) == 0;
            }
            catch { return false; }
        }

        public static VulkanGpuInfo ProbeVulkanGpu()
        {
            if (vkProbed && cachedVkGpu != null) return cachedVkGpu;
            VulkanGpuInfo gpu = new VulkanGpuInfo();
            if (IsAvailable)
            {
                try
                {
                    byte[] raw = new byte[160];
                    if (ppl_probe_vulkan_gpu(raw) == 0)
                    {
                        gpu.Available = BitConverter.ToUInt32(raw, 0) != 0;
                        gpu.ApiMajor = BitConverter.ToUInt32(raw, 4);
                        gpu.ApiMinor = BitConverter.ToUInt32(raw, 8);
                        gpu.ApiPatch = BitConverter.ToUInt32(raw, 12);
                        gpu.DeviceType = BitConverter.ToUInt32(raw, 16);
                        gpu.VramMb = BitConverter.ToUInt32(raw, 20);
                        gpu.DeviceCount = BitConverter.ToUInt32(raw, 24);
                        uint nLen = BitConverter.ToUInt32(raw, 28);
                        if (nLen > 127) nLen = 127;
                        if (nLen > 0)
                        {
                            gpu.Name = Encoding.UTF8.GetString(raw, 32, (int)nLen).Trim();
                        }
                    }
                }
                catch { }
            }
            cachedVkGpu = gpu;
            vkProbed = true;
            return gpu;
        }

        public static string ScanScreenshotsTsv(string dir)
        {
            if (!IsAvailable || string.IsNullOrEmpty(dir)) return null;
            try
            {
                byte[] dirBytes = Encoding.UTF8.GetBytes(dir);
                int cap = 65536;
                for (int attempt = 0; attempt < 2; attempt++)
                {
                    byte[] buf = new byte[cap];
                    UIntPtr needed;
                    int rc = ppl_scan_screenshots_utf8(dirBytes, (UIntPtr)dirBytes.Length, buf, (UIntPtr)buf.Length, out needed);
                    if (rc >= 0)
                    {
                        return rc == 0 ? "" : Encoding.UTF8.GetString(buf, 0, rc);
                    }
                    if (rc == -5)
                    {
                        int n = (int)needed.ToUInt64();
                        if (n > cap && n <= 8 * 1024 * 1024)
                        {
                            cap = n + 64;
                            continue;
                        }
                    }
                    break;
                }
            }
            catch { }
            return null;
        }

        public static string DetectJava25(string launcherJavaDir)
        {
            if (!IsAvailable) return null;
            try
            {
                byte[] lrBytes = string.IsNullOrEmpty(launcherJavaDir)
                    ? new byte[0]
                    : Encoding.UTF8.GetBytes(launcherJavaDir);
                byte[] outBuf = new byte[2048];
                int rc = ppl_detect_java25_utf8(lrBytes, (UIntPtr)lrBytes.Length, outBuf, (UIntPtr)outBuf.Length);
                if (rc > 0)
                {
                    string path = Encoding.UTF8.GetString(outBuf, 0, rc);
                    if (!string.IsNullOrEmpty(path) && File.Exists(path)) return path;
                }
            }
            catch { }
            return null;
        }

        public static string IndexModrinthCacheTsv(string profilesRoot)
        {
            if (!IsAvailable || string.IsNullOrEmpty(profilesRoot)) return null;
            try
            {
                byte[] pBytes = Encoding.UTF8.GetBytes(profilesRoot);
                int cap = 262144;
                for (int attempt = 0; attempt < 2; attempt++)
                {
                    byte[] buf = new byte[cap];
                    UIntPtr needed;
                    int rc = ppl_index_modrinth_cache_utf8(pBytes, (UIntPtr)pBytes.Length, buf, (UIntPtr)buf.Length, out needed);
                    if (rc >= 0)
                    {
                        return rc == 0 ? "" : Encoding.UTF8.GetString(buf, 0, rc);
                    }
                    if (rc == -5)
                    {
                        int n = (int)needed.ToUInt64();
                        if (n > cap && n <= 16 * 1024 * 1024)
                        {
                            cap = n + 64;
                            continue;
                        }
                    }
                    break;
                }
            }
            catch { }
            return null;
        }

        /// <summary>
        /// Extracts embedded Horizon-Bridge Java 25 FFM -javaagent JAR into
        /// %LOCALAPPDATA%\PPL-Launcher\native\<hash>\ppl_rust_agent.jar (keeps single-file .exe standalone).
        /// </summary>
        public static string ExtractHorizonAgentJarPath()
        {
            if (!string.IsNullOrEmpty(cachedHorizonAgentPath) && File.Exists(cachedHorizonAgentPath))
            {
                return cachedHorizonAgentPath;
            }
            lock (AgentSync)
            {
                if (!string.IsNullOrEmpty(cachedHorizonAgentPath) && File.Exists(cachedHorizonAgentPath))
                {
                    return cachedHorizonAgentPath;
                }

                try
                {
                    Assembly asm = Assembly.GetExecutingAssembly();
                    using (Stream s = asm.GetManifestResourceStream(EmbeddedAgentResource))
                    {
                        if (s != null)
                        {
                            byte[] jarBytes;
                            using (MemoryStream ms = new MemoryStream())
                            {
                                s.CopyTo(ms);
                                jarBytes = ms.ToArray();
                            }
                            if (jarBytes.Length > 256)
                            {
                                string shortHash = ComputeManagedSha256Prefix(jarBytes, 12);
                                string nativeDir = Path.Combine(LauncherBootstrap.BootstrapConfigDir, "native", shortHash);
                                if (!Directory.Exists(nativeDir)) Directory.CreateDirectory(nativeDir);
                                string targetPath = Path.Combine(nativeDir, "ppl_rust_agent.jar");
                                bool needWrite = true;
                                if (File.Exists(targetPath))
                                {
                                    try
                                    {
                                        if (new FileInfo(targetPath).Length == jarBytes.Length) needWrite = false;
                                    }
                                    catch { }
                                }
                                if (needWrite)
                                {
                                    string tmp = targetPath + ".tmp." + Guid.NewGuid().ToString("N");
                                    try
                                    {
                                        File.WriteAllBytes(tmp, jarBytes);
                                        if (File.Exists(targetPath))
                                        {
                                            try { File.Replace(tmp, targetPath, null, true); tmp = null; }
                                            catch { File.Copy(tmp, targetPath, true); }
                                        }
                                        else
                                        {
                                            File.Move(tmp, targetPath);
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
                                cachedHorizonAgentPath = targetPath;
                                return targetPath;
                            }
                        }
                    }
                }
                catch { }

                // Dev fallback next to exe
                string devCand = Path.Combine(LauncherBootstrap.ExeBaseDir, "assets", "ppl_rust_agent.jar");
                if (File.Exists(devCand))
                {
                    cachedHorizonAgentPath = devCand;
                    return devCand;
                }
                return null;
            }
        }

        public static string SelfTest()
        {
            EnsureLoaded();
            if (!loaded)
            {
                return "FAIL ppl_core.dll not loaded: " + loadError;
            }

            // 1. Verify NIST SHA-256 vector in Rust
            string shaAbc = Sha256BytesHex(Encoding.ASCII.GetBytes("abc"));
            if (shaAbc != "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
            {
                return "FAIL Rust SHA-256 mismatch: " + shaAbc;
            }

            // 2. Verify Rust voxel mesher on 8x8 solid overlay face (expects 34 quads)
            byte[] px = new byte[8 * 8 * 4];
            for (int i = 0; i < px.Length; i++) px[i] = 255;
            VoxelFaceSpec spec = new VoxelFaceSpec
            {
                TlX = 4, TlY = 8, TlZ = -4,
                TrX = -4, TrY = 8, TrZ = -4,
                BlX = 4, BlY = 0, BlZ = -4,
                Nx = 0, Ny = 0, Nz = -1,
                Depth = 0.36,
                TexW = 8, TexH = 8,
                Rx = 0, Ry = 0, Rw = 8, Rh = 8,
                Pw = 8, Ph = 8
            };
            double[] pos = new double[256 * 12];
            double[] nrm = new double[256 * 12];
            double[] uv = new double[256 * 8];
            int[] idx = new int[256 * 6];
            int quads = BuildVoxelOverlayFace(ref spec, px, pos, nrm, uv, idx, 256);
            if (quads != 34)
            {
                return "FAIL Rust voxel mesher expected 34 quads, got " + quads;
            }

            // 3. Verify Rust 19-spring physics step
            double[] st = new double[PhysicsStateLen];
            st[1] = -18.0; st[2] = -18.0; st[3] = 162.0;
            double[] frame = new double[PhysicsOutLen];
            if (!StepAvatarPhysics(st, 0.02, false, frame) || double.IsNaN(frame[0]))
            {
                return "FAIL Rust physics step failed";
            }

            // 4. Verify Rust BGRA upscaler
            byte[] small = new byte[] { 10, 20, 30, 255, 40, 50, 60, 255 };
            byte[] big = new byte[4 * 2 * 4];
            if (!UpscaleNearestBgra(small, 2, 1, 2, big) || big[0] != 10 || big[4] != 10 || big[8] != 40 || big[16] != 10)
            {
                return "FAIL Rust upscaler mismatch";
            }

            // 5. Verify Rust MD5 OfflinePlayer UUID v3
            string notchUuid = OfflineUuidV3("Notch");
            if (notchUuid != "b50ad385-829d-3141-a216-7e7d7539ba7f")
            {
                return "FAIL Rust OfflineUuidV3 mismatch: " + notchUuid;
            }

            // 6. Verify Rust lock-free Ring Buffer FIFO
            ulong popped;
            if (!RingPush(0xCAFEBABEUL) || !RingPop(out popped) || popped != 0xCAFEBABEUL)
            {
                return "FAIL Rust lock-free ring buffer mismatch";
            }

            // 7. Verify Rust SoA Fireworks Engine
            IntPtr fw = FwCreate(20270101UL);
            if (fw == IntPtr.Zero) return "FAIL Rust FwCreate returned null";
            int fwR, fwS;
            try
            {
                FwPrewarm(fw, 1120.0, 680.0);
                double[] rb = new double[FwMaxRockets * FwRocketStride];
                double[] sb = new double[FwMaxSparks * FwSparkStride];
                if (!FwStepAndPack(fw, 1.0 / 60.0, 1120.0, 680.0, rb, sb, out fwR, out fwS) || fwS < 40)
                {
                    return "FAIL Rust SoA fireworks step failed";
                }
            }
            finally
            {
                FwDestroy(fw);
            }

            // 8. Verify Horizon-Bridge Rust Minecraft Client Kernels (4 kernels)
            float[] planes = new float[] {
                 1,0,0,10, -1,0,0,10,
                 0,1,0,10,  0,-1,0,10,
                 0,0,1,10,  0,0,-1,10
            };
            float[] boxes = new float[] { -1,-1,-1, 1,1,1,  50,50,50, 52,52,52 };
            byte[] vis = new byte[2];
            int testedCount = ppl_mc_cull_aabb_batch(planes, boxes, 2, vis);
            if (testedCount != 2 || vis[0] != 1 || vis[1] != 0)
            {
                return "FAIL Rust Horizon AABB culling mismatch";
            }

            int pCount = 2500;
            float[] pxA = new float[pCount]; float[] pyA = new float[pCount]; float[] pzA = new float[pCount];
            float[] vxA = new float[pCount]; float[] vyA = new float[pCount]; float[] vzA = new float[pCount];
            int[] ageA = new int[pCount]; int[] maxAgeA = new int[pCount];
            for (int i = 0; i < pCount; i++) { pyA[i] = 10f; maxAgeA[i] = 40; }
            int aliveP = ppl_mc_step_particles_soa(pCount, pxA, pyA, pzA, vxA, vyA, vzA, ageA, maxAgeA, 9.8f, 0.98f, 0.05f);
            if (aliveP != pCount || ageA[0] != 1 || pyA[2499] >= 10f)
            {
                return "FAIL Rust Horizon SoA particles mismatch";
            }

            float[] vIn = new float[] { 1.5f, 2.5f, 3.5f, 0f, 1f, 0f, 0.5f, 0.25f };
            uint[] lcIn = new uint[] { 0x00F000F0u, 0xFFFFFFFFu };
            byte[] vOut = new byte[20];
            if (ppl_mc_pack_chunk_vertices_20b(1, vIn, lcIn, vOut) != 1 || vOut[13] != 127)
            {
                return "FAIL Rust Horizon 20B vertex pack failed";
            }

            float[] prevP = new float[] { 0f, 0f, 0f, 0f };
            float[] currP = new float[] { 10f, 4f, -6f, 0f };
            float[] matOut = new float[16];
            if (ppl_mc_interpolate_entities_mat4(1, prevP, currP, 0.5f, matOut) != 1 || Math.Abs(matOut[12] - 5f) > 0.01f)
            {
                return "FAIL Rust Horizon entity mat4 lerp failed";
            }

            ulong kOps = ppl_mc_get_kernel_ops();
            if (kOps < 2500UL)
            {
                return "FAIL Rust Horizon kernel ops counter too low: " + kOps;
            }

            // 9. Verify Horizon Java 25 FFM Agent JAR extraction
            string agentJar = ExtractHorizonAgentJarPath();
            if (string.IsNullOrEmpty(agentJar) || !File.Exists(agentJar))
            {
                return "FAIL Horizon ppl_rust_agent.jar missing";
            }

            // 10. Hardware & full Vulkan GPU enumeration
            HardwareInfo hw = GetHardwareInfo();
            VulkanGpuInfo gpu = ProbeVulkanGpu();
            string vkStr = gpu.Available
                ? (gpu.ApiMajor + "." + gpu.ApiMinor + "." + gpu.ApiPatch
                    + (!string.IsNullOrEmpty(gpu.Name) ? ("/" + gpu.Name + "/" + gpu.VramMb + "MB") : ""))
                : "none";

            return "PASS ppl_core.dll v" + VersionString
                + " sha256=OK voxel=" + quads
                + " physics=OK soaFw=" + fwR + "/" + fwS
                + " horizonKernels=4(ops=" + kOps + ") agentJar=OK"
                + " cores=" + hw.LogicalCores
                + " workers=" + hw.RecommendedWorkers
                + " vulkan=" + vkStr;
        }
    }
}
