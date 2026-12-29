using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Runtime.CompilerServices;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Media.Media3D;
using System.Windows.Threading;

namespace PplLauncher
{
    public class PplAvatar3DControl : Border
    {
        private struct UvBox
        {
            public double U1;
            public double V1;
            public double U2;
            public double V2;
            public bool Enabled;

            public static UvBox FromRect(double x, double y, double w, double h)
            {
                UvBox b = new UvBox();
                b.U1 = x;
                b.V1 = y;
                b.U2 = x + w;
                b.V2 = y + h;
                b.Enabled = true;
                return b;
            }

            public static UvBox FromCoords(double u1, double v1, double u2, double v2)
            {
                UvBox b = new UvBox();
                b.U1 = u1;
                b.V1 = v1;
                b.U2 = u2;
                b.V2 = v2;
                b.Enabled = true;
                return b;
            }

            public static UvBox FromMirroredRect(double x, double y, double w, double h)
            {
                UvBox b = new UvBox();
                b.U1 = x + w;
                b.V1 = y;
                b.U2 = x;
                b.V2 = y + h;
                b.Enabled = true;
                return b;
            }
        }

        private class BbCube
        {
            public string Uuid;
            public string Name;
            public double Fx, Fy, Fz;
            public double Tx, Ty, Tz;
            public double Ox, Oy, Oz;
            public double Rx, Ry, Rz;
            public int LightEmission;
            public UvBox North;
            public UvBox South;
            public UvBox East;
            public UvBox West;
            public UvBox Up;
            public UvBox Down;
        }

        private class BbGroupNode
        {
            public string Name;
            public double Ox, Oy, Oz;
            public double Rx, Ry, Rz;
            public List<string> CubeUuids = new List<string>();
            public List<BbGroupNode> Children = new List<BbGroupNode>();
        }

        private class ParsedBbModel
        {
            public string SourcePath;
            public DateTime LastWriteUtc;
            public double ResW;
            public double ResH;
            public List<BbCube> Cubes;
            public Dictionary<string, BbCube> CubeByUuid;
            public List<BbGroupNode> RootGroups;
            public string EmbeddedPngBase64;
        }

        private class BoneHook
        {
            public AxisAngleRotation3D RotX;
            public AxisAngleRotation3D RotY;
            public AxisAngleRotation3D RotZ;
            public TranslateTransform3D Offset;
            public double BaseRx, BaseRy, BaseRz;
        }

        private class Spring1D
        {
            public double Pos;
            public double Vel;

            public double Step(double target, double stiffness, double damping, double dt)
            {
                double force = (target - Pos) * stiffness - Vel * damping;
                Vel += force * dt;
                Pos += Vel * dt;
                if (Pos > 85.0) Pos = 85.0;
                else if (Pos < -85.0) Pos = -85.0;
                return Pos;
            }

            public void Reset(double v)
            {
                Pos = v;
                Vel = 0.0;
            }
        }

        private class SkinFetchResult
        {
            public BitmapSource Bitmap;
            public bool IsSlim;
        }

        // Static shared HTTP client & asset caches (UI-thread safe)
        private static readonly HttpClient SkinHttp = CreateSkinHttpClient();
        private static readonly Dictionary<string, ParsedBbModel> ModelCache = new Dictionary<string, ParsedBbModel>(StringComparer.OrdinalIgnoreCase);
        private static readonly Dictionary<string, BitmapSource> TextureCache = new Dictionary<string, BitmapSource>(StringComparer.OrdinalIgnoreCase);
        private static readonly ConditionalWeakTable<BitmapSource, BitmapSource> UpscaledCache = new ConditionalWeakTable<BitmapSource, BitmapSource>();
        private static readonly HashSet<string> SessionRefreshedSkins = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        private static readonly Dictionary<string, Task<SkinFetchResult>> InFlightSkinFetches = new Dictionary<string, Task<SkinFetchResult>>(StringComparer.OrdinalIgnoreCase);
        private static BitmapSource DefaultSkinBitmap;

        // Reusable UI-thread FFI scratch buffers for Rust voxel mesher (zero per-skin GC churn)
        private static double[] VoxelPosScratch = new double[2048 * 12];
        private static double[] VoxelNrmScratch = new double[2048 * 12];
        private static double[] VoxelUvScratch = new double[2048 * 8];
        private static int[] VoxelIdxScratch = new int[2048 * 6];
        private static int VoxelScratchCapQuads = 2048;

        public static void ClearSkinSessionCache()
        {
            lock (SessionRefreshedSkins)
            {
                SessionRefreshedSkins.Clear();
            }
        }

        // UI & 3D scene fields
        private readonly bool showRotateButton;
        private readonly Grid rootGrid;
        private readonly Grid dragSurface;
        private readonly Viewport3D viewport;
        private readonly PerspectiveCamera camera;
        private readonly Model3DGroup rootModelGroup;
        private readonly Model3DGroup playerRootGroup;
        private readonly AxisAngleRotation3D playerYawRot;
        private readonly TranslateTransform3D playerBobTrans;

        // Articulated Player Skeleton Bones (all cosmetics strictly attached to their respective body bone!)
        private readonly Model3DGroup torsoBoneGroup;
        private readonly Model3DGroup torsoMeshGroup;
        private readonly Model3DGroup torsoCosmeticsGroup;
        private readonly AxisAngleRotation3D torsoPitchRot;
        private readonly AxisAngleRotation3D torsoYawRot;

        private readonly Model3DGroup headBoneGroup;
        private readonly Model3DGroup headMeshGroup;
        private readonly Model3DGroup headCosmeticsGroup;
        private readonly AxisAngleRotation3D headPitchRot;
        private readonly AxisAngleRotation3D headYawRot;
        private readonly AxisAngleRotation3D headRollRot;

        private readonly Model3DGroup leftArmBoneGroup;
        private readonly Model3DGroup leftArmMeshGroup;
        private readonly Model3DGroup leftArmCosmeticsGroup;
        private readonly AxisAngleRotation3D leftArmPitchRot;
        private readonly AxisAngleRotation3D leftArmRollRot;

        private readonly Model3DGroup rightArmBoneGroup;
        private readonly Model3DGroup rightArmMeshGroup;
        private readonly Model3DGroup rightArmCosmeticsGroup;
        private readonly AxisAngleRotation3D rightArmPitchRot;
        private readonly AxisAngleRotation3D rightArmRollRot;

        private readonly Model3DGroup leftLegBoneGroup;
        private readonly Model3DGroup leftLegMeshGroup;
        private readonly Model3DGroup leftLegCosmeticsGroup;
        private readonly AxisAngleRotation3D leftLegPitchRot;

        private readonly Model3DGroup rightLegBoneGroup;
        private readonly Model3DGroup rightLegMeshGroup;
        private readonly Model3DGroup rightLegCosmeticsGroup;
        private readonly AxisAngleRotation3D rightLegPitchRot;

        private Button btnRotate;

        // Dynamic physics hooks for every equipped .bbmodel bone group + multi-segment cloth cape + aura
        private readonly Dictionary<string, BoneHook> physBones = new Dictionary<string, BoneHook>(StringComparer.OrdinalIgnoreCase);
        private readonly List<AxisAngleRotation3D> capeSegPitchRots = new List<AxisAngleRotation3D>();
        private readonly List<AxisAngleRotation3D> capeSegRollRots = new List<AxisAngleRotation3D>();
        private AxisAngleRotation3D auraOrbitRot;
        private TranslateTransform3D auraBobTrans;
        private bool hasWingsEquipped;

        // Second-order spring-damper physics states (driven by mouse spin inertia, head turn, breathing bob!)
        private readonly Spring1D spSpinLag = new Spring1D();
        private readonly Spring1D spSpinFlare = new Spring1D();
        private readonly Spring1D spHeadLagX = new Spring1D();
        private readonly Spring1D spHeadLagZ = new Spring1D();
        private readonly Spring1D spTail1 = new Spring1D();
        private readonly Spring1D spTail2 = new Spring1D();
        private readonly Spring1D spPom = new Spring1D();
        private readonly Spring1D spLanternX = new Spring1D();
        private readonly Spring1D spLanternZ = new Spring1D();
        private readonly Spring1D spChain1 = new Spring1D();
        private readonly Spring1D spChain2 = new Spring1D();
        private readonly Spring1D spChain3 = new Spring1D();
        private readonly Spring1D spAntenna = new Spring1D();
        private readonly Spring1D spWingInner = new Spring1D();
        private readonly Spring1D spWingOuter = new Spring1D();
        private readonly Spring1D spScarf = new Spring1D();
        private readonly Spring1D spEarL = new Spring1D();
        private readonly Spring1D spEarR = new Spring1D();
        private readonly Spring1D spAuraLag = new Spring1D();

        // Skin & interaction state
        private BitmapSource currentSkin;
        private bool currentSkinSlim;
        private int skinRequestVersion;
        private double yawAngle = -18.0;
        private double prevYawAngle = -18.0;
        private double targetYaw = -18.0;
        private double prevHeadYaw = 0.0;
        private double prevHeadPitch = 0.0;
        private bool isDragging;
        private Point lastMousePos;
        private double animPhase;
        private bool animStoppedExplicitly;
        private bool windowMinimized;
        private readonly DispatcherTimer animTimer;
        private readonly Stopwatch animClock = Stopwatch.StartNew();
        private readonly double[] rustPhysState = new double[NativeCore.PhysicsStateLen];
        private readonly double[] rustPhysOut = new double[NativeCore.PhysicsOutLen];

        static PplAvatar3DControl()
        {
            NetCompat.ConfigureNetwork();
        }

        private static HttpClient CreateSkinHttpClient()
        {
            HttpClientHandler handler = new HttpClientHandler();
            handler.AutomaticDecompression = DecompressionMethods.GZip | DecompressionMethods.Deflate;
            HttpClient c = new HttpClient(handler);
            c.Timeout = TimeSpan.FromSeconds(12);
            try
            {
                c.DefaultRequestHeaders.TryAddWithoutValidation("User-Agent", "PPL-Launcher");
            }
            catch { }
            return c;
        }

        public PplAvatar3DControl(bool showRotateButton)
        {
            this.showRotateButton = showRotateButton;
            this.Background = Brushes.Transparent;
            this.ClipToBounds = true;
            this.SnapsToDevicePixels = true;

            rootGrid = new Grid();
            rootGrid.Background = Brushes.Transparent;

            // Subtle dark-emerald studio backdrop glow behind the 3D scene
            Border backdropGlow = new Border();
            backdropGlow.IsHitTestVisible = false;
            RadialGradientBrush bgGrad = new RadialGradientBrush();
            bgGrad.Center = new Point(0.5, 0.56);
            bgGrad.GradientOrigin = new Point(0.5, 0.56);
            bgGrad.RadiusX = 0.56;
            bgGrad.RadiusY = 0.50;
            bgGrad.GradientStops.Add(new GradientStop(Color.FromArgb(48, 16, 185, 129), 0.0));
            bgGrad.GradientStops.Add(new GradientStop(Color.FromArgb(20, 15, 118, 110), 0.55));
            bgGrad.GradientStops.Add(new GradientStop(Color.FromArgb(0, 10, 20, 24), 1.0));
            bgGrad.Freeze();
            backdropGlow.Background = bgGrad;
            rootGrid.Children.Add(backdropGlow);

            // Hit-testable drag surface wrapping Viewport3D
            dragSurface = new Grid();
            dragSurface.Background = Brushes.Transparent;
            dragSurface.Cursor = Cursors.Hand;
            dragSurface.MouseLeftButtonDown += OnDragMouseDown;
            dragSurface.MouseMove += OnDragMouseMove;
            dragSurface.MouseLeftButtonUp += OnDragMouseUp;
            dragSurface.LostMouseCapture += OnLostCapture;

            // Perspective camera looking from -Z toward +Z so Blockbench -Z front faces camera directly
            camera = new PerspectiveCamera();
            camera.Position = new Point3D(0.0, 18.5, -52.0);
            camera.LookDirection = new Vector3D(0.0, -2.0, 52.0);
            camera.UpDirection = new Vector3D(0.0, 1.0, 0.0);
            camera.FieldOfView = 34.0;
            camera.NearPlaneDistance = 1.0;
            camera.FarPlaneDistance = 300.0;

            viewport = new Viewport3D();
            viewport.Camera = camera;
            viewport.ClipToBounds = true;
            viewport.IsHitTestVisible = false;

            rootModelGroup = new Model3DGroup();
            AddStudioLights(rootModelGroup);
            AddStudioPedestal(rootModelGroup);

            // Player root transform: turntable yaw + subtle breathing vertical motion
            playerYawRot = new AxisAngleRotation3D(new Vector3D(0.0, 1.0, 0.0), yawAngle);
            playerBobTrans = new TranslateTransform3D(0.0, 0.0, 0.0);
            Transform3DGroup playerRootTf = new Transform3DGroup();
            playerRootTf.Children.Add(new RotateTransform3D(playerYawRot));
            playerRootTf.Children.Add(playerBobTrans);
            playerRootGroup = new Model3DGroup();
            playerRootGroup.Transform = playerRootTf;

            // --- ARTICULATED SKELETON HIERARCHY ---
            // 1. Torso bone (pivot at waist 0, 12, 0)
            torsoPitchRot = new AxisAngleRotation3D(new Vector3D(1.0, 0.0, 0.0), 0.0);
            torsoYawRot = new AxisAngleRotation3D(new Vector3D(0.0, 1.0, 0.0), 0.0);
            torsoBoneGroup = new Model3DGroup();
            torsoBoneGroup.Transform = MakePivotRotXY(0.0, 12.0, 0.0, torsoPitchRot, torsoYawRot);
            torsoMeshGroup = new Model3DGroup();
            torsoCosmeticsGroup = new Model3DGroup();
            torsoBoneGroup.Children.Add(torsoMeshGroup);
            torsoBoneGroup.Children.Add(torsoCosmeticsGroup);

            // 2. Head bone (child of torso! pivot at neck 0, 24, 0)
            headPitchRot = new AxisAngleRotation3D(new Vector3D(1.0, 0.0, 0.0), 0.0);
            headYawRot = new AxisAngleRotation3D(new Vector3D(0.0, 1.0, 0.0), 0.0);
            headRollRot = new AxisAngleRotation3D(new Vector3D(0.0, 0.0, 1.0), 0.0);
            headBoneGroup = new Model3DGroup();
            headBoneGroup.Transform = MakePivotRotXYZ(0.0, 24.0, 0.0, headPitchRot, headYawRot, headRollRot);
            headMeshGroup = new Model3DGroup();
            headCosmeticsGroup = new Model3DGroup();
            headBoneGroup.Children.Add(headMeshGroup);
            headBoneGroup.Children.Add(headCosmeticsGroup);
            torsoBoneGroup.Children.Add(headBoneGroup);

            // 3. Left Arm bone (child of torso! pivot at left shoulder -4, 22, 0)
            leftArmPitchRot = new AxisAngleRotation3D(new Vector3D(1.0, 0.0, 0.0), 0.0);
            leftArmRollRot = new AxisAngleRotation3D(new Vector3D(0.0, 0.0, 1.0), -2.5);
            leftArmBoneGroup = new Model3DGroup();
            leftArmBoneGroup.Transform = MakePivotRotXZ(-4.0, 22.5, 0.0, leftArmPitchRot, leftArmRollRot);
            leftArmMeshGroup = new Model3DGroup();
            leftArmCosmeticsGroup = new Model3DGroup();
            leftArmBoneGroup.Children.Add(leftArmMeshGroup);
            leftArmBoneGroup.Children.Add(leftArmCosmeticsGroup);
            torsoBoneGroup.Children.Add(leftArmBoneGroup);

            // 4. Right Arm bone (child of torso! pivot at right shoulder +4, 22, 0)
            rightArmPitchRot = new AxisAngleRotation3D(new Vector3D(1.0, 0.0, 0.0), 0.0);
            rightArmRollRot = new AxisAngleRotation3D(new Vector3D(0.0, 0.0, 1.0), 2.5);
            rightArmBoneGroup = new Model3DGroup();
            rightArmBoneGroup.Transform = MakePivotRotXZ(4.0, 22.5, 0.0, rightArmPitchRot, rightArmRollRot);
            rightArmMeshGroup = new Model3DGroup();
            rightArmCosmeticsGroup = new Model3DGroup();
            rightArmBoneGroup.Children.Add(rightArmMeshGroup);
            rightArmBoneGroup.Children.Add(rightArmCosmeticsGroup);
            torsoBoneGroup.Children.Add(rightArmBoneGroup);

            // 5. Left Leg bone (pivot at left hip -2, 12, 0)
            leftLegPitchRot = new AxisAngleRotation3D(new Vector3D(1.0, 0.0, 0.0), 0.0);
            leftLegBoneGroup = new Model3DGroup();
            leftLegBoneGroup.Transform = MakePivotRotX(-2.0, 12.0, 0.0, leftLegPitchRot);
            leftLegMeshGroup = new Model3DGroup();
            leftLegCosmeticsGroup = new Model3DGroup();
            leftLegBoneGroup.Children.Add(leftLegMeshGroup);
            leftLegBoneGroup.Children.Add(leftLegCosmeticsGroup);

            // 6. Right Leg bone (pivot at right hip +2, 12, 0)
            rightLegPitchRot = new AxisAngleRotation3D(new Vector3D(1.0, 0.0, 0.0), 0.0);
            rightLegBoneGroup = new Model3DGroup();
            rightLegBoneGroup.Transform = MakePivotRotX(2.0, 12.0, 0.0, rightLegPitchRot);
            rightLegMeshGroup = new Model3DGroup();
            rightLegCosmeticsGroup = new Model3DGroup();
            rightLegBoneGroup.Children.Add(rightLegMeshGroup);
            rightLegBoneGroup.Children.Add(rightLegCosmeticsGroup);

            playerRootGroup.Children.Add(leftLegBoneGroup);
            playerRootGroup.Children.Add(rightLegBoneGroup);
            playerRootGroup.Children.Add(torsoBoneGroup);
            rootModelGroup.Children.Add(playerRootGroup);

            ModelVisual3D sceneVisual = new ModelVisual3D();
            sceneVisual.Content = rootModelGroup;
            viewport.Children.Add(sceneVisual);

            dragSurface.Children.Add(viewport);
            rootGrid.Children.Add(dragSurface);

            if (showRotateButton)
            {
                btnRotate = BuildRotatePillButton();
                rootGrid.Children.Add(btnRotate);
            }

            this.Child = rootGrid;

            // Default procedural skin + live cosmetics
            rustPhysState[1] = yawAngle;
            rustPhysState[2] = prevYawAngle;
            rustPhysState[3] = targetYaw;
            currentSkin = GetOrCreateDefaultSkin();
            currentSkinSlim = false;
            RebuildPlayerMesh();
            RefreshCosmetics();

            this.SizeChanged += delegate { UpdateCameraFraming(); };
            this.IsVisibleChanged += OnControlVisibilityChanged;

            // Smooth 50 FPS on GPU (Tier >= 1), 30 FPS on software/RDP fallback (Tier == 0)
            int renderTier = 0;
            try { renderTier = RenderCapability.Tier >> 16; } catch { }
            animTimer = new DispatcherTimer();
            animTimer.Interval = TimeSpan.FromMilliseconds(renderTier >= 1 ? 20 : 33);
            animTimer.Tick += OnAnimTick;
            animTimer.Start();
        }

