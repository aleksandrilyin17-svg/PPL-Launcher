using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Media.Imaging;
using System.Windows.Shapes;
using System.Windows.Threading;

namespace PplLauncher
{
    public class MainWindow : Window
    {
        private LauncherConfig cfg;
        private AuthAccount account;
        private ServerPingResult lastPing;
        private readonly string previewPngPath;
        private readonly string previewState;
        private string activeTab = "play";
        private string currentDeviceCode = "";
        private string currentVerifyUri = "https://www.microsoft.com/link";
        private CancellationTokenSource authCts;

        // Palette matching PPL Lobby dark frosted glass + emerald accent
        private static readonly Color C_CARD = Color.FromArgb(228, 19, 29, 34);
        private static readonly Color C_CARD_SOFT = Color.FromArgb(210, 26, 39, 46);
        private static readonly Color C_BORDER = Color.FromArgb(78, 148, 179, 170);
        private static readonly Color C_EMERALD = Color.FromRgb(34, 197, 94);
        private static readonly Color C_EMERALD_FG = Color.FromRgb(6, 20, 12);
        private static readonly Color C_TEXT = Color.FromRgb(241, 245, 249);
        private static readonly Color C_MUTED = Color.FromRgb(148, 163, 184);
        private static readonly Color C_WARN = Color.FromRgb(245, 158, 11);
        private static readonly Color C_ERR = Color.FromRgb(239, 68, 68);
        private static readonly Color C_CANCEL_BG = Color.FromArgb(190, 58, 28, 34);
        private static readonly Color C_CANCEL_FG = Color.FromRgb(254, 202, 202);
        private static readonly Color C_CANCEL_BORDER = Color.FromArgb(130, 239, 68, 68);

        // Window chrome & maximize/restore state
        private Border windowRoot;
        private Grid windowShell;
        private Border windowNavbar;
        private Grid navGrid;
        private Grid contentHost;
        private Button btnMax;
        private bool isCustomMaximized;
        private bool suppressStateChange;
        private Rect normalBounds = Rect.Empty;

        // Top nav controls (6 unified PPL Hub tabs)
        private Button btnTabPlay;
        private Border ulTabPlay;
        private Button btnTabWardrobe;
        private Border ulTabWardrobe;
        private Button btnTabShots;
        private Border ulTabShots;
        private Button btnTabSchematics;
        private Border ulTabSchematics;
        private Button btnTabAdvent;
        private Border ulTabAdvent;
        private Button btnTabSettings;
        private Border ulTabSettings;
        private Border onlineChip;
        private Ellipse dotOnline;
        private TextBlock lblOnlinePill;
        private Button btnLang;

        // Tab views + Hub Views controller + Toast overlay
        private HubViews hubViews;
        private Grid viewPlay;
        private Grid viewWardrobe;
        private Grid viewShots;
        private Grid viewSchematics;
        private Grid viewAdvent;
        private Grid viewSettings;
        private Border toastPill;
        private TextBlock lblToast;
        private DispatcherTimer toastTimer;

        // Play tab controls (3-column 3D Showcase Stage: Left Info | Center 3D Skin + Play CTA | Right Account Card)
        private Border stageCard;
        private ColumnDefinition playColLeft;
        private ColumnDefinition playColRight;
        private PplAvatar3DControl mainAvatar3D;
        private TextBlock lblHeroTitle;
        private TextBlock lblHeroSub;
        private Border holidayCard;
        private TextBlock lblHolidayTag;
        private TextBlock lblHolidayBigYear;
        private TextBlock lblHolidayCountdown;
        private TextBlock lblStageHint;
        private NewYearFireworksOverlay fireworksOverlay;
        private DispatcherTimer holidayTimer;
        private TextBlock lblAccountHdr;
        private TextBlock lblAccountName;
        private Border passBadgeBox;
        private TextBlock lblPassBadge;
        private TextBlock lblPassDetail;
        private Button btnSignIn;
        private Button btnCheckPass;
        private Button btnOpenCabinet;

        // Skin sync tracking
        private bool skinInitialized;
        private string lastSkinUser = "";
        private string lastSkinUuid = "";

        // Inline Device Code banner (shown cleanly inside Account card during login)
        private Border deviceBanner;
        private TextBlock lblDeviceHint;
        private TextBlock lblDeviceCode;
        private Button btnCopyCode;
        private Button btnOpenDeviceUri;
        private Button btnCancelLogin;

        private Button btnPlay;

        // Settings tab controls (Pack Installer card + Launch Settings + Logs)
        private TextBlock lblPackHdr;
        private TextBlock lblPackVer;
        private Button btnInstallPack;
        private ProgressBar progressBar;
        private TextBlock lblProgressText;

        private TextBlock lblSettingsHdr;
        private TextBlock lblRamTitle;
        private TextBlock lblRamVal;
        private Slider sldRam;
        private TextBlock lblJavaTitle;
        private TextBox txtJava;
        private Button btnAutoJava;
        private TextBlock lblDataDirTitle;
        private TextBox txtDataDir;
        private Button btnOpenDataDir;
        private Button btnChangeDataDir;
        private TextBlock lblGfxTitle;
        private Button btnGfxVulkan;
        private Button btnGfxOpenGl;
        private Button btnGfxAuto;
        private Border gfxStatusBadge;
        private TextBlock lblGfxStatus;
        private TextBlock lblThreadsVal;
        private Button btnThreadsCycle;
        private CheckBox chkAutoJoin;
        private CheckBox chkLocalMode;
        private Grid localNickRow;
        private TextBlock lblLocalNick;
        private TextBox txtLocalNick;
        private TextBlock lblLogsHdr;
        private Button btnStopInLogs;
        private TextBox txtLog;
        private readonly object logSync = new object();
        private readonly Queue<string> pendingLogLines = new Queue<string>();
        private readonly StringBuilder logBuf = new StringBuilder();
        private DispatcherTimer logFlushTimer;

        private bool packCompleteCacheValid;
        private bool cachedPackComplete;
        private string cachedMrpackPath;
        private string cachedPackVersion;

        private int lastHolidayNyMode = -1; // -1 unset, 0 normal, 1 celebration
        private static readonly SolidColorBrush BrushGold = FreezeBrush(Color.FromRgb(250, 204, 21));
        private static readonly SolidColorBrush BrushGoldTag = FreezeBrush(Color.FromRgb(253, 224, 71));
        private static readonly SolidColorBrush BrushGoldSoft = FreezeBrush(Color.FromRgb(254, 240, 138));
        private static readonly SolidColorBrush BrushGoldBorder = FreezeBrush(Color.FromArgb(155, 250, 204, 21));
        private static readonly SolidColorBrush BrushNormalBorder = FreezeBrush(Color.FromArgb(88, 148, 179, 170));
        private static readonly SolidColorBrush BrushTextFrozen = FreezeBrush(C_TEXT);
        private static readonly SolidColorBrush BrushMutedFrozen = FreezeBrush(C_MUTED);
        private static readonly SolidColorBrush BrushMintFrozen = FreezeBrush(Color.FromRgb(187, 247, 208));
        private static readonly DropShadowEffect EffectYearGold = FreezeEffect(Color.FromRgb(250, 204, 21), 22, 0.58);
        private static readonly DropShadowEffect EffectYearEmerald = FreezeEffect(C_EMERALD, 14, 0.25);
        private static readonly DropShadowEffect EffectPlayEmerald = FreezeEffect(Color.FromRgb(16, 185, 129), 18, 0.34);
        private static readonly DropShadowEffect EffectStopRed = FreezeEffect(C_ERR, 18, 0.38);

        private Process activeGameProc;
        private bool isGameRunning;
        private bool isBusy;
        private bool isCheckingPass;

        private static SolidColorBrush FreezeBrush(Color c)
        {
            SolidColorBrush b = new SolidColorBrush(c);
            b.Freeze();
            return b;
        }

        private static DropShadowEffect FreezeEffect(Color c, double blur, double opacity)
        {
            DropShadowEffect e = new DropShadowEffect
            {
                Color = c,
                BlurRadius = blur,
                ShadowDepth = 0,
                Opacity = opacity
            };
            e.Freeze();
            return e;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct WinRect
        {
            public int Left;
            public int Top;
            public int Right;
            public int Bottom;
        }

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Auto)]
        private struct MonitorInfo
        {
            public int cbSize;
            public WinRect rcMonitor;
            public WinRect rcWork;
            public uint dwFlags;
        }

        private const uint MONITOR_DEFAULTTONEAREST = 2;

        [DllImport("user32.dll")]
        private static extern IntPtr MonitorFromWindow(IntPtr hwnd, uint dwFlags);

        [DllImport("user32.dll", CharSet = CharSet.Auto)]
        private static extern bool GetMonitorInfo(IntPtr hMonitor, ref MonitorInfo lpmi);

        [DllImport("shcore.dll")]
        private static extern int GetDpiForMonitor(IntPtr hmonitor, int dpiType, out uint dpiX, out uint dpiY);

        public MainWindow(string previewPath, string startTab)
            : this(previewPath, startTab, "normal")
        {
        }

        public MainWindow(string previewPath, string startTab, string previewState)
        {
            previewPngPath = previewPath;
            this.previewState = string.IsNullOrEmpty(previewState) ? "normal" : previewState;
            activeTab = NormalizeTabKey(startTab);

            cfg = LauncherConfig.Load();
            Lang.IsRu = (cfg.Lang != "en");
            account = MicrosoftAuth.LoadSaved();
            HubCosmetics.Load();

            Title = Lang.WindowTitle;
            try
            {
                BitmapImage iconBmp = LauncherBootstrap.LoadLogoBitmap();
                if (iconBmp != null) Icon = iconBmp;
            }
            catch { }
            double targetW = 1120;
            double targetH = 680;
            if (string.IsNullOrEmpty(previewPath))
            {
                try
                {
                    Rect wa = SystemParameters.WorkArea;
                    if (wa.Width > 0 && wa.Width - 20 < targetW)
                    {
                        targetW = Math.Max(900, Math.Floor(wa.Width - 20));
                    }
                    if (wa.Height > 0 && wa.Height - 20 < targetH)
                    {
                        targetH = Math.Max(560, Math.Floor(wa.Height - 20));
                    }
                }
                catch { }
            }
            Width = targetW;
            Height = targetH;
            UseLayoutRounding = true;
            WindowStartupLocation = WindowStartupLocation.CenterScreen;
            WindowStyle = WindowStyle.None;
            AllowsTransparency = true;
            Background = Brushes.Transparent;
            ResizeMode = ResizeMode.NoResize;
            FontFamily = new FontFamily("Segoe UI");

            hubViews = new HubViews(AppendLog, ShowToast, OnCosmeticsChanged);

            InstallDarkScrollBarStyle();
            BuildUi();
            ApplyStrings();
            UpdateHolidayVisuals();
            StartHolidayTimer();
            SwitchTab(activeTab);
            RefreshAccountUi();
            StateChanged += OnWindowStateChanged;
            Loaded += OnLoadedAsync;
            Closed += OnWindowClosed;
        }

        private void OnCosmeticsChanged()
        {
            if (mainAvatar3D != null)
            {
                try { mainAvatar3D.RefreshCosmetics(); } catch { }
            }
        }

        private void SyncAvatarSkin()
        {
            string user = "";
            string uuid = "";
            if (cfg != null && cfg.LocalMode)
            {
                user = string.IsNullOrEmpty(cfg.LocalUsername) ? "PPLPlayer" : cfg.LocalUsername.Trim();
                uuid = "";
            }
            else if (account != null && !string.IsNullOrEmpty(account.Username) && account.HasJavaLicense)
            {
                user = account.Username;
                uuid = account.Uuid ?? "";
            }

            if (skinInitialized && string.Equals(lastSkinUser, user, StringComparison.Ordinal) && string.Equals(lastSkinUuid, uuid, StringComparison.Ordinal))
            {
                return;
            }
            skinInitialized = true;
            lastSkinUser = user;
            lastSkinUuid = uuid;

            if (mainAvatar3D != null)
            {
                try { mainAvatar3D.SetPlayerSkin(user, uuid); } catch { }
            }
            if (hubViews != null)
            {
                try { hubViews.SetPlayerSkin(user, uuid); } catch { }
            }
        }

        private static string NormalizeTabKey(string tab)
        {
            if (string.IsNullOrEmpty(tab)) return "play";
            string t = tab.Trim().ToLowerInvariant();
            if (t == "wardrobe" || t == "shots" || t == "schematics" || t == "advent" || t == "settings") return t;
            return "play";
        }

        private void OnWindowClosed(object sender, EventArgs e)
        {
            CommitSettingsInputs();
            CancelActiveAuth();
            if (activeGameProc != null)
            {
                try { activeGameProc.Dispose(); } catch { }
                activeGameProc = null;
            }
            if (logFlushTimer != null)
            {
                try { logFlushTimer.Stop(); } catch { }
            }
            if (mainAvatar3D != null)
            {
                try { mainAvatar3D.StopAnimation(); } catch { }
            }
            if (hubViews != null)
            {
                try { hubViews.StopAnimations(); } catch { }
            }
            if (toastTimer != null)
            {
                try { toastTimer.Stop(); } catch { }
            }
            if (holidayTimer != null)
            {
                try { holidayTimer.Stop(); } catch { }
            }
            if (fireworksOverlay != null)
            {
                try { fireworksOverlay.Stop(); } catch { }
            }
        }

