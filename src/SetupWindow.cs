using System;
using System.IO;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace PplLauncher
{
    public class SetupWindow : Window
    {
        private static readonly Color C_CARD = Color.FromArgb(230, 19, 29, 34);
        private static readonly Color C_CARD_SOFT = Color.FromArgb(214, 26, 39, 46);
        private static readonly Color C_BORDER = Color.FromArgb(84, 148, 179, 170);
        private static readonly Color C_EMERALD = Color.FromRgb(34, 197, 94);
        private static readonly Color C_EMERALD_FG = Color.FromRgb(6, 20, 12);
        private static readonly Color C_TEXT = Color.FromRgb(241, 245, 249);
        private static readonly Color C_MUTED = Color.FromRgb(148, 163, 184);
        private static readonly Color C_WARN = Color.FromRgb(245, 158, 11);
        private static readonly Color C_ERR = Color.FromRgb(239, 68, 68);

        private readonly bool reconfigureMode;
        private readonly bool autoRefreshMode;
        private readonly string previewPngPath;

        private TextBlock lblBrandTitle;
        private TextBlock lblHeading;
        private TextBlock lblSubtitle;
        private TextBlock lblPathHdr;
        private TextBox txtPath;
        private Button btnBrowse;
        private Button btnPresetAppData;
        private Button btnPresetDocs;
        private TextBlock lblDiskInfo;
        private TextBlock lblError;
        private TextBlock lblStandaloneNote;
        private TextBlock lblContentsHdr;
        private TextBlock lblContentsBody;
        private ProgressBar progressBar;
        private TextBlock lblStatus;
        private Button btnLang;
        private Button btnCancel;
        private Button btnInstall;
        private bool isInstalling;

        public bool SetupSucceeded { get; private set; }
        public string SelectedDataDir { get; private set; }

        public SetupWindow(bool reconfigureMode, bool autoRefreshMode, string previewPngPath)
        {
            this.reconfigureMode = reconfigureMode;
            this.autoRefreshMode = autoRefreshMode;
            this.previewPngPath = previewPngPath;

            if (!reconfigureMode && string.IsNullOrEmpty(previewPngPath))
            {
                Lang.IsRu = (LauncherBootstrap.SavedLanguage != "en");
            }

            Title = Lang.T("Настройка PPL Лаунчера", "PPL Launcher Setup");
            BitmapImage logoBmp = LauncherBootstrap.LoadLogoBitmap();
            if (logoBmp != null) Icon = logoBmp;

            double targetW = 660;
            double targetH = 568;
            if (string.IsNullOrEmpty(previewPngPath))
            {
                try
                {
                    Rect wa = SystemParameters.WorkArea;
                    if (wa.Width > 0 && wa.Width - 20 < targetW)
                    {
                        targetW = Math.Max(540, Math.Floor(wa.Width - 20));
                    }
                    if (wa.Height > 0 && wa.Height - 20 < targetH)
                    {
                        targetH = Math.Max(480, Math.Floor(wa.Height - 20));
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

            string initialDir = LauncherBootstrap.IsSetupCompleted
                ? LauncherBootstrap.DataDir
                : LauncherBootstrap.DefaultDataDir;
            SelectedDataDir = initialDir;

            BuildUi(logoBmp, initialDir);
            ApplyStrings();
            UpdatePathHints();

            Loaded += OnSetupLoaded;
            Closing += delegate(object s, System.ComponentModel.CancelEventArgs ev)
            {
                if (isInstalling) ev.Cancel = true;
            };
        }

        private async void OnSetupLoaded(object sender, RoutedEventArgs e)
        {
            if (!string.IsNullOrEmpty(previewPngPath))
            {
                await Task.Delay(180);
                RenderToPng(previewPngPath);
                Close();
                return;
            }

            if (autoRefreshMode)
            {
                await RunInstallAsync();
            }
        }

        private void BuildUi(BitmapImage logoBmp, string initialDir)
        {
            Border root = new Border
            {
                CornerRadius = new CornerRadius(18),
                BorderBrush = new SolidColorBrush(Color.FromArgb(85, 34, 197, 94)),
                BorderThickness = new Thickness(1),
                Background = new LinearGradientBrush(
                    Color.FromRgb(10, 16, 20),
                    Color.FromRgb(13, 28, 28),
                    new Point(0, 0),
                    new Point(1, 1)
                ),
                SnapsToDevicePixels = true,
                UseLayoutRounding = true
            };

            Grid shell = new Grid();
            shell.RowDefinitions.Add(new RowDefinition { Height = new GridLength(54) });
            shell.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

            // Draggable top bar
            Border navbar = new Border
            {
                CornerRadius = new CornerRadius(17, 17, 0, 0),
                Background = new SolidColorBrush(Color.FromArgb(175, 8, 12, 16)),
                BorderBrush = new SolidColorBrush(Color.FromArgb(40, 255, 255, 255)),
                BorderThickness = new Thickness(0, 0, 0, 1)
            };
            navbar.MouseLeftButtonDown += delegate(object s, MouseButtonEventArgs ev)
            {
                if (ev.ButtonState == MouseButtonState.Pressed)
                {
                    try { DragMove(); } catch { }
                }
            };

            Grid navGrid = new Grid { Margin = new Thickness(20, 0, 16, 0) };
            navGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            navGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            StackPanel brand = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                VerticalAlignment = VerticalAlignment.Center
            };
            if (logoBmp != null)
            {
                brand.Children.Add(new Image
                {
                    Source = logoBmp,
                    Width = 24,
                    Height = 24,
                    Margin = new Thickness(0, 0, 10, 0)
                });
            }
            lblBrandTitle = new TextBlock
            {
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 15,
                FontWeight = FontWeights.Bold,
                VerticalAlignment = VerticalAlignment.Center
            };
            brand.Children.Add(lblBrandTitle);
            Grid.SetColumn(brand, 0);
            navGrid.Children.Add(brand);

            StackPanel navRight = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                VerticalAlignment = VerticalAlignment.Center
            };
            btnLang = MakeButton("RU", C_CARD_SOFT, C_TEXT, 44, 28, 8);
            btnLang.Padding = new Thickness(0);
            btnLang.Margin = new Thickness(0, 0, 8, 0);
            btnLang.Click += delegate
            {
                if (isInstalling) return;
                Lang.IsRu = !Lang.IsRu;
                ApplyStrings();
                UpdatePathHints();
            };
            navRight.Children.Add(btnLang);

            Button btnClose = MakeButton("", C_CARD_SOFT, C_TEXT, 32, 28, 8);
            btnClose.Padding = new Thickness(0);
            btnClose.Content = new System.Windows.Shapes.Path
            {
                Data = Geometry.Parse("M 2,2 L 10,10 M 10,2 L 2,10"),
                Stroke = new SolidColorBrush(C_TEXT),
                StrokeThickness = 1.5,
                StrokeStartLineCap = PenLineCap.Round,
                StrokeEndLineCap = PenLineCap.Round,
                Width = 12,
                Height = 12,
                Stretch = Stretch.None,
                SnapsToDevicePixels = true
            };
            btnClose.Click += delegate
            {
                if (!isInstalling)
                {
                    SetupSucceeded = false;
                    Close();
                }
            };
            navRight.Children.Add(btnClose);
            Grid.SetColumn(navRight, 1);
            navGrid.Children.Add(navRight);

            navbar.Child = navGrid;
            Grid.SetRow(navbar, 0);
            shell.Children.Add(navbar);

            // Main content body
            Grid body = new Grid { Margin = new Thickness(24, 18, 24, 22) };
            body.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            body.RowDefinitions.Add(new RowDefinition { Height = new GridLength(14) });
            body.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            body.RowDefinitions.Add(new RowDefinition { Height = new GridLength(12) });
            body.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
            body.RowDefinitions.Add(new RowDefinition { Height = new GridLength(14) });
            body.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

            // Row 0: Heading + subtitle
            StackPanel headerStack = new StackPanel();
            lblHeading = new TextBlock
            {
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 20,
                FontWeight = FontWeights.Bold
            };
            headerStack.Children.Add(lblHeading);

            lblSubtitle = new TextBlock
            {
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 12.5,
                Margin = new Thickness(0, 6, 0, 0),
                TextWrapping = TextWrapping.Wrap,
                LineHeight = 18
            };
            headerStack.Children.Add(lblSubtitle);
            Grid.SetRow(headerStack, 0);
            body.Children.Add(headerStack);

            // Row 2: Folder Picker Card
            Border pathCard = new Border
            {
                CornerRadius = new CornerRadius(12),
                Background = new SolidColorBrush(C_CARD),
                BorderBrush = new SolidColorBrush(C_BORDER),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(16, 14, 16, 14)
            };
            StackPanel pathStack = new StackPanel();

            lblPathHdr = new TextBlock
            {
                Foreground = new SolidColorBrush(Color.FromRgb(187, 247, 208)),
                FontSize = 11,
                FontWeight = FontWeights.Bold,
                Margin = new Thickness(0, 0, 0, 8)
            };
            pathStack.Children.Add(lblPathHdr);

            Grid inputRow = new Grid();
            inputRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            inputRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(10) });
            inputRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(112) });

            Border inputWrap = new Border
            {
                Height = 36,
                CornerRadius = new CornerRadius(8),
                Background = new SolidColorBrush(Color.FromArgb(200, 10, 15, 18)),
                BorderBrush = new SolidColorBrush(C_BORDER),
                BorderThickness = new Thickness(1)
            };
            txtPath = new TextBox
            {
                Text = initialDir,
                Background = Brushes.Transparent,
                Foreground = new SolidColorBrush(C_TEXT),
                CaretBrush = Brushes.White,
                BorderThickness = new Thickness(0),
                Padding = new Thickness(10, 0, 10, 0),
                FontSize = 12.5,
                VerticalContentAlignment = VerticalAlignment.Center,
                HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden
            };
            txtPath.TextChanged += delegate { UpdatePathHints(); };
            inputWrap.Child = txtPath;
            Grid.SetColumn(inputWrap, 0);
            inputRow.Children.Add(inputWrap);

            btnBrowse = MakeButton("", C_CARD_SOFT, C_TEXT, 112, 36, 8);
            btnBrowse.Click += OnBrowseClick;
            Grid.SetColumn(btnBrowse, 2);
            inputRow.Children.Add(btnBrowse);
            pathStack.Children.Add(inputRow);

            // Preset buttons + disk info row
            DockPanel presetRow = new DockPanel { Margin = new Thickness(0, 9, 0, 0), LastChildFill = true };
            StackPanel presets = new StackPanel { Orientation = Orientation.Horizontal };
            btnPresetAppData = MakeButton("", C_CARD_SOFT, C_TEXT, double.NaN, 26, 7);
            btnPresetAppData.FontSize = 11;
            btnPresetAppData.Padding = new Thickness(10, 0, 10, 0);
            btnPresetAppData.Margin = new Thickness(0, 0, 8, 0);
            btnPresetAppData.Click += delegate
            {
                if (!isInstalling) txtPath.Text = LauncherBootstrap.DefaultDataDir;
            };
            presets.Children.Add(btnPresetAppData);

            btnPresetDocs = MakeButton("", C_CARD_SOFT, C_TEXT, double.NaN, 26, 7);
            btnPresetDocs.FontSize = 11;
            btnPresetDocs.Padding = new Thickness(10, 0, 10, 0);
            btnPresetDocs.Click += delegate
            {
                if (!isInstalling) txtPath.Text = LauncherBootstrap.DocumentsDataDir;
            };
            presets.Children.Add(btnPresetDocs);
            DockPanel.SetDock(presets, Dock.Left);
            presetRow.Children.Add(presets);

            lblDiskInfo = new TextBlock
            {
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 11,
                VerticalAlignment = VerticalAlignment.Center,
                HorizontalAlignment = HorizontalAlignment.Right,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            presetRow.Children.Add(lblDiskInfo);
            pathStack.Children.Add(presetRow);

            lblError = new TextBlock
            {
                Foreground = new SolidColorBrush(C_ERR),
                FontSize = 11.5,
                Margin = new Thickness(0, 8, 0, 0),
                TextWrapping = TextWrapping.Wrap,
                Visibility = Visibility.Collapsed
            };
            pathStack.Children.Add(lblError);

            pathCard.Child = pathStack;
            Grid.SetRow(pathCard, 2);
            body.Children.Add(pathCard);

            // Row 4: Info Card (standalone guarantee + folder layout)
            Border infoCard = new Border
            {
                CornerRadius = new CornerRadius(12),
                Background = new SolidColorBrush(Color.FromArgb(180, 14, 24, 29)),
                BorderBrush = new SolidColorBrush(Color.FromArgb(65, 34, 197, 94)),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(16, 13, 16, 13)
            };
            StackPanel infoStack = new StackPanel { VerticalAlignment = VerticalAlignment.Top };

            lblStandaloneNote = new TextBlock
            {
                Foreground = new SolidColorBrush(Color.FromRgb(187, 247, 208)),
                FontSize = 12,
                FontWeight = FontWeights.SemiBold,
                TextWrapping = TextWrapping.Wrap,
                LineHeight = 17,
                Margin = new Thickness(0, 0, 0, 9)
            };
            infoStack.Children.Add(lblStandaloneNote);

            lblContentsHdr = new TextBlock
            {
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 10.5,
                FontWeight = FontWeights.Bold,
                Margin = new Thickness(0, 0, 0, 4)
            };
            infoStack.Children.Add(lblContentsHdr);

            lblContentsBody = new TextBlock
            {
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 11.5,
                TextWrapping = TextWrapping.Wrap,
                LineHeight = 18
            };
            infoStack.Children.Add(lblContentsBody);

            infoCard.Child = infoStack;
            Grid.SetRow(infoCard, 4);
            body.Children.Add(infoCard);

            // Row 6: Progress bar + action buttons
            StackPanel footer = new StackPanel();
            progressBar = new ProgressBar
            {
                Height = 8,
                Minimum = 0,
                Maximum = 100,
                Value = 0,
                Background = new SolidColorBrush(Color.FromArgb(130, 6, 12, 16)),
                Foreground = new SolidColorBrush(C_EMERALD),
                BorderThickness = new Thickness(0),
                Template = BuildProgressBarTemplate()
            };
            footer.Children.Add(progressBar);

            lblStatus = new TextBlock
            {
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 11.5,
                Margin = new Thickness(0, 5, 0, 12),
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            footer.Children.Add(lblStatus);

            Grid btnRow = new Grid();
            btnRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            btnRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            btnCancel = MakeButton("", C_CARD_SOFT, C_TEXT, 118, 40, 10);
            btnCancel.HorizontalAlignment = HorizontalAlignment.Left;
            btnCancel.Click += delegate
            {
                if (!isInstalling)
                {
                    SetupSucceeded = false;
                    Close();
                }
            };
            Grid.SetColumn(btnCancel, 0);
            btnRow.Children.Add(btnCancel);

            btnInstall = MakeButton("", C_EMERALD, C_EMERALD_FG, 248, 40, 10);
            btnInstall.FontSize = 13.5;
            btnInstall.FontWeight = FontWeights.Bold;
            btnInstall.Click += async delegate { await RunInstallAsync(); };
            Grid.SetColumn(btnInstall, 1);
            btnRow.Children.Add(btnInstall);

            footer.Children.Add(btnRow);
            Grid.SetRow(footer, 6);
            body.Children.Add(footer);

            Grid.SetRow(body, 1);
            shell.Children.Add(body);
            root.Child = shell;
            Content = root;
        }

        private void ApplyStrings()
        {
            Title = Lang.T("Настройка PPL Лаунчера", "PPL Launcher Setup");
            lblBrandTitle.Text = Lang.T("PPL Лаунчер • Первый запуск", "PPL Launcher • Setup");
            btnLang.Content = Lang.IsRu ? "RU" : "EN";

            if (autoRefreshMode)
            {
                lblHeading.Text = Lang.T("Обновление ресурсов лаунчера", "Updating Launcher Resources");
                lblSubtitle.Text = Lang.T(
                    "Обнаружена новая версия PPL-Launcher.exe — обновляем ресурсы и сборку в выбранной папке данных.",
                    "A new version of PPL-Launcher.exe was detected — updating bundled assets and modpack in your data folder."
                );
            }
            else if (reconfigureMode)
            {
                lblHeading.Text = Lang.T("Смена папки данных и настроек", "Change Data & Settings Folder");
                lblSubtitle.Text = Lang.T(
                    "Выберите новую папку для настроек, аккаунта, ресурсов и файлов Minecraft. Текущие настройки будут перенесены.",
                    "Pick a new folder for settings, account, assets, and Minecraft files. Current settings will be carried over."
                );
            }
            else
            {
                lblHeading.Text = Lang.T("Куда сохранить настройки лаунчера?", "Where should launcher settings live?");
                lblSubtitle.Text = Lang.T(
                    "Выберите папку для настроек, ресурсов, 3D-моделей и файлов Minecraft. При следующих запусках лаунчер откроется сразу.",
                    "Choose a folder for settings, assets, 3D models, and Minecraft files. Future launches will open directly."
                );
            }

            lblPathHdr.Text = Lang.T("ПАПКА НАСТРОЕК И ДАННЫХ", "SETTINGS & DATA FOLDER");
            btnBrowse.Content = Lang.T("Обзор...", "Browse...");
            btnPresetAppData.Content = Lang.T("По умолчанию (AppData)", "Default (AppData)");
            btnPresetDocs.Content = Lang.T("Документы", "Documents");

            lblStandaloneNote.Text = Lang.T(
                "✓ Сам файл PPL-Launcher.exe работает отдельно — его можно держать прямо на Рабочем столе без папки рядом.",
                "✓ PPL-Launcher.exe is fully standalone — you can keep it right on your Desktop with zero folders next to it."
            );
            lblContentsHdr.Text = Lang.T("ЧТО БУДЕТ В ВЫБРАННОЙ ПАПКЕ:", "STORED INSIDE THE SELECTED FOLDER:");
            lblContentsBody.Text = Lang.T(
                "• settings.json, auth.dat, skins\\ — настройки, аккаунт и кеш скинов\n"
                + "• assets\\, models\\, pack\\ — иконки, 3D-косметика и сборка PPL 26.3\n"
                + "• instance\\ — моды, миры, скриншоты и схемы Litematica",
                "• settings.json, auth.dat, skins\\ — settings, account, and skin cache\n"
                + "• assets\\, models\\, pack\\ — icons, 3D cosmetics, and PPL 26.3 pack\n"
                + "• instance\\ — mods, worlds, screenshots, and Litematica schematics"
            );

            btnCancel.Content = reconfigureMode ? Lang.T("Отмена", "Cancel") : Lang.T("Выход", "Exit");
            btnInstall.Content = reconfigureMode
                ? Lang.T("Сохранить и применить", "Save & Apply")
                : Lang.T("Установить и открыть", "Setup & Launch");

            if (!isInstalling)
            {
                lblStatus.Text = Lang.T("Готово к распаковке (~115 МБ)", "Ready to unpack (~115 MB)");
            }
        }

        private void UpdatePathHints()
        {
            if (txtPath == null || lblDiskInfo == null || lblError == null || btnInstall == null) return;
            string raw = txtPath.Text ?? "";
            string norm;
            string err;
            bool valid = LauncherBootstrap.ValidateTargetDirectory(raw, out norm, out err);

            const long MinRequiredFreeBytes = 250L * 1024L * 1024L;
            long freeBytes = LauncherBootstrap.GetFreeDiskBytes(norm);
            bool alreadyHasPack = !string.IsNullOrEmpty(norm) && File.Exists(Path.Combine(norm, "pack", "PPL-26.3-fabric.mrpack"));
            bool lowDiskSpace = false;
            if (freeBytes >= 0)
            {
                double freeGb = freeBytes / (1024.0 * 1024.0 * 1024.0);
                string root = Path.GetPathRoot(norm) ?? "";
                lblDiskInfo.Text = Lang.T("Свободно на " + root + " ", "Free on " + root + " ") + freeGb.ToString("0.0") + Lang.T(" ГБ", " GB");
                lowDiskSpace = !alreadyHasPack && freeBytes < MinRequiredFreeBytes;
                lblDiskInfo.Foreground = new SolidColorBrush(lowDiskSpace ? C_ERR : (freeGb < 1.0 ? C_WARN : C_MUTED));
            }
            else
            {
                lblDiskInfo.Text = "";
            }

            if (!valid)
            {
                lblError.Text = err;
                lblError.Visibility = Visibility.Visible;
                btnInstall.IsEnabled = false;
            }
            else if (lowDiskSpace)
            {
                lblError.Text = Lang.T(
                    "На выбранном диске недостаточно места (нужно минимум 250 МБ свободного пространства).",
                    "Not enough free space on the selected drive (at least 250 MB required)."
                );
                lblError.Visibility = Visibility.Visible;
                btnInstall.IsEnabled = false;
            }
            else
            {
                lblError.Visibility = Visibility.Collapsed;
                if (!isInstalling) btnInstall.IsEnabled = true;
            }
        }

        private void OnBrowseClick(object sender, RoutedEventArgs e)
        {
            if (isInstalling) return;
            try
            {
                using (System.Windows.Forms.FolderBrowserDialog dlg = new System.Windows.Forms.FolderBrowserDialog())
                {
                    dlg.Description = Lang.T(
                        "Выберите папку для настроек и файлов PPL Лаунчера",
                        "Select folder for PPL Launcher settings and data"
                    );
                    dlg.ShowNewFolderButton = true;
                    string cur = LauncherBootstrap.NormalizeDirectoryPath(txtPath.Text);
                    if (!string.IsNullOrEmpty(cur) && Directory.Exists(cur))
                    {
                        dlg.SelectedPath = cur;
                    }
                    if (dlg.ShowDialog() == System.Windows.Forms.DialogResult.OK && !string.IsNullOrWhiteSpace(dlg.SelectedPath))
                    {
                        string chosen = dlg.SelectedPath.TrimEnd('\\');
                        // If user picks a generic folder (e.g. Desktop, Documents, Games), append PPL-Launcher automatically
                        string leaf = Path.GetFileName(chosen);
                        string desktop = Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory).TrimEnd('\\');
                        if (string.Equals(chosen, desktop, StringComparison.OrdinalIgnoreCase)
                            || (string.IsNullOrEmpty(leaf)))
                        {
                            chosen = Path.Combine(chosen, "PPL-Launcher");
                        }
                        txtPath.Text = chosen;
                    }
                }
            }
            catch (Exception ex)
            {
                lblError.Text = ex.Message;
                lblError.Visibility = Visibility.Visible;
            }
        }

        private async Task RunInstallAsync()
        {
            if (isInstalling) return;
            string norm;
            string err;
            if (!LauncherBootstrap.ValidateTargetDirectory(txtPath.Text, out norm, out err))
            {
                lblError.Text = err;
                lblError.Visibility = Visibility.Visible;
                return;
            }

            isInstalling = true;
            txtPath.IsEnabled = false;
            btnBrowse.IsEnabled = false;
            btnPresetAppData.IsEnabled = false;
            btnPresetDocs.IsEnabled = false;
            btnLang.IsEnabled = false;
            btnCancel.IsEnabled = false;
            btnInstall.IsEnabled = false;
            lblError.Visibility = Visibility.Collapsed;

            try
            {
                string langCode = Lang.IsRu ? "ru" : "en";
                await LauncherBootstrap.InstallOrUpdateDataDirAsync(
                    norm,
                    langCode,
                    true,
                    delegate(int pct, string msg)
                    {
                        Dispatcher.BeginInvoke(new Action(delegate
                        {
                            progressBar.Value = pct;
                            lblStatus.Text = pct + "%  •  " + msg;
                        }));
                    }
                );

                SelectedDataDir = norm;
                SetupSucceeded = true;
                isInstalling = false;
                Close();
            }
            catch (Exception ex)
            {
                isInstalling = false;
                txtPath.IsEnabled = true;
                btnBrowse.IsEnabled = true;
                btnPresetAppData.IsEnabled = true;
                btnPresetDocs.IsEnabled = true;
                btnLang.IsEnabled = true;
                btnCancel.IsEnabled = true;
                btnInstall.IsEnabled = true;
                lblError.Text = Lang.T("Ошибка установки: ", "Setup error: ") + ex.Message;
                lblError.Visibility = Visibility.Visible;
                lblStatus.Text = Lang.T("Исправьте путь и попробуйте снова", "Fix the folder path and try again");
            }
        }

        private void RenderToPng(string outPath)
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
                int pw = (int)Math.Ceiling((ActualWidth > 0 ? ActualWidth : Width) * dpiX / 96.0);
                int ph = (int)Math.Ceiling((ActualHeight > 0 ? ActualHeight : Height) * dpiY / 96.0);
                RenderTargetBitmap rtb = new RenderTargetBitmap(pw, ph, dpiX, dpiY, PixelFormats.Pbgra32);
                rtb.Render(this);
                PngBitmapEncoder enc = new PngBitmapEncoder();
                enc.Frames.Add(BitmapFrame.Create(rtb));
                string dir = Path.GetDirectoryName(outPath);
                if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir)) Directory.CreateDirectory(dir);
                using (FileStream fs = File.Create(outPath)) enc.Save(fs);
            }
            catch { }
        }

        private static Button MakeButton(string text, Color bg, Color fg, double width, double height, double radius)
        {
            Button b = new Button
            {
                Content = text,
                Height = height,
                Background = new SolidColorBrush(bg),
                Foreground = new SolidColorBrush(fg),
                BorderBrush = new SolidColorBrush(Color.FromArgb(65, 255, 255, 255)),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(12, 0, 12, 0),
                FontSize = 12.5,
                FontWeight = FontWeights.SemiBold,
                Cursor = Cursors.Hand
            };
            if (!double.IsNaN(width)) b.Width = width;

            ControlTemplate tpl = new ControlTemplate(typeof(Button));
            FrameworkElementFactory bd = new FrameworkElementFactory(typeof(Border));
            bd.Name = "bd";
            bd.SetValue(Border.CornerRadiusProperty, new CornerRadius(radius));
            bd.SetBinding(Border.BackgroundProperty, new System.Windows.Data.Binding("Background") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });
            bd.SetBinding(Border.BorderBrushProperty, new System.Windows.Data.Binding("BorderBrush") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });
            bd.SetBinding(Border.BorderThicknessProperty, new System.Windows.Data.Binding("BorderThickness") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });
            bd.SetBinding(Border.PaddingProperty, new System.Windows.Data.Binding("Padding") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });

            FrameworkElementFactory cp = new FrameworkElementFactory(typeof(ContentPresenter));
            cp.SetValue(ContentPresenter.HorizontalAlignmentProperty, HorizontalAlignment.Center);
            cp.SetValue(ContentPresenter.VerticalAlignmentProperty, VerticalAlignment.Center);
            bd.AppendChild(cp);
            tpl.VisualTree = bd;

            Trigger hover = new Trigger { Property = UIElement.IsMouseOverProperty, Value = true };
            hover.Setters.Add(new Setter(UIElement.OpacityProperty, 0.88, "bd"));
            tpl.Triggers.Add(hover);

            Trigger disabled = new Trigger { Property = UIElement.IsEnabledProperty, Value = false };
            disabled.Setters.Add(new Setter(UIElement.OpacityProperty, 0.45, "bd"));
            tpl.Triggers.Add(disabled);

            b.Template = tpl;
            return b;
        }

        private static ControlTemplate BuildProgressBarTemplate()
        {
            ControlTemplate tpl = new ControlTemplate(typeof(ProgressBar));
            FrameworkElementFactory grid = new FrameworkElementFactory(typeof(Grid));
            grid.SetValue(FrameworkElement.ClipToBoundsProperty, true);

            FrameworkElementFactory track = new FrameworkElementFactory(typeof(Border));
            track.Name = "PART_Track";
            track.SetValue(Border.CornerRadiusProperty, new CornerRadius(4));
            track.SetBinding(Border.BackgroundProperty, new System.Windows.Data.Binding("Background") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });
            grid.AppendChild(track);

            FrameworkElementFactory indicator = new FrameworkElementFactory(typeof(Border));
            indicator.Name = "PART_Indicator";
            indicator.SetValue(Border.CornerRadiusProperty, new CornerRadius(4));
            indicator.SetValue(FrameworkElement.HorizontalAlignmentProperty, HorizontalAlignment.Left);
            indicator.SetBinding(Border.BackgroundProperty, new System.Windows.Data.Binding("Foreground") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });
            grid.AppendChild(indicator);

            tpl.VisualTree = grid;
            return tpl;
        }
    }
}