        // =====================================================================
        // Public API
        // =====================================================================

        public void SetPlayerSkin(string username, string uuid)
        {
            int version = ++skinRequestVersion;
            string cleanName = (username ?? "").Trim();
            string cleanUuid = NormalizeUuid(uuid);

            if (string.IsNullOrEmpty(cleanName) && string.IsNullOrEmpty(cleanUuid))
            {
                currentSkin = GetOrCreateDefaultSkin();
                currentSkinSlim = false;
                RebuildPlayerMesh();
                RefreshCosmetics();
                return;
            }

            string cachePath = GetSkinCachePath(cleanName, cleanUuid);
            bool loadedFromCache = false;
            if (!string.IsNullOrEmpty(cachePath) && File.Exists(cachePath))
            {
                BitmapSource cached = LoadSkinBitmapFromFile(cachePath);
                if (cached != null)
                {
                    currentSkin = cached;
                    currentSkinSlim = DetectSlimSkinHeuristic(cached);
                    RebuildPlayerMesh();
                    RefreshCosmetics();
                    loadedFromCache = true;
                }
            }

            if (!loadedFromCache)
            {
                currentSkin = GetOrCreateDefaultSkin();
                currentSkinSlim = false;
                RebuildPlayerMesh();
            }

            string refreshKey = (!string.IsNullOrEmpty(cleanUuid) ? cleanUuid : cleanName).ToLowerInvariant();
            bool shouldFetch = !loadedFromCache;
            if (!shouldFetch)
            {
                lock (SessionRefreshedSkins)
                {
                    if (!SessionRefreshedSkins.Contains(refreshKey))
                    {
                        shouldFetch = true;
                    }
                }
            }

            if (!shouldFetch) return;

            Task<SkinFetchResult> fetchTask;
            lock (SessionRefreshedSkins)
            {
                if (!InFlightSkinFetches.TryGetValue(refreshKey, out fetchTask))
                {
                    fetchTask = Task.Run(delegate
                    {
                        try
                        {
                            bool slimFromMojang = false;
                            byte[] pngBytes = FetchSkinBytes(cleanName, cleanUuid, out slimFromMojang);
                            if (pngBytes == null || pngBytes.Length < 64) return (SkinFetchResult)null;

                            BitmapSource decoded = DecodeSkinBytes(pngBytes);
                            if (decoded == null) return (SkinFetchResult)null;

                            bool finalSlim = slimFromMojang || DetectSlimSkinHeuristic(decoded);
                            try
                            {
                                if (!string.IsNullOrEmpty(cachePath))
                                {
                                    SaveBytesAtomically(cachePath, pngBytes);
                                }
                            }
                            catch { }

                            lock (SessionRefreshedSkins)
                            {
                                SessionRefreshedSkins.Add(refreshKey);
                            }

                            SkinFetchResult r = new SkinFetchResult();
                            r.Bitmap = decoded;
                            r.IsSlim = finalSlim;
                            return r;
                        }
                        finally
                        {
                            lock (SessionRefreshedSkins)
                            {
                                InFlightSkinFetches.Remove(refreshKey);
                            }
                        }
                    });
                    InFlightSkinFetches[refreshKey] = fetchTask;
                }
            }

            fetchTask.ContinueWith(delegate(Task<SkinFetchResult> t)
            {
                if (t.IsFaulted || t.IsCanceled) return;
                SkinFetchResult res = t.Result;
                if (res == null || res.Bitmap == null) return;
                try
                {
                    Dispatcher.BeginInvoke(new Action(delegate
                    {
                        if (version != skinRequestVersion) return;
                        currentSkin = res.Bitmap;
                        currentSkinSlim = res.IsSlim;
                        RebuildPlayerMesh();
                        RefreshCosmetics();
                    }));
                }
                catch { }
            });
        }

        public void RefreshCosmetics()
        {
            if (btnRotate != null)
            {
                btnRotate.Content = Lang.T("Повернуть 180° • Тяни мышкой", "Rotate 180° • Drag to spin");
            }

            headCosmeticsGroup.Children.Clear();
            torsoCosmeticsGroup.Children.Clear();
            leftArmCosmeticsGroup.Children.Clear();
            rightArmCosmeticsGroup.Children.Clear();
            leftLegCosmeticsGroup.Children.Clear();
            rightLegCosmeticsGroup.Children.Clear();

            physBones.Clear();
            capeSegPitchRots.Clear();
            capeSegRollRots.Clear();
            auraOrbitRot = null;
            auraBobTrans = null;
            hasWingsEquipped = false;

            string head = HubCosmetics.GetSelected("HEAD");
            string face = HubCosmetics.GetSelected("FACE");
            string cape = HubCosmetics.GetSelected("CAPES");
            string wings = HubCosmetics.GetSelected("WINGS");
            string back = HubCosmetics.GetSelected("BACK");
            string shoulders = HubCosmetics.GetSelected("SHOULDERS");
            string feet = HubCosmetics.GetSelected("FEET");
            string aura = HubCosmetics.GetSelected("AURA");

            // Every cosmetic attaches strictly to its real articulated skeleton bone!
            BuildHeadCosmetic(head);
            BuildCapeCosmetic(cape);
            BuildWingsCosmetic(wings);
            BuildBackCosmetic(back);
            BuildShouldersCosmetic(shoulders);
            BuildFeetCosmetic(feet);
            BuildFaceCosmetic(face);
            BuildAuraCosmetic(aura);

            UpdateCameraFraming();
        }

        public void SetYaw(double degrees)
        {
            yawAngle = degrees;
            prevYawAngle = degrees;
            targetYaw = degrees;
            rustPhysState[1] = degrees;
            rustPhysState[2] = degrees;
            rustPhysState[3] = degrees;
            if (playerYawRot != null)
            {
                playerYawRot.Angle = yawAngle;
            }
        }

        public void ToggleFlip180()
        {
            targetYaw += 180.0;
            rustPhysState[3] = targetYaw;
        }

        public void StopAnimation()
        {
            animStoppedExplicitly = true;
            if (animTimer != null)
            {
                try { animTimer.Stop(); } catch { }
            }
        }

        public void SetWindowMinimized(bool minimized)
        {
            windowMinimized = minimized;
            UpdateAnimTimerState();
        }

        private void UpdateAnimTimerState()
        {
            if (animTimer == null || animStoppedExplicitly) return;
            if (this.IsVisible && !windowMinimized)
            {
                if (!animTimer.IsEnabled)
                {
                    animClock.Restart();
                    animTimer.Start();
                }
            }
            else
            {
                if (animTimer.IsEnabled) animTimer.Stop();
            }
        }

        // =====================================================================
        // Interactive Mouse Drag & Real-Time Spring-Damper Physics Loop (50 FPS)
        // =====================================================================

        private void OnDragMouseDown(object sender, MouseButtonEventArgs e)
        {
            isDragging = true;
            lastMousePos = e.GetPosition(dragSurface);
            targetYaw = yawAngle;
            rustPhysState[1] = yawAngle;
            rustPhysState[3] = targetYaw;
            dragSurface.CaptureMouse();
            e.Handled = true;
        }

        private void OnDragMouseMove(object sender, MouseEventArgs e)
        {
            if (!isDragging) return;
            Point cur = e.GetPosition(dragSurface);
            double dx = cur.X - lastMousePos.X;
            lastMousePos = cur;
            yawAngle += dx * 0.65;
            targetYaw = yawAngle;
            rustPhysState[1] = yawAngle;
            rustPhysState[3] = targetYaw;
            playerYawRot.Angle = yawAngle;
        }

        private void OnDragMouseUp(object sender, MouseButtonEventArgs e)
        {
            if (!isDragging) return;
            isDragging = false;
            if (dragSurface.IsMouseCaptured)
            {
                dragSurface.ReleaseMouseCapture();
            }
            e.Handled = true;
        }

        private void OnLostCapture(object sender, MouseEventArgs e)
        {
            isDragging = false;
        }

        private void OnControlVisibilityChanged(object sender, DependencyPropertyChangedEventArgs e)
        {
            UpdateAnimTimerState();
        }