        private void ShowToast(string message)
        {
            if (string.IsNullOrEmpty(message)) return;
            Dispatcher.BeginInvoke(new Action(delegate
            {
                if (lblToast == null || toastPill == null) return;
                lblToast.Text = message;
                toastPill.Visibility = Visibility.Visible;
                if (toastTimer == null)
                {
                    toastTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(2600) };
                    toastTimer.Tick += delegate
                    {
                        toastTimer.Stop();
                        if (toastPill != null) toastPill.Visibility = Visibility.Collapsed;
                    };
                }
                toastTimer.Stop();
                toastTimer.Start();
            }));
        }

        private void CancelActiveAuth()
        {
            CancellationTokenSource cts = authCts;
            if (cts != null)
            {
                try { cts.Cancel(); } catch { }
            }
        }

        private async void OnLoadedAsync(object sender, RoutedEventArgs e)
        {
            AppendLog("[PPL] Ready. Pack: " + (PackInstaller.FindMrpackPath() ?? "not found"));
            NativeCore.HardwareInfo hw = NativeCore.GetHardwareInfo();
            NativeCore.VulkanGpuInfo gpu = NativeCore.ProbeVulkanGpu();
            string vkTag = gpu.Available
                ? ("Vulkan " + gpu.ApiMajor + "." + gpu.ApiMinor + "." + gpu.ApiPatch
                    + (!string.IsNullOrEmpty(gpu.Name) ? (" (" + gpu.Name + ", " + gpu.VramMb + " MB)") : ""))
                : "Vulkan N/A";
            string agentState = !string.IsNullOrEmpty(NativeCore.ExtractHorizonAgentJarPath()) ? "ready" : "off";
            AppendLog(NativeCore.IsAvailable
                ? ("[RustCore] Loaded ppl_core.dll v" + NativeCore.VersionString + " | CPU=" + hw.LogicalCores + " workers=" + GameLauncher.ResolveWorkerThreads(cfg, hw) + " | " + vkTag + " | Horizon-Agent=" + agentState + " | API=" + GameLauncher.NormalizeGraphicsBackend(cfg.GraphicsBackend))
                : ("[RustCore] Managed fallback (" + NativeCore.LoadError + ")"));
            await RefreshPingAsync();

            if (!string.IsNullOrEmpty(previewPngPath))
            {
                ApplyPreviewState();
                UpdateHolidayVisuals();
                await Task.Delay(300);
                if (fireworksOverlay != null && HolidayClock.IsNewYearCelebration)
                {
                    fireworksOverlay.SetActive(true);
                    UpdateLayout();
                    double fwW = windowShell != null && windowShell.ActualWidth > 0 ? windowShell.ActualWidth : Width;
                    double fwH = windowShell != null && windowShell.ActualHeight > 0 ? windowShell.ActualHeight : Height;
                    fireworksOverlay.PreWarmForScreenshot(fwW, fwH);
                    UpdateLayout();
                }
                RenderWindowToPng(previewPngPath);
                Application.Current.Shutdown(0);
            }
        }

        private void ApplyPreviewState()
        {
            if (string.Equals(previewState, "devicecode", StringComparison.OrdinalIgnoreCase))
            {
                currentDeviceCode = "ABCD-1234";
                lblDeviceCode.Text = "ABCD-1234";
                lblPassDetail.Visibility = Visibility.Collapsed;
                deviceBanner.Visibility = Visibility.Visible;
                SetBadge(Lang.T("Введите код на сайте", "Enter code in browser"), C_WARN);
            }
            else if (string.Equals(previewState, "error", StringComparison.OrdinalIgnoreCase))
            {
                deviceBanner.Visibility = Visibility.Collapsed;
                lblPassDetail.Visibility = Visibility.Visible;
                SetBadge(Lang.T("Ошибка входа", "Sign-in error"), C_ERR);
                SetPassDetail(Lang.T(
                    "Не удалось связаться с серверами авторизации Microsoft OAuth (HTTP 503 Service Unavailable): превышено время ожидания ответа от login.microsoftonline.com, проверьте подключение к интернету, системное время и настройки прокси или VPN и повторите попытку входа ещё раз.",
                    "Failed to contact Microsoft OAuth authorization servers (HTTP 503 Service Unavailable): timed out waiting for login.microsoftonline.com, check internet connection, system clock, proxy or VPN settings and try signing in again."
                ));
            }
            else if (string.Equals(previewState, "local", StringComparison.OrdinalIgnoreCase))
            {
                cfg.LocalMode = true;
                chkLocalMode.IsChecked = true;
                localNickRow.Visibility = Visibility.Visible;
                ApplyStrings();
                RefreshAccountUi();
            }
            else if (string.Equals(previewState, "running", StringComparison.OrdinalIgnoreCase))
            {
                isGameRunning = true;
                UpdateGameRunningUi();
                AppendLog("[Launch] Starting 26.3-0.20.1 (PID=4242)...");
                AppendLog("[Launch] Loading Fabric mods (178 client mods)...");
            }
            else if (string.Equals(previewState, "maximized", StringComparison.OrdinalIgnoreCase))
            {
                if (!isCustomMaximized) ToggleMaximizeRestore();
            }
            else if (string.Equals(previewState, "toast", StringComparison.OrdinalIgnoreCase))
            {
                if (lblToast != null && toastPill != null)
                {
                    lblToast.Text = Lang.T("Надето: Корона PPL", "Equipped: PPL Crown");
                    toastPill.Visibility = Visibility.Visible;
                }
            }
        }

        private void RenderWindowToPng(string outPath)
        {
            try
            {
                UpdateLayout();
                double dpiX = 96.0;
                double dpiY = 96.0;
                PresentationSource src = PresentationSource.FromVisual(this);
                if (src != null && src.CompositionTarget != null)
                {
                    Matrix m = src.CompositionTarget.TransformToDevice;
                    dpiX = 96.0 * m.M11;
                    dpiY = 96.0 * m.M22;
                }
                double aw = ActualWidth > 0 ? ActualWidth : Width;
                double ah = ActualHeight > 0 ? ActualHeight : Height;
                int pw = (int)Math.Ceiling(aw * dpiX / 96.0);
                int ph = (int)Math.Ceiling(ah * dpiY / 96.0);
                if (pw <= 0) pw = 900;
                if (ph <= 0) ph = 620;
                RenderTargetBitmap rtb = new RenderTargetBitmap(pw, ph, dpiX, dpiY, PixelFormats.Pbgra32);
                rtb.Render(this);
                PngBitmapEncoder enc = new PngBitmapEncoder();
                enc.Frames.Add(BitmapFrame.Create(rtb));
                string dir = System.IO.Path.GetDirectoryName(outPath);
                if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir)) Directory.CreateDirectory(dir);
                using (FileStream fs = File.Create(outPath)) enc.Save(fs);
            }
            catch (Exception ex)
            {
                try { File.WriteAllText(outPath + ".err.txt", ex.ToString()); } catch { }
            }
        }

        private void InstallDarkScrollBarStyle()
        {
            try
            {
                const string xaml =
                    "<Style xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' "
                    + "xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' TargetType='{x:Type ScrollBar}'>"
                    + "<Setter Property='Width' Value='7'/>"
                    + "<Setter Property='MinWidth' Value='7'/>"
                    + "<Setter Property='Background' Value='Transparent'/>"
                    + "<Setter Property='Margin' Value='4,0,0,0'/>"
                    + "<Setter Property='Template'><Setter.Value>"
                    + "<ControlTemplate TargetType='{x:Type ScrollBar}'>"
                    + "<Grid Background='Transparent'>"
                    + "<Track x:Name='PART_Track' IsDirectionReversed='True'>"
                    + "<Track.Thumb><Thumb><Thumb.Template><ControlTemplate TargetType='{x:Type Thumb}'>"
                    + "<Border x:Name='th' CornerRadius='3.5' Background='#5594B3AA' Margin='1,2,1,2'/>"
                    + "<ControlTemplate.Triggers>"
                    + "<Trigger Property='IsMouseOver' Value='True'><Setter TargetName='th' Property='Background' Value='#CC22C55E'/></Trigger>"
                    + "</ControlTemplate.Triggers>"
                    + "</ControlTemplate></Thumb.Template></Thumb></Track.Thumb>"
                    + "</Track></Grid>"
                    + "</ControlTemplate></Setter.Value></Setter></Style>";
                Style sbStyle = (Style)System.Windows.Markup.XamlReader.Parse(xaml);
                Resources.Add(typeof(System.Windows.Controls.Primitives.ScrollBar), sbStyle);
            }
            catch { }
        }

        private void BuildUi()
        {
            Border root = new Border();
            windowRoot = root;
            root.CornerRadius = new CornerRadius(18);
            root.BorderBrush = new SolidColorBrush(Color.FromArgb(65, 148, 179, 170));
            root.BorderThickness = new Thickness(1);
            root.Background = new LinearGradientBrush(
                Color.FromRgb(10, 16, 20),
                Color.FromRgb(13, 27, 27),
                new Point(0, 0),
                new Point(1, 1)
            );
            root.SnapsToDevicePixels = true;
            root.UseLayoutRounding = true;

            Grid shell = new Grid();
            windowShell = shell;
            shell.SizeChanged += delegate
            {
                UpdateShellClip();
            };
            shell.RowDefinitions.Add(new RowDefinition { Height = new GridLength(60) });
            shell.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

            // Top frameless navbar matching PPL Lobby design (rounded top corners match outer shell!)
            Border navbar = new Border();
            windowNavbar = navbar;
            navbar.CornerRadius = new CornerRadius(17, 17, 0, 0);
            navbar.Background = new SolidColorBrush(Color.FromArgb(170, 8, 12, 16));
            navbar.BorderBrush = new SolidColorBrush(Color.FromArgb(42, 255, 255, 255));
            navbar.BorderThickness = new Thickness(0, 0, 0, 1);
            navbar.MouseLeftButtonDown += delegate(object s, MouseButtonEventArgs ev)
            {
                if (ev.Handled) return;
                if (ev.ClickCount == 2)
                {
                    ToggleMaximizeRestore();
                    ev.Handled = true;
                    return;
                }
                if (ev.ButtonState == MouseButtonState.Pressed)
                {
                    if (isCustomMaximized)
                    {
                        Point rel = ev.GetPosition(this);
                        double ratioX = ActualWidth > 0 ? rel.X / ActualWidth : 0.5;
                        Point screenDev = PointToScreen(rel);
                        Point screenDip = DevicePixelsToDips(screenDev);
                        ToggleMaximizeRestore();
                        Left = screenDip.X - Width * ratioX;
                        Top = Math.Max(0, screenDip.Y - 24);
                    }
                    try
                    {
                        if (Mouse.LeftButton == MouseButtonState.Pressed)
                        {
                            DragMove();
                        }
                    }
                    catch { }
                }
            };

            // Unified horizontal margins (28px normal / 40px maximized) matching contentHost
            navGrid = new Grid { Margin = new Thickness(28, 0, 28, 0) };
            navGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            navGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            navGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            // Col 0: Brand left
            StackPanel brand = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(0, 0, 12, 0)
            };
            Image logo = LoadLogoImage(28);
            if (logo != null)
            {
                logo.Margin = new Thickness(0, 0, 10, 0);
                brand.Children.Add(logo);
            }
            brand.Children.Add(new TextBlock
            {
                Text = "PPL",
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 19,
                FontWeight = FontWeights.Bold,
                VerticalAlignment = VerticalAlignment.Center
            });
            Grid.SetColumn(brand, 0);
            navGrid.Children.Add(brand);

            // Col 1: 6 centered uniform PPL Hub tabs (Играть | Гардероб | Снимки | Схемы | Адвент | Настройки)
            StackPanel tabs = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center
            };

            Grid tpWrap = MakeNavTabWrap(out btnTabPlay, out ulTabPlay, 84);
            tpWrap.Margin = new Thickness(0, 0, 6, 0);
            btnTabPlay.Click += delegate { SwitchTab("play"); };
            tabs.Children.Add(tpWrap);

            Grid twWrap = MakeNavTabWrap(out btnTabWardrobe, out ulTabWardrobe, 98);
            twWrap.Margin = new Thickness(0, 0, 6, 0);
            btnTabWardrobe.Click += delegate { SwitchTab("wardrobe"); };
            tabs.Children.Add(twWrap);

            Grid tshWrap = MakeNavTabWrap(out btnTabShots, out ulTabShots, 86);
            tshWrap.Margin = new Thickness(0, 0, 6, 0);
            btnTabShots.Click += delegate { SwitchTab("shots"); };
            tabs.Children.Add(tshWrap);

            Grid tscWrap = MakeNavTabWrap(out btnTabSchematics, out ulTabSchematics, 94);
            tscWrap.Margin = new Thickness(0, 0, 6, 0);
            btnTabSchematics.Click += delegate { SwitchTab("schematics"); };
            tabs.Children.Add(tscWrap);

            Grid taWrap = MakeNavTabWrap(out btnTabAdvent, out ulTabAdvent, 86);
            taWrap.Margin = new Thickness(0, 0, 6, 0);
            btnTabAdvent.Click += delegate { SwitchTab("advent"); };
            tabs.Children.Add(taWrap);

            Grid tsWrap = MakeNavTabWrap(out btnTabSettings, out ulTabSettings, 102);
            btnTabSettings.Click += delegate { SwitchTab("settings"); };
            tabs.Children.Add(tsWrap);

            Grid.SetColumn(tabs, 1);
            navGrid.Children.Add(tabs);

            // Col 2: Right uniform-height (30px) rounded (8px) controls
            StackPanel rightNav = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                HorizontalAlignment = HorizontalAlignment.Right,
                VerticalAlignment = VerticalAlignment.Center
            };

            onlineChip = new Border
            {
                Height = 30,
                CornerRadius = new CornerRadius(8),
                Background = new SolidColorBrush(Color.FromArgb(40, 34, 197, 94)),
                BorderBrush = new SolidColorBrush(Color.FromArgb(95, 34, 197, 94)),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(10, 0, 10, 0),
                Margin = new Thickness(0, 0, 8, 0),
                VerticalAlignment = VerticalAlignment.Center,
                Cursor = Cursors.Hand
            };
            StackPanel ocStack = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                VerticalAlignment = VerticalAlignment.Center,
                HorizontalAlignment = HorizontalAlignment.Center
            };
            dotOnline = new Ellipse
            {
                Width = 7,
                Height = 7,
                Fill = new SolidColorBrush(C_WARN),
                Margin = new Thickness(0, 0, 6, 0),
                VerticalAlignment = VerticalAlignment.Center
            };
            lblOnlinePill = new TextBlock
            {
                Text = "...",
                Foreground = new SolidColorBrush(Color.FromRgb(187, 247, 208)),
                FontSize = 11.5,
                FontWeight = FontWeights.SemiBold,
                VerticalAlignment = VerticalAlignment.Center,
                TextTrimming = TextTrimming.CharacterEllipsis,
                MaxWidth = 116
            };
            ocStack.Children.Add(dotOnline);
            ocStack.Children.Add(lblOnlinePill);
            onlineChip.Child = ocStack;
            onlineChip.MouseLeftButtonDown += async delegate(object s, MouseButtonEventArgs ev)
            {
                ev.Handled = true;
                await RefreshPingAsync();
            };
            rightNav.Children.Add(onlineChip);

            btnLang = MakePillBtn("RU", C_CARD_SOFT, C_TEXT, 44, 30);
            btnLang.Margin = new Thickness(0, 0, 8, 0);
            btnLang.Click += delegate
            {
                Lang.IsRu = !Lang.IsRu;
                cfg.Lang = Lang.IsRu ? "ru" : "en";
                cfg.Save();
                HubCosmetics.SyncGameLanguage(Lang.IsRu);
                ApplyStrings();
                RefreshAccountUi();
                UpdateOnlinePill(false);
            };
            rightNav.Children.Add(btnLang);

            Button btnMin = MakeWindowIconBtn(CreateMinimizeGlyph(C_TEXT), C_CARD_SOFT, false);
            btnMin.Margin = new Thickness(0, 0, 6, 0);
            btnMin.ToolTip = Lang.T("Свернуть", "Minimize");
            btnMin.Click += delegate { WindowState = WindowState.Minimized; };
            rightNav.Children.Add(btnMin);

            btnMax = MakeWindowIconBtn(CreateMaximizeGlyph(C_TEXT, false), C_CARD_SOFT, false);
            btnMax.Margin = new Thickness(0, 0, 6, 0);
            btnMax.ToolTip = Lang.T("Развернуть", "Maximize");
            btnMax.Click += delegate { ToggleMaximizeRestore(); };
            rightNav.Children.Add(btnMax);

            Button btnClose = MakeWindowIconBtn(CreateCloseGlyph(C_TEXT), C_CARD_SOFT, true);
            btnClose.ToolTip = Lang.T("Закрыть", "Close");
            btnClose.Click += delegate { Close(); };
            rightNav.Children.Add(btnClose);

            Grid.SetColumn(rightNav, 2);
            navGrid.Children.Add(rightNav);

            navbar.Child = navGrid;
            Grid.SetRow(navbar, 0);
            shell.Children.Add(navbar);

            // Body container hosting all 6 switchable views (matching 28px normal / 40px maximized gridline)
            contentHost = new Grid { Margin = new Thickness(28, 20, 28, 22) };
            viewPlay = BuildPlayView();
            viewWardrobe = hubViews.BuildWardrobeView();
            viewShots = hubViews.BuildShotsView();
            viewSchematics = hubViews.BuildSchematicsView();
            viewAdvent = hubViews.BuildAdventView();
            viewSettings = BuildSettingsView();

            contentHost.Children.Add(viewPlay);
            contentHost.Children.Add(viewWardrobe);
            contentHost.Children.Add(viewShots);
            contentHost.Children.Add(viewSchematics);
            contentHost.Children.Add(viewAdvent);
            contentHost.Children.Add(viewSettings);

            // Sleek dark-glass rounded-rectangle toast matching PPL card aesthetic
            toastPill = new Border
            {
                Visibility = Visibility.Collapsed,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Top,
                Margin = new Thickness(0, 10, 0, 0),
                CornerRadius = new CornerRadius(10),
                Background = new SolidColorBrush(Color.FromArgb(242, 16, 26, 32)),
                BorderBrush = new SolidColorBrush(Color.FromArgb(150, 34, 197, 94)),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(16, 9, 16, 9),
                IsHitTestVisible = false
            };
            Panel.SetZIndex(toastPill, 99);
            StackPanel toastRow = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                VerticalAlignment = VerticalAlignment.Center
            };
            Border toastAccent = new Border
            {
                Width = 3,
                Height = 14,
                CornerRadius = new CornerRadius(1.5),
                Background = new SolidColorBrush(C_EMERALD),
                Margin = new Thickness(0, 0, 10, 0),
                VerticalAlignment = VerticalAlignment.Center
            };
            lblToast = new TextBlock
            {
                Foreground = new SolidColorBrush(Color.FromRgb(241, 245, 249)),
                FontSize = 12.5,
                FontWeight = FontWeights.SemiBold,
                VerticalAlignment = VerticalAlignment.Center,
                TextTrimming = TextTrimming.CharacterEllipsis,
                MaxWidth = 520
            };
            toastRow.Children.Add(toastAccent);
            toastRow.Children.Add(lblToast);
            toastPill.Child = toastRow;
            contentHost.Children.Add(toastPill);

            Grid.SetRow(contentHost, 1);
            shell.Children.Add(contentHost);

            // Full-window left & right New Year fireworks overlay (non-hit-testable, auto-starts at 2027-01-01 00:00)
            fireworksOverlay = new NewYearFireworksOverlay();
            Grid.SetRow(fireworksOverlay, 0);
            Grid.SetRowSpan(fireworksOverlay, 2);
            Panel.SetZIndex(fireworksOverlay, 85);
            shell.Children.Add(fireworksOverlay);

            root.Child = shell;
            Content = root;
        }

        private Grid BuildPlayView()
        {
            Grid g = new Grid();
            g.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

            // Unified 3-column 3D Showcase Stage filling the Play view cleanly
            LinearGradientBrush stageBg = new LinearGradientBrush();
            stageBg.StartPoint = new Point(0.5, 0.0);
            stageBg.EndPoint = new Point(0.5, 1.0);
            stageBg.GradientStops.Add(new GradientStop(Color.FromArgb(238, 15, 42, 35), 0.0));
            stageBg.GradientStops.Add(new GradientStop(Color.FromArgb(232, 13, 28, 30), 0.55));
            stageBg.GradientStops.Add(new GradientStop(Color.FromArgb(238, 10, 18, 22), 1.0));

            stageCard = new Border
            {
                CornerRadius = new CornerRadius(14),
                BorderBrush = new SolidColorBrush(Color.FromArgb(95, 34, 197, 94)),
                BorderThickness = new Thickness(1),
                Background = stageBg,
                Padding = new Thickness(22, 20, 22, 22),
                ClipToBounds = true
            };

            // Strictly symmetrical Left & Right columns so Center (3D Skin + Play button) is mathematically dead-center!
            Grid stageGrid = new Grid();
            playColLeft = new ColumnDefinition { Width = new GridLength(264) };
            playColRight = new ColumnDefinition { Width = new GridLength(264) };
            stageGrid.ColumnDefinitions.Add(playColLeft);
            stageGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            stageGrid.ColumnDefinitions.Add(playColRight);

            // --- COLUMN 0 (LEFT): Brand Header, Pack Status, Server Tag & Subtle Drag Hint ---
            Grid leftCol = new Grid { Margin = new Thickness(0, 0, 12, 0) };
            leftCol.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            leftCol.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
            leftCol.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

            StackPanel topLeftOverlay = new StackPanel
            {
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Top,
                IsHitTestVisible = false
            };

            lblHeroTitle = new TextBlock
            {
                Text = "PPL Client • 26.3",
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 22,
                FontWeight = FontWeights.Bold,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            topLeftOverlay.Children.Add(lblHeroTitle);

            lblHeroSub = new TextBlock
            {
                Foreground = new SolidColorBrush(Color.FromRgb(187, 247, 208)),
                FontSize = 12.5,
                Margin = new Thickness(0, 5, 0, 0),
                TextWrapping = TextWrapping.Wrap,
                MaxHeight = 38,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            topLeftOverlay.Children.Add(lblHeroSub);

            Border serverChip = new Border
            {
                CornerRadius = new CornerRadius(8),
                Background = new SolidColorBrush(Color.FromArgb(145, 10, 20, 24)),
                BorderBrush = new SolidColorBrush(Color.FromArgb(72, 148, 179, 170)),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(10, 5, 10, 5),
                Margin = new Thickness(0, 12, 0, 0),
                HorizontalAlignment = HorizontalAlignment.Left
            };
            serverChip.Child = new TextBlock
            {
                Text = "ru.play.pepeland.net",
                Foreground = new SolidColorBrush(Color.FromRgb(167, 243, 208)),
                FontFamily = new FontFamily("Consolas"),
                FontSize = 11.5,
                FontWeight = FontWeights.SemiBold
            };
            topLeftOverlay.Children.Add(serverChip);

            Grid.SetRow(topLeftOverlay, 0);
            leftCol.Children.Add(topLeftOverlay);

            // Symmetrical Left-Side Holiday Year Card (2026 -> automatically switches to 2027 at New Year!)
            holidayCard = new Border
            {
                CornerRadius = new CornerRadius(12),
                Background = new SolidColorBrush(Color.FromArgb(196, 14, 24, 29)),
                BorderBrush = new SolidColorBrush(Color.FromArgb(88, 148, 179, 170)),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(18, 16, 18, 16),
                VerticalAlignment = VerticalAlignment.Center,
                HorizontalAlignment = HorizontalAlignment.Stretch,
                IsHitTestVisible = false
            };
            StackPanel holStack = new StackPanel();
            lblHolidayTag = MakeSectionHdr("");
            holStack.Children.Add(lblHolidayTag);

            lblHolidayBigYear = new TextBlock
            {
                Text = HolidayClock.DisplayYear.ToString(),
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 62,
                FontWeight = FontWeights.Bold,
                Margin = new Thickness(0, 2, 0, 2),
                LineHeight = 66,
                LineStackingStrategy = LineStackingStrategy.BlockLineHeight
            };
            holStack.Children.Add(lblHolidayBigYear);

            lblHolidayCountdown = new TextBlock
            {
                Text = "",
                Foreground = new SolidColorBrush(Color.FromRgb(187, 247, 208)),
                FontSize = 12,
                FontWeight = FontWeights.SemiBold,
                Margin = new Thickness(0, 6, 0, 0),
                TextWrapping = TextWrapping.Wrap,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            holStack.Children.Add(lblHolidayCountdown);
            holidayCard.Child = holStack;
            Grid.SetRow(holidayCard, 1);
            leftCol.Children.Add(holidayCard);

            lblStageHint = new TextBlock
            {
                Foreground = new SolidColorBrush(Color.FromArgb(170, 148, 163, 184)),
                FontSize = 11.5,
                VerticalAlignment = VerticalAlignment.Bottom,
                HorizontalAlignment = HorizontalAlignment.Left,
                TextTrimming = TextTrimming.CharacterEllipsis,
                IsHitTestVisible = false
            };
            Grid.SetRow(lblStageHint, 2);
            leftCol.Children.Add(lblStageHint);

            Grid.SetColumn(leftCol, 0);
            stageGrid.Children.Add(leftCol);

            // --- COLUMN 1 (CENTER): Live 3D Skin + Play CTA centered directly beneath the pedestal ---
            Grid centerCol = new Grid();
            centerCol.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
            centerCol.RowDefinitions.Add(new RowDefinition { Height = new GridLength(12) });
            centerCol.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

            mainAvatar3D = new PplAvatar3DControl(false);
            mainAvatar3D.Background = Brushes.Transparent;
            mainAvatar3D.BorderBrush = Brushes.Transparent;
            mainAvatar3D.BorderThickness = new Thickness(0);
            mainAvatar3D.CornerRadius = new CornerRadius(0);
            mainAvatar3D.HorizontalAlignment = HorizontalAlignment.Stretch;
            mainAvatar3D.VerticalAlignment = VerticalAlignment.Stretch;
            mainAvatar3D.SetYaw(18.0);
            Grid.SetRow(mainAvatar3D, 0);
            centerCol.Children.Add(mainAvatar3D);

            // Play CTA centered directly underneath the 3D player skin!
            btnPlay = MakeActionBtn("", C_EMERALD, C_EMERALD_FG, 50);
            btnPlay.Width = 276;
            btnPlay.HorizontalAlignment = HorizontalAlignment.Center;
            btnPlay.VerticalAlignment = VerticalAlignment.Center;
            btnPlay.FontSize = 16;
            btnPlay.FontWeight = FontWeights.Bold;
            btnPlay.BorderBrush = new SolidColorBrush(Color.FromArgb(145, 167, 243, 208));
            btnPlay.BorderThickness = new Thickness(1);
            btnPlay.Template = BuildRoundTemplate(12);
            btnPlay.Effect = EffectPlayEmerald;
            btnPlay.Click += OnPlayClick;
            Grid.SetRow(btnPlay, 2);
            centerCol.Children.Add(btnPlay);

            Grid.SetColumn(centerCol, 1);
            stageGrid.Children.Add(centerCol);

            // --- COLUMN 2 (RIGHT): Frosted-glass Account & Pass Panel with stacked uniform buttons ---
            Border accCard = new Border
            {
                CornerRadius = new CornerRadius(12),
                Background = new SolidColorBrush(Color.FromArgb(208, 14, 24, 29)),
                BorderBrush = new SolidColorBrush(Color.FromArgb(88, 148, 179, 170)),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(16, 16, 16, 16),
                Margin = new Thickness(12, 0, 0, 0),
                VerticalAlignment = VerticalAlignment.Center,
                HorizontalAlignment = HorizontalAlignment.Stretch
            };

            StackPanel accStack = new StackPanel();

            lblAccountHdr = MakeSectionHdr("");
            accStack.Children.Add(lblAccountHdr);

            lblAccountName = new TextBlock
            {
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 17,
                FontWeight = FontWeights.Bold,
                Margin = new Thickness(0, 6, 0, 8),
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            accStack.Children.Add(lblAccountName);

            passBadgeBox = new Border
            {
                Height = 26,
                CornerRadius = new CornerRadius(7),
                Padding = new Thickness(10, 0, 10, 0),
                BorderThickness = new Thickness(1),
                HorizontalAlignment = HorizontalAlignment.Left,
                Margin = new Thickness(0, 0, 0, 10)
            };
            lblPassBadge = new TextBlock
            {
                FontSize = 11.5,
                FontWeight = FontWeights.SemiBold,
                VerticalAlignment = VerticalAlignment.Center,
                TextTrimming = TextTrimming.CharacterEllipsis,
                MaxWidth = 210
            };
            passBadgeBox.Child = lblPassBadge;
            accStack.Children.Add(passBadgeBox);

            // Mutually exclusive bounded detail text OR vertical Device Code banner
            Grid accMid = new Grid { Margin = new Thickness(0, 0, 0, 14) };

            lblPassDetail = new TextBlock
            {
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 11.8,
                LineHeight = 16.5,
                MaxHeight = 52,
                TextWrapping = TextWrapping.Wrap,
                TextTrimming = TextTrimming.CharacterEllipsis,
                VerticalAlignment = VerticalAlignment.Top
            };
            accMid.Children.Add(lblPassDetail);

            deviceBanner = new Border
            {
                Visibility = Visibility.Collapsed,
                CornerRadius = new CornerRadius(10),
                Background = new SolidColorBrush(Color.FromArgb(58, 34, 197, 94)),
                BorderBrush = new SolidColorBrush(Color.FromArgb(145, 34, 197, 94)),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(10, 10, 10, 10)
            };
            StackPanel devStack = new StackPanel();
            lblDeviceHint = new TextBlock
            {
                Foreground = new SolidColorBrush(Color.FromRgb(187, 247, 208)),
                FontSize = 11,
                TextWrapping = TextWrapping.Wrap,
                MaxHeight = 32,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            devStack.Children.Add(lblDeviceHint);

            lblDeviceCode = new TextBlock
            {
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 19,
                FontWeight = FontWeights.Bold,
                FontFamily = new FontFamily("Consolas"),
                Margin = new Thickness(0, 4, 0, 8),
                HorizontalAlignment = HorizontalAlignment.Center
            };
            devStack.Children.Add(lblDeviceCode);

            Grid devRow1 = new Grid { Margin = new Thickness(0, 0, 0, 6) };
            devRow1.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            devRow1.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(6) });
            devRow1.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

            btnCopyCode = MakeCompactBtn("", C_CARD_SOFT, C_TEXT);
            btnCopyCode.Height = 30;
            btnCopyCode.FontSize = 11;
            btnCopyCode.Padding = new Thickness(6, 0, 6, 0);
            btnCopyCode.Click += delegate
            {
                try { if (!string.IsNullOrEmpty(currentDeviceCode)) Clipboard.SetText(currentDeviceCode); } catch { }
            };
            Grid.SetColumn(btnCopyCode, 0);
            devRow1.Children.Add(btnCopyCode);

            btnOpenDeviceUri = MakeCompactBtn("", C_EMERALD, C_EMERALD_FG);
            btnOpenDeviceUri.Height = 30;
            btnOpenDeviceUri.FontSize = 11;
            btnOpenDeviceUri.Padding = new Thickness(6, 0, 6, 0);
            btnOpenDeviceUri.FontWeight = FontWeights.Bold;
            btnOpenDeviceUri.Click += delegate { OpenUrl(currentVerifyUri); };
            Grid.SetColumn(btnOpenDeviceUri, 2);
            devRow1.Children.Add(btnOpenDeviceUri);
            devStack.Children.Add(devRow1);

            btnCancelLogin = MakeCompactBtn("", C_CANCEL_BG, C_CANCEL_FG);
            btnCancelLogin.Height = 28;
            btnCancelLogin.FontSize = 11;
            btnCancelLogin.BorderBrush = new SolidColorBrush(C_CANCEL_BORDER);
            btnCancelLogin.Click += OnCancelLoginClick;
            devStack.Children.Add(btnCancelLogin);

            deviceBanner.Child = devStack;
            accMid.Children.Add(deviceBanner);
            accStack.Children.Add(accMid);

            // 3 uniform parallel stacked buttons on the right side
            btnSignIn = MakeActionBtn("", C_EMERALD, C_EMERALD_FG, 36);
            btnSignIn.FontSize = 12.5;
            btnSignIn.FontWeight = FontWeights.Bold;
            btnSignIn.Margin = new Thickness(0, 0, 0, 8);
            btnSignIn.Click += OnSignInClick;
            accStack.Children.Add(btnSignIn);

            btnCheckPass = MakeActionBtn("", C_CARD_SOFT, C_TEXT, 36);
            btnCheckPass.FontSize = 12.5;
            btnCheckPass.Margin = new Thickness(0, 0, 0, 8);
            btnCheckPass.Click += OnCheckPassClick;
            accStack.Children.Add(btnCheckPass);

            btnOpenCabinet = MakeActionBtn("", C_CARD_SOFT, C_TEXT, 36);
            btnOpenCabinet.FontSize = 12.5;
            btnOpenCabinet.Click += delegate { OpenUrl("https://pepeland.net/"); };
            accStack.Children.Add(btnOpenCabinet);

            accCard.Child = accStack;
            Grid.SetColumn(accCard, 2);
            stageGrid.Children.Add(accCard);

            stageCard.Child = stageGrid;
            Grid.SetRow(stageCard, 0);
            g.Children.Add(stageCard);

            return g;
        }

        private Grid BuildSettingsView()
        {
            Grid g = new Grid();
            g.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            g.RowDefinitions.Add(new RowDefinition { Height = new GridLength(12) });
            g.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            g.RowDefinitions.Add(new RowDefinition { Height = new GridLength(12) });
            g.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star), MinHeight = 104 });

            // 1. Moved Pack Installer Card (Row 0 = Auto, ~92px compact emerald-accented card)
            Border packCard = new Border
            {
                CornerRadius = new CornerRadius(14),
                BorderBrush = new SolidColorBrush(Color.FromArgb(95, 34, 197, 94)),
                BorderThickness = new Thickness(1),
                Background = new LinearGradientBrush(
                    Color.FromArgb(232, 16, 44, 36),
                    Color.FromArgb(224, 17, 28, 34),
                    new Point(0, 0),
                    new Point(1, 1)
                ),
                Padding = new Thickness(20, 14, 20, 14)
            };

            StackPanel ps = new StackPanel();
            DockPanel packTop = new DockPanel { LastChildFill = true, Margin = new Thickness(0, 0, 0, 10) };

            lblPackVer = new TextBlock
            {
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 11.5,
                VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(14, 0, 0, 0),
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            DockPanel.SetDock(lblPackVer, Dock.Right);
            packTop.Children.Add(lblPackVer);

            lblPackHdr = MakeSectionHdr("");
            lblPackHdr.Foreground = new SolidColorBrush(Color.FromRgb(187, 247, 208));
            lblPackHdr.VerticalAlignment = VerticalAlignment.Center;
            packTop.Children.Add(lblPackHdr);
            ps.Children.Add(packTop);

            // Bottom row: btnInstallPack (210x36) strictly parallel to rounded emerald progress bar + status text
            Grid packRow = new Grid();
            packRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(210) });
            packRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(14) });
            packRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

            btnInstallPack = MakeActionBtn("", C_CARD_SOFT, C_TEXT, 36);
            btnInstallPack.Width = 210;
            btnInstallPack.FontSize = 12.5;
            btnInstallPack.Click += OnInstallPackClick;
            Grid.SetColumn(btnInstallPack, 0);
            packRow.Children.Add(btnInstallPack);

            StackPanel progWrap = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            progressBar = new ProgressBar
            {
                Height = 9,
                Minimum = 0,
                Maximum = 100,
                Value = 0,
                Background = new SolidColorBrush(Color.FromArgb(125, 6, 12, 16)),
                Foreground = new SolidColorBrush(C_EMERALD),
                BorderThickness = new Thickness(0),
                Template = BuildProgressBarTemplate()
            };
            progWrap.Children.Add(progressBar);

            lblProgressText = new TextBlock
            {
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 11.5,
                Margin = new Thickness(0, 5, 0, 0),
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            progWrap.Children.Add(lblProgressText);
            Grid.SetColumn(progWrap, 2);
            packRow.Children.Add(progWrap);

            ps.Children.Add(packRow);
            packCard.Child = ps;
            Grid.SetRow(packCard, 0);
            g.Children.Add(packCard);

            // 2. Launch Settings Card (Row 2 = Auto, compact ~218px height)
            Border setCard = MakeCard(new Thickness(20, 14, 20, 14));
            StackPanel ss = new StackPanel();
            lblSettingsHdr = MakeSectionHdr("");
            ss.Children.Add(lblSettingsHdr);

            // RAM row
            DockPanel ramTop = new DockPanel { LastChildFill = true, Margin = new Thickness(0, 10, 0, 4) };
            lblRamVal = new TextBlock
            {
                Foreground = new SolidColorBrush(C_EMERALD),
                FontSize = 13,
                FontWeight = FontWeights.SemiBold,
                VerticalAlignment = VerticalAlignment.Center
            };
            DockPanel.SetDock(lblRamVal, Dock.Right);
            ramTop.Children.Add(lblRamVal);

            lblRamTitle = new TextBlock
            {
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 13,
                VerticalAlignment = VerticalAlignment.Center,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            ramTop.Children.Add(lblRamTitle);
            ss.Children.Add(ramTop);

            sldRam = new Slider
            {
                Minimum = 2048,
                Maximum = 12288,
                TickFrequency = 512,
                IsSnapToTickEnabled = true,
                IsMoveToPointEnabled = true,
                Value = cfg.RamMb,
                Margin = new Thickness(0, 0, 0, 10)
            };
            sldRam.ValueChanged += delegate
            {
                cfg.RamMb = (int)sldRam.Value;
                if (lblRamVal != null) lblRamVal.Text = FormatRamLabel(cfg.RamMb);
            };
            sldRam.PreviewMouseUp += delegate { cfg.Save(); };
            sldRam.LostFocus += delegate { cfg.Save(); };
            sldRam.KeyUp += delegate { cfg.Save(); };
            lblRamVal.Text = FormatRamLabel(cfg.RamMb);
            ss.Children.Add(sldRam);

            // Java 25 row: txtJava (Height=34) strictly parallel to Auto-detect button (120x34)
            lblJavaTitle = new TextBlock
            {
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 13,
                Margin = new Thickness(0, 0, 0, 4),
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            ss.Children.Add(lblJavaTitle);

            Grid javaRow = new Grid { Margin = new Thickness(0, 0, 0, 10) };
            javaRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            javaRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            Border javaInputWrap = new Border
            {
                Height = 34,
                CornerRadius = new CornerRadius(8),
                Background = new SolidColorBrush(Color.FromArgb(190, 10, 15, 18)),
                BorderBrush = new SolidColorBrush(C_BORDER),
                BorderThickness = new Thickness(1)
            };
            txtJava = new TextBox
            {
                Text = cfg.JavaPath,
                Background = Brushes.Transparent,
                Foreground = new SolidColorBrush(C_TEXT),
                CaretBrush = Brushes.White,
                BorderThickness = new Thickness(0),
                Padding = new Thickness(10, 0, 10, 0),
                FontSize = 12.5,
                VerticalContentAlignment = VerticalAlignment.Center,
                HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden,
                ToolTip = cfg.JavaPath
            };
            txtJava.TextChanged += delegate
            {
                txtJava.ToolTip = txtJava.Text;
                cfg.JavaPath = txtJava.Text.Trim();
            };
            txtJava.LostFocus += delegate
            {
                cfg.JavaPath = txtJava.Text.Trim();
                cfg.Save();
            };
            javaInputWrap.Child = txtJava;
            Grid.SetColumn(javaInputWrap, 0);
            javaRow.Children.Add(javaInputWrap);

            btnAutoJava = MakeActionBtn("", C_CARD_SOFT, C_TEXT, 34);
            btnAutoJava.Width = 120;
            btnAutoJava.FontSize = 12.5;
            btnAutoJava.Padding = new Thickness(12, 0, 12, 0);
            btnAutoJava.Template = BuildRoundTemplate(8);
            btnAutoJava.Margin = new Thickness(10, 0, 0, 0);
            btnAutoJava.Click += delegate
            {
                string detected = GameLauncher.DetectJava25();
                txtJava.Text = detected;
                txtJava.ToolTip = detected;
                cfg.JavaPath = detected;
                cfg.Save();
                AppendLog("[Java] Detected: " + detected);
            };
            Grid.SetColumn(btnAutoJava, 1);
            javaRow.Children.Add(btnAutoJava);
            ss.Children.Add(javaRow);

            // Launcher Data & Settings Folder row (allows viewing, opening, or changing storage location)
            lblDataDirTitle = new TextBlock
            {
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 13,
                Margin = new Thickness(0, 0, 0, 4),
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            ss.Children.Add(lblDataDirTitle);

            Grid dataDirRow = new Grid { Margin = new Thickness(0, 0, 0, 10) };
            dataDirRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            dataDirRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            dataDirRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            Border dataDirWrap = new Border
            {
                Height = 34,
                CornerRadius = new CornerRadius(8),
                Background = new SolidColorBrush(Color.FromArgb(190, 10, 15, 18)),
                BorderBrush = new SolidColorBrush(C_BORDER),
                BorderThickness = new Thickness(1)
            };
            txtDataDir = new TextBox
            {
                Text = LauncherBootstrap.DataDir,
                IsReadOnly = true,
                Background = Brushes.Transparent,
                Foreground = new SolidColorBrush(C_MUTED),
                BorderThickness = new Thickness(0),
                Padding = new Thickness(10, 0, 10, 0),
                FontSize = 12,
                VerticalContentAlignment = VerticalAlignment.Center,
                HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden,
                ToolTip = LauncherBootstrap.DataDir
            };
            dataDirWrap.Child = txtDataDir;
            Grid.SetColumn(dataDirWrap, 0);
            dataDirRow.Children.Add(dataDirWrap);

            btnOpenDataDir = MakeActionBtn("", C_CARD_SOFT, C_TEXT, 34);
            btnOpenDataDir.Width = 94;
            btnOpenDataDir.FontSize = 12;
            btnOpenDataDir.Padding = new Thickness(8, 0, 8, 0);
            btnOpenDataDir.Template = BuildRoundTemplate(8);
            btnOpenDataDir.Margin = new Thickness(8, 0, 0, 0);
            btnOpenDataDir.Click += delegate
            {
                try
                {
                    string d = LauncherBootstrap.DataDir;
                    if (!Directory.Exists(d)) Directory.CreateDirectory(d);
                    Process.Start(new ProcessStartInfo { FileName = d, UseShellExecute = true });
                }
                catch { }
            };
            Grid.SetColumn(btnOpenDataDir, 1);
            dataDirRow.Children.Add(btnOpenDataDir);

            btnChangeDataDir = MakeActionBtn("", C_CARD_SOFT, C_TEXT, 34);
            btnChangeDataDir.Width = 112;
            btnChangeDataDir.FontSize = 12;
            btnChangeDataDir.Padding = new Thickness(8, 0, 8, 0);
            btnChangeDataDir.Template = BuildRoundTemplate(8);
            btnChangeDataDir.Margin = new Thickness(8, 0, 0, 0);
            btnChangeDataDir.Click += OnChangeDataDirClick;
            Grid.SetColumn(btnChangeDataDir, 2);
            dataDirRow.Children.Add(btnChangeDataDir);
            ss.Children.Add(dataDirRow);

            // Graphics API (Vulkan default!) + Multithreading Worker Pool row (powered by Rust hardware probe)
            Grid engineRow = new Grid { Margin = new Thickness(0, 0, 0, 10) };
            engineRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            engineRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(10) });
            engineRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            engineRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(10) });
            engineRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            engineRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            lblGfxTitle = new TextBlock
            {
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 12.5,
                VerticalAlignment = VerticalAlignment.Center
            };
            Grid.SetColumn(lblGfxTitle, 0);
            engineRow.Children.Add(lblGfxTitle);

            StackPanel gfxPills = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                VerticalAlignment = VerticalAlignment.Center
            };
            btnGfxVulkan = MakeActionBtn("Vulkan", C_CARD_SOFT, C_TEXT, 30);
            btnGfxVulkan.Width = 76;
            btnGfxVulkan.FontSize = 12;
            btnGfxVulkan.Padding = new Thickness(6, 0, 6, 0);
            btnGfxVulkan.Template = BuildRoundTemplate(7);
            btnGfxVulkan.Margin = new Thickness(0, 0, 6, 0);
            btnGfxVulkan.Click += delegate { SetGraphicsBackend("vulkan"); };
            gfxPills.Children.Add(btnGfxVulkan);

            btnGfxOpenGl = MakeActionBtn("OpenGL", C_CARD_SOFT, C_TEXT, 30);
            btnGfxOpenGl.Width = 76;
            btnGfxOpenGl.FontSize = 12;
            btnGfxOpenGl.Padding = new Thickness(6, 0, 6, 0);
            btnGfxOpenGl.Template = BuildRoundTemplate(7);
            btnGfxOpenGl.Margin = new Thickness(0, 0, 6, 0);
            btnGfxOpenGl.Click += delegate { SetGraphicsBackend("opengl"); };
            gfxPills.Children.Add(btnGfxOpenGl);

            btnGfxAuto = MakeActionBtn("Auto", C_CARD_SOFT, C_TEXT, 30);
            btnGfxAuto.Width = 64;
            btnGfxAuto.FontSize = 12;
            btnGfxAuto.Padding = new Thickness(6, 0, 6, 0);
            btnGfxAuto.Template = BuildRoundTemplate(7);
            btnGfxAuto.Click += delegate { SetGraphicsBackend("default"); };
            gfxPills.Children.Add(btnGfxAuto);

            Grid.SetColumn(gfxPills, 2);
            engineRow.Children.Add(gfxPills);

            gfxStatusBadge = new Border
            {
                Height = 26,
                CornerRadius = new CornerRadius(7),
                Padding = new Thickness(9, 0, 9, 0),
                BorderThickness = new Thickness(1),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Center
            };
            lblGfxStatus = new TextBlock
            {
                FontSize = 11,
                FontWeight = FontWeights.SemiBold,
                VerticalAlignment = VerticalAlignment.Center,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            gfxStatusBadge.Child = lblGfxStatus;
            Grid.SetColumn(gfxStatusBadge, 4);
            engineRow.Children.Add(gfxStatusBadge);

            StackPanel threadsBox = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                VerticalAlignment = VerticalAlignment.Center
            };
            lblThreadsVal = new TextBlock
            {
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 12,
                VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(0, 0, 8, 0)
            };
            threadsBox.Children.Add(lblThreadsVal);

            btnThreadsCycle = MakeActionBtn("", C_CARD_SOFT, C_TEXT, 30);
            btnThreadsCycle.MinWidth = 104;
            btnThreadsCycle.FontSize = 11.5;
            btnThreadsCycle.Padding = new Thickness(10, 0, 10, 0);
            btnThreadsCycle.Template = BuildRoundTemplate(7);
            btnThreadsCycle.Click += delegate { CycleWorkerThreads(); };
            threadsBox.Children.Add(btnThreadsCycle);

            Grid.SetColumn(threadsBox, 5);
            engineRow.Children.Add(threadsBox);
            ss.Children.Add(engineRow);

            // Checkboxes: uniform FontSize=13, VerticalContentAlignment=Center, compact spacing
            chkAutoJoin = new CheckBox
            {
                IsChecked = cfg.AutoJoinPepeland,
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 13,
                VerticalContentAlignment = VerticalAlignment.Center,
                Margin = new Thickness(0, 0, 0, 7),
                Cursor = Cursors.Hand
            };
            chkAutoJoin.Click += delegate
            {
                cfg.AutoJoinPepeland = (chkAutoJoin.IsChecked == true);
                cfg.Save();
            };
            ss.Children.Add(chkAutoJoin);

            chkLocalMode = new CheckBox
            {
                IsChecked = cfg.LocalMode,
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 13,
                VerticalContentAlignment = VerticalAlignment.Center,
                Cursor = Cursors.Hand
            };
            chkLocalMode.Click += delegate
            {
                cfg.LocalMode = (chkLocalMode.IsChecked == true);
                cfg.Save();
                localNickRow.Visibility = cfg.LocalMode ? Visibility.Visible : Visibility.Collapsed;
                ApplyStrings();
                RefreshAccountUi();
            };
            ss.Children.Add(chkLocalMode);

            // Inline local test nickname row (visible only when LocalMode is enabled)
            localNickRow = new Grid
            {
                Margin = new Thickness(0, 8, 0, 0),
                Visibility = cfg.LocalMode ? Visibility.Visible : Visibility.Collapsed
            };
            localNickRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            localNickRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(12) });
            localNickRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(220) });

            lblLocalNick = new TextBlock
            {
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 12.5,
                VerticalAlignment = VerticalAlignment.Center,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            Grid.SetColumn(lblLocalNick, 0);
            localNickRow.Children.Add(lblLocalNick);

            Border nickInputWrap = new Border
            {
                Height = 32,
                Width = 220,
                CornerRadius = new CornerRadius(8),
                Background = new SolidColorBrush(Color.FromArgb(190, 10, 15, 18)),
                BorderBrush = new SolidColorBrush(C_BORDER),
                BorderThickness = new Thickness(1)
            };
            txtLocalNick = new TextBox
            {
                Text = cfg.LocalUsername,
                Background = Brushes.Transparent,
                Foreground = new SolidColorBrush(C_TEXT),
                CaretBrush = Brushes.White,
                BorderThickness = new Thickness(0),
                Padding = new Thickness(10, 0, 10, 0),
                FontSize = 12.5,
                MaxLength = 16,
                VerticalContentAlignment = VerticalAlignment.Center,
                HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden
            };
            txtLocalNick.LostFocus += delegate { CommitLocalNick(); };
            txtLocalNick.KeyDown += delegate(object s, KeyEventArgs ev)
            {
                if (ev.Key == Key.Enter)
                {
                    CommitLocalNick();
                }
            };
            nickInputWrap.Child = txtLocalNick;
            Grid.SetColumn(nickInputWrap, 2);
            localNickRow.Children.Add(nickInputWrap);
            ss.Children.Add(localNickRow);

            setCard.Child = ss;
            Grid.SetRow(setCard, 2);
            g.Children.Add(setCard);

            // 3. Launch Logs Card (Row 4 = 1*, MinHeight=140, expands smoothly in fullscreen!)
            Border logCard = MakeCard(new Thickness(20, 14, 20, 14));
            Grid lg = new Grid();
            lg.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            lg.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

            DockPanel logHdrRow = new DockPanel { Margin = new Thickness(0, 0, 0, 8) };
            btnStopInLogs = MakeActionBtn("", C_ERR, Colors.White, 28);
            btnStopInLogs.Width = 104;
            btnStopInLogs.FontSize = 12;
            btnStopInLogs.FontWeight = FontWeights.Bold;
            btnStopInLogs.Visibility = Visibility.Collapsed;
            btnStopInLogs.Click += delegate { StopRunningGame(); };
            DockPanel.SetDock(btnStopInLogs, Dock.Right);
            logHdrRow.Children.Add(btnStopInLogs);

            lblLogsHdr = MakeSectionHdr("");
            lblLogsHdr.VerticalAlignment = VerticalAlignment.Center;
            logHdrRow.Children.Add(lblLogsHdr);
            Grid.SetRow(logHdrRow, 0);
            lg.Children.Add(logHdrRow);

            Border logBoxWrap = new Border
            {
                CornerRadius = new CornerRadius(8),
                Background = new SolidColorBrush(Color.FromArgb(165, 7, 11, 14)),
                BorderBrush = new SolidColorBrush(Color.FromArgb(55, 148, 179, 170)),
                BorderThickness = new Thickness(1)
            };
            txtLog = new TextBox
            {
                IsReadOnly = true,
                Background = Brushes.Transparent,
                Foreground = new SolidColorBrush(Color.FromRgb(167, 243, 208)),
                CaretBrush = Brushes.White,
                BorderThickness = new Thickness(0),
                Padding = new Thickness(10, 8, 10, 8),
                FontFamily = new FontFamily("Consolas"),
                FontSize = 11.5,
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
                TextWrapping = TextWrapping.Wrap
            };
            logBoxWrap.Child = txtLog;
            Grid.SetRow(logBoxWrap, 1);
            lg.Children.Add(logBoxWrap);

            logCard.Child = lg;
            Grid.SetRow(logCard, 4);
            g.Children.Add(logCard);

            return g;
        }

        private void SetGraphicsBackend(string backend)
        {
            string norm = GameLauncher.NormalizeGraphicsBackend(backend);
            cfg.GraphicsBackend = norm;
            cfg.Save();
            RefreshEngineControlsUi();
            AppendLog("[Engine] Graphics backend set to: " + norm.ToUpperInvariant());
        }

        private void CycleWorkerThreads()
        {
            NativeCore.HardwareInfo hw = NativeCore.GetHardwareInfo();
            int maxW = Math.Max(2, Math.Min(12, (int)hw.LogicalCores));
            int[] presets = new int[] { 0, 2, 4, 6, 8, 12 };
            int next = 0;
            for (int i = 0; i < presets.Length; i++)
            {
                if (presets[i] == cfg.WorkerThreads)
                {
                    for (int step = 1; step <= presets.Length; step++)
                    {
                        int cand = presets[(i + step) % presets.Length];
                        if (cand == 0 || cand <= maxW)
                        {
                            next = cand;
                            break;
                        }
                    }
                    break;
                }
            }
            cfg.WorkerThreads = next;
            cfg.Save();
            RefreshEngineControlsUi();
            AppendLog("[Engine] Worker threads: " + (next == 0 ? ("Auto (" + GameLauncher.ResolveWorkerThreads(cfg, hw) + ")") : next.ToString()));
        }

        private void RefreshEngineControlsUi()
        {
            if (btnGfxVulkan == null || cfg == null) return;
            string active = GameLauncher.NormalizeGraphicsBackend(cfg.GraphicsBackend);
            StyleEnginePill(btnGfxVulkan, active == "vulkan");
            StyleEnginePill(btnGfxOpenGl, active == "opengl");
            StyleEnginePill(btnGfxAuto, active == "default");

            NativeCore.HardwareInfo hw = NativeCore.GetHardwareInfo();
            NativeCore.VulkanGpuInfo gpu = NativeCore.ProbeVulkanGpu();
            if (gfxStatusBadge != null && lblGfxStatus != null)
            {
                if (gpu.Available)
                {
                    bool vkModern = (gpu.ApiMajor > 1) || (gpu.ApiMajor == 1 && gpu.ApiMinor >= 2);
                    Color c = vkModern ? C_EMERALD : C_WARN;
                    string shortGpu = string.IsNullOrEmpty(gpu.Name) ? "" : gpu.Name;
                    if (shortGpu.StartsWith("NVIDIA ", StringComparison.OrdinalIgnoreCase))
                    {
                        shortGpu = shortGpu.Substring(7);
                    }
                    else if (shortGpu.StartsWith("AMD ", StringComparison.OrdinalIgnoreCase))
                    {
                        shortGpu = shortGpu.Substring(4);
                    }
                    string vramBadge = gpu.VramMb >= 512
                        ? (" (" + Math.Max(1, (int)Math.Round(gpu.VramMb / 1024.0)) + Lang.T(" ГБ)", " GB)"))
                        : "";
                    if (vkModern)
                    {
                        lblGfxStatus.Text = string.IsNullOrEmpty(shortGpu)
                            ? ("Vulkan " + gpu.ApiMajor + "." + gpu.ApiMinor + " ✓")
                            : ("Vulkan " + gpu.ApiMajor + "." + gpu.ApiMinor + " • " + shortGpu + vramBadge + " ✓");
                        gfxStatusBadge.ToolTip = "Vulkan " + gpu.ApiMajor + "." + gpu.ApiMinor + "." + gpu.ApiPatch
                            + (string.IsNullOrEmpty(gpu.Name) ? "" : (" • " + gpu.Name + " (" + gpu.VramMb + " MB VRAM)"))
                            + "\n" + Lang.T("Подключено через Rust v" + NativeCore.VersionString + " + Horizon Java 25 FFM Agent", "Detected via Rust v" + NativeCore.VersionString + " + Horizon Java 25 FFM Agent");
                    }
                    else
                    {
                        lblGfxStatus.Text = "Vulkan " + gpu.ApiMajor + "." + gpu.ApiMinor + " • "
                            + (string.IsNullOrEmpty(shortGpu) ? Lang.T("обновите драйвер", "update driver") : (shortGpu + Lang.T(" (обн. драйвер)", " (old driver)")));
                        gfxStatusBadge.ToolTip = "Vulkan " + gpu.ApiMajor + "." + gpu.ApiMinor + "." + gpu.ApiPatch
                            + (string.IsNullOrEmpty(gpu.Name) ? "" : (" • " + gpu.Name + " (" + gpu.VramMb + " MB VRAM)"))
                            + "\n" + Lang.T(
                                "Для нативного Vulkan в Minecraft 26.3 требуется драйвер с Vulkan 1.2+. Обновите драйвер видеокарты (до обновления игра автоматически запустится на OpenGL).",
                                "Minecraft 26.3 native Vulkan requires Vulkan 1.2+. Update your GPU driver (until updated, the game falls back to OpenGL automatically)."
                            );
                    }
                    lblGfxStatus.Foreground = new SolidColorBrush(c);
                    gfxStatusBadge.Background = new SolidColorBrush(Color.FromArgb(40, c.R, c.G, c.B));
                    gfxStatusBadge.BorderBrush = new SolidColorBrush(Color.FromArgb(130, c.R, c.G, c.B));
                }
                else
                {
                    Color c = C_WARN;
                    lblGfxStatus.Text = Lang.T("Vulkan не найден (CPU/драйвер)", "Vulkan driver not found");
                    lblGfxStatus.Foreground = new SolidColorBrush(c);
                    gfxStatusBadge.Background = new SolidColorBrush(Color.FromArgb(40, c.R, c.G, c.B));
                    gfxStatusBadge.BorderBrush = new SolidColorBrush(Color.FromArgb(130, c.R, c.G, c.B));
                    gfxStatusBadge.ToolTip = Lang.T("Если игра не запустится на Vulkan, переключитесь на OpenGL", "If game fails on Vulkan, switch to OpenGL");
                }
            }

            if (btnThreadsCycle != null)
            {
                int resolved = GameLauncher.ResolveWorkerThreads(cfg, hw);
                btnThreadsCycle.Content = (cfg.WorkerThreads == 0)
                    ? (Lang.T("Авто (", "Auto (") + resolved + " / " + hw.LogicalCores + ")")
                    : (resolved + Lang.T(" потоков", " threads"));
            }
        }

        private static void StyleEnginePill(Button btn, bool active)
        {
            if (btn == null) return;
            if (active)
            {
                btn.Background = new SolidColorBrush(C_EMERALD);
                btn.Foreground = new SolidColorBrush(C_EMERALD_FG);
                btn.BorderBrush = new SolidColorBrush(C_EMERALD);
                btn.FontWeight = FontWeights.Bold;
            }
            else
            {
                btn.Background = new SolidColorBrush(C_CARD_SOFT);
                btn.Foreground = new SolidColorBrush(C_TEXT);
                btn.BorderBrush = new SolidColorBrush(Color.FromArgb(60, 255, 255, 255));
                btn.FontWeight = FontWeights.SemiBold;
            }
        }

        private void CommitLocalNick()
        {
            if (txtLocalNick == null) return;
            string raw = txtLocalNick.Text.Trim();
            StringBuilder clean = new StringBuilder(16);
            for (int i = 0; i < raw.Length && clean.Length < 16; i++)
            {
                char ch = raw[i];
                if ((ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || (ch >= '0' && ch <= '9') || ch == '_')
                {
                    clean.Append(ch);
                }
            }
            string nick = clean.ToString();
            if (nick.Length < 3) nick = "PPLPlayer";
            if (txtLocalNick.Text != nick) txtLocalNick.Text = nick;
            if (!string.Equals(cfg.LocalUsername, nick, StringComparison.Ordinal))
            {
                cfg.LocalUsername = nick;
                cfg.Save();
            }
            RefreshAccountUi();
        }

        private void CommitSettingsInputs()
        {
            if (cfg == null) return;
            bool changed = false;
            if (txtJava != null)
            {
                string j = txtJava.Text.Trim();
                if (!string.Equals(cfg.JavaPath, j, StringComparison.Ordinal))
                {
                    cfg.JavaPath = j;
                    changed = true;
                }
            }
            if (cfg.LocalMode)
            {
                CommitLocalNick();
            }
            if (changed)
            {
                cfg.Save();
            }
        }

        private static string FormatRamLabel(int ramMb)
        {
            return (ramMb / 1024.0).ToString("0.0") + " GB (" + ramMb + " MB)";
        }

        private void SwitchTab(string tab)
        {
            if (activeTab == "settings")
            {
                CommitSettingsInputs();
            }
            activeTab = NormalizeTabKey(tab);

            SetTabState("play", viewPlay, btnTabPlay, ulTabPlay);
            SetTabState("wardrobe", viewWardrobe, btnTabWardrobe, ulTabWardrobe);
            SetTabState("shots", viewShots, btnTabShots, ulTabShots);
            SetTabState("schematics", viewSchematics, btnTabSchematics, ulTabSchematics);
            SetTabState("advent", viewAdvent, btnTabAdvent, ulTabAdvent);
            SetTabState("settings", viewSettings, btnTabSettings, ulTabSettings);

            if (hubViews != null && activeTab != "play" && activeTab != "settings")
            {
                hubViews.RefreshTab(activeTab);
            }
        }

        private void SetTabState(string key, Grid view, Button btn, Border ul)
        {
            bool active = (activeTab == key);
            if (view != null) view.Visibility = active ? Visibility.Visible : Visibility.Collapsed;
            if (btn != null) btn.Foreground = new SolidColorBrush(active ? C_TEXT : C_MUTED);
            if (ul != null) ul.Visibility = active ? Visibility.Visible : Visibility.Hidden;
        }

        private void ApplyStrings()
        {
            Title = Lang.WindowTitle;
            btnTabPlay.Content = Lang.TabPlay;
            btnTabWardrobe.Content = Lang.TabWardrobe;
            btnTabShots.Content = Lang.TabShots;
            btnTabSchematics.Content = Lang.TabSchematics;
            btnTabAdvent.Content = Lang.TabAdvent;
            btnTabSettings.Content = Lang.TabSettings;
            btnLang.Content = Lang.IsRu ? "RU" : "EN";
            if (hubViews != null) hubViews.ApplyStrings();

            if (!packCompleteCacheValid)
            {
                cachedMrpackPath = PackInstaller.FindMrpackPath();
                cachedPackVersion = PackInstaller.ReadPackVersion(cachedMrpackPath);
                cachedPackComplete = !string.IsNullOrEmpty(cachedMrpackPath) && PackInstaller.IsInstanceComplete(cachedMrpackPath);
                packCompleteCacheValid = true;
            }
            string mrp = cachedMrpackPath;
            string ver = cachedPackVersion;
            bool packComplete = cachedPackComplete;
            bool packReady = packComplete && !string.IsNullOrEmpty(cfg.InstalledVersion) && (string.IsNullOrEmpty(ver) || cfg.InstalledVersion == ver);
            bool packUpdateAvail = packComplete && !string.IsNullOrEmpty(cfg.InstalledVersion) && !string.IsNullOrEmpty(ver) && cfg.InstalledVersion != ver;

            lblHeroTitle.Text = "PPL Client • 26.3";
            if (lblAccountHdr != null) lblAccountHdr.Text = Lang.AccountHeader;
            if (lblStageHint != null) lblStageHint.Text = Lang.T("Тяни скин мышкой • 3D физика", "Drag skin to spin • 3D physics");
            if (packReady)
            {
                lblHeroSub.Text = Lang.T("Готов к запуску • ", "Ready to launch • ") + cfg.InstalledVersion;
                lblHeroSub.Foreground = new SolidColorBrush(Color.FromRgb(187, 247, 208));
            }
            else if (packUpdateAvail)
            {
                lblHeroSub.Text = Lang.T("Доступно обновление в Настройках • ", "Update available in Settings • ") + ver;
                lblHeroSub.Foreground = new SolidColorBrush(C_WARN);
            }
            else
            {
                lblHeroSub.Text = Lang.T("Требуется установка в Настройках", "Install required in Settings");
                lblHeroSub.Foreground = new SolidColorBrush(C_WARN);
            }
            lblHeroSub.ToolTip = lblHeroSub.Text;

            lblPackHdr.Text = Lang.T("СБОРКА PPL", "PPL MODPACK");
            string installState = (packComplete && !string.IsNullOrEmpty(cfg.InstalledVersion))
                ? (Lang.T("установлен ", "installed ") + cfg.InstalledVersion)
                : Lang.T("требуется установка", "install required");
            string packVerText = Lang.T("Пакет: ", "Pack: ")
                + (string.IsNullOrEmpty(ver) ? Lang.T("не найден", "not found") : ver)
                + "  •  " + installState;
            lblPackVer.Text = packVerText;
            lblPackVer.ToolTip = packVerText;
            btnInstallPack.Content = Lang.PackInstall;

            if (!isBusy)
            {
                if (packReady)
                {
                    progressBar.Value = 100;
                    SetProgressText(Lang.T("Сборка готова • ", "Pack ready • ") + cfg.InstalledVersion);
                }
                else if (packUpdateAvail)
                {
                    progressBar.Value = 0;
                    SetProgressText(Lang.T("Доступно обновление до ", "Update available to ") + ver);
                }
                else
                {
                    progressBar.Value = 0;
                    SetProgressText(Lang.T("Нажмите «Установить / Обновить» перед запуском", "Click 'Install / Update' before launching"));
                }
            }

            btnCheckPass.Content = Lang.CheckPass;
            btnOpenCabinet.Content = Lang.OpenCabinet;
            lblDeviceHint.Text = Lang.DeviceCodeHint;
            lblDeviceHint.ToolTip = Lang.DeviceCodeHint;
            btnCopyCode.Content = Lang.CopyCode;
            btnOpenDeviceUri.Content = Lang.OpenLink;
            btnCancelLogin.Content = Lang.CancelLogin;
            if (btnStopInLogs != null) btnStopInLogs.Content = Lang.StopCompactBtn;
            UpdateGameRunningUi();

            lblSettingsHdr.Text = Lang.SettingsHeader;
            lblRamTitle.Text = Lang.RamLabel;
            lblJavaTitle.Text = Lang.JavaLabel;
            btnAutoJava.Content = Lang.AutoDetect;
            if (lblDataDirTitle != null) lblDataDirTitle.Text = Lang.T("Папка данных и настроек лаунчера", "Launcher data & settings folder");
            if (txtDataDir != null)
            {
                txtDataDir.Text = LauncherBootstrap.DataDir;
                txtDataDir.ToolTip = LauncherBootstrap.DataDir;
            }
            if (btnOpenDataDir != null) btnOpenDataDir.Content = Lang.T("Открыть", "Open");
            if (btnChangeDataDir != null) btnChangeDataDir.Content = Lang.T("Изменить...", "Change...");
            if (lblGfxTitle != null) lblGfxTitle.Text = Lang.T("Графика:", "Graphics:");
            if (btnGfxAuto != null) btnGfxAuto.Content = Lang.T("Авто", "Auto");
            if (lblThreadsVal != null) lblThreadsVal.Text = Lang.T("Воркеры:", "Workers:");
            RefreshEngineControlsUi();
            chkAutoJoin.Content = Lang.AutoJoinLabel;
            chkLocalMode.Content = Lang.LocalModeLabel;
            lblLocalNick.Text = Lang.LocalNickLabel;
            lblLogsHdr.Text = Lang.LogsHeader;
            UpdateHolidayVisuals();
        }

        private void StartHolidayTimer()
        {
            if (holidayTimer != null) return;
            holidayTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
            holidayTimer.Tick += delegate
            {
                UpdateHolidayVisuals();
            };
            holidayTimer.Start();
        }

        private void UpdateHolidayVisuals()
        {
            int year = HolidayClock.DisplayYear;
            bool ny = HolidayClock.IsNewYearCelebration;
            int nyMode = ny ? 1 : 0;
            bool styleChanged = (nyMode != lastHolidayNyMode);
            lastHolidayNyMode = nyMode;

            if (lblHolidayBigYear != null)
            {
                string yearText = year.ToString();
                if (lblHolidayBigYear.Text != yearText) lblHolidayBigYear.Text = yearText;
                if (styleChanged)
                {
                    lblHolidayBigYear.Foreground = ny ? BrushGold : BrushTextFrozen;
                    lblHolidayBigYear.Effect = ny ? EffectYearGold : EffectYearEmerald;
                }
            }

            if (holidayCard != null && styleChanged)
            {
                holidayCard.BorderBrush = ny ? BrushGoldBorder : BrushNormalBorder;
            }

            if (lblHolidayTag != null)
            {
                lblHolidayTag.Text = ny
                    ? Lang.T("С НОВЫМ ГОДОМ!", "HAPPY NEW YEAR!")
                    : Lang.T("ПЕПЕЛЕНД • НОВЫЙ ГОД", "PEPELAND • NEW YEAR");
                if (styleChanged)
                {
                    lblHolidayTag.Foreground = ny ? BrushGoldTag : BrushMutedFrozen;
                }
            }

            if (lblHolidayCountdown != null)
            {
                if (ny)
                {
                    lblHolidayCountdown.Text = Lang.T(
                        "С Новым " + year + " годом!\nАдвент открыт до 10 янв",
                        "Happy New Year " + year + "!\nAdvent open until Jan 10"
                    );
                }
                else
                {
                    string rem = HolidayClock.FormatCountdown(HolidayClock.TimeUntilNewYear, Lang.IsRu);
                    lblHolidayCountdown.Text = Lang.T(
                        "До " + HolidayClock.NextYearTarget + ": " + rem,
                        "Until " + HolidayClock.NextYearTarget + ": " + rem
                    );
                }
                if (styleChanged)
                {
                    lblHolidayCountdown.Foreground = ny ? BrushGoldSoft : BrushMintFrozen;
                }
            }

            if (fireworksOverlay != null)
            {
                fireworksOverlay.SetActive(ny);
            }

            if (hubViews != null)
            {
                hubViews.TickHolidayClock();
            }
        }

        private void SetPassDetail(string text)
        {
            lblPassDetail.Text = text ?? "";
            lblPassDetail.ToolTip = string.IsNullOrEmpty(text) ? null : text;
        }

        private void SetProgressText(string text)
        {
            lblProgressText.Text = text ?? "";
            lblProgressText.ToolTip = string.IsNullOrEmpty(text) ? null : text;
        }

        private void RefreshAccountUi()
        {
            if (cfg.LocalMode)
            {
                lblAccountName.Text = cfg.LocalUsername + " (Local)";
                SetBadge(Lang.T("Локальный режим", "Local Mode"), C_WARN);
                SetPassDetail(Lang.T("Для входа на PepeLand нужен аккаунт Microsoft с лицензией Java.", "Microsoft account with Java license required for PepeLand."));
                StyleSignInButton(true);
                btnSignIn.Content = Lang.SignInMs;
                SyncAvatarSkin();
                return;
            }
            if (account != null && !string.IsNullOrEmpty(account.Username))
            {
                lblAccountName.Text = account.Username;
                if (account.HasJavaLicense)
                    SetBadge(Lang.T("Лицензия Java ✓", "Java License ✓"), C_EMERALD);
                else
                    SetBadge(Lang.T("Нет лицензии Java", "No Java License"), C_ERR);
                SetPassDetail(Lang.PassShortNote);
                StyleSignInButton(false);
                btnSignIn.Content = Lang.SignOut;
            }
            else
            {
                lblAccountName.Text = Lang.NotLoggedIn;
                SetBadge(Lang.T("Ожидается вход", "Sign-in required"), C_WARN);
                SetPassDetail(Lang.PassShortNote);
                StyleSignInButton(true);
                btnSignIn.Content = Lang.SignInMs;
            }
            SyncAvatarSkin();
        }

        private void StyleSignInButton(bool primary)
        {
            if (primary)
            {
                btnSignIn.Background = new SolidColorBrush(C_EMERALD);
                btnSignIn.Foreground = new SolidColorBrush(C_EMERALD_FG);
                btnSignIn.FontWeight = FontWeights.Bold;
            }
            else
            {
                btnSignIn.Background = new SolidColorBrush(C_CARD_SOFT);
                btnSignIn.Foreground = new SolidColorBrush(C_TEXT);
                btnSignIn.FontWeight = FontWeights.SemiBold;
            }
        }

        private void SetBadge(string text, Color c)
        {
            lblPassBadge.Text = text;
            lblPassBadge.ToolTip = text;
            lblPassBadge.Foreground = new SolidColorBrush(c);
            passBadgeBox.Background = new SolidColorBrush(Color.FromArgb(45, c.R, c.G, c.B));
            passBadgeBox.BorderBrush = new SolidColorBrush(Color.FromArgb(140, c.R, c.G, c.B));
        }

        private async Task RefreshPingAsync()
        {
            lblOnlinePill.Text = "...";
            lastPing = await PepelandChecker.PingAsync();
            UpdateOnlinePill(true);
        }

        private void UpdateOnlinePill(bool logToConsole)
        {
            if (lastPing == null) return;
            if (lastPing.Online)
            {
                dotOnline.Fill = new SolidColorBrush(C_EMERALD);
                lblOnlinePill.Text = lastPing.PlayersOnline + Lang.T(" онлайн", " online");
                lblOnlinePill.Foreground = new SolidColorBrush(Color.FromRgb(187, 247, 208));
                onlineChip.ToolTip = "ru.play.pepeland.net • " + lastPing.PingMs + " ms";
                if (logToConsole)
                {
                    AppendLog("[Ping] PepeLand online: " + lastPing.PlayersOnline + " (" + lastPing.PingMs + " ms)");
                }
            }
            else
            {
                dotOnline.Fill = new SolidColorBrush(C_ERR);
                lblOnlinePill.Text = Lang.T("офлайн", "offline");
                lblOnlinePill.Foreground = new SolidColorBrush(Color.FromRgb(254, 202, 202));
                onlineChip.ToolTip = string.IsNullOrEmpty(lastPing.Error) ? "ru.play.pepeland.net" : lastPing.Error;
                if (logToConsole)
                {
                    AppendLog("[Ping] Offline: " + lastPing.Error);
                }
            }
        }

        private void OnCancelLoginClick(object sender, RoutedEventArgs e)
        {
            if (authCts != null)
            {
                CancelActiveAuth();
            }
            else
            {
                deviceBanner.Visibility = Visibility.Collapsed;
                lblPassDetail.Visibility = Visibility.Visible;
                RefreshAccountUi();
            }
        }

        private async void OnSignInClick(object sender, RoutedEventArgs e)
        {
            if (isBusy || isCheckingPass) return;
            if (account != null && !cfg.LocalMode)
            {
                MicrosoftAuth.SignOut();
                account = null;
                deviceBanner.Visibility = Visibility.Collapsed;
                lblPassDetail.Visibility = Visibility.Visible;
                RefreshAccountUi();
                AppendLog("[Auth] Signed out.");
                return;
            }
            isBusy = true;
            btnSignIn.IsEnabled = false;
            btnCheckPass.IsEnabled = false;
            btnInstallPack.IsEnabled = false;
            btnPlay.IsEnabled = false;

            CancellationTokenSource cts = new CancellationTokenSource();
            authCts = cts;

            try
            {
                if (cfg.LocalMode)
                {
                    cfg.LocalMode = false;
                    chkLocalMode.IsChecked = false;
                    localNickRow.Visibility = Visibility.Collapsed;
                    cfg.Save();
                    ApplyStrings();
                }

                AppendLog("[Auth] Requesting Microsoft device code...");
                DeviceCodeInfo dc = await MicrosoftAuth.RequestDeviceCodeAsync(cfg.MicrosoftClientId);
                cts.Token.ThrowIfCancellationRequested();

                currentDeviceCode = dc.UserCode;
                currentVerifyUri = dc.VerificationUri;
                try { Clipboard.SetText(dc.UserCode); } catch { }

                lblDeviceCode.Text = dc.UserCode;
                lblPassDetail.Visibility = Visibility.Collapsed;
                deviceBanner.Visibility = Visibility.Visible;
                SetBadge(Lang.T("Введите код на сайте", "Enter code in browser"), C_WARN);
                OpenUrl(dc.VerificationUri);

                account = await MicrosoftAuth.PollDeviceCodeAsync(cfg.MicrosoftClientId, dc, cts.Token);
                deviceBanner.Visibility = Visibility.Collapsed;
                lblPassDetail.Visibility = Visibility.Visible;

                cfg.LastAccountName = account.Username;
                cfg.LastAccountUuid = account.Uuid;
                cfg.Save();
                RefreshAccountUi();
                AppendLog("[Auth] Signed in as " + account.Username + " (license=" + account.HasJavaLicense + ")");
                await RunPassCheckAsync();
            }
            catch (OperationCanceledException)
            {
                deviceBanner.Visibility = Visibility.Collapsed;
                lblPassDetail.Visibility = Visibility.Visible;
                RefreshAccountUi();
                AppendLog("[Auth] Sign-in cancelled.");
            }
            catch (Exception ex)
            {
                deviceBanner.Visibility = Visibility.Collapsed;
                lblPassDetail.Visibility = Visibility.Visible;
                AppendLog("[Auth] Error: " + ex.Message);
                SetBadge(Lang.T("Ошибка входа", "Sign-in error"), C_ERR);
                SetPassDetail(ex.Message);
            }
            finally
            {
                authCts = null;
                try { cts.Dispose(); } catch { }
                btnSignIn.IsEnabled = true;
                btnCheckPass.IsEnabled = true;
                btnInstallPack.IsEnabled = !isGameRunning;
                isBusy = false;
                UpdateGameRunningUi();
            }
        }

        private async void OnCheckPassClick(object sender, RoutedEventArgs e)
        {
            if (isBusy || isCheckingPass) return;
            await RunPassCheckAsync();
        }

        private async Task RunPassCheckAsync()
        {
            if (isCheckingPass) return;
            isCheckingPass = true;
            if (btnCheckPass != null) btnCheckPass.IsEnabled = false;
            try
            {
                if (lastPing == null || !lastPing.Online) await RefreshPingAsync();
                PassCheckResult res = await PepelandChecker.VerifyPassAsync(account, lastPing);
                Color c = C_WARN;
                if (res.State == PassState.LicenseVerifiedCheckCabinet) c = C_EMERALD;
                else if (res.State == PassState.NoLicense || res.State == PassState.RejectedByServer || res.State == PassState.ServerOffline) c = C_ERR;
                deviceBanner.Visibility = Visibility.Collapsed;
                lblPassDetail.Visibility = Visibility.Visible;
                SetBadge(res.Title, c);
                SetPassDetail(res.Detail);
                AppendLog("[Pass] " + res.State + ": " + res.Title);
            }
            finally
            {
                isCheckingPass = false;
                if (btnCheckPass != null && !isBusy) btnCheckPass.IsEnabled = true;
            }
        }

        private async void OnInstallPackClick(object sender, RoutedEventArgs e)
        {
            if (isBusy) return;
            if (isGameRunning)
            {
                ShowToast(Lang.T("Сначала остановите запущенную игру", "Stop the running game first"));
                return;
            }
            isBusy = true;
            btnInstallPack.IsEnabled = false;
            btnSignIn.IsEnabled = false;
            btnPlay.IsEnabled = false;
            try
            {
                string ver = await PackInstaller.InstallOrUpdateAsync(
                    delegate(int pct, string msg)
                    {
                        Dispatcher.BeginInvoke(new Action(delegate
                        {
                            progressBar.Value = pct;
                            SetProgressText(pct + "%  •  " + msg);
                        }));
                    },
                    AppendLog
                );
                cfg.InstalledVersion = ver;
                cfg.Save();

                if (RuntimeProvisioner.NeedsRuntimeProvision(cfg))
                {
                    await RuntimeProvisioner.EnsureRuntimeReadyAsync(
                        cfg,
                        delegate(int pct, string msg)
                        {
                            Dispatcher.BeginInvoke(new Action(delegate
                            {
                                progressBar.Value = pct;
                                SetProgressText(pct + "%  •  " + msg);
                            }));
                        },
                        AppendLog
                    );
                    if (txtJava != null && !string.IsNullOrWhiteSpace(cfg.JavaPath))
                    {
                        txtJava.Text = cfg.JavaPath;
                        txtJava.ToolTip = cfg.JavaPath;
                    }
                }

                packCompleteCacheValid = false;
                isBusy = false;
                ApplyStrings();
                SetProgressText(Lang.T("Готово • ", "Ready • ") + ver);
            }
            catch (Exception ex)
            {
                packCompleteCacheValid = false;
                AppendLog("[Pack] Error: " + ex.Message);
                SetProgressText(Lang.T("Ошибка: ", "Error: ") + ex.Message);
            }
            finally
            {
                isBusy = false;
                btnInstallPack.IsEnabled = !isGameRunning;
                btnSignIn.IsEnabled = true;
                UpdateGameRunningUi();
            }
        }

        private void UpdateGameRunningUi()
        {
            if (btnPlay == null) return;
            if (isGameRunning)
            {
                btnPlay.Content = Lang.StopBtn;
                btnPlay.Background = new SolidColorBrush(C_ERR);
                btnPlay.Foreground = Brushes.White;
                btnPlay.BorderBrush = new SolidColorBrush(Color.FromArgb(160, 254, 202, 202));
                btnPlay.Effect = EffectStopRed;
                btnPlay.IsEnabled = true;
                if (btnInstallPack != null) btnInstallPack.IsEnabled = false;
                if (btnStopInLogs != null)
                {
                    btnStopInLogs.Content = Lang.StopCompactBtn;
                    btnStopInLogs.Visibility = Visibility.Visible;
                    btnStopInLogs.IsEnabled = true;
                }
            }
            else
            {
                btnPlay.Content = cfg.LocalMode ? Lang.PlayOfflineBtn : Lang.PlayBtn;
                btnPlay.Background = new SolidColorBrush(C_EMERALD);
                btnPlay.Foreground = new SolidColorBrush(C_EMERALD_FG);
                btnPlay.BorderBrush = new SolidColorBrush(Color.FromArgb(145, 167, 243, 208));
                btnPlay.Effect = EffectPlayEmerald;
                btnPlay.IsEnabled = !isBusy;
                if (btnInstallPack != null) btnInstallPack.IsEnabled = !isBusy;
                if (btnStopInLogs != null)
                {
                    btnStopInLogs.Visibility = Visibility.Collapsed;
                }
            }
        }

        private void StopRunningGame()
        {
            Process proc = activeGameProc;
            activeGameProc = null;
            isGameRunning = false;
            if (proc != null)
            {
                try
                {
                    if (!proc.HasExited)
                    {
                        int pid = proc.Id;
                        proc.Kill();
                        AppendLog("[Launch] " + Lang.T("Игра остановлена пользователем (PID=", "Game stopped by user (PID=") + pid + ")");
                    }
                }
                catch (Exception ex)
                {
                    AppendLog("[Launch] Stop error: " + ex.Message);
                }
                finally
                {
                    try { proc.Dispose(); } catch { }
                }
            }
            UpdateGameRunningUi();
        }

        private async void OnPlayClick(object sender, RoutedEventArgs e)
        {
            if (isGameRunning)
            {
                StopRunningGame();
                return;
            }
            if (isBusy) return;
            if (!cfg.LocalMode && (account == null || !account.HasJavaLicense))
            {
                SetBadge(Lang.T("Сначала войдите", "Sign in first"), C_WARN);
                SetPassDetail(Lang.T("Нажмите «Войти через Microsoft» или включите локальный режим в «Настройках».", "Click 'Sign in with Microsoft' or enable Local mode in 'Settings'."));
                return;
            }
            isBusy = true;
            btnPlay.IsEnabled = false;
            btnInstallPack.IsEnabled = false;
            btnSignIn.IsEnabled = false;
            btnCheckPass.IsEnabled = false;
            try
            {
                if (!cfg.LocalMode && account != null && MicrosoftAuth.IsExpired(account))
                {
                    if (string.IsNullOrEmpty(account.RefreshToken))
                    {
                        SetBadge(Lang.T("Сессия истекла", "Session expired"), C_ERR);
                        SetPassDetail(Lang.T("Срок действия токена истёк. Нажмите «Выйти» и войдите через Microsoft снова.", "Session token expired. Sign out and sign in with Microsoft again."));
                        AppendLog("[Auth] Session expired and no refresh token is available.");
                        return;
                    }
                    AppendLog("[Auth] Session expired, refreshing Microsoft token...");
                    SetBadge(Lang.T("Обновление сессии...", "Refreshing session..."), C_WARN);
                    account = await MicrosoftAuth.RefreshAsync(cfg.MicrosoftClientId, account);
                    cfg.LastAccountName = account.Username;
                    cfg.LastAccountUuid = account.Uuid;
                    cfg.Save();
                    RefreshAccountUi();
                    AppendLog("[Auth] Token refreshed for " + account.Username);
                    if (!account.HasJavaLicense)
                    {
                        SetBadge(Lang.T("Нет лицензии Java", "No Java License"), C_ERR);
                        return;
                    }
                }

                string mrpPath = PackInstaller.FindMrpackPath();
                string mrpVer = PackInstaller.ReadPackVersion(mrpPath);
                bool needInstall = string.IsNullOrEmpty(cfg.InstalledVersion)
                    || (!string.IsNullOrEmpty(mrpVer) && cfg.InstalledVersion != mrpVer)
                    || (!string.IsNullOrEmpty(mrpPath) && !PackInstaller.IsInstanceComplete(mrpPath));

                if (needInstall)
                {
                    AppendLog("[Play] Installing/repairing pack " + (string.IsNullOrEmpty(mrpVer) ? "" : mrpVer) + "...");
                    string ver = await PackInstaller.InstallOrUpdateAsync(
                        delegate(int pct, string msg)
                        {
                            Dispatcher.BeginInvoke(new Action(delegate
                            {
                                progressBar.Value = pct;
                                string line = pct + "%  •  " + msg;
                                SetProgressText(line);
                                if (lblHeroSub != null)
                                {
                                    lblHeroSub.Text = line;
                                    lblHeroSub.Foreground = new SolidColorBrush(Color.FromRgb(187, 247, 208));
                                }
                            }));
                        },
                        AppendLog
                    );
                    cfg.InstalledVersion = ver;
                    cfg.Save();
                    packCompleteCacheValid = false;
                    SetProgressText(Lang.T("Готово • ", "Ready • ") + ver);
                }
                else if (!string.IsNullOrEmpty(mrpPath))
                {
                    LauncherBootstrap.SyncBundledPplThemeIntoInstance(mrpPath, PackInstaller.InstanceDir);
                }

                if (RuntimeProvisioner.NeedsRuntimeProvision(cfg))
                {
                    AppendLog("[Play] Provisioning standalone Minecraft 26.3 Fabric & Java 25 runtime...");
                    await RuntimeProvisioner.EnsureRuntimeReadyAsync(
                        cfg,
                        delegate(int pct, string msg)
                        {
                            Dispatcher.BeginInvoke(new Action(delegate
                            {
                                progressBar.Value = pct;
                                string line = pct + "%  •  " + msg;
                                SetProgressText(line);
                                if (lblHeroSub != null)
                                {
                                    lblHeroSub.Text = line;
                                    lblHeroSub.Foreground = new SolidColorBrush(Color.FromRgb(187, 247, 208));
                                }
                            }));
                        },
                        AppendLog
                    );
                    if (txtJava != null && !string.IsNullOrWhiteSpace(cfg.JavaPath))
                    {
                        txtJava.Text = cfg.JavaPath;
                        txtJava.ToolTip = cfg.JavaPath;
                    }
                }

                Process launched = GameLauncher.Launch(
                    cfg,
                    account,
                    AppendLog,
                    delegate(Process exitedProc, int exitCode)
                    {
                        AppendLog("[Launch] Game exited with code " + exitCode);
                        Dispatcher.BeginInvoke(new Action(delegate
                        {
                            if (exitedProc != null && ReferenceEquals(activeGameProc, exitedProc))
                            {
                                activeGameProc = null;
                                isGameRunning = false;
                                try { exitedProc.Dispose(); } catch { }
                                UpdateGameRunningUi();
                            }
                        }));
                    }
                );
                bool alreadyExited = false;
                try { alreadyExited = (launched == null || launched.HasExited); } catch { alreadyExited = true; }
                if (alreadyExited)
                {
                    activeGameProc = null;
                    isGameRunning = false;
                    if (launched != null) { try { launched.Dispose(); } catch { } }
                }
                else
                {
                    activeGameProc = launched;
                    isGameRunning = true;
                }
                isBusy = false;
                ApplyStrings();
                UpdateGameRunningUi();
                SwitchTab("settings");
            }
            catch (Exception ex)
            {
                if (activeGameProc != null)
                {
                    try { activeGameProc.Dispose(); } catch { }
                    activeGameProc = null;
                }
                isGameRunning = false;
                AppendLog("[Play] Error: " + ex.Message);
                SetBadge(Lang.T("Ошибка запуска", "Launch error"), C_ERR);
                SetPassDetail(ex.Message);
                SwitchTab("settings");
            }
            finally
            {
                isBusy = false;
                btnInstallPack.IsEnabled = !isGameRunning;
                btnSignIn.IsEnabled = true;
                btnCheckPass.IsEnabled = true;
                UpdateGameRunningUi();
            }
        }

        private void AppendLog(string line)
        {
            if (line == null) return;
            string stamped = DateTime.Now.ToString("HH:mm:ss") + " " + line;
            lock (logSync)
            {
                pendingLogLines.Enqueue(stamped);
                while (pendingLogLines.Count > 500)
                {
                    pendingLogLines.Dequeue();
                }
            }
            if (Dispatcher.CheckAccess())
            {
                EnsureLogFlushTimerStarted();
            }
            else
            {
                try
                {
                    Dispatcher.BeginInvoke(new Action(EnsureLogFlushTimerStarted), DispatcherPriority.Background);
                }
                catch { }
            }
        }

        private void EnsureLogFlushTimerStarted()
        {
            if (logFlushTimer == null)
            {
                logFlushTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(60) };
                logFlushTimer.Tick += delegate { FlushPendingLogs(); };
            }
            if (!logFlushTimer.IsEnabled)
            {
                logFlushTimer.Start();
            }
        }

        private void FlushPendingLogs()
        {
            bool hasAny = false;
            lock (logSync)
            {
                while (pendingLogLines.Count > 0)
                {
                    logBuf.AppendLine(pendingLogLines.Dequeue());
                    hasAny = true;
                }
            }
            if (!hasAny)
            {
                if (logFlushTimer != null) logFlushTimer.Stop();
                return;
            }
            if (logBuf.Length > 24000)
            {
                int cut = logBuf.Length - 16000;
                int nl = -1;
                for (int i = cut; i < logBuf.Length; i++)
                {
                    if (logBuf[i] == '\n') { nl = i + 1; break; }
                }
                logBuf.Remove(0, nl > cut ? nl : cut);
            }
            if (txtLog != null)
            {
                txtLog.Text = logBuf.ToString();
                txtLog.ScrollToEnd();
            }
        }

        private static void OpenUrl(string url)
        {
            if (string.IsNullOrWhiteSpace(url)) return;
            Uri uri;
            if (!Uri.TryCreate(url.Trim(), UriKind.Absolute, out uri)) return;
            if (!string.Equals(uri.Scheme, Uri.UriSchemeHttp, StringComparison.OrdinalIgnoreCase)
                && !string.Equals(uri.Scheme, Uri.UriSchemeHttps, StringComparison.OrdinalIgnoreCase))
            {
                return;
            }
            try { Process.Start(new ProcessStartInfo { FileName = uri.AbsoluteUri, UseShellExecute = true }); } catch { }
        }

        private void OnChangeDataDirClick(object sender, RoutedEventArgs e)
        {
            if (isBusy) return;
            if (isGameRunning)
            {
                ShowToast(Lang.T("Сначала остановите запущенную игру", "Stop the running game first"));
                return;
            }
            SetupWindow dlg = new SetupWindow(true, false, null);
            dlg.Owner = this;
            dlg.ShowDialog();
            if (dlg.SetupSucceeded)
            {
                cfg = LauncherConfig.Load();
                Lang.IsRu = (cfg.Lang != "en");
                account = MicrosoftAuth.LoadSaved();
                HubCosmetics.Load();
                PplAvatar3DControl.ClearSkinSessionCache();
                packCompleteCacheValid = false;
                skinInitialized = false;
                ApplyStrings();
                RefreshAccountUi();
                OnCosmeticsChanged();
                AppendLog("[Setup] Data directory updated to: " + LauncherBootstrap.DataDir);
                ShowToast(Lang.T("Папка данных обновлена", "Data folder updated"));
            }
        }

        private static Image LoadLogoImage(double size)
        {
            try
            {
                BitmapImage bi = LauncherBootstrap.LoadLogoBitmap();
                if (bi == null) return null;
                return new Image { Source = bi, Width = size, Height = size };
            }
            catch { return null; }
        }

        private static Grid MakeNavTabWrap(out Button btn, out Border underline, double width)
        {
            Grid wrap = new Grid
            {
                Width = width,
                Height = 38,
                VerticalAlignment = VerticalAlignment.Center
            };
            wrap.RowDefinitions.Add(new RowDefinition { Height = new GridLength(32) });
            wrap.RowDefinitions.Add(new RowDefinition { Height = new GridLength(6) });

            btn = new Button
            {
                Content = "",
                Height = 32,
                Background = Brushes.Transparent,
                BorderThickness = new Thickness(0),
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 13.5,
                FontWeight = FontWeights.SemiBold,
                Padding = new Thickness(6, 0, 6, 0),
                Cursor = Cursors.Hand
            };
            btn.Template = BuildRoundTemplate(8);
            Grid.SetRow(btn, 0);
            wrap.Children.Add(btn);

            underline = new Border
            {
                Height = 3,
                CornerRadius = new CornerRadius(1.5),
                Background = new SolidColorBrush(C_EMERALD),
                Margin = new Thickness(18, 1, 18, 0),
                VerticalAlignment = VerticalAlignment.Center
            };
            Grid.SetRow(underline, 1);
            wrap.Children.Add(underline);

            return wrap;
        }

        private static Border MakeCard(Thickness pad)
        {
            return new Border
            {
                CornerRadius = new CornerRadius(14),
                Background = new SolidColorBrush(C_CARD),
                BorderBrush = new SolidColorBrush(C_BORDER),
                BorderThickness = new Thickness(1),
                Padding = pad
            };
        }

        private static TextBlock MakeSectionHdr(string text)
        {
            return new TextBlock
            {
                Text = text,
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 11,
                FontWeight = FontWeights.Bold,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
        }

        private void UpdateShellClip()
        {
            if (windowShell == null) return;
            if (isCustomMaximized)
            {
                windowShell.Clip = null;
            }
            else if (windowShell.ActualWidth > 0 && windowShell.ActualHeight > 0)
            {
                windowShell.Clip = new RectangleGeometry(new Rect(0, 0, windowShell.ActualWidth, windowShell.ActualHeight), 17, 17);
            }
        }

        private Point DevicePixelsToDips(Point devPt)
        {
            try
            {
                PresentationSource src = PresentationSource.FromVisual(this);
                if (src != null && src.CompositionTarget != null)
                {
                    return src.CompositionTarget.TransformFromDevice.Transform(devPt);
                }
            }
            catch { }
            return devPt;
        }

        private Rect GetCurrentMonitorWorkAreaDip()
        {
            try
            {
                IntPtr hwnd = new WindowInteropHelper(this).Handle;
                if (hwnd != IntPtr.Zero)
                {
                    IntPtr hMon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                    if (hMon != IntPtr.Zero)
                    {
                        MonitorInfo mi = new MonitorInfo();
                        mi.cbSize = Marshal.SizeOf(typeof(MonitorInfo));
                        if (GetMonitorInfo(hMon, ref mi))
                        {
                            double scaleX = 1.0;
                            double scaleY = 1.0;
                            bool gotMonDpi = false;
                            try
                            {
                                uint dx, dy;
                                if (GetDpiForMonitor(hMon, 0, out dx, out dy) == 0 && dx >= 72 && dy >= 72)
                                {
                                    scaleX = 96.0 / dx;
                                    scaleY = 96.0 / dy;
                                    gotMonDpi = true;
                                }
                            }
                            catch { }

                            double x, y, w, h;
                            if (gotMonDpi)
                            {
                                x = mi.rcWork.Left * scaleX;
                                y = mi.rcWork.Top * scaleY;
                                w = (mi.rcWork.Right - mi.rcWork.Left) * scaleX;
                                h = (mi.rcWork.Bottom - mi.rcWork.Top) * scaleY;
                            }
                            else
                            {
                                Point tl = DevicePixelsToDips(new Point(mi.rcWork.Left, mi.rcWork.Top));
                                Point br = DevicePixelsToDips(new Point(mi.rcWork.Right, mi.rcWork.Bottom));
                                x = tl.X;
                                y = tl.Y;
                                w = br.X - tl.X;
                                h = br.Y - tl.Y;
                            }
                            if (w >= 400 && h >= 300)
                            {
                                return new Rect(x, y, w, h);
                            }
                        }
                    }
                }
            }
            catch { }
            return SystemParameters.WorkArea;
        }

        private void OnWindowStateChanged(object sender, EventArgs e)
        {
            if (suppressStateChange) return;
            bool minimized = (WindowState == WindowState.Minimized);
            if (mainAvatar3D != null) mainAvatar3D.SetWindowMinimized(minimized);
            if (hubViews != null) hubViews.SetWindowMinimized(minimized);
            if (fireworksOverlay != null) fireworksOverlay.SetWindowMinimized(minimized);
            if (holidayTimer != null)
            {
                if (minimized) holidayTimer.Stop();
                else
                {
                    if (!holidayTimer.IsEnabled) holidayTimer.Start();
                    UpdateHolidayVisuals();
                }
            }

            if (WindowState == WindowState.Maximized)
            {
                suppressStateChange = true;
                try
                {
                    WindowState = WindowState.Normal;
                }
                finally
                {
                    suppressStateChange = false;
                }
                if (!isCustomMaximized)
                {
                    ToggleMaximizeRestore();
                }
                else
                {
                    ApplyLayoutForMaximize(true);
                }
            }
            else if (WindowState == WindowState.Normal)
            {
                ApplyLayoutForMaximize(isCustomMaximized);
            }
        }

        private void ApplyLayoutForMaximize(bool maximized)
        {
            if (navGrid != null)
            {
                navGrid.Margin = maximized
                    ? new Thickness(40, 0, 40, 0)
                    : new Thickness(28, 0, 28, 0);
            }
            if (contentHost != null)
            {
                contentHost.Margin = maximized
                    ? new Thickness(40, 24, 40, 28)
                    : new Thickness(28, 20, 28, 22);
            }
            if (stageCard != null)
            {
                stageCard.Padding = maximized
                    ? new Thickness(32, 26, 32, 28)
                    : new Thickness(22, 20, 22, 22);
            }
            if (playColLeft != null && playColRight != null)
            {
                double sideW = maximized ? 316 : 264;
                playColLeft.Width = new GridLength(sideW);
                playColRight.Width = new GridLength(sideW);
            }
            if (btnPlay != null)
            {
                btnPlay.Width = maximized ? 330 : 276;
                btnPlay.Height = maximized ? 54 : 50;
            }
            if (hubViews != null)
            {
                try { hubViews.SetExpandedLayout(maximized); } catch { }
            }
        }

        private void ToggleMaximizeRestore()
        {
            if (!isCustomMaximized)
            {
                normalBounds = new Rect(Left, Top, Width, Height);
                Rect wa = GetCurrentMonitorWorkAreaDip();
                Left = wa.Left;
                Top = wa.Top;
                Width = wa.Width;
                Height = wa.Height;
                isCustomMaximized = true;
                if (windowRoot != null)
                {
                    windowRoot.CornerRadius = new CornerRadius(0);
                    windowRoot.BorderThickness = new Thickness(0);
                }
                if (windowNavbar != null) windowNavbar.CornerRadius = new CornerRadius(0);
            }
            else
            {
                if (!normalBounds.IsEmpty && normalBounds.Width >= 800 && normalBounds.Height >= 500)
                {
                    Left = normalBounds.Left;
                    Top = normalBounds.Top;
                    Width = normalBounds.Width;
                    Height = normalBounds.Height;
                }
                else
                {
                    Width = 1120;
                    Height = 680;
                }
                isCustomMaximized = false;
                if (windowRoot != null)
                {
                    windowRoot.CornerRadius = new CornerRadius(18);
                    windowRoot.BorderThickness = new Thickness(1);
                }
                if (windowNavbar != null) windowNavbar.CornerRadius = new CornerRadius(17, 17, 0, 0);
            }
            if (btnMax != null)
            {
                btnMax.Content = CreateMaximizeGlyph(C_TEXT, isCustomMaximized);
                btnMax.ToolTip = isCustomMaximized ? Lang.T("Восстановить", "Restore") : Lang.T("Развернуть", "Maximize");
            }
            ApplyLayoutForMaximize(isCustomMaximized);
            UpdateShellClip();
        }

        private static UIElement CreateMinimizeGlyph(Color c)
        {
            System.Windows.Shapes.Path p = new System.Windows.Shapes.Path
            {
                Data = Geometry.Parse("M 1,5.5 L 11,5.5"),
                Stroke = new SolidColorBrush(c),
                StrokeThickness = 1.5,
                StrokeStartLineCap = PenLineCap.Round,
                StrokeEndLineCap = PenLineCap.Round,
                Width = 12,
                Height = 11,
                Stretch = Stretch.None,
                SnapsToDevicePixels = true,
                UseLayoutRounding = true
            };
            return p;
        }

        private static UIElement CreateMaximizeGlyph(Color c, bool restored)
        {
            string geom = restored
                ? "M 3.5,1.5 H 10.5 V 8.5 M 1.5,3.5 H 8.5 V 10.5 H 1.5 Z"
                : "M 1.5,1.5 H 10.5 V 10.5 H 1.5 Z";
            System.Windows.Shapes.Path p = new System.Windows.Shapes.Path
            {
                Data = Geometry.Parse(geom),
                Stroke = new SolidColorBrush(c),
                StrokeThickness = 1.4,
                StrokeLineJoin = PenLineJoin.Round,
                StrokeStartLineCap = PenLineCap.Round,
                StrokeEndLineCap = PenLineCap.Round,
                Width = 12,
                Height = 12,
                Stretch = Stretch.None,
                SnapsToDevicePixels = true,
                UseLayoutRounding = true
            };
            return p;
        }

        private static UIElement CreateCloseGlyph(Color c)
        {
            System.Windows.Shapes.Path p = new System.Windows.Shapes.Path
            {
                Data = Geometry.Parse("M 2,2 L 10,10 M 10,2 L 2,10"),
                Stroke = new SolidColorBrush(c),
                StrokeThickness = 1.5,
                StrokeStartLineCap = PenLineCap.Round,
                StrokeEndLineCap = PenLineCap.Round,
                Width = 12,
                Height = 12,
                Stretch = Stretch.None,
                SnapsToDevicePixels = true,
                UseLayoutRounding = true
            };
            return p;
        }

        private static Button MakeWindowIconBtn(UIElement glyph, Color bg, bool isCloseDanger)
        {
            Button b = new Button
            {
                Content = glyph,
                Width = 34,
                Height = 30,
                Background = new SolidColorBrush(bg),
                BorderBrush = new SolidColorBrush(C_BORDER),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(0),
                Cursor = Cursors.Hand,
                SnapsToDevicePixels = true,
                UseLayoutRounding = true
            };
            ControlTemplate tpl = new ControlTemplate(typeof(Button));
            FrameworkElementFactory border = new FrameworkElementFactory(typeof(Border));
            border.Name = "bd";
            border.SetValue(Border.CornerRadiusProperty, new CornerRadius(8));
            border.SetValue(Border.SnapsToDevicePixelsProperty, true);
            border.SetBinding(Border.BackgroundProperty, new System.Windows.Data.Binding("Background") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });
            border.SetBinding(Border.BorderBrushProperty, new System.Windows.Data.Binding("BorderBrush") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });
            border.SetBinding(Border.BorderThicknessProperty, new System.Windows.Data.Binding("BorderThickness") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });

            FrameworkElementFactory cp = new FrameworkElementFactory(typeof(ContentPresenter));
            cp.SetValue(ContentPresenter.HorizontalAlignmentProperty, HorizontalAlignment.Center);
            cp.SetValue(ContentPresenter.VerticalAlignmentProperty, VerticalAlignment.Center);
            border.AppendChild(cp);
            tpl.VisualTree = border;

            Trigger hover = new Trigger { Property = UIElement.IsMouseOverProperty, Value = true };
            if (isCloseDanger)
            {
                hover.Setters.Add(new Setter(Border.BackgroundProperty, new SolidColorBrush(Color.FromArgb(215, 220, 38, 38)), "bd"));
                hover.Setters.Add(new Setter(Border.BorderBrushProperty, new SolidColorBrush(Color.FromArgb(230, 248, 113, 113)), "bd"));
            }
            else
            {
                hover.Setters.Add(new Setter(Border.BackgroundProperty, new SolidColorBrush(Color.FromArgb(230, 40, 58, 68)), "bd"));
                hover.Setters.Add(new Setter(Border.BorderBrushProperty, new SolidColorBrush(Color.FromArgb(140, 148, 179, 170)), "bd"));
            }
            tpl.Triggers.Add(hover);

            Trigger pressed = new Trigger { Property = Button.IsPressedProperty, Value = true };
            pressed.Setters.Add(new Setter(UIElement.OpacityProperty, 0.78, "bd"));
            tpl.Triggers.Add(pressed);

            b.Template = tpl;
            return b;
        }

        private static Button MakePillBtn(string text, Color bg, Color fg, double w, double h)
        {
            Button b = new Button
            {
                Content = text,
                Width = w,
                Height = h,
                Background = new SolidColorBrush(bg),
                Foreground = new SolidColorBrush(fg),
                BorderBrush = new SolidColorBrush(C_BORDER),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(4, 0, 4, 0),
                FontWeight = FontWeights.SemiBold,
                FontSize = 12,
                Cursor = Cursors.Hand
            };
            b.Template = BuildRoundTemplate(8);
            return b;
        }

        private static Button MakeActionBtn(string text, Color bg, Color fg, double h)
        {
            Button b = new Button
            {
                Content = text,
                Height = h,
                Background = new SolidColorBrush(bg),
                Foreground = new SolidColorBrush(fg),
                BorderBrush = new SolidColorBrush(Color.FromArgb(60, 255, 255, 255)),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(14, 0, 14, 0),
                FontWeight = FontWeights.SemiBold,
                FontSize = 13,
                Cursor = Cursors.Hand
            };
            b.Template = BuildRoundTemplate(10);
            return b;
        }

        private static Button MakeCompactBtn(string text, Color bg, Color fg)
        {
            Button b = new Button
            {
                Content = text,
                Height = 34,
                Background = new SolidColorBrush(bg),
                Foreground = new SolidColorBrush(fg),
                BorderBrush = new SolidColorBrush(Color.FromArgb(60, 255, 255, 255)),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(10, 0, 10, 0),
                FontWeight = FontWeights.SemiBold,
                FontSize = 12,
                Cursor = Cursors.Hand
            };
            b.Template = BuildRoundTemplate(8);
            return b;
        }

        private static ControlTemplate BuildRoundTemplate(double radius)
        {
            ControlTemplate tpl = new ControlTemplate(typeof(Button));
            FrameworkElementFactory border = new FrameworkElementFactory(typeof(Border));
            border.Name = "bd";
            border.SetValue(Border.CornerRadiusProperty, new CornerRadius(radius));
            border.SetBinding(Border.BackgroundProperty, new System.Windows.Data.Binding("Background") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });
            border.SetBinding(Border.BorderBrushProperty, new System.Windows.Data.Binding("BorderBrush") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });
            border.SetBinding(Border.BorderThicknessProperty, new System.Windows.Data.Binding("BorderThickness") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });
            border.SetBinding(Border.PaddingProperty, new System.Windows.Data.Binding("Padding") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });

            FrameworkElementFactory cp = new FrameworkElementFactory(typeof(ContentPresenter));
            cp.SetValue(ContentPresenter.HorizontalAlignmentProperty, HorizontalAlignment.Center);
            cp.SetValue(ContentPresenter.VerticalAlignmentProperty, VerticalAlignment.Center);
            cp.SetValue(ContentPresenter.RecognizesAccessKeyProperty, false);
            border.AppendChild(cp);
            tpl.VisualTree = border;

            Trigger hover = new Trigger { Property = UIElement.IsMouseOverProperty, Value = true };
            hover.Setters.Add(new Setter(UIElement.OpacityProperty, 0.88, "bd"));
            tpl.Triggers.Add(hover);

            Trigger pressed = new Trigger { Property = System.Windows.Controls.Primitives.ButtonBase.IsPressedProperty, Value = true };
            pressed.Setters.Add(new Setter(UIElement.OpacityProperty, 0.76, "bd"));
            tpl.Triggers.Add(pressed);

            Trigger disabled = new Trigger { Property = UIElement.IsEnabledProperty, Value = false };
            disabled.Setters.Add(new Setter(UIElement.OpacityProperty, 0.45, "bd"));
            tpl.Triggers.Add(disabled);

            return tpl;
        }

        private static ControlTemplate BuildProgressBarTemplate()
        {
            ControlTemplate tpl = new ControlTemplate(typeof(ProgressBar));
            FrameworkElementFactory grid = new FrameworkElementFactory(typeof(Grid));
            grid.SetValue(FrameworkElement.ClipToBoundsProperty, true);

            FrameworkElementFactory track = new FrameworkElementFactory(typeof(Border));
            track.Name = "PART_Track";
            track.SetValue(Border.CornerRadiusProperty, new CornerRadius(5));
            track.SetBinding(Border.BackgroundProperty, new System.Windows.Data.Binding("Background") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });
            grid.AppendChild(track);

            FrameworkElementFactory indicator = new FrameworkElementFactory(typeof(Border));
            indicator.Name = "PART_Indicator";
            indicator.SetValue(Border.CornerRadiusProperty, new CornerRadius(5));
            indicator.SetValue(FrameworkElement.HorizontalAlignmentProperty, HorizontalAlignment.Left);
            indicator.SetBinding(Border.BackgroundProperty, new System.Windows.Data.Binding("Foreground") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });
            grid.AppendChild(indicator);

            FrameworkElementFactory outline = new FrameworkElementFactory(typeof(Border));
            outline.SetValue(Border.CornerRadiusProperty, new CornerRadius(5));
            outline.SetValue(Border.BorderBrushProperty, new SolidColorBrush(Color.FromArgb(45, 255, 255, 255)));
            outline.SetValue(Border.BorderThicknessProperty, new Thickness(1));
            outline.SetValue(UIElement.IsHitTestVisibleProperty, false);
            grid.AppendChild(outline);

            tpl.VisualTree = grid;
            return tpl;
        }
    }
}