        private void OnAnimTick(object sender, EventArgs e)
        {
            double elapsed = animClock.Elapsed.TotalSeconds;
            animClock.Restart();
            double dt = Clamp(elapsed > 0.0005 ? elapsed : 0.02, 0.004, 0.05);

            // Fast native Rust 19-spring damper + articulated skeleton kinematics (zero per-frame allocs!)
            rustPhysState[1] = yawAngle;
            rustPhysState[3] = targetYaw;
            if (NativeCore.StepAvatarPhysics(rustPhysState, dt, isDragging, rustPhysOut))
            {
                double[] o = rustPhysOut;
                animPhase = rustPhysState[0];
                yawAngle = o[0];
                prevYawAngle = rustPhysState[2];
                playerYawRot.Angle = yawAngle;

                playerBobTrans.OffsetY = o[1];
                torsoPitchRot.Angle = o[2];
                torsoYawRot.Angle = o[3];
                headPitchRot.Angle = o[4];
                headYawRot.Angle = o[5];
                headRollRot.Angle = o[6];

                leftArmPitchRot.Angle = o[7];
                rightArmPitchRot.Angle = o[8];
                leftArmRollRot.Angle = o[9];
                rightArmRollRot.Angle = o[10];
                leftLegPitchRot.Angle = o[11];
                rightLegPitchRot.Angle = o[12];

                int capeN = Math.Min(6, capeSegPitchRots.Count);
                for (int i = 0; i < capeN; i++)
                {
                    capeSegPitchRots[i].Angle = o[13 + i];
                    if (i < capeSegRollRots.Count) capeSegRollRots[i].Angle = o[19 + i];
                }

                ApplyBoneRot("left_inner", 0.0, o[25], o[26]);
                ApplyBoneRot("right_inner", 0.0, o[27], o[28]);
                ApplyBoneRot("left_outer", 0.0, o[29], o[30]);
                ApplyBoneRot("right_outer", 0.0, o[31], o[32]);

                ApplyBoneRot("phys_tail_1", o[33], 0.0, o[34]);
                ApplyBoneRot("phys_tail_2", o[35], 0.0, o[36]);
                ApplyBoneRot("phys_pom", o[37], 0.0, o[38]);

                ApplyBoneRot("phys_ear_l", o[39], 0.0, o[40]);
                ApplyBoneRot("phys_ear_r", o[41], 0.0, o[42]);

                ApplyBoneRot("phys_flap_l", o[43], 0.0, o[44]);
                ApplyBoneRot("phys_flap_r", o[45], 0.0, o[46]);
                ApplyBoneRot("phys_sway_l", o[47], 0.0, o[48]);
                ApplyBoneRot("phys_sway_r", o[49], 0.0, o[50]);

                ApplyBoneRot("phys_chain_1", o[51], 0.0, o[52]);
                ApplyBoneRot("phys_chain_2", o[53], 0.0, o[54]);
                ApplyBoneRot("phys_chain_3", o[55], 0.0, o[56]);

                ApplyBoneRot("phys_antenna", o[57], 0.0, o[58]);

                ApplyBoneRot("phys_lantern", o[59], 0.0, o[60]);
                ApplyBoneRot("phys_tassel", o[61], 0.0, o[62]);

                ApplyBoneRot("phys_head", o[63], o[64], o[65]);
                ApplyBoneRot("phys_scarf", o[66], 0.0, o[67]);
                ApplyBoneRot("phys_leg_l", o[68], 0.0, 0.0);
                ApplyBoneRot("phys_leg_r", o[69], 0.0, 0.0);
                ApplyBoneRot("phys_arm_l", o[70], 0.0, 0.0);
                ApplyBoneRot("phys_arm_r", o[71], 0.0, 0.0);

                ApplyBoneTransform("phys_ring", 5.0, o[72], 0.0, 0.0, o[73], 0.0);
                ApplyBoneTransform("phys_orbit", -4.0, o[74], 0.0, 0.0, o[75], 0.0);
                ApplyBoneTransform("phys_crystal_l", 0.0, o[76], 0.0, 0.0, o[77], 0.0);
                ApplyBoneTransform("phys_crystal_r", 0.0, o[78], 0.0, 0.0, o[79], 0.0);

                if (auraOrbitRot != null) auraOrbitRot.Angle = o[80];
                if (auraBobTrans != null) auraBobTrans.OffsetY = o[81];
                return;
            }

            // Managed fallback (framerate-independent real dt)
            animPhase += 2.1 * dt;

            // Smooth 180-degree turntable easing when ToggleFlip180() was triggered
            if (!isDragging)
            {
                double diff = targetYaw - yawAngle;
                if (Math.Abs(diff) > 0.2)
                {
                    double alpha = 1.0 - Math.Exp(-8.72 * dt);
                    yawAngle += diff * alpha;
                    playerYawRot.Angle = yawAngle;
                }
                else if (Math.Abs(diff) > 0.001)
                {
                    yawAngle = targetYaw;
                    playerYawRot.Angle = yawAngle;
                }
            }

            // Compute angular velocity from user spinning or 180 flip!
            double yawDelta = yawAngle - prevYawAngle;
            prevYawAngle = yawAngle;
            double yawVel = Clamp(yawDelta / dt, -520.0, 520.0);

            // --- 1. Articulated Player Skeleton Lifelike Idle Animation ---
            double breath = Math.Sin(animPhase * 0.9);
            playerBobTrans.OffsetY = breath * 0.22;

            torsoPitchRot.Angle = breath * 1.1;
            torsoYawRot.Angle = Math.Sin(animPhase * 0.45) * 2.2;

            // Head gently looks around with subtle curiosity (all head/face cosmetics move with it!)
            double hYaw = Math.Sin(animPhase * 0.55) * 6.5;
            double hPitch = Math.Sin(animPhase * 0.78 + 0.6) * 2.6;
            double hRoll = Math.Sin(animPhase * 0.42 + 1.1) * 1.8;
            headYawRot.Angle = hYaw;
            headPitchRot.Angle = hPitch;
            headRollRot.Angle = hRoll;

            double headYawVel = Clamp((hYaw - prevHeadYaw) / dt, -180.0, 180.0);
            double headPitchVel = Clamp((hPitch - prevHeadPitch) / dt, -180.0, 180.0);
            prevHeadYaw = hYaw;
            prevHeadPitch = hPitch;

            // Arms & legs gentle idle breathing sway (pauldrons & boots move strictly with limbs!)
            leftArmPitchRot.Angle = Math.Sin(animPhase * 0.85) * 2.8;
            rightArmPitchRot.Angle = -Math.Sin(animPhase * 0.85) * 2.8;
            leftArmRollRot.Angle = -2.4 - Math.Sin(animPhase * 0.9) * 1.1;
            rightArmRollRot.Angle = 2.4 + Math.Sin(animPhase * 0.9) * 1.1;

            leftLegPitchRot.Angle = Math.Sin(animPhase * 0.45) * 1.4;
            rightLegPitchRot.Angle = -Math.Sin(animPhase * 0.45) * 1.4;

            // --- 2. Second-Order Spring-Damper Physics Simulation ---
            double spinLag = spSpinLag.Step(Clamp(-yawVel * 0.085, -36.0, 36.0), 42.0, 6.2, dt);
            double spinFlare = spSpinFlare.Step(Clamp(Math.Abs(yawVel) * 0.055, 0.0, 28.0), 34.0, 5.4, dt);
            double headLagZ = spHeadLagZ.Step(Clamp(-headYawVel * 0.06 - yawVel * 0.05, -24.0, 24.0), 55.0, 6.5, dt);
            double headLagX = spHeadLagX.Step(Clamp(-headPitchVel * 0.08 + breath * 1.5, -18.0, 18.0), 52.0, 6.2, dt);

            // 6-Segment Articulated Cloth Cape Physics!
            if (capeSegPitchRots.Count > 0)
            {
                for (int i = 0; i < capeSegPitchRots.Count; i++)
                {
                    double wave = Math.Sin(animPhase * 2.1 - i * 0.65) * (1.2 + i * 0.72);
                    double baseCurve = (i == 0) ? (-8.0 - spinFlare * 0.55) : (-1.6 - spinFlare * 0.14);
                    capeSegPitchRots[i].Angle = baseCurve - wave;
                    if (i < capeSegRollRots.Count)
                    {
                        capeSegRollRots[i].Angle = spinLag * (0.14 + i * 0.045) + Math.Sin(animPhase * 1.3 - i * 0.5) * 0.9;
                    }
                }
            }

            // 2-Stage Articulated Wings (inner beat + phase-delayed outer pinion whip + spin flex!)
            double innerBeatTarget = 14.0 + Math.Sin(animPhase * 1.6) * 4.5 + spinFlare * 0.25;
            double outerBeatTarget = Math.Sin(animPhase * 1.6 - 0.75) * 6.5 + spinFlare * 0.4;
            double wInner = spWingInner.Step(innerBeatTarget, 48.0, 6.8, dt);
            double wOuter = spWingOuter.Step(outerBeatTarget, 38.0, 5.5, dt);
            ApplyBoneRot("left_inner", 0.0, wInner + spinLag * 0.15, Math.Sin(animPhase * 1.6) * 1.8);
            ApplyBoneRot("right_inner", 0.0, -wInner + spinLag * 0.15, -Math.Sin(animPhase * 1.6) * 1.8);
            ApplyBoneRot("left_outer", 0.0, wOuter, Math.Sin(animPhase * 1.6 - 0.7) * 2.4);
            ApplyBoneRot("right_outer", 0.0, -wOuter, -Math.Sin(animPhase * 1.6 - 0.7) * 2.4);

            // Winter Hat 3-stage soft-body drooping tail + swinging pom-pom!
            double t1 = spTail1.Step(headLagZ * 0.45 + Math.Sin(animPhase * 1.7) * 2.2, 46.0, 5.2, dt);
            double t2 = spTail2.Step(t1 * 1.25 + headLagZ * 0.5 + Math.Sin(animPhase * 1.7 - 0.6) * 3.5, 36.0, 4.4, dt);
            double pom = spPom.Step(t2 * 1.15 + Math.Sin(animPhase * 1.7 - 1.2) * 4.5, 28.0, 3.6, dt);
            ApplyBoneRot("phys_tail_1", headLagX * 0.35, 0.0, t1);
            ApplyBoneRot("phys_tail_2", headLagX * 0.55, 0.0, t2);
            ApplyBoneRot("phys_pom", headLagX * 0.7 + spinFlare * 0.35, 0.0, pom);

            // Cat Ears independent spring droop + cute periodic ear twitch!
            double twitchPhase = animPhase % 8.5;
            double twitchR = (twitchPhase > 7.7) ? Math.Sin((twitchPhase - 7.7) * 26.0) * 11.0 : 0.0;
            double twitchL = (twitchPhase > 3.6 && twitchPhase < 4.1) ? Math.Sin((twitchPhase - 3.6) * 28.0) * 7.5 : 0.0;
            double eL = spEarL.Step(headLagZ * 0.32 + twitchL, 65.0, 5.8, dt);
            double eR = spEarR.Step(headLagZ * 0.32 - twitchR, 65.0, 5.8, dt);
            ApplyBoneRot("phys_ear_l", headLagX * 0.35, 0.0, eL);
            ApplyBoneRot("phys_ear_r", headLagX * 0.35, 0.0, eR);

            // Pepe Hat swaying knitted earflaps + Crown royal dangling tassels!
            double flapOut = spinFlare * 0.45 + Math.Sin(animPhase * 1.5) * 2.2;
            ApplyBoneRot("phys_flap_l", headLagX * 0.5, 0.0, -flapOut + headLagZ * 0.4);
            ApplyBoneRot("phys_flap_r", headLagX * 0.5, 0.0, flapOut + headLagZ * 0.4);
            ApplyBoneRot("phys_sway_l", headLagX * 0.65, 0.0, -spinFlare * 0.4 + headLagZ * 0.55 + Math.Sin(animPhase * 2.0) * 2.6);
            ApplyBoneRot("phys_sway_r", headLagX * 0.65, 0.0, spinFlare * 0.4 + headLagZ * 0.55 - Math.Sin(animPhase * 2.0) * 2.6);

            // Gold Monocle 3-link swinging chain pendulum!
            double c1 = spChain1.Step(headLagZ * 0.48 + Math.Sin(animPhase * 1.9) * 2.4, 48.0, 4.8, dt);
            double c2 = spChain2.Step(c1 * 1.15 + Math.Sin(animPhase * 1.9 - 0.6) * 3.0, 38.0, 4.2, dt);
            double c3 = spChain3.Step(c2 * 1.15 + Math.Sin(animPhase * 1.9 - 1.2) * 3.8, 30.0, 3.6, dt);
            ApplyBoneRot("phys_chain_1", headLagX * 0.4, 0.0, c1);
            ApplyBoneRot("phys_chain_2", headLagX * 0.55, 0.0, c2);
            ApplyBoneRot("phys_chain_3", headLagX * 0.7, 0.0, c3);

            // Cyber Visor flexing micro-antenna!
            double ant = spAntenna.Step(headLagZ * 0.85 + Math.Sin(animPhase * 3.2) * 2.5, 72.0, 4.2, dt);
            ApplyBoneRot("phys_antenna", headLagX * 0.75, 0.0, ant);

            // Explorer Backpack swinging brass lantern + Greatsword pommel tassel!
            double lanZ = spLanternZ.Step(spinLag * 0.75 + Math.Sin(animPhase * 2.1) * 4.2, 34.0, 3.4, dt);
            double lanX = spLanternX.Step(spinFlare * 0.4 + Math.Cos(animPhase * 1.6) * 2.5, 34.0, 3.8, dt);
            ApplyBoneRot("phys_lantern", lanX, 0.0, lanZ);
            ApplyBoneRot("phys_tassel", lanX * 0.8, 0.0, lanZ * 1.15);

            // Mini-Pepe companion: curious bobbing head, flapping scarf tail, kicking feet & waving arms!
            double scf = spScarf.Step(spinLag * 0.65 + spinFlare * 0.45 + Math.Sin(animPhase * 2.4) * 5.0, 40.0, 4.6, dt);
            ApplyBoneRot("phys_head", Math.Sin(animPhase * 1.5) * 6.5, Math.Sin(animPhase * 0.95) * 14.0 + spinLag * 0.25, Math.Sin(animPhase * 1.2) * 3.5);
            ApplyBoneRot("phys_scarf", -spinFlare * 0.4 - Math.Sin(animPhase * 2.4) * 4.0, 0.0, scf);
            ApplyBoneRot("phys_leg_l", Math.Sin(animPhase * 2.6) * 10.0, 0.0, 0.0);
            ApplyBoneRot("phys_leg_r", -Math.Sin(animPhase * 2.6) * 10.0, 0.0, 0.0);
            ApplyBoneRot("phys_arm_l", Math.Sin(animPhase * 1.8) * 7.0, 0.0, 0.0);
            ApplyBoneRot("phys_arm_r", -Math.Sin(animPhase * 1.8) * 7.0, 0.0, 0.0);

            // Levitating Emerald Halo & Shoulder Crystals!
            double haloSpin = (animPhase * 28.0 + spinLag * 0.6) % 360.0;
            ApplyBoneTransform("phys_ring", 5.0, haloSpin, 0.0, 0.0, Math.Sin(animPhase * 1.8) * 0.32, 0.0);
            ApplyBoneTransform("phys_orbit", -4.0, -haloSpin * 1.35, 0.0, 0.0, Math.Cos(animPhase * 1.8) * 0.36, 0.0);

            double crysSpin = (animPhase * 34.0 + spinLag * 0.8) % 360.0;
            ApplyBoneTransform("phys_crystal_l", 0.0, crysSpin, 0.0, 0.0, Math.Sin(animPhase * 2.0) * 0.42, 0.0);
            ApplyBoneTransform("phys_crystal_r", 0.0, -crysSpin, 0.0, 0.0, Math.Sin(animPhase * 2.0 + Math.PI) * 0.42, 0.0);

            // Orbiting spring-lagged Aura ring!
            if (auraOrbitRot != null)
            {
                double aLag = spAuraLag.Step(spinLag * 0.9, 26.0, 4.2, dt);
                auraOrbitRot.Angle = ((animPhase * 24.0) + aLag) % 360.0;
            }
            if (auraBobTrans != null)
            {
                auraBobTrans.OffsetY = Math.Sin(animPhase * 1.4) * 0.5;
            }
        }

        private void ApplyBoneRot(string name, double rx, double ry, double rz)
        {
            BoneHook h;
            if (!physBones.TryGetValue(name, out h)) return;
            h.RotX.Angle = h.BaseRx + rx;
            h.RotY.Angle = h.BaseRy + ry;
            h.RotZ.Angle = h.BaseRz + rz;
        }

        private void ApplyBoneTransform(string name, double rx, double ry, double rz, double tx, double ty, double tz)
        {
            BoneHook h;
            if (!physBones.TryGetValue(name, out h)) return;
            h.RotX.Angle = h.BaseRx + rx;
            h.RotY.Angle = h.BaseRy + ry;
            h.RotZ.Angle = h.BaseRz + rz;
            h.Offset.OffsetX = tx;
            h.Offset.OffsetY = ty;
            h.Offset.OffsetZ = tz;
        }

        private static double Clamp(double v, double lo, double hi)
        {
            if (v < lo) return lo;
            if (v > hi) return hi;
            return v;
        }

        private void UpdateCameraFraming()
        {
            double w = this.ActualWidth;
            double h = this.ActualHeight;
            if (w < 20.0 || h < 20.0)
            {
                w = 280.0;
                h = 340.0;
            }

            double aspect = w / h;
            if (aspect < 0.45) aspect = 0.45;
            if (aspect > 4.2) aspect = 4.2;

            double halfW = hasWingsEquipped ? 20.2 : 14.6;
            double halfH = showRotateButton ? 25.2 : 22.8;
            double targetY = showRotateButton ? 16.0 : 16.6;

            double tanHalfFovX = Math.Tan(34.0 * 0.5 * Math.PI / 180.0);
            double tanHalfFovY = tanHalfFovX / aspect;

            double distW = halfW / tanHalfFovX;
            double distH = halfH / tanHalfFovY;
            double dist = Math.Max(52.0, Math.Max(distW, distH));

            double camY = targetY + 2.2;
            camera.Position = new Point3D(0.0, camY, -dist);
            camera.LookDirection = new Vector3D(0.0, targetY - camY, dist);
        }

        // =====================================================================
        // Studio Lights, Pedestal & Rotate Pill Button
        // =====================================================================

        private static void AddStudioLights(Model3DGroup grp)
        {
            grp.Children.Add(new AmbientLight(Color.FromRgb(108, 114, 124)));
            grp.Children.Add(new DirectionalLight(Color.FromRgb(138, 142, 148), new Vector3D(-0.35, -0.52, 0.78)));
            grp.Children.Add(new DirectionalLight(Color.FromRgb(60, 68, 78), new Vector3D(0.68, -0.25, 0.69)));
            grp.Children.Add(new DirectionalLight(Color.FromRgb(88, 126, 114), new Vector3D(0.32, -0.22, -0.92)));
        }

        private static void AddStudioPedestal(Model3DGroup grp)
        {
            RadialGradientBrush discBrush = new RadialGradientBrush();
            discBrush.Center = new Point(0.5, 0.5);
            discBrush.GradientOrigin = new Point(0.5, 0.5);
            discBrush.RadiusX = 0.5;
            discBrush.RadiusY = 0.5;
            discBrush.GradientStops.Add(new GradientStop(Color.FromArgb(148, 16, 185, 129), 0.0));
            discBrush.GradientStops.Add(new GradientStop(Color.FromArgb(95, 15, 118, 110), 0.48));
            discBrush.GradientStops.Add(new GradientStop(Color.FromArgb(36, 16, 185, 129), 0.76));
            discBrush.GradientStops.Add(new GradientStop(Color.FromArgb(0, 8, 28, 26), 1.0));
            discBrush.Freeze();

            MaterialGroup discMat = new MaterialGroup();
            discMat.Children.Add(new DiffuseMaterial(discBrush));
            discMat.Children.Add(new EmissiveMaterial(new SolidColorBrush(Color.FromArgb(44, 16, 185, 129))));
            discMat.Freeze();

            MeshGeometry3D discMesh = CreateDiscMesh(9.4, -0.38, 28);
            GeometryModel3D discModel = new GeometryModel3D(discMesh, discMat);
            discModel.BackMaterial = discMat;
            grp.Children.Add(discModel);

            SolidColorBrush ringBrush = new SolidColorBrush(Color.FromArgb(140, 52, 211, 153));
            ringBrush.Freeze();
            EmissiveMaterial ringMat = new EmissiveMaterial(ringBrush);
            ringMat.Freeze();

            MeshGeometry3D ringMesh = CreateRingMesh(6.8, 7.25, -0.34, 32);
            GeometryModel3D ringModel = new GeometryModel3D(ringMesh, ringMat);
            ringModel.BackMaterial = ringMat;
            grp.Children.Add(ringModel);
        }

        private Button BuildRotatePillButton()
        {
            Button btn = new Button();
            btn.Content = Lang.T("Повернуть 180° • Тяни мышкой", "Rotate 180° • Drag to spin");
            btn.Height = 30;
            btn.Padding = new Thickness(12, 0, 12, 0);
            btn.Margin = new Thickness(8, 0, 8, 8);
            btn.HorizontalAlignment = HorizontalAlignment.Center;
            btn.VerticalAlignment = VerticalAlignment.Bottom;
            btn.FontSize = 11.5;
            btn.FontWeight = FontWeights.SemiBold;
            btn.Foreground = new SolidColorBrush(Color.FromRgb(226, 232, 240));
            btn.Background = new SolidColorBrush(Color.FromArgb(208, 19, 29, 34));
            btn.BorderBrush = new SolidColorBrush(Color.FromArgb(105, 148, 179, 170));
            btn.BorderThickness = new Thickness(1);
            btn.Cursor = Cursors.Hand;
            btn.Focusable = false;

            ControlTemplate tpl = new ControlTemplate(typeof(Button));
            FrameworkElementFactory bd = new FrameworkElementFactory(typeof(Border));
            bd.Name = "pillBd";
            bd.SetValue(Border.CornerRadiusProperty, new CornerRadius(8));
            bd.SetValue(Border.BackgroundProperty, new TemplateBindingExtension(Button.BackgroundProperty));
            bd.SetValue(Border.BorderBrushProperty, new TemplateBindingExtension(Button.BorderBrushProperty));
            bd.SetValue(Border.BorderThicknessProperty, new TemplateBindingExtension(Button.BorderThicknessProperty));
            bd.SetValue(Border.PaddingProperty, new TemplateBindingExtension(Button.PaddingProperty));

            FrameworkElementFactory cp = new FrameworkElementFactory(typeof(ContentPresenter));
            cp.SetValue(ContentPresenter.HorizontalAlignmentProperty, HorizontalAlignment.Center);
            cp.SetValue(ContentPresenter.VerticalAlignmentProperty, VerticalAlignment.Center);
            bd.AppendChild(cp);
            tpl.VisualTree = bd;

            Trigger hover = new Trigger();
            hover.Property = UIElement.IsMouseOverProperty;
            hover.Value = true;
            hover.Setters.Add(new Setter(Border.BackgroundProperty, new SolidColorBrush(Color.FromArgb(232, 26, 43, 50)), "pillBd"));
            hover.Setters.Add(new Setter(Border.BorderBrushProperty, new SolidColorBrush(Color.FromArgb(185, 34, 197, 94)), "pillBd"));
            tpl.Triggers.Add(hover);

            Trigger pressed = new Trigger();
            pressed.Property = Button.IsPressedProperty;
            pressed.Value = true;
            pressed.Setters.Add(new Setter(Border.BackgroundProperty, new SolidColorBrush(Color.FromArgb(240, 16, 36, 40)), "pillBd"));
            tpl.Triggers.Add(pressed);

            btn.Template = tpl;
            btn.Click += delegate { ToggleFlip180(); };
            return btn;
        }

        // =====================================================================
        // Articulated Minecraft Player 3D Mesh Builder (64x64 + Legacy 64x32)
        // =====================================================================

        private void RebuildPlayerMesh()
        {
            headMeshGroup.Children.Clear();
            torsoMeshGroup.Children.Clear();
            leftArmMeshGroup.Children.Clear();
            rightArmMeshGroup.Children.Clear();
            leftLegMeshGroup.Children.Clear();
            rightLegMeshGroup.Children.Clear();

            BitmapSource skin = currentSkin;
            if (skin == null) skin = GetOrCreateDefaultSkin();

            bool isLegacy32 = (skin.PixelWidth == skin.PixelHeight * 2);
            double texW = 64.0;
            double texH = isLegacy32 ? 32.0 : 64.0;
            double armW = currentSkinSlim ? 3.0 : 4.0;

            BitmapSource opaqueSkin = MakeOpaqueSkinBitmap(skin);
            Material opaqueMat = CreatePixelMaterial(opaqueSkin, false, false);
            Material overlayMat = CreatePixelMaterial(skin, false, false);

            // 1. Head -> headMeshGroup
            AddTexturedBox(headMeshGroup, -4.0, 24.0, -4.0, 4.0, 32.0, 4.0, opaqueMat, false,
                UvBox.FromRect(8, 8, 8, 8),
                UvBox.FromRect(24, 8, 8, 8),
                UvBox.FromRect(16, 8, 8, 8),
                UvBox.FromRect(0, 8, 8, 8),
                UvBox.FromRect(8, 0, 8, 8),
                UvBox.FromRect(16, 0, 8, 8),
                texW, texH, null);

            // 2. Torso -> torsoMeshGroup
            AddTexturedBox(torsoMeshGroup, -4.0, 12.0, -2.0, 4.0, 24.0, 2.0, opaqueMat, false,
                UvBox.FromRect(20, 20, 8, 12),
                UvBox.FromRect(32, 20, 8, 12),
                UvBox.FromRect(28, 20, 4, 12),
                UvBox.FromRect(16, 20, 4, 12),
                UvBox.FromRect(20, 16, 8, 4),
                UvBox.FromRect(28, 16, 8, 4),
                texW, texH, null);

            // 3. Right Arm (+X) -> rightArmMeshGroup
            AddTexturedBox(rightArmMeshGroup, 4.0, 12.0, -2.0, 4.0 + armW, 24.0, 2.0, opaqueMat, false,
                UvBox.FromRect(44, 20, armW, 12),
                UvBox.FromRect(44 + armW + 4, 20, armW, 12),
                UvBox.FromRect(44 + armW, 20, 4, 12),
                UvBox.FromRect(40, 20, 4, 12),
                UvBox.FromRect(44, 16, armW, 4),
                UvBox.FromRect(44 + armW, 16, armW, 4),
                texW, texH, null);

            // 4. Left Arm (-X) -> leftArmMeshGroup
            if (!isLegacy32)
            {
                AddTexturedBox(leftArmMeshGroup, -4.0 - armW, 12.0, -2.0, -4.0, 24.0, 2.0, opaqueMat, false,
                    UvBox.FromRect(36, 52, armW, 12),
                    UvBox.FromRect(36 + armW + 4, 52, armW, 12),
                    UvBox.FromRect(36 + armW, 52, 4, 12),
                    UvBox.FromRect(32, 52, 4, 12),
                    UvBox.FromRect(36, 48, armW, 4),
                    UvBox.FromRect(36 + armW, 48, armW, 4),
                    texW, texH, null);
            }
            else
            {
                AddTexturedBox(leftArmMeshGroup, -4.0 - armW, 12.0, -2.0, -4.0, 24.0, 2.0, opaqueMat, false,
                    UvBox.FromMirroredRect(44, 20, armW, 12),
                    UvBox.FromMirroredRect(44 + armW + 4, 20, armW, 12),
                    UvBox.FromMirroredRect(40, 20, 4, 12),
                    UvBox.FromMirroredRect(44 + armW, 20, 4, 12),
                    UvBox.FromMirroredRect(44, 16, armW, 4),
                    UvBox.FromMirroredRect(44 + armW, 16, armW, 4),
                    texW, texH, null);
            }

            // 5. Right Leg (+X) -> rightLegMeshGroup
            AddTexturedBox(rightLegMeshGroup, 0.0, 0.0, -2.0, 4.0, 12.0, 2.0, opaqueMat, false,
                UvBox.FromRect(4, 20, 4, 12),
                UvBox.FromRect(12, 20, 4, 12),
                UvBox.FromRect(8, 20, 4, 12),
                UvBox.FromRect(0, 20, 4, 12),
                UvBox.FromRect(4, 16, 4, 4),
                UvBox.FromRect(8, 16, 4, 4),
                texW, texH, null);

            // 6. Left Leg (-X) -> leftLegMeshGroup
            if (!isLegacy32)
            {
                AddTexturedBox(leftLegMeshGroup, -4.0, 0.0, -2.0, 0.0, 12.0, 2.0, opaqueMat, false,
                    UvBox.FromRect(20, 52, 4, 12),
                    UvBox.FromRect(28, 52, 4, 12),
                    UvBox.FromRect(24, 52, 4, 12),
                    UvBox.FromRect(16, 52, 4, 12),
                    UvBox.FromRect(20, 48, 4, 4),
                    UvBox.FromRect(24, 48, 4, 4),
                    texW, texH, null);
            }
            else
            {
                AddTexturedBox(leftLegMeshGroup, -4.0, 0.0, -2.0, 0.0, 12.0, 2.0, opaqueMat, false,
                    UvBox.FromMirroredRect(4, 20, 4, 12),
                    UvBox.FromMirroredRect(12, 20, 4, 12),
                    UvBox.FromMirroredRect(0, 20, 4, 12),
                    UvBox.FromMirroredRect(8, 20, 4, 12),
                    UvBox.FromMirroredRect(4, 16, 4, 4),
                    UvBox.FromMirroredRect(8, 16, 4, 4),
                    texW, texH, null);
            }

            // --- OUTER 3D VOXEL-MESHED OVERLAY LAYERS (zero alpha=0 Z-buffer holes + 0.04 clearance prevents Z-fighting!) ---
            byte[] skinPixels = ExtractBgraPixels(skin);
            int skinPw = skin.PixelWidth;
            int skinPh = skin.PixelHeight;

            AddOverlayBox(headMeshGroup, -4.4, 23.6, -4.4, 4.4, 32.4, 4.4, 0.36, overlayMat,
                skinPixels, skinPw, skinPh, texW, texH,
                40, 8, 8, 8, 56, 8, 8, 8, 48, 8, 8, 8, 32, 8, 8, 8, 40, 0, 8, 8, 48, 0, 8, 8, null);

            if (!isLegacy32)
            {
                AddOverlayBox(torsoMeshGroup, -4.25, 11.75, -2.25, 4.25, 24.25, 2.25, 0.21, overlayMat,
                    skinPixels, skinPw, skinPh, texW, texH,
                    20, 36, 8, 12, 32, 36, 8, 12, 28, 36, 4, 12, 16, 36, 4, 12, 20, 32, 8, 4, 28, 32, 8, 4, null);

                AddOverlayBox(rightArmMeshGroup, 3.76, 11.74, -2.25, 4.0 + armW + 0.25, 24.25, 2.25, 0.21, overlayMat,
                    skinPixels, skinPw, skinPh, texW, texH,
                    44, 36, armW, 12, 44 + armW + 4, 36, armW, 12, 44 + armW, 36, 4, 12, 40, 36, 4, 12, 44, 32, armW, 4, 44 + armW, 32, armW, 4, null);

                AddOverlayBox(leftArmMeshGroup, -4.0 - armW - 0.25, 11.74, -2.25, -3.76, 24.25, 2.25, 0.21, overlayMat,
                    skinPixels, skinPw, skinPh, texW, texH,
                    52, 52, armW, 12, 52 + armW + 4, 52, armW, 12, 52 + armW, 52, 4, 12, 48, 52, 4, 12, 52, 48, armW, 4, 52 + armW, 48, armW, 4, null);

                AddOverlayBox(rightLegMeshGroup, 0.01, -0.22, -2.24, 4.24, 12.22, 2.24, 0.20, overlayMat,
                    skinPixels, skinPw, skinPh, texW, texH,
                    4, 36, 4, 12, 12, 36, 4, 12, 8, 36, 4, 12, 0, 36, 4, 12, 4, 32, 4, 4, 8, 32, 4, 4, null);

                AddOverlayBox(leftLegMeshGroup, -4.24, -0.22, -2.24, -0.01, 12.22, 2.24, 0.20, overlayMat,
                    skinPixels, skinPw, skinPh, texW, texH,
                    4, 52, 4, 12, 12, 52, 4, 12, 8, 52, 4, 12, 0, 52, 4, 12, 4, 48, 4, 4, 8, 48, 4, 4, null);
            }
        }

        private static BitmapSource MakeOpaqueSkinBitmap(BitmapSource src)
        {
            if (src == null) return null;
            try
            {
                byte[] px = ExtractBgraPixels(src);
                if (px == null) return src;
                int pw = src.PixelWidth;
                int ph = src.PixelHeight;
                if (!NativeCore.MakeOpaqueSkinBgra(px))
                {
                    for (int i = 0; i < px.Length; i += 4)
                    {
                        if (px[i + 3] <= 12)
                        {
                            px[i] = 0;
                            px[i + 1] = 0;
                            px[i + 2] = 0;
                        }
                        px[i + 3] = 255;
                    }
                }
                WriteableBitmap wb = new WriteableBitmap(pw, ph, 96.0, 96.0, PixelFormats.Bgra32, null);
                wb.WritePixels(new Int32Rect(0, 0, pw, ph), px, pw * 4, 0);
                wb.Freeze();
                return wb;
            }
            catch
            {
                return src;
            }
        }

        private static void AddOverlayBox(
            Model3DGroup grp,
            double x1, double y1, double z1, double x2, double y2, double z2,
            double extrudeDepth,
            Material mat,
            byte[] pixels, int pw, int ph, double texW, double texH,
            double fnX, double fnY, double fnW, double fnH,
            double bkX, double bkY, double bkW, double bkH,
            double ltX, double ltY, double ltW, double ltH,
            double rtX, double rtY, double rtW, double rtH,
            double tpX, double tpY, double tpW, double tpH,
            double btX, double btY, double btW, double btH,
            Transform3D tf)
        {
            if (pixels == null || pw <= 0 || ph <= 0) return;

            MeshGeometry3D mesh = new MeshGeometry3D();

            // Front (-Z)
            AddVoxelOverlayFace(mesh,
                new Point3D(x2, y2, z1), new Point3D(x1, y2, z1), new Point3D(x1, y1, z1), new Point3D(x2, y1, z1),
                new Vector3D(0.0, 0.0, -1.0), extrudeDepth,
                pixels, pw, ph, texW, texH, fnX, fnY, fnW, fnH);

            // Back (+Z)
            AddVoxelOverlayFace(mesh,
                new Point3D(x1, y2, z2), new Point3D(x2, y2, z2), new Point3D(x2, y1, z2), new Point3D(x1, y1, z2),
                new Vector3D(0.0, 0.0, 1.0), extrudeDepth,
                pixels, pw, ph, texW, texH, bkX, bkY, bkW, bkH);

            // Right (+X, viewer's left)
            AddVoxelOverlayFace(mesh,
                new Point3D(x2, y2, z2), new Point3D(x2, y2, z1), new Point3D(x2, y1, z1), new Point3D(x2, y1, z2),
                new Vector3D(1.0, 0.0, 0.0), extrudeDepth,
                pixels, pw, ph, texW, texH, rtX, rtY, rtW, rtH);

            // Left (-X, viewer's right)
            AddVoxelOverlayFace(mesh,
                new Point3D(x1, y2, z1), new Point3D(x1, y2, z2), new Point3D(x1, y1, z2), new Point3D(x1, y1, z1),
                new Vector3D(-1.0, 0.0, 0.0), extrudeDepth,
                pixels, pw, ph, texW, texH, ltX, ltY, ltW, ltH);

            // Top (+Y)
            AddVoxelOverlayFace(mesh,
                new Point3D(x2, y2, z2), new Point3D(x1, y2, z2), new Point3D(x1, y2, z1), new Point3D(x2, y2, z1),
                new Vector3D(0.0, 1.0, 0.0), extrudeDepth,
                pixels, pw, ph, texW, texH, tpX, tpY, tpW, tpH);

            // Bottom (-Y)
            AddVoxelOverlayFace(mesh,
                new Point3D(x2, y1, z1), new Point3D(x1, y1, z1), new Point3D(x1, y1, z2), new Point3D(x2, y1, z2),
                new Vector3D(0.0, -1.0, 0.0), extrudeDepth,
                pixels, pw, ph, texW, texH, btX, btY, btW, btH);

            if (mesh.Positions.Count == 0) return;

            mesh.Freeze();
            GeometryModel3D model = new GeometryModel3D(mesh, mat);
            if (tf != null) model.Transform = tf;
            grp.Children.Add(model);
        }

        private static Point3D LerpQuad(Point3D tl, Point3D tr, Point3D bl, double fu, double fv)
        {
            Vector3D du = tr - tl;
            Vector3D dv = bl - tl;
            return tl + du * fu + dv * fv;
        }

        private static void AddVoxelOverlayFace(
            MeshGeometry3D mesh,
            Point3D tl, Point3D tr, Point3D br, Point3D bl,
            Vector3D normal, double depth,
            byte[] pixels, int pw, int ph, double texW, double texH,
            double rx, double ry, double rw, double rh)
        {
            // Fast native Rust greedy 2D mesher + 3D perimeter extrusion
            if (NativeCore.IsAvailable && pixels != null && pw > 0 && ph > 0)
            {
                NativeCore.VoxelFaceSpec spec = new NativeCore.VoxelFaceSpec
                {
                    TlX = tl.X, TlY = tl.Y, TlZ = tl.Z,
                    TrX = tr.X, TrY = tr.Y, TrZ = tr.Z,
                    BlX = bl.X, BlY = bl.Y, BlZ = bl.Z,
                    Nx = normal.X, Ny = normal.Y, Nz = normal.Z,
                    Depth = depth,
                    TexW = texW, TexH = texH,
                    Rx = rx, Ry = ry, Rw = rw, Rh = rh,
                    Pw = pw, Ph = ph
                };

                int quads = NativeCore.BuildVoxelOverlayFace(
                    ref spec,
                    pixels,
                    VoxelPosScratch,
                    VoxelNrmScratch,
                    VoxelUvScratch,
                    VoxelIdxScratch,
                    VoxelScratchCapQuads
                );

                if (quads == -2 && VoxelScratchCapQuads < 8192)
                {
                    VoxelScratchCapQuads = 8192;
                    VoxelPosScratch = new double[VoxelScratchCapQuads * 12];
                    VoxelNrmScratch = new double[VoxelScratchCapQuads * 12];
                    VoxelUvScratch = new double[VoxelScratchCapQuads * 8];
                    VoxelIdxScratch = new int[VoxelScratchCapQuads * 6];
                    quads = NativeCore.BuildVoxelOverlayFace(
                        ref spec,
                        pixels,
                        VoxelPosScratch,
                        VoxelNrmScratch,
                        VoxelUvScratch,
                        VoxelIdxScratch,
                        VoxelScratchCapQuads
                    );
                }

                if (quads >= 0)
                {
                    if (quads == 0) return;
                    int baseVertex = mesh.Positions.Count;
                    int vertCount = quads * 4;
                    for (int v = 0; v < vertCount; v++)
                    {
                        int po = v * 3;
                        int to = v * 2;
                        mesh.Positions.Add(new Point3D(VoxelPosScratch[po], VoxelPosScratch[po + 1], VoxelPosScratch[po + 2]));
                        mesh.Normals.Add(new Vector3D(VoxelNrmScratch[po], VoxelNrmScratch[po + 1], VoxelNrmScratch[po + 2]));
                        mesh.TextureCoordinates.Add(new Point(VoxelUvScratch[to], VoxelUvScratch[to + 1]));
                    }
                    int idxCount = quads * 6;
                    for (int i = 0; i < idxCount; i++)
                    {
                        mesh.TriangleIndices.Add(baseVertex + VoxelIdxScratch[i]);
                    }
                    return;
                }
            }

            double sx = pw / texW;
            double sy = ph / texH;
            int px0 = (int)Math.Round(rx * sx);
            int py0 = (int)Math.Round(ry * sy);
            int gw = (int)Math.Round(rw * sx);
            int gh = (int)Math.Round(rh * sy);
            if (gw <= 0 || gh <= 0) return;

            // Cap resolution grid on ultra-HD skins (>256px) to keep triangle count light
            int step = 1;
            while (gw / step > 32 || gh / step > 32) step *= 2;
            int cw = Math.Max(1, gw / step);
            int ch = Math.Max(1, gh / step);

            bool[,] solid = new bool[cw, ch];
            bool anySolid = false;
            int stride = pw * 4;

            for (int cy = 0; cy < ch; cy++)
            {
                for (int cx = 0; cx < cw; cx++)
                {
                    bool vis = false;
                    int sy0 = py0 + cy * step;
                    int sx0 = px0 + cx * step;
                    for (int dy = 0; dy < step && !vis; dy++)
                    {
                        int py = sy0 + dy;
                        if (py < 0 || py >= ph) continue;
                        int row = py * stride;
                        for (int dx = 0; dx < step; dx++)
                        {
                            int px = sx0 + dx;
                            if (px < 0 || px >= pw) continue;
                            if (pixels[row + px * 4 + 3] > 12)
                            {
                                vis = true;
                                break;
                            }
                        }
                    }
                    solid[cx, cy] = vis;
                    if (vis) anySolid = true;
                }
            }

            if (!anySolid) return;

            Vector3D uVec = tr - tl;
            Vector3D vVec = bl - tl;
            Vector3D uDir = uVec;
            if (uDir.LengthSquared > 1e-12) uDir.Normalize();
            Vector3D vDir = vVec;
            if (vDir.LengthSquared > 1e-12) vDir.Normalize();
            Vector3D inward = -normal * depth;

            // 1. Greedy 2D rectangle merging for outer & inner faces (zero alpha=0 pixels!)
            bool[,] visited = new bool[cw, ch];
            for (int cy = 0; cy < ch; cy++)
            {
                for (int cx = 0; cx < cw; cx++)
                {
                    if (!solid[cx, cy] || visited[cx, cy]) continue;

                    int w = 1;
                    while (cx + w < cw && solid[cx + w, cy] && !visited[cx + w, cy]) w++;

                    int h = 1;
                    while (cy + h < ch)
                    {
                        bool rowOk = true;
                        for (int k = 0; k < w; k++)
                        {
                            if (!solid[cx + k, cy + h] || visited[cx + k, cy + h])
                            {
                                rowOk = false;
                                break;
                            }
                        }
                        if (!rowOk) break;
                        h++;
                    }

                    for (int dy = 0; dy < h; dy++)
                    {
                        for (int dx = 0; dx < w; dx++)
                        {
                            visited[cx + dx, cy + dy] = true;
                        }
                    }

                    double fu0 = (double)cx / cw;
                    double fu1 = (double)(cx + w) / cw;
                    double fv0 = (double)cy / ch;
                    double fv1 = (double)(cy + h) / ch;

                    Point3D oTL = LerpQuad(tl, tr, bl, fu0, fv0);
                    Point3D oTR = LerpQuad(tl, tr, bl, fu1, fv0);
                    Point3D oBR = LerpQuad(tl, tr, bl, fu1, fv1);
                    Point3D oBL = LerpQuad(tl, tr, bl, fu0, fv1);

                    UvBox uv = UvBox.FromCoords(
                        rx + fu0 * rw,
                        ry + fv0 * rh,
                        rx + fu1 * rw,
                        ry + fv1 * rh
                    );

                    // Outer visible surface
                    AddQuad(mesh, oTL, oTR, oBR, oBL, normal, uv, texW, texH);

                    // Inner back surface (closes overhangs cleanly when viewed from behind/underneath)
                    Point3D iTL = oTL + inward;
                    Point3D iTR = oTR + inward;
                    Point3D iBR = oBR + inward;
                    Point3D iBL = oBL + inward;
                    UvBox uvBack = UvBox.FromCoords(uv.U2, uv.V1, uv.U1, uv.V2);
                    AddQuad(mesh, iTR, iTL, iBL, iBR, -normal, uvBack, texW, texH);
                }
            }

            // 2. Solid 3D voxel perimeter side-walls (eliminates floating paper slivers & seals every pixel edge)
            if (depth > 0.001)
            {
                for (int cy = 0; cy < ch; cy++)
                {
                    double fv0 = (double)cy / ch;
                    double fv1 = (double)(cy + 1) / ch;
                    double pv1 = ry + fv0 * rh;
                    double pv2 = ry + fv1 * rh;

                    for (int cx = 0; cx < cw; cx++)
                    {
                        if (!solid[cx, cy]) continue;

                        double fu0 = (double)cx / cw;
                        double fu1 = (double)(cx + 1) / cw;
                        double pu1 = rx + fu0 * rw;
                        double pu2 = rx + fu1 * rw;

                        // Sample center sub-rect of this exact pixel so side-wall matches pixel color crisply
                        double insetU = (pu2 - pu1) * 0.2;
                        double insetV = (pv2 - pv1) * 0.2;
                        UvBox pxUv = UvBox.FromCoords(pu1 + insetU, pv1 + insetV, pu2 - insetU, pv2 - insetV);

                        Point3D oTL = LerpQuad(tl, tr, bl, fu0, fv0);
                        Point3D oTR = LerpQuad(tl, tr, bl, fu1, fv0);
                        Point3D oBR = LerpQuad(tl, tr, bl, fu1, fv1);
                        Point3D oBL = LerpQuad(tl, tr, bl, fu0, fv1);

                        Point3D iTL = oTL + inward;
                        Point3D iTR = oTR + inward;
                        Point3D iBR = oBR + inward;
                        Point3D iBL = oBL + inward;

                        if (cx == 0 || !solid[cx - 1, cy])
                        {
                            AddQuad(mesh, iTL, oTL, oBL, iBL, -uDir, pxUv, texW, texH);
                        }
                        if (cx == cw - 1 || !solid[cx + 1, cy])
                        {
                            AddQuad(mesh, oTR, iTR, iBR, oBR, uDir, pxUv, texW, texH);
                        }
                        if (cy == 0 || !solid[cx, cy - 1])
                        {
                            AddQuad(mesh, iTL, iTR, oTR, oTL, -vDir, pxUv, texW, texH);
                        }
                        if (cy == ch - 1 || !solid[cx, cy + 1])
                        {
                            AddQuad(mesh, oBL, oBR, iBR, iBL, vDir, pxUv, texW, texH);
                        }
                    }
                }
            }
        }

        // =====================================================================
        // 3D Cosmetics Builders (ALL 21 .bbmodel files + 6-Segment Cloth Capes + Aura)
        // =====================================================================

        private void BuildHeadCosmetic(string key)
        {
            if (string.IsNullOrEmpty(key) || string.Equals(key, "NONE", StringComparison.OrdinalIgnoreCase)) return;

            if (string.Equals(key, "PPL_CROWN", StringComparison.OrdinalIgnoreCase))
            {
                AddBbModel(headCosmeticsGroup, "crown", "crown.png", 0.0, 32.0, 0.0, null, null);
            }
            else if (string.Equals(key, "PEPE_HAT", StringComparison.OrdinalIgnoreCase))
            {
                AddBbModel(headCosmeticsGroup, "pepe_hat", "pepe_hat.png", 0.0, 32.0, 0.0, null, null);
            }
            else if (string.Equals(key, "EMERALD_HALO", StringComparison.OrdinalIgnoreCase))
            {
                AddBbModel(headCosmeticsGroup, "emerald_halo", "halo.png", 0.0, 32.0, 0.0, null, null);
            }
            else if (string.Equals(key, "WINTER_HAT", StringComparison.OrdinalIgnoreCase))
            {
                AddBbModel(headCosmeticsGroup, "winter_hat", "winter_hat.png", 0.0, 32.0, 0.0, null, null);
            }
            else if (string.Equals(key, "CAT_EARS", StringComparison.OrdinalIgnoreCase))
            {
                AddBbModel(headCosmeticsGroup, "cat_ears", "cat_ears.png", 0.0, 32.0, 0.0, null, null);
            }
        }

        private void BuildFaceCosmetic(string key)
        {
            if (string.IsNullOrEmpty(key) || string.Equals(key, "NONE", StringComparison.OrdinalIgnoreCase)) return;

            if (string.Equals(key, "PEPE_GLASSES", StringComparison.OrdinalIgnoreCase))
            {
                AddBbModel(headCosmeticsGroup, "face_glasses", "face_glasses.png", 0.0, 24.0, 0.0, null, null);
            }
            else if (string.Equals(key, "GOLD_MONOCLE", StringComparison.OrdinalIgnoreCase))
            {
                AddBbModel(headCosmeticsGroup, "face_monocle", "face_monocle.png", 0.0, 24.0, 0.0, null, null);
            }
            else if (string.Equals(key, "EMERALD_VISOR", StringComparison.OrdinalIgnoreCase))
            {
                AddBbModel(headCosmeticsGroup, "face_visor", "face_visor.png", 0.0, 24.0, 0.0, null, null);
            }
        }

        private void BuildCapeCosmetic(string key)
        {
            if (string.IsNullOrEmpty(key) || string.Equals(key, "NONE", StringComparison.OrdinalIgnoreCase)) return;

            string path = ResolveCapeTexturePath(key);
            if (string.IsNullOrEmpty(path) || !File.Exists(path)) return;

            bool isCustom = string.Equals(key, "CUSTOM", StringComparison.OrdinalIgnoreCase);
            BitmapSource tex = LoadTextureFromPath(path, !isCustom);
            if (tex == null) return;

            Material capeMat = CreatePixelMaterial(tex, false, false);
            bool isStandard2to1 = (tex.PixelWidth == tex.PixelHeight * 2) && tex.PixelWidth >= 22 && tex.PixelHeight >= 17;

            // 6-Segment Articulated Cloth Cape bound to torsoBoneGroup!
            const int segs = 6;
            const double totalLen = 16.0;
            double segH = totalLen / segs;

            Model3DGroup parent = torsoCosmeticsGroup;
            for (int i = 0; i < segs; i++)
            {
                AxisAngleRotation3D pitchRot = new AxisAngleRotation3D(new Vector3D(1.0, 0.0, 0.0), i == 0 ? -8.0 : -1.6);
                AxisAngleRotation3D rollRot = new AxisAngleRotation3D(new Vector3D(0.0, 0.0, 1.0), 0.0);
                capeSegPitchRots.Add(pitchRot);
                capeSegRollRots.Add(rollRot);

                Model3DGroup segGrp = new Model3DGroup();
                Transform3DGroup tf = new Transform3DGroup();
                tf.Children.Add(new RotateTransform3D(pitchRot));
                tf.Children.Add(new RotateTransform3D(rollRot));
                if (i == 0)
                {
                    tf.Children.Add(new TranslateTransform3D(0.0, 23.6, 2.15));
                }
                else
                {
                    tf.Children.Add(new TranslateTransform3D(0.0, -segH, 0.0));
                }
                segGrp.Transform = tf;

                double vStart = 1.0 + (16.0 * i / segs);
                double vLen = 16.0 / segs;

                if (isStandard2to1)
                {
                    UvBox uTop = (i == 0) ? UvBox.FromRect(1, 0, 10, 1) : new UvBox();
                    UvBox uBot = (i == segs - 1) ? UvBox.FromRect(11, 0, 10, 1) : new UvBox();
                    AddTexturedBox(segGrp, -5.0, -segH - 0.04, 0.0, 5.0, 0.04, 0.9, capeMat, false,
                        UvBox.FromRect(12, vStart, 10, vLen),  // Inner (-Z)
                        UvBox.FromRect(1, vStart, 10, vLen),   // Outer (+Z)
                        UvBox.FromRect(11, vStart, 1, vLen),   // Left edge
                        UvBox.FromRect(0, vStart, 1, vLen),    // Right edge
                        uTop, uBot, 64.0, 32.0, null);
                }
                else
                {
                    double nf0 = (double)i / segs;
                    double nf1 = (double)(i + 1) / segs;
                    UvBox strip = UvBox.FromCoords(0.0, nf0, 1.0, nf1);
                    AddTexturedBox(segGrp, -5.0, -segH - 0.04, 0.0, 5.0, 0.04, 0.9, capeMat, false,
                        strip, strip, strip, strip,
                        i == 0 ? strip : new UvBox(),
                        i == segs - 1 ? strip : new UvBox(),
                        1.0, 1.0, null);
                }

                parent.Children.Add(segGrp);
                parent = segGrp;
            }
        }

        private void BuildWingsCosmetic(string key)
        {
            if (string.IsNullOrEmpty(key) || string.Equals(key, "NONE", StringComparison.OrdinalIgnoreCase)) return;

            string modelName = null;
            string texFile = null;
            if (string.Equals(key, "EMERALD_WINGS", StringComparison.OrdinalIgnoreCase)) { modelName = "wings_emerald"; texFile = "wings_emerald.png"; }
            else if (string.Equals(key, "SUNSET_WINGS", StringComparison.OrdinalIgnoreCase)) { modelName = "wings_sunset"; texFile = "wings_sunset.png"; }
            else if (string.Equals(key, "WINTER_WINGS", StringComparison.OrdinalIgnoreCase)) { modelName = "wings_winter"; texFile = "wings_winter.png"; }
            else if (string.Equals(key, "ENDER_WINGS", StringComparison.OrdinalIgnoreCase)) { modelName = "wings_ender"; texFile = "wings_ender.png"; }

            if (modelName == null) return;
            hasWingsEquipped = true;
            AddBbModel(torsoCosmeticsGroup, modelName, texFile, 0.0, 18.8, 2.35, null, null);
        }

        private void BuildBackCosmetic(string key)
        {
            if (string.IsNullOrEmpty(key) || string.Equals(key, "NONE", StringComparison.OrdinalIgnoreCase)) return;

            if (string.Equals(key, "TRAVEL_PACK", StringComparison.OrdinalIgnoreCase))
            {
                AddBbModel(torsoCosmeticsGroup, "back_pack", "back_pack.png", 0.0, 14.0, 2.05, null, null);
            }
            else if (string.Equals(key, "PEPE_SHIELD", StringComparison.OrdinalIgnoreCase))
            {
                AddBbModel(torsoCosmeticsGroup, "back_shield", "back_shield.png", 0.0, 14.0, 2.1, null, null);
            }
            else if (string.Equals(key, "EMERALD_SWORD", StringComparison.OrdinalIgnoreCase))
            {
                Transform3DGroup swordTf = new Transform3DGroup();
                swordTf.Children.Add(new RotateTransform3D(new AxisAngleRotation3D(new Vector3D(0.0, 0.0, 1.0), 42.0)));
                swordTf.Children.Add(new TranslateTransform3D(0.0, 18.5, 2.55));
                AddBbModel(torsoCosmeticsGroup, "back_sword", "back_sword.png", 0.0, 0.0, 0.0, swordTf, null);
            }
        }

        private void BuildShouldersCosmetic(string key)
        {
            if (string.IsNullOrEmpty(key) || string.Equals(key, "NONE", StringComparison.OrdinalIgnoreCase)) return;

            if (string.Equals(key, "MINI_PEPE", StringComparison.OrdinalIgnoreCase))
            {
                AddBbModel(torsoCosmeticsGroup, "shoulder_pepe", "shoulder_pepe.png", -6.35, 24.0, 0.0, null, null);
            }
            else if (string.Equals(key, "EMERALD_CRYSTALS", StringComparison.OrdinalIgnoreCase))
            {
                AddBbModel(torsoCosmeticsGroup, "shoulder_crystals", "shoulder_crystals.png", 0.0, 23.6, 0.0, null, null);
            }
            else if (string.Equals(key, "GUARD_PAULDRONS", StringComparison.OrdinalIgnoreCase))
            {
                // Bind left_pauldron strictly to leftArmBoneGroup and right_pauldron strictly to rightArmBoneGroup!
                double armCenter = 4.0 + (currentSkinSlim ? 1.5 : 2.0);
                double leftShiftX = (-armCenter) - (-6.0);
                double rightShiftX = armCenter - 6.0;
                AddBbModel(leftArmCosmeticsGroup, "shoulder_pauldrons", "shoulder_pauldrons.png", leftShiftX, 23.2, 0.0, null, "left_pauldron");
                AddBbModel(rightArmCosmeticsGroup, "shoulder_pauldrons", "shoulder_pauldrons.png", rightShiftX, 23.2, 0.0, null, "right_pauldron");
            }
        }

        private void BuildFeetCosmetic(string key)
        {
            if (string.IsNullOrEmpty(key) || string.Equals(key, "NONE", StringComparison.OrdinalIgnoreCase)) return;

            string modelName = null;
            string texFile = null;
            if (string.Equals(key, "EMERALD_BOOTS", StringComparison.OrdinalIgnoreCase)) { modelName = "feet_emerald"; texFile = "feet_emerald.png"; }
            else if (string.Equals(key, "SUNSET_BOOTS", StringComparison.OrdinalIgnoreCase)) { modelName = "feet_sunset"; texFile = "feet_sunset.png"; }
            else if (string.Equals(key, "ICE_SKATES", StringComparison.OrdinalIgnoreCase)) { modelName = "feet_skates"; texFile = "feet_skates.png"; }

            if (modelName == null) return;
            // Bind left_foot strictly to leftLegBoneGroup and right_foot strictly to rightLegBoneGroup!
            AddBbModel(leftLegCosmeticsGroup, modelName, texFile, 0.02, 0.0, 0.0, null, "left_foot");
            AddBbModel(rightLegCosmeticsGroup, modelName, texFile, -0.02, 0.0, 0.0, null, "right_foot");
        }

        private void BuildAuraCosmetic(string key)
        {
            if (string.IsNullOrEmpty(key) || string.Equals(key, "NONE", StringComparison.OrdinalIgnoreCase)) return;

            UvBox spriteUv = new UvBox();
            if (string.Equals(key, "FIREFLIES", StringComparison.OrdinalIgnoreCase)) spriteUv = UvBox.FromRect(0, 0, 32, 32);
            else if (string.Equals(key, "SNOWFLAKES", StringComparison.OrdinalIgnoreCase)) spriteUv = UvBox.FromRect(32, 0, 32, 32);
            else if (string.Equals(key, "EMERALD_ORBIT", StringComparison.OrdinalIgnoreCase)) spriteUv = UvBox.FromRect(0, 32, 32, 32);
            else if (string.Equals(key, "GOLD_STARS", StringComparison.OrdinalIgnoreCase)) spriteUv = UvBox.FromRect(32, 32, 32, 32);
            else return;

            BitmapSource tex = LoadCosmeticTexture("aura_particles.png");
            if (tex == null) return;

            ImageBrush brush = CreatePixelBrush(tex);
            EmissiveMaterial auraMat = new EmissiveMaterial(brush);
            auraMat.Freeze();

            Model3DGroup auraGrp = new Model3DGroup();
            auraOrbitRot = new AxisAngleRotation3D(new Vector3D(0.0, 1.0, 0.0), 0.0);
            auraBobTrans = new TranslateTransform3D(0.0, 0.0, 0.0);
            Transform3DGroup auraTf = new Transform3DGroup();
            auraTf.Children.Add(new RotateTransform3D(auraOrbitRot));
            auraTf.Children.Add(auraBobTrans);
            auraGrp.Transform = auraTf;

            double[] heights = new double[] { 9.0, 14.5, 20.5, 26.5, 11.5, 17.5, 23.5, 28.0 };
            double[] radii = new double[] { 10.2, 11.0, 10.4, 10.8, 11.2, 10.1, 10.9, 10.3 };
            double[] sizes = new double[] { 2.7, 3.1, 2.5, 2.9, 2.6, 3.2, 2.8, 2.4 };

            for (int i = 0; i < 8; i++)
            {
                double rad = (i * 45.0) * Math.PI / 180.0;
                double px = Math.Cos(rad) * radii[i];
                double pz = Math.Sin(rad) * radii[i];
                double py = heights[i];
                double hs = sizes[i] * 0.5;

                MeshGeometry3D crossMesh = CreateCrossedSpriteMesh(hs, spriteUv, 64.0, 64.0);
                GeometryModel3D gm = new GeometryModel3D(crossMesh, auraMat);
                gm.BackMaterial = auraMat;

                Transform3DGroup pTf = new Transform3DGroup();
                pTf.Children.Add(new RotateTransform3D(new AxisAngleRotation3D(new Vector3D(0.0, 1.0, 0.0), i * 33.0)));
                pTf.Children.Add(new TranslateTransform3D(px, py, pz));
                gm.Transform = pTf;

                auraGrp.Children.Add(gm);
            }

            torsoCosmeticsGroup.Children.Add(auraGrp);
        }

        // =====================================================================
        // Hierarchical Blockbench 4.x/5.x .bbmodel Loader & Bone-Tree Renderer
        // =====================================================================

        private void AddBbModel(
            Model3DGroup target,
            string modelName,
            string texFile,
            double offX, double offY, double offZ,
            Transform3D customTransform,
            string onlyRootGroupName)
        {
            ParsedBbModel model = LoadBbModel(modelName);
            if (model == null || model.Cubes == null || model.Cubes.Count == 0) return;

            BitmapSource tex = LoadCosmeticTextureOrFallback(texFile, model.EmbeddedPngBase64);
            if (tex == null) return;

            Material baseMat = CreatePixelMaterial(tex, false, false);
            Material glowMat = CreateGlowingPixelMaterial(tex, 0.58);
            Material glassMat = CreateTranslucentPixelMaterial(tex, 0.80, 0.32);

            Model3DGroup rootSub = new Model3DGroup();
            if (customTransform != null)
            {
                rootSub.Transform = customTransform;
            }
            else if (Math.Abs(offX) > 0.0001 || Math.Abs(offY) > 0.0001 || Math.Abs(offZ) > 0.0001)
            {
                rootSub.Transform = new TranslateTransform3D(offX, offY, offZ);
            }

            if (model.RootGroups != null && model.RootGroups.Count > 0)
            {
                HashSet<string> renderedUuids = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
                for (int i = 0; i < model.RootGroups.Count; i++)
                {
                    BbGroupNode grp = model.RootGroups[i];
                    if (!string.IsNullOrEmpty(onlyRootGroupName) && !string.Equals(grp.Name, onlyRootGroupName, StringComparison.OrdinalIgnoreCase))
                    {
                        continue;
                    }
                    BuildBbGroupRecursive(rootSub, grp, model, baseMat, glowMat, glassMat, renderedUuids);
                }

                // Fallback: if user edited in Blockbench and left ungrouped cubes at top level (when not filtering a single bone)
                if (string.IsNullOrEmpty(onlyRootGroupName))
                {
                    for (int i = 0; i < model.Cubes.Count; i++)
                    {
                        BbCube c = model.Cubes[i];
                        if (!string.IsNullOrEmpty(c.Uuid) && renderedUuids.Contains(c.Uuid)) continue;
                        AddBbCube(rootSub, c, PickCubeMaterial(c, baseMat, glowMat, glassMat), model.ResW, model.ResH);
                    }
                }
            }
            else
            {
                for (int i = 0; i < model.Cubes.Count; i++)
                {
                    BbCube c = model.Cubes[i];
                    AddBbCube(rootSub, c, PickCubeMaterial(c, baseMat, glowMat, glassMat), model.ResW, model.ResH);
                }
            }

            target.Children.Add(rootSub);
        }

        private void BuildBbGroupRecursive(
            Model3DGroup parentWpf,
            BbGroupNode node,
            ParsedBbModel model,
            Material baseMat,
            Material glowMat,
            Material glassMat,
            HashSet<string> renderedUuids)
        {
            Model3DGroup wpfGrp = new Model3DGroup();

            AxisAngleRotation3D rotX = new AxisAngleRotation3D(new Vector3D(1.0, 0.0, 0.0), node.Rx);
            AxisAngleRotation3D rotY = new AxisAngleRotation3D(new Vector3D(0.0, 1.0, 0.0), node.Ry);
            AxisAngleRotation3D rotZ = new AxisAngleRotation3D(new Vector3D(0.0, 0.0, 1.0), node.Rz);
            TranslateTransform3D dynOff = new TranslateTransform3D(0.0, 0.0, 0.0);

            Transform3DGroup tg = new Transform3DGroup();
            tg.Children.Add(new TranslateTransform3D(-node.Ox, -node.Oy, -node.Oz));
            tg.Children.Add(new RotateTransform3D(rotX));
            tg.Children.Add(new RotateTransform3D(rotY));
            tg.Children.Add(new RotateTransform3D(rotZ));
            tg.Children.Add(new TranslateTransform3D(node.Ox, node.Oy, node.Oz));
            tg.Children.Add(dynOff);
            wpfGrp.Transform = tg;

            if (!string.IsNullOrEmpty(node.Name))
            {
                BoneHook hook = new BoneHook();
                hook.RotX = rotX;
                hook.RotY = rotY;
                hook.RotZ = rotZ;
                hook.Offset = dynOff;
                hook.BaseRx = node.Rx;
                hook.BaseRy = node.Ry;
                hook.BaseRz = node.Rz;
                physBones[node.Name] = hook;
            }

            for (int i = 0; i < node.CubeUuids.Count; i++)
            {
                string id = node.CubeUuids[i];
                BbCube c;
                if (model.CubeByUuid.TryGetValue(id, out c))
                {
                    renderedUuids.Add(id);
                    AddBbCube(wpfGrp, c, PickCubeMaterial(c, baseMat, glowMat, glassMat), model.ResW, model.ResH);
                }
            }

            for (int i = 0; i < node.Children.Count; i++)
            {
                BuildBbGroupRecursive(wpfGrp, node.Children[i], model, baseMat, glowMat, glassMat, renderedUuids);
            }

            parentWpf.Children.Add(wpfGrp);
        }

        private static Material PickCubeMaterial(BbCube c, Material baseMat, Material glowMat, Material glassMat)
        {
            if (c != null && !string.IsNullOrEmpty(c.Name))
            {
                if (c.Name.IndexOf("glass", StringComparison.OrdinalIgnoreCase) >= 0
                    || c.Name.StartsWith("hud_", StringComparison.OrdinalIgnoreCase))
                {
                    return glassMat;
                }
            }
            if (c != null && c.LightEmission > 0) return glowMat;
            return baseMat;
        }

        private static void AddBbCube(Model3DGroup target, BbCube c, Material mat, double resW, double resH)
        {
            Transform3D cubeTf = null;
            if (Math.Abs(c.Rx) > 0.001 || Math.Abs(c.Ry) > 0.001 || Math.Abs(c.Rz) > 0.001)
            {
                Transform3DGroup tg = new Transform3DGroup();
                tg.Children.Add(new TranslateTransform3D(-c.Ox, -c.Oy, -c.Oz));
                if (Math.Abs(c.Rx) > 0.001) tg.Children.Add(new RotateTransform3D(new AxisAngleRotation3D(new Vector3D(1.0, 0.0, 0.0), c.Rx)));
                if (Math.Abs(c.Ry) > 0.001) tg.Children.Add(new RotateTransform3D(new AxisAngleRotation3D(new Vector3D(0.0, 1.0, 0.0), c.Ry)));
                if (Math.Abs(c.Rz) > 0.001) tg.Children.Add(new RotateTransform3D(new AxisAngleRotation3D(new Vector3D(0.0, 0.0, 1.0), c.Rz)));
                tg.Children.Add(new TranslateTransform3D(c.Ox, c.Oy, c.Oz));
                tg.Freeze();
                cubeTf = tg;
            }

            AddTexturedBox(target, c.Fx, c.Fy, c.Fz, c.Tx, c.Ty, c.Tz, mat, false,
                c.North, c.South, c.West, c.East, c.Up, c.Down, resW, resH, cubeTf);
        }

        private static string ResolveBbModelPath(string modelName)
        {
            // Check user override folder first so edits saved from Blockbench 5.x appear immediately!
            string userOverride = Path.Combine(PackInstaller.InstanceDir, "config", "ppl-cosmetics", "models", modelName + ".bbmodel");
            if (File.Exists(userOverride)) return userOverride;

            string bundled = Path.Combine(PackInstaller.LauncherDir, "models", modelName + ".bbmodel");
            if (File.Exists(bundled)) return bundled;

            return null;
        }

        private static ParsedBbModel LoadBbModel(string modelName)
        {
            if (string.IsNullOrEmpty(modelName)) return null;

            string path = ResolveBbModelPath(modelName);
            if (string.IsNullOrEmpty(path)) return null;

            DateTime mtime = DateTime.MinValue;
            try { mtime = File.GetLastWriteTimeUtc(path); } catch { }

            ParsedBbModel cached;
            if (ModelCache.TryGetValue(modelName, out cached) && cached != null)
            {
                if (string.Equals(cached.SourcePath, path, StringComparison.OrdinalIgnoreCase) && cached.LastWriteUtc == mtime)
                {
                    return cached;
                }
            }

            try
            {
                string json = File.ReadAllText(path, Encoding.UTF8);
                IDictionary<string, object> root = JsonUtil.ParseDict(json);
                if (root == null) return null;

                ParsedBbModel parsed = new ParsedBbModel();
                parsed.SourcePath = path;
                parsed.LastWriteUtc = mtime;
                parsed.ResW = 64.0;
                parsed.ResH = 64.0;
                parsed.Cubes = new List<BbCube>();
                parsed.CubeByUuid = new Dictionary<string, BbCube>(StringComparer.OrdinalIgnoreCase);
                parsed.RootGroups = new List<BbGroupNode>();

                if (root.ContainsKey("resolution"))
                {
                    IDictionary<string, object> res = JsonUtil.AsDict(root["resolution"]);
                    if (res != null)
                    {
                        double rw = GetDouble(res, "width", 64.0);
                        double rh = GetDouble(res, "height", 64.0);
                        if (rw > 0.0) parsed.ResW = rw;
                        if (rh > 0.0) parsed.ResH = rh;
                    }
                }

                if (root.ContainsKey("textures"))
                {
                    IList texList = JsonUtil.AsList(root["textures"]);
                    if (texList != null && texList.Count > 0)
                    {
                        IDictionary<string, object> t0 = JsonUtil.AsDict(texList[0]);
                        string src = JsonUtil.GetStr(t0, "source", "");
                        int comma = src.IndexOf(',');
                        if (comma > 0 && comma + 1 < src.Length)
                        {
                            parsed.EmbeddedPngBase64 = src.Substring(comma + 1);
                        }
                    }
                }

                if (root.ContainsKey("elements"))
                {
                    IList elems = JsonUtil.AsList(root["elements"]);
                    if (elems != null)
                    {
                        for (int i = 0; i < elems.Count; i++)
                        {
                            IDictionary<string, object> ed = JsonUtil.AsDict(elems[i]);
                            if (ed == null) continue;
                            string typeStr = JsonUtil.GetStr(ed, "type", "cube");
                            if (!string.Equals(typeStr, "cube", StringComparison.OrdinalIgnoreCase)) continue;

                            double[] from = ReadVec3(ed, "from", 0.0);
                            double[] to = ReadVec3(ed, "to", 0.0);
                            double[] orig = ReadVec3(ed, "origin", 0.0);
                            double[] rot = ReadVec3(ed, "rotation", 0.0);

                            BbCube cube = new BbCube();
                            cube.Uuid = JsonUtil.GetStr(ed, "uuid", "");
                            cube.Name = JsonUtil.GetStr(ed, "name", "");
                            cube.Fx = Math.Min(from[0], to[0]);
                            cube.Fy = Math.Min(from[1], to[1]);
                            cube.Fz = Math.Min(from[2], to[2]);
                            cube.Tx = Math.Max(from[0], to[0]);
                            cube.Ty = Math.Max(from[1], to[1]);
                            cube.Tz = Math.Max(from[2], to[2]);
                            cube.Ox = orig[0];
                            cube.Oy = orig[1];
                            cube.Oz = orig[2];
                            cube.Rx = rot[0];
                            cube.Ry = rot[1];
                            cube.Rz = rot[2];
                            cube.LightEmission = (int)Math.Round(GetDouble(ed, "light_emission", 0.0));

                            if (ed.ContainsKey("faces"))
                            {
                                IDictionary<string, object> faces = JsonUtil.AsDict(ed["faces"]);
                                if (faces != null)
                                {
                                    cube.North = ParseBbFaceUv(faces, "north");
                                    cube.South = ParseBbFaceUv(faces, "south");
                                    cube.East = ParseBbFaceUv(faces, "east");
                                    cube.West = ParseBbFaceUv(faces, "west");
                                    cube.Up = ParseBbFaceUv(faces, "up");
                                    cube.Down = ParseBbFaceUv(faces, "down");
                                }
                            }

                            parsed.Cubes.Add(cube);
                            if (!string.IsNullOrEmpty(cube.Uuid))
                            {
                                parsed.CubeByUuid[cube.Uuid] = cube;
                            }
                        }
                    }
                }

                if (root.ContainsKey("outliner"))
                {
                    IList outliner = JsonUtil.AsList(root["outliner"]);
                    if (outliner != null)
                    {
                        for (int i = 0; i < outliner.Count; i++)
                        {
                            IDictionary<string, object> gd = JsonUtil.AsDict(outliner[i]);
                            if (gd != null)
                            {
                                parsed.RootGroups.Add(ParseBbGroup(gd));
                            }
                        }
                    }
                }

                ModelCache[modelName] = parsed;
                return parsed;
            }
            catch
            {
                return null;
            }
        }

        private static BbGroupNode ParseBbGroup(IDictionary<string, object> gd)
        {
            BbGroupNode node = new BbGroupNode();
            node.Name = JsonUtil.GetStr(gd, "name", "");
            double[] orig = ReadVec3(gd, "origin", 0.0);
            double[] rot = ReadVec3(gd, "rotation", 0.0);
            node.Ox = orig[0]; node.Oy = orig[1]; node.Oz = orig[2];
            node.Rx = rot[0]; node.Ry = rot[1]; node.Rz = rot[2];

            if (gd.ContainsKey("children"))
            {
                IList kids = JsonUtil.AsList(gd["children"]);
                if (kids != null)
                {
                    for (int i = 0; i < kids.Count; i++)
                    {
                        object item = kids[i];
                        if (item is string)
                        {
                            node.CubeUuids.Add((string)item);
                        }
                        else
                        {
                            IDictionary<string, object> childDict = JsonUtil.AsDict(item);
                            if (childDict != null)
                            {
                                node.Children.Add(ParseBbGroup(childDict));
                            }
                        }
                    }
                }
            }
            return node;
        }

        private static UvBox ParseBbFaceUv(IDictionary<string, object> faces, string faceName)
        {
            if (faces == null || !faces.ContainsKey(faceName)) return new UvBox();
            IDictionary<string, object> f = JsonUtil.AsDict(faces[faceName]);
            if (f == null || !f.ContainsKey("uv")) return new UvBox();
            IList uv = JsonUtil.AsList(f["uv"]);
            if (uv == null || uv.Count < 4) return new UvBox();
            return UvBox.FromCoords(
                ToDouble(uv[0], 0.0),
                ToDouble(uv[1], 0.0),
                ToDouble(uv[2], 1.0),
                ToDouble(uv[3], 1.0));
        }

        private static double[] ReadVec3(IDictionary<string, object> d, string key, double def)
        {
            double[] res = new double[] { def, def, def };
            if (d == null || !d.ContainsKey(key)) return res;
            IList arr = JsonUtil.AsList(d[key]);
            if (arr == null) return res;
            if (arr.Count > 0) res[0] = ToDouble(arr[0], def);
            if (arr.Count > 1) res[1] = ToDouble(arr[1], def);
            if (arr.Count > 2) res[2] = ToDouble(arr[2], def);
            return res;
        }

        private static double GetDouble(IDictionary<string, object> d, string key, double def)
        {
            if (d == null || !d.ContainsKey(key) || d[key] == null) return def;
            return ToDouble(d[key], def);
        }

        private static double ToDouble(object v, double def)
        {
            if (v == null) return def;
            if (v is double) return (double)v;
            if (v is float) return (double)(float)v;
            if (v is int) return (double)(int)v;
            if (v is long) return (double)(long)v;
            if (v is decimal) return (double)(decimal)v;
            double parsed;
            if (double.TryParse(v.ToString(), NumberStyles.Float, CultureInfo.InvariantCulture, out parsed))
            {
                return parsed;
            }
            return def;
        }

        // =====================================================================
        // Core 3D Mesh, Pivot & Pixel-Perfect Material Helpers
        // =====================================================================

        private static Transform3D MakePivotRotX(double px, double py, double pz, AxisAngleRotation3D rx)
        {
            Transform3DGroup g = new Transform3DGroup();
            g.Children.Add(new TranslateTransform3D(-px, -py, -pz));
            g.Children.Add(new RotateTransform3D(rx));
            g.Children.Add(new TranslateTransform3D(px, py, pz));
            return g;
        }

        private static Transform3D MakePivotRotXY(double px, double py, double pz, AxisAngleRotation3D rx, AxisAngleRotation3D ry)
        {
            Transform3DGroup g = new Transform3DGroup();
            g.Children.Add(new TranslateTransform3D(-px, -py, -pz));
            g.Children.Add(new RotateTransform3D(rx));
            g.Children.Add(new RotateTransform3D(ry));
            g.Children.Add(new TranslateTransform3D(px, py, pz));
            return g;
        }

        private static Transform3D MakePivotRotXZ(double px, double py, double pz, AxisAngleRotation3D rx, AxisAngleRotation3D rz)
        {
            Transform3DGroup g = new Transform3DGroup();
            g.Children.Add(new TranslateTransform3D(-px, -py, -pz));
            g.Children.Add(new RotateTransform3D(rx));
            g.Children.Add(new RotateTransform3D(rz));
            g.Children.Add(new TranslateTransform3D(px, py, pz));
            return g;
        }

        private static Transform3D MakePivotRotXYZ(double px, double py, double pz, AxisAngleRotation3D rx, AxisAngleRotation3D ry, AxisAngleRotation3D rz)
        {
            Transform3DGroup g = new Transform3DGroup();
            g.Children.Add(new TranslateTransform3D(-px, -py, -pz));
            g.Children.Add(new RotateTransform3D(rx));
            g.Children.Add(new RotateTransform3D(ry));
            g.Children.Add(new RotateTransform3D(rz));
            g.Children.Add(new TranslateTransform3D(px, py, pz));
            return g;
        }

        private static BitmapSource UpscalePixelArtNearest(BitmapSource src)
        {
            if (src == null) return null;
            BitmapSource cached;
            if (UpscaledCache.TryGetValue(src, out cached)) return cached;

            int w = src.PixelWidth;
            int h = src.PixelHeight;
            int maxDim = Math.Max(w, h);
            if (w <= 0 || h <= 0 || maxDim >= 512) return src;

            int scale = 512 / maxDim;
            if (scale > 8) scale = 8;
            if (scale < 2) return src;

            try
            {
                BitmapSource bgra = src;
                if (bgra.Format != PixelFormats.Bgra32)
                {
                    FormatConvertedBitmap fcb = new FormatConvertedBitmap();
                    fcb.BeginInit();
                    fcb.Source = src;
                    fcb.DestinationFormat = PixelFormats.Bgra32;
                    fcb.EndInit();
                    fcb.Freeze();
                    bgra = fcb;
                }

                int srcStride = w * 4;
                byte[] srcPx = new byte[srcStride * h];
                bgra.CopyPixels(srcPx, srcStride, 0);

                int dw = w * scale;
                int dh = h * scale;
                int dstStride = dw * 4;
                byte[] dstPx = new byte[dstStride * dh];

                if (!NativeCore.UpscaleNearestBgra(srcPx, w, h, scale, dstPx))
                {
                    for (int y = 0; y < h; y++)
                    {
                        int srcRow = y * srcStride;
                        int dstRow0 = (y * scale) * dstStride;
                        for (int x = 0; x < w; x++)
                        {
                            int si = srcRow + x * 4;
                            byte b0 = srcPx[si];
                            byte b1 = srcPx[si + 1];
                            byte b2 = srcPx[si + 2];
                            byte b3 = srcPx[si + 3];
                            int dxBase = dstRow0 + (x * scale) * 4;
                            for (int sx = 0; sx < scale; sx++)
                            {
                                int di = dxBase + sx * 4;
                                dstPx[di] = b0;
                                dstPx[di + 1] = b1;
                                dstPx[di + 2] = b2;
                                dstPx[di + 3] = b3;
                            }
                        }
                        for (int sy = 1; sy < scale; sy++)
                        {
                            Buffer.BlockCopy(dstPx, dstRow0, dstPx, dstRow0 + sy * dstStride, dstStride);
                        }
                    }
                }

                WriteableBitmap wb = new WriteableBitmap(dw, dh, 96.0, 96.0, PixelFormats.Bgra32, null);
                wb.WritePixels(new Int32Rect(0, 0, dw, dh), dstPx, dstStride, 0);
                wb.Freeze();

                UpscaledCache.Remove(src);
                UpscaledCache.Add(src, wb);
                return wb;
            }
            catch
            {
                return src;
            }
        }

        private static ImageBrush CreatePixelBrush(BitmapSource bmp)
        {
            BitmapSource crisp = UpscalePixelArtNearest(bmp);
            ImageBrush brush = new ImageBrush(crisp);
            brush.ViewportUnits = BrushMappingMode.Absolute;
            brush.Viewport = new Rect(0.0, 0.0, 1.0, 1.0);
            brush.ViewboxUnits = BrushMappingMode.RelativeToBoundingBox;
            brush.Viewbox = new Rect(0.0, 0.0, 1.0, 1.0);
            brush.Stretch = Stretch.Fill;
            brush.TileMode = TileMode.None;
            RenderOptions.SetBitmapScalingMode(brush, BitmapScalingMode.NearestNeighbor);
            brush.Freeze();
            return brush;
        }

        private static Material CreatePixelMaterial(BitmapSource bmp, bool emissiveOnly, bool freezeMaterial)
        {
            ImageBrush brush = CreatePixelBrush(bmp);
            Material mat = emissiveOnly ? (Material)new EmissiveMaterial(brush) : (Material)new DiffuseMaterial(brush);
            mat.Freeze();
            return mat;
        }

        private static Material CreateGlowingPixelMaterial(BitmapSource bmp, double glowStrength)
        {
            BitmapSource crisp = UpscalePixelArtNearest(bmp);
            ImageBrush diffBrush = CreatePixelBrush(crisp);
            ImageBrush glowBrush = new ImageBrush(crisp);
            glowBrush.ViewportUnits = BrushMappingMode.Absolute;
            glowBrush.Viewport = new Rect(0.0, 0.0, 1.0, 1.0);
            glowBrush.ViewboxUnits = BrushMappingMode.RelativeToBoundingBox;
            glowBrush.Viewbox = new Rect(0.0, 0.0, 1.0, 1.0);
            glowBrush.Stretch = Stretch.Fill;
            glowBrush.TileMode = TileMode.None;
            glowBrush.Opacity = glowStrength;
            RenderOptions.SetBitmapScalingMode(glowBrush, BitmapScalingMode.NearestNeighbor);
            glowBrush.Freeze();

            MaterialGroup mg = new MaterialGroup();
            mg.Children.Add(new DiffuseMaterial(diffBrush));
            mg.Children.Add(new EmissiveMaterial(glowBrush));
            mg.Freeze();
            return mg;
        }

        private static Material CreateTranslucentPixelMaterial(BitmapSource bmp, double opacity, double glowStrength)
        {
            BitmapSource crisp = UpscalePixelArtNearest(bmp);
            ImageBrush diffBrush = new ImageBrush(crisp);
            diffBrush.ViewportUnits = BrushMappingMode.Absolute;
            diffBrush.Viewport = new Rect(0.0, 0.0, 1.0, 1.0);
            diffBrush.ViewboxUnits = BrushMappingMode.RelativeToBoundingBox;
            diffBrush.Viewbox = new Rect(0.0, 0.0, 1.0, 1.0);
            diffBrush.Stretch = Stretch.Fill;
            diffBrush.TileMode = TileMode.None;
            diffBrush.Opacity = opacity;
            RenderOptions.SetBitmapScalingMode(diffBrush, BitmapScalingMode.NearestNeighbor);
            diffBrush.Freeze();

            MaterialGroup mg = new MaterialGroup();
            mg.Children.Add(new DiffuseMaterial(diffBrush));
            if (glowStrength > 0.01)
            {
                ImageBrush glowBrush = new ImageBrush(crisp);
                glowBrush.ViewportUnits = BrushMappingMode.Absolute;
                glowBrush.Viewport = new Rect(0.0, 0.0, 1.0, 1.0);
                glowBrush.ViewboxUnits = BrushMappingMode.RelativeToBoundingBox;
                glowBrush.Viewbox = new Rect(0.0, 0.0, 1.0, 1.0);
                glowBrush.Stretch = Stretch.Fill;
                glowBrush.TileMode = TileMode.None;
                glowBrush.Opacity = glowStrength;
                RenderOptions.SetBitmapScalingMode(glowBrush, BitmapScalingMode.NearestNeighbor);
                glowBrush.Freeze();
                mg.Children.Add(new EmissiveMaterial(glowBrush));
            }
            mg.Freeze();
            return mg;
        }

        private static void AddTexturedBox(
            Model3DGroup grp,
            double x1, double y1, double z1, double x2, double y2, double z2,
            Material mat, bool doubleSided,
            UvBox uvFront, UvBox uvBack, UvBox uvLeft, UvBox uvRight, UvBox uvTop, UvBox uvBottom,
            double texW, double texH, Transform3D tf)
        {
            MeshGeometry3D mesh = new MeshGeometry3D();

            if (uvFront.Enabled)
            {
                AddQuad(mesh, new Point3D(x2, y2, z1), new Point3D(x1, y2, z1), new Point3D(x1, y1, z1), new Point3D(x2, y1, z1),
                    new Vector3D(0.0, 0.0, -1.0), uvFront, texW, texH);
            }
            if (uvBack.Enabled)
            {
                AddQuad(mesh, new Point3D(x1, y2, z2), new Point3D(x2, y2, z2), new Point3D(x2, y1, z2), new Point3D(x1, y1, z2),
                    new Vector3D(0.0, 0.0, 1.0), uvBack, texW, texH);
            }
            if (uvRight.Enabled)
            {
                AddQuad(mesh, new Point3D(x2, y2, z2), new Point3D(x2, y2, z1), new Point3D(x2, y1, z1), new Point3D(x2, y1, z2),
                    new Vector3D(1.0, 0.0, 0.0), uvRight, texW, texH);
            }
            if (uvLeft.Enabled)
            {
                AddQuad(mesh, new Point3D(x1, y2, z1), new Point3D(x1, y2, z2), new Point3D(x1, y1, z2), new Point3D(x1, y1, z1),
                    new Vector3D(-1.0, 0.0, 0.0), uvLeft, texW, texH);
            }
            if (uvTop.Enabled)
            {
                AddQuad(mesh, new Point3D(x2, y2, z2), new Point3D(x1, y2, z2), new Point3D(x1, y2, z1), new Point3D(x2, y2, z1),
                    new Vector3D(0.0, 1.0, 0.0), uvTop, texW, texH);
            }
            if (uvBottom.Enabled)
            {
                AddQuad(mesh, new Point3D(x2, y1, z1), new Point3D(x1, y1, z1), new Point3D(x1, y1, z2), new Point3D(x2, y1, z2),
                    new Vector3D(0.0, -1.0, 0.0), uvBottom, texW, texH);
            }

            if (mesh.Positions.Count == 0) return;

            mesh.Freeze();
            GeometryModel3D model = new GeometryModel3D(mesh, mat);
            if (doubleSided) model.BackMaterial = mat;
            if (tf != null) model.Transform = tf;
            grp.Children.Add(model);
        }

        private static void AddQuad(
            MeshGeometry3D mesh,
            Point3D tl, Point3D tr, Point3D br, Point3D bl,
            Vector3D normal, UvBox uv, double texW, double texH)
        {
            int idx = mesh.Positions.Count;
            mesh.Positions.Add(tl);
            mesh.Positions.Add(tr);
            mesh.Positions.Add(br);
            mesh.Positions.Add(bl);

            mesh.Normals.Add(normal);
            mesh.Normals.Add(normal);
            mesh.Normals.Add(normal);
            mesh.Normals.Add(normal);

            double u1 = uv.U1 / texW;
            double v1 = uv.V1 / texH;
            double u2 = uv.U2 / texW;
            double v2 = uv.V2 / texH;

            double epsU = 0.0002;
            double epsV = 0.0002;
            if (u2 > u1 + epsU * 2.0) { u1 += epsU; u2 -= epsU; }
            else if (u1 > u2 + epsU * 2.0) { u1 -= epsU; u2 += epsU; }
            if (v2 > v1 + epsV * 2.0) { v1 += epsV; v2 -= epsV; }
            else if (v1 > v2 + epsV * 2.0) { v1 -= epsV; v2 += epsV; }

            mesh.TextureCoordinates.Add(new Point(u1, v1));
            mesh.TextureCoordinates.Add(new Point(u2, v1));
            mesh.TextureCoordinates.Add(new Point(u2, v2));
            mesh.TextureCoordinates.Add(new Point(u1, v2));

            mesh.TriangleIndices.Add(idx + 0);
            mesh.TriangleIndices.Add(idx + 3);
            mesh.TriangleIndices.Add(idx + 2);
            mesh.TriangleIndices.Add(idx + 0);
            mesh.TriangleIndices.Add(idx + 2);
            mesh.TriangleIndices.Add(idx + 1);
        }

        private static MeshGeometry3D CreateCrossedSpriteMesh(double halfSize, UvBox uv, double texW, double texH)
        {
            MeshGeometry3D mesh = new MeshGeometry3D();
            AddQuad(mesh,
                new Point3D(halfSize, halfSize, 0.0), new Point3D(-halfSize, halfSize, 0.0),
                new Point3D(-halfSize, -halfSize, 0.0), new Point3D(halfSize, -halfSize, 0.0),
                new Vector3D(0.0, 0.0, -1.0), uv, texW, texH);
            AddQuad(mesh,
                new Point3D(0.0, halfSize, halfSize), new Point3D(0.0, halfSize, -halfSize),
                new Point3D(0.0, -halfSize, -halfSize), new Point3D(0.0, -halfSize, halfSize),
                new Vector3D(1.0, 0.0, 0.0), uv, texW, texH);
            mesh.Freeze();
            return mesh;
        }

        private static MeshGeometry3D CreateDiscMesh(double radius, double y, int segments)
        {
            MeshGeometry3D mesh = new MeshGeometry3D();
            Vector3D up = new Vector3D(0.0, 1.0, 0.0);
            mesh.Positions.Add(new Point3D(0.0, y, 0.0));
            mesh.Normals.Add(up);
            mesh.TextureCoordinates.Add(new Point(0.5, 0.5));

            for (int i = 0; i <= segments; i++)
            {
                double ang = (i * 2.0 * Math.PI) / segments;
                double cx = Math.Cos(ang);
                double sz = Math.Sin(ang);
                mesh.Positions.Add(new Point3D(cx * radius, y, sz * radius));
                mesh.Normals.Add(up);
                mesh.TextureCoordinates.Add(new Point(0.5 + cx * 0.5, 0.5 + sz * 0.5));
            }

            for (int i = 1; i <= segments; i++)
            {
                mesh.TriangleIndices.Add(0);
                mesh.TriangleIndices.Add(i + 1);
                mesh.TriangleIndices.Add(i);
            }
            mesh.Freeze();
            return mesh;
        }

        private static MeshGeometry3D CreateRingMesh(double rInner, double rOuter, double y, int segments)
        {
            MeshGeometry3D mesh = new MeshGeometry3D();
            Vector3D up = new Vector3D(0.0, 1.0, 0.0);
            for (int i = 0; i <= segments; i++)
            {
                double ang = (i * 2.0 * Math.PI) / segments;
                double cx = Math.Cos(ang);
                double sz = Math.Sin(ang);
                mesh.Positions.Add(new Point3D(cx * rInner, y, sz * rInner));
                mesh.Normals.Add(up);
                mesh.TextureCoordinates.Add(new Point(0.0, (double)i / segments));

                mesh.Positions.Add(new Point3D(cx * rOuter, y, sz * rOuter));
                mesh.Normals.Add(up);
                mesh.TextureCoordinates.Add(new Point(1.0, (double)i / segments));
            }

            for (int i = 0; i < segments; i++)
            {
                int a = i * 2;
                int b = a + 1;
                int c = a + 2;
                int d = a + 3;
                mesh.TriangleIndices.Add(a);
                mesh.TriangleIndices.Add(c);
                mesh.TriangleIndices.Add(b);
                mesh.TriangleIndices.Add(b);
                mesh.TriangleIndices.Add(c);
                mesh.TriangleIndices.Add(d);
            }
            mesh.Freeze();
            return mesh;
        }

        // =====================================================================
        // Texture Loading & Skin Networking / Caching
        // =====================================================================

        private static string ResolveCapeTexturePath(string key)
        {
            string capesDir = Path.Combine(PackInstaller.LauncherDir, "assets", "capes");
            if (string.Equals(key, "PEPE_CLASSIC", StringComparison.OrdinalIgnoreCase)) return Path.Combine(capesDir, "pepeland_classic.png");
            if (string.Equals(key, "PEPE_SUNSET", StringComparison.OrdinalIgnoreCase)) return Path.Combine(capesDir, "pepeland_sunset.png");
            if (string.Equals(key, "EMERALD_AURORA", StringComparison.OrdinalIgnoreCase)) return Path.Combine(capesDir, "emerald_aurora.png");
            if (string.Equals(key, "MIDNIGHT_MINIMAL", StringComparison.OrdinalIgnoreCase)) return Path.Combine(capesDir, "midnight_minimal.png");
            if (string.Equals(key, "PEPE_GOLD", StringComparison.OrdinalIgnoreCase)) return Path.Combine(capesDir, "pepeland_gold.png");
            if (string.Equals(key, "WINTER_FROST", StringComparison.OrdinalIgnoreCase)) return Path.Combine(capesDir, "winter_frost.png");
            if (string.Equals(key, "CUSTOM", StringComparison.OrdinalIgnoreCase))
            {
                return HubCosmetics.GetCustomCapePath();
            }
            return null;
        }

        private static BitmapSource LoadCosmeticTexture(string fileName)
        {
            if (string.IsNullOrEmpty(fileName)) return null;
            string path = Path.Combine(PackInstaller.LauncherDir, "assets", "cosmetics", fileName);
            return LoadTextureFromPath(path, true);
        }

        private static BitmapSource LoadCosmeticTextureOrFallback(string fileName, string embeddedBase64)
        {
            // Prefer embedded texture from .bbmodel first if present so user edits in Blockbench recolor immediately!
            if (!string.IsNullOrEmpty(embeddedBase64))
            {
                int headLen = Math.Min(16, embeddedBase64.Length);
                string tail = embeddedBase64.Substring(embeddedBase64.Length - headLen, headLen);
                string cacheKey = "embedded:" + (fileName ?? "") + ":" + embeddedBase64.Length + ":" + embeddedBase64.GetHashCode() + ":" + tail;
                BitmapSource cached;
                if (TextureCache.TryGetValue(cacheKey, out cached)) return cached;
                try
                {
                    byte[] bytes = Convert.FromBase64String(embeddedBase64);
                    BitmapSource decoded = DecodeImageBytes(bytes);
                    if (decoded != null)
                    {
                        TextureCache[cacheKey] = decoded;
                        return decoded;
                    }
                }
                catch { }
            }
            return LoadCosmeticTexture(fileName);
        }

        private static BitmapSource LoadTextureFromPath(string path, bool useCache)
        {
            if (string.IsNullOrEmpty(path)) return null;
            if (useCache)
            {
                BitmapSource cached;
                if (TextureCache.TryGetValue(path, out cached)) return cached;
            }
            if (!File.Exists(path)) return null;
            try
            {
                byte[] bytes = File.ReadAllBytes(path);
                BitmapSource bmp = DecodeImageBytes(bytes);
                if (bmp != null && useCache) TextureCache[path] = bmp;
                return bmp;
            }
            catch
            {
                return null;
            }
        }

        private static BitmapSource DecodeImageBytes(byte[] bytes)
        {
            if (bytes == null || bytes.Length < 16) return null;
            try
            {
                using (MemoryStream ms = new MemoryStream(bytes))
                {
                    BitmapImage bmp = new BitmapImage();
                    bmp.BeginInit();
                    bmp.CacheOption = BitmapCacheOption.OnLoad;
                    bmp.CreateOptions = BitmapCreateOptions.IgnoreColorProfile;
                    bmp.StreamSource = ms;
                    bmp.EndInit();
                    bmp.Freeze();
                    if (bmp.PixelWidth <= 0 || bmp.PixelHeight <= 0) return null;
                    return bmp;
                }
            }
            catch
            {
                return null;
            }
        }

        private static BitmapSource DecodeSkinBytes(byte[] bytes)
        {
            BitmapSource bmp = DecodeImageBytes(bytes);
            if (bmp == null) return null;
            if (bmp.PixelWidth < 32 || bmp.PixelHeight < 32) return null;
            return bmp;
        }

        private static BitmapSource LoadSkinBitmapFromFile(string path)
        {
            try { return DecodeSkinBytes(File.ReadAllBytes(path)); } catch { return null; }
        }

        private static string NormalizeUuid(string uuid)
        {
            if (string.IsNullOrWhiteSpace(uuid)) return "";
            string s = uuid.Trim().Replace("-", "");
            if (s.Length != 32) return "";
            for (int i = 0; i < s.Length; i++)
            {
                char ch = s[i];
                bool isHex = (ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f') || (ch >= 'A' && ch <= 'F');
                if (!isHex) return "";
            }
            return s.ToLowerInvariant();
        }

        private static string GetSkinCachePath(string username, string cleanUuid)
        {
            string raw = !string.IsNullOrWhiteSpace(username) ? username.Trim() : cleanUuid;
            if (string.IsNullOrEmpty(raw)) return null;

            StringBuilder sb = new StringBuilder(raw.Length);
            for (int i = 0; i < raw.Length; i++)
            {
                char ch = raw[i];
                if ((ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || (ch >= '0' && ch <= '9') || ch == '_' || ch == '-')
                {
                    sb.Append(ch);
                }
            }
            string safe = sb.ToString();
            if (string.IsNullOrEmpty(safe)) safe = "player";

            string dir = Path.Combine(LauncherConfig.DataDir, "skins");
            return Path.Combine(dir, safe + ".png");
        }

        private static byte[] FetchSkinBytes(string username, string cleanUuid, out bool isSlimModel)
        {
            isSlimModel = false;

            if (!string.IsNullOrEmpty(cleanUuid))
            {
                try
                {
                    string profileUrl = "https://sessionserver.mojang.com/session/minecraft/profile/" + cleanUuid;
                    using (HttpResponseMessage resp = SkinHttp.GetAsync(profileUrl).Result)
                    {
                        if (resp.IsSuccessStatusCode)
                        {
                            string json = resp.Content.ReadAsStringAsync().Result;
                            IDictionary<string, object> root = JsonUtil.ParseDict(json);
                            if (root != null && root.ContainsKey("properties"))
                            {
                                IList props = JsonUtil.AsList(root["properties"]);
                                if (props != null && props.Count > 0)
                                {
                                    string b64 = "";
                                    for (int i = 0; i < props.Count; i++)
                                    {
                                        IDictionary<string, object> pd = JsonUtil.AsDict(props[i]);
                                        if (pd == null) continue;
                                        string pName = JsonUtil.GetStr(pd, "name", "");
                                        if (string.Equals(pName, "textures", StringComparison.OrdinalIgnoreCase) || string.IsNullOrEmpty(b64))
                                        {
                                            b64 = JsonUtil.GetStr(pd, "value", "");
                                            if (string.Equals(pName, "textures", StringComparison.OrdinalIgnoreCase)) break;
                                        }
                                    }

                                    if (!string.IsNullOrEmpty(b64))
                                    {
                                        string decodedJson = Encoding.UTF8.GetString(Convert.FromBase64String(b64));
                                        IDictionary<string, object> texRoot = JsonUtil.ParseDict(decodedJson);
                                        if (texRoot != null && texRoot.ContainsKey("textures"))
                                        {
                                            IDictionary<string, object> texObj = JsonUtil.AsDict(texRoot["textures"]);
                                            if (texObj != null && texObj.ContainsKey("SKIN"))
                                            {
                                                IDictionary<string, object> skinObj = JsonUtil.AsDict(texObj["SKIN"]);
                                                string skinUrl = JsonUtil.GetStr(skinObj, "url", "").Trim();
                                                if (skinObj != null && skinObj.ContainsKey("metadata"))
                                                {
                                                    IDictionary<string, object> meta = JsonUtil.AsDict(skinObj["metadata"]);
                                                    string model = JsonUtil.GetStr(meta, "model", "");
                                                    if (string.Equals(model, "slim", StringComparison.OrdinalIgnoreCase)) isSlimModel = true;
                                                }
                                                if (!string.IsNullOrEmpty(skinUrl) && IsAllowedSkinHttpUrl(skinUrl))
                                                {
                                                    using (HttpResponseMessage imgResp = SkinHttp.GetAsync(skinUrl).Result)
                                                    {
                                                        if (imgResp.IsSuccessStatusCode)
                                                        {
                                                            byte[] data = imgResp.Content.ReadAsByteArrayAsync().Result;
                                                            if (data != null && data.Length >= 64) return data;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                catch { }
            }

            if (!string.IsNullOrEmpty(username))
            {
                try
                {
                    string url = "https://mc-heads.net/skin/" + Uri.EscapeDataString(username);
                    using (HttpResponseMessage resp = SkinHttp.GetAsync(url).Result)
                    {
                        if (resp.IsSuccessStatusCode)
                        {
                            byte[] data = resp.Content.ReadAsByteArrayAsync().Result;
                            if (data != null && data.Length >= 64) return data;
                        }
                    }
                }
                catch { }
            }

            return null;
        }

        private static void SaveBytesAtomically(string targetPath, byte[] bytes)
        {
            string tmp = null;
            try
            {
                string dir = Path.GetDirectoryName(targetPath);
                if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir)) Directory.CreateDirectory(dir);
                tmp = targetPath + ".tmp." + Guid.NewGuid().ToString("N");
                File.WriteAllBytes(tmp, bytes);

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
            catch { }
            finally
            {
                if (!string.IsNullOrEmpty(tmp) && File.Exists(tmp))
                {
                    try { File.Delete(tmp); } catch { }
                }
            }
        }

        // =====================================================================
        // Pixel Inspection & Built-in Procedural PepeLand Hoodie Skin (64x64)
        // =====================================================================

        private static byte[] ExtractBgraPixels(BitmapSource src)
        {
            try
            {
                BitmapSource formatted = src;
                if (src.Format != PixelFormats.Bgra32)
                {
                    FormatConvertedBitmap fcb = new FormatConvertedBitmap(src, PixelFormats.Bgra32, null, 0.0);
                    fcb.Freeze();
                    formatted = fcb;
                }
                int stride = formatted.PixelWidth * 4;
                byte[] pixels = new byte[stride * formatted.PixelHeight];
                formatted.CopyPixels(pixels, stride, 0);
                return pixels;
            }
            catch
            {
                return null;
            }
        }

        private static bool HasVisiblePixels(byte[] bgra, int pw, int ph, double texW, double texH, double rx, double ry, double rw, double rh)
        {
            if (bgra == null || pw <= 0 || ph <= 0) return false;
            double sx = pw / texW;
            double sy = ph / texH;
            int x0 = (int)Math.Floor(rx * sx);
            int y0 = (int)Math.Floor(ry * sy);
            int x1 = (int)Math.Ceiling((rx + rw) * sx);
            int y1 = (int)Math.Ceiling((ry + rh) * sy);
            if (x0 < 0) x0 = 0;
            if (y0 < 0) y0 = 0;
            if (x1 > pw) x1 = pw;
            if (y1 > ph) y1 = ph;

            int stride = pw * 4;
            for (int y = y0; y < y1; y++)
            {
                int row = y * stride;
                for (int x = x0; x < x1; x++)
                {
                    if (bgra[row + x * 4 + 3] > 12) return true;
                }
            }
            return false;
        }

        private static bool IsAllowedSkinHttpUrl(string url)
        {
            if (string.IsNullOrWhiteSpace(url)) return false;
            Uri uri;
            if (!Uri.TryCreate(url.Trim(), UriKind.Absolute, out uri)) return false;
            return string.Equals(uri.Scheme, Uri.UriSchemeHttp, StringComparison.OrdinalIgnoreCase)
                || string.Equals(uri.Scheme, Uri.UriSchemeHttps, StringComparison.OrdinalIgnoreCase);
        }

        private static bool DetectSlimSkinHeuristic(BitmapSource skin)
        {
            if (skin == null || skin.PixelWidth != skin.PixelHeight) return false;
            byte[] px = ExtractBgraPixels(skin);
            if (px == null) return false;
            int pw = skin.PixelWidth;
            int ph = skin.PixelHeight;
            bool rustSlim;
            if (NativeCore.TryDetectSlimSkinBgra(px, pw, ph, out rustSlim))
            {
                return rustSlim;
            }
            bool rightColVisible = HasVisiblePixels(px, pw, ph, 64.0, 64.0, 54.0, 20.0, 2.0, 12.0);
            bool armCoreVisible = HasVisiblePixels(px, pw, ph, 64.0, 64.0, 44.0, 20.0, 3.0, 12.0);
            return armCoreVisible && !rightColVisible;
        }

        private static BitmapSource GetOrCreateDefaultSkin()
        {
            if (DefaultSkinBitmap != null) return DefaultSkinBitmap;

            const int w = 64;
            const int h = 64;
            byte[] px = new byte[w * h * 4];

            Color skinBase = Color.FromRgb(236, 193, 159);
            Color skinShade = Color.FromRgb(218, 170, 134);
            Color hairDark = Color.FromRgb(30, 38, 46);
            Color hairHi = Color.FromRgb(46, 58, 70);
            Color eyeWhite = Color.FromRgb(245, 249, 252);
            Color eyeIris = Color.FromRgb(16, 185, 129);
            Color mouthCol = Color.FromRgb(186, 126, 98);

            Color hoodie = Color.FromRgb(22, 46, 52);
            Color hoodieLight = Color.FromRgb(32, 66, 74);
            Color hoodieDark = Color.FromRgb(14, 31, 36);
            Color emerald = Color.FromRgb(34, 197, 94);
            Color emeraldBright = Color.FromRgb(74, 222, 128);
            Color frogGreen = Color.FromRgb(94, 152, 58);

            Color pants = Color.FromRgb(28, 36, 44);
            Color pantsShade = Color.FromRgb(20, 27, 34);
            Color shoe = Color.FromRgb(18, 24, 30);
            Color sole = Color.FromRgb(226, 232, 240);

            FillRect(px, w, 0, 8, 32, 8, skinBase);
            FillRect(px, w, 8, 0, 8, 8, hairDark);
            FillRect(px, w, 16, 0, 8, 8, skinShade);

            FillRect(px, w, 24, 8, 8, 7, hairDark);
            FillRect(px, w, 0, 8, 8, 3, hairDark);
            FillRect(px, w, 0, 11, 4, 3, hairDark);
            FillRect(px, w, 16, 8, 8, 3, hairDark);
            FillRect(px, w, 20, 11, 4, 3, hairDark);
            FillRect(px, w, 8, 8, 8, 2, hairDark);
            SetPx(px, w, 8, 10, hairDark);
            SetPx(px, w, 15, 10, hairDark);
            FillRect(px, w, 9, 1, 6, 2, hairHi);
            FillRect(px, w, 10, 4, 4, 2, hairHi);

            SetPx(px, w, 9, 12, eyeWhite);
            SetPx(px, w, 10, 12, eyeIris);
            SetPx(px, w, 13, 12, eyeIris);
            SetPx(px, w, 14, 12, eyeWhite);
            SetPx(px, w, 11, 14, mouthCol);
            SetPx(px, w, 12, 14, mouthCol);
            SetPx(px, w, 8, 15, skinShade);
            SetPx(px, w, 15, 15, skinShade);

            FillRect(px, w, 40, 8, 8, 2, hairHi);
            SetPx(px, w, 41, 10, hairDark);
            SetPx(px, w, 42, 10, hairHi);
            SetPx(px, w, 46, 10, hairDark);
            FillRect(px, w, 41, 1, 6, 6, Color.FromArgb(180, 46, 58, 70));

            FillRect(px, w, 16, 20, 24, 12, hoodie);
            FillRect(px, w, 20, 16, 16, 4, hoodieDark);
            FillRect(px, w, 22, 20, 4, 1, skinShade);
            FillRect(px, w, 20, 30, 8, 2, hoodieDark);
            FillRect(px, w, 20, 29, 8, 1, emerald);
            FillRect(px, w, 22, 23, 4, 3, frogGreen);
            SetPx(px, w, 22, 24, eyeWhite);
            SetPx(px, w, 25, 24, eyeWhite);
            SetPx(px, w, 23, 25, emeraldBright);
            SetPx(px, w, 24, 25, emeraldBright);
            FillRect(px, w, 33, 20, 6, 3, hoodieLight);
            FillRect(px, w, 32, 29, 8, 1, emerald);
            SetPx(px, w, 35, 24, emeraldBright);
            SetPx(px, w, 36, 24, emeraldBright);
            SetPx(px, w, 34, 25, emerald);
            SetPx(px, w, 37, 25, emerald);

            FillRect(px, w, 22, 37, 1, 3, sole);
            FillRect(px, w, 25, 37, 1, 3, sole);
            FillRect(px, w, 21, 45, 6, 2, hoodieLight);

            FillArmHoodie(px, w, 40, 16, hoodie, hoodieLight, emerald, skinBase, skinShade);
            FillArmHoodie(px, w, 32, 48, hoodie, hoodieLight, emerald, skinBase, skinShade);

            FillLegPants(px, w, 0, 16, pants, pantsShade, shoe, emerald, sole);
            FillLegPants(px, w, 16, 48, pants, pantsShade, shoe, emerald, sole);

            WriteableBitmap wb = new WriteableBitmap(w, h, 96.0, 96.0, PixelFormats.Bgra32, null);
            wb.WritePixels(new Int32Rect(0, 0, w, h), px, w * 4, 0);
            wb.Freeze();
            DefaultSkinBitmap = wb;
            return wb;
        }

        private static void FillArmHoodie(byte[] px, int w, int ox, int oy, Color hoodie, Color light, Color emerald, Color skin, Color skinShade)
        {
            FillRect(px, w, ox + 4, oy, 8, 4, light);
            FillRect(px, w, ox, oy + 4, 16, 8, hoodie);
            FillRect(px, w, ox, oy + 12, 16, 1, emerald);
            FillRect(px, w, ox, oy + 13, 16, 3, skin);
            FillRect(px, w, ox + 8, oy, 4, 4, skinShade);
        }

        private static void FillLegPants(byte[] px, int w, int ox, int oy, Color pants, Color shade, Color shoe, Color emerald, Color sole)
        {
            FillRect(px, w, ox + 4, oy, 8, 4, shade);
            FillRect(px, w, ox, oy + 4, 16, 8, pants);
            FillRect(px, w, ox, oy + 12, 16, 2, shoe);
            FillRect(px, w, ox + 4, oy + 13, 4, 1, emerald);
            FillRect(px, w, ox, oy + 14, 16, 2, sole);
            FillRect(px, w, ox + 8, oy, 4, 4, shoe);
        }

        private static void FillRect(byte[] px, int strideW, int x, int y, int rw, int rh, Color c)
        {
            for (int yy = y; yy < y + rh; yy++)
            {
                if (yy < 0 || yy >= 64) continue;
                for (int xx = x; xx < x + rw; xx++)
                {
                    if (xx < 0 || xx >= strideW) continue;
                    SetPx(px, strideW, xx, yy, c);
                }
            }
        }

        private static void SetPx(byte[] px, int strideW, int x, int y, Color c)
        {
            int idx = (y * strideW + x) * 4;
            px[idx + 0] = c.B;
            px[idx + 1] = c.G;
            px[idx + 2] = c.R;
            px[idx + 3] = c.A;
        }
    }
}
