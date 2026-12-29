using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Microsoft.Win32;

namespace PplLauncher
{
    public class HubViews
    {
        private readonly Action<string> onLog;
        private readonly Action<string> onToast;
        private readonly Action onCosmeticsChanged;

        // Palette matching MainWindow.cs 1:1
        private static readonly Color C_CARD = Color.FromArgb(228, 19, 29, 34);
        private static readonly Color C_CARD_SOFT = Color.FromArgb(210, 26, 39, 46);
        private static readonly Color C_ITEM_BG = Color.FromArgb(188, 22, 34, 40);
        private static readonly Color C_ITEM_BORDER = Color.FromArgb(62, 148, 179, 170);
        private static readonly Color C_INPUT_BG = Color.FromArgb(190, 10, 15, 18);
        private static readonly Color C_BORDER = Color.FromArgb(78, 148, 179, 170);
        private static readonly Color C_EMERALD = Color.FromRgb(34, 197, 94);
        private static readonly Color C_EMERALD_FG = Color.FromRgb(6, 20, 12);
        private static readonly Color C_SEL_BG = Color.FromArgb(55, 34, 197, 94);
        private static readonly Color C_SEL_BORDER = Color.FromArgb(170, 34, 197, 94);
        private static readonly Color C_TEXT = Color.FromRgb(241, 245, 249);
        private static readonly Color C_MUTED = Color.FromRgb(148, 163, 184);
        private static readonly Color C_WARN = Color.FromRgb(245, 158, 11);
        private static readonly Color C_ROSE = Color.FromRgb(244, 63, 94);
        private static readonly Color C_CANCEL_BG = Color.FromArgb(190, 58, 28, 34);
        private static readonly Color C_CANCEL_FG = Color.FromRgb(254, 202, 202);
        private static readonly Color C_CANCEL_BORDER = Color.FromArgb(130, 239, 68, 68);

        // =====================================================================
        // Wardrobe state & controls
        // =====================================================================
        private Grid wardrobeRoot;
        private ColumnDefinition wardrobeLeftCol;
        private ColumnDefinition wardrobeRightCol;
        private PplAvatar3DControl wardrobeAvatar3D;
        private string pendingSkinUsername = "";
        private string pendingSkinUuid = "";
        private bool hasPendingSkin;
        private TextBlock lblWardrobeHdr;
        private StackPanel wardrobeSlotsPanel;
        private Button btnImportCape;
        private Button btnClearWardrobe;
        private TextBlock lblWardrobeSlotTitle;
        private TextBlock lblWardrobeSlotSub;
        private StackPanel wardrobeItemsPanel;
        private string selectedWardrobeSlotKey = "";

        // =====================================================================
        // Screenshots state & controls
        // =====================================================================
        private Grid shotsRoot;
        private TextBlock lblShotsHdr;
        private TextBlock lblShotsCount;
        private Button btnShotsRefresh;
        private Button btnShotsFolder;
        private ScrollViewer shotsScroll;
        private WrapPanel shotsWrap;
        private Border shotsEmptyBox;
        private TextBlock lblShotsEmptyTitle;
        private TextBlock lblShotsEmptyHint;
        private List<ShotEntry> currentShots = new List<ShotEntry>();

        // =====================================================================
        // Schematics state & controls
        // =====================================================================
        private Grid schemRoot;
        private TextBox txtSchemSearch;
        private TextBlock phSchemSearch;
        private Button btnSchemToggleImport;
        private Button btnSchemFolder;
        private Button btnSchemFilterAll;
        private Button btnSchemFilterFav;
        private Button btnSchemFilterLikes;
        private Button btnSchemFilterLocal;
        private TextBlock lblSchemCount;
        private Border schemImportBar;
        private TextBox txtSchemImportUrl;
        private TextBlock phSchemImportUrl;
        private Button btnSchemDoImport;
        private Button btnSchemHideImport;
        private StackPanel schemListPanel;
        private string schemFilter = "all"; // "all" | "favorites" | "likes" | "local"
        private bool isSchemImporting;
        private bool customReposHydrated;
        private readonly HashSet<string> downloadingSchematicIds = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        private int lastAdventNyMode = -1;
        private static readonly SolidColorBrush BrushAdvGold = FreezeBrush(Color.FromRgb(250, 204, 21));
        private static readonly SolidColorBrush BrushAdvGoldTag = FreezeBrush(Color.FromRgb(253, 224, 71));
        private static readonly SolidColorBrush BrushAdvText = FreezeBrush(C_TEXT);
        private static readonly SolidColorBrush BrushAdvMint = FreezeBrush(Color.FromRgb(187, 247, 208));
        private static readonly SolidColorBrush BrushAdvEmerald = FreezeBrush(C_EMERALD);
        private static readonly DropShadowEffect EffectAdvGold = FreezeEffect(Color.FromRgb(250, 204, 21), 16, 0.55);
        private static readonly DropShadowEffect EffectAdvEmerald = FreezeEffect(C_EMERALD, 10, 0.25);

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

        // =====================================================================
        // Advent state & controls
        // =====================================================================
        private Grid adventRoot;
        private TextBlock lblAdventTitle;
        private TextBlock lblAdventSub;
        private TextBlock lblAdventCountdown;
        private TextBlock lblAdventYear;
        private Button btnAdventClaimAll;
        private ScrollViewer adventScroll;
        private UniformGrid adventGrid;
        private bool adventScrolledToToday;
        private Border adventStripDateBadge;
        private TextBlock lblAdventStripDate;
        private TextBlock lblAdventSelTitle;
        private TextBlock lblAdventSelDesc;
        private Button btnAdventEquip;
        private int selectedAdventDay = 1;
        private int lastAdventUnlockedCount = -1;
        private int lastAdventDisplayYear = -1;

        public HubViews(Action<string> onLog, Action<string> onToast, Action onCosmeticsChanged)
        {
            this.onLog = onLog;
            this.onToast = onToast;
            this.onCosmeticsChanged = onCosmeticsChanged;
        }

        public void SetPlayerSkin(string username, string uuid)
        {
            pendingSkinUsername = username ?? "";
            pendingSkinUuid = uuid ?? "";
            hasPendingSkin = true;
            if (wardrobeAvatar3D != null)
            {
                try { wardrobeAvatar3D.SetPlayerSkin(pendingSkinUsername, pendingSkinUuid); } catch { }
            }
        }

        public void RefreshCosmeticsPreview()
        {
            if (wardrobeAvatar3D != null)
            {
                try { wardrobeAvatar3D.RefreshCosmetics(); } catch { }
            }
        }

        public void SetExpandedLayout(bool maximized)
        {
            if (wardrobeLeftCol != null)
            {
                wardrobeLeftCol.Width = new GridLength(maximized ? 290 : 250);
            }
            if (wardrobeRightCol != null)
            {
                wardrobeRightCol.Width = new GridLength(maximized ? 400 : 340);
            }
        }

        public void StopAnimations()
        {
            if (wardrobeAvatar3D != null)
            {
                try { wardrobeAvatar3D.StopAnimation(); } catch { }
            }
        }

        public void SetWindowMinimized(bool minimized)
        {
            if (wardrobeAvatar3D != null)
            {
                try { wardrobeAvatar3D.SetWindowMinimized(minimized); } catch { }
            }
        }

        private void NotifyCosmeticsUpdated()
        {
            RefreshCosmeticsPreview();
            if (onCosmeticsChanged != null)
            {
                try { onCosmeticsChanged(); } catch { }
            }
        }

        private void SetWardrobeYawForSlot(string slotKey)
        {
            if (wardrobeAvatar3D == null || string.IsNullOrEmpty(slotKey)) return;
            string u = slotKey.Trim().ToUpperInvariant();
            try
            {
                if (u == "CAPES" || u == "WINGS" || u == "BACK")
                {
                    wardrobeAvatar3D.SetYaw(180.0);
                }
                else
                {
                    wardrobeAvatar3D.SetYaw(18.0);
                }
            }
            catch { }
        }

        private void Log(string msg)
        {
            if (onLog != null && !string.IsNullOrEmpty(msg))
            {
                try { onLog(msg); } catch { }
            }
        }

        private void Toast(string msg)
        {
            if (onToast != null && !string.IsNullOrEmpty(msg))
            {
                try { onToast(msg); } catch { }
            }
        }

        // =====================================================================
        // PUBLIC API: ApplyStrings, RefreshTab, StopAudio
        // =====================================================================

        public void ApplyStrings()
        {
            // Wardrobe
            if (lblWardrobeHdr != null)
            {
                lblWardrobeHdr.Text = Lang.T("ГАРДЕРОБ PPL", "PPL WARDROBE");
                btnImportCape.Content = Lang.T("+ Плащ PNG", "+ Cape PNG");
                btnClearWardrobe.Content = Lang.T("Снять всё", "Clear all");
                lblWardrobeSlotSub.Text = Lang.T("Локальная косметика PPL", "Local PPL cosmetics");
                RefreshWardrobeUi();
            }

            // Screenshots
            if (lblShotsHdr != null)
            {
                lblShotsHdr.Text = Lang.T("СНИМКИ ЭКРАНА", "SCREENSHOTS");
                btnShotsRefresh.Content = Lang.T("Обновить", "Refresh");
                btnShotsFolder.Content = Lang.T("Папка снимков", "Shots folder");
                lblShotsEmptyTitle.Text = Lang.T(
                    "Снимков пока нет — сделай скриншот в игре клавишей F2",
                    "No screenshots yet — press F2 in-game to take one"
                );
                lblShotsEmptyHint.Text = Lang.T(
                    "Папка снимков: instance\\screenshots",
                    "Screenshots folder: instance\\screenshots"
                );
                if (shotsRoot != null && shotsRoot.Visibility == Visibility.Visible)
                {
                    RenderShotsGallery();
                }
                else if (lblShotsCount != null)
                {
                    lblShotsCount.Text = Lang.T("Всего снимков: ", "Total screenshots: ") + currentShots.Count;
                }
            }

            // Schematics
            if (txtSchemSearch != null)
            {
                phSchemSearch.Text = Lang.T(
                    "Поиск схем (ферма, дом, redstone...)",
                    "Search schematics (farm, house, redstone...)"
                );
                btnSchemToggleImport.Content = Lang.T("+ URL / Репо", "+ URL / Repo");
                btnSchemFolder.Content = Lang.T("Папка", "Folder");
                btnSchemFilterAll.Content = Lang.T("Все", "All");
                btnSchemFilterFav.Content = Lang.T("Избранное ★", "Favorites ★");
                btnSchemFilterLikes.Content = Lang.T("Лайки ♥", "Likes ♥");
                btnSchemFilterLocal.Content = Lang.T("Локальные", "Local");
                phSchemImportUrl.Text = Lang.T(
                    "GitHub owner/repo или прямая ссылка на .litematic...",
                    "GitHub owner/repo or direct .litematic URL..."
                );
                btnSchemDoImport.Content = isSchemImporting
                    ? Lang.T("Импорт...", "Importing...")
                    : Lang.T("Импортировать", "Import");
                btnSchemHideImport.Content = Lang.T("Скрыть", "Hide");
                try { HubSchematics.RefreshLocals(); } catch { }
                UpdateSchemFilterVisuals();
                RenderSchematicsList();
            }

            // Advent
            if (lblAdventTitle != null)
            {
                lblAdventTitle.Text = Lang.T("АДВЕНТ-КАЛЕНДАРЬ PPL", "PPL ADVENT CALENDAR");
                btnAdventClaimAll.Content = Lang.T("Открыть доступные", "Claim available");
                RefreshAdventUi();
            }
        }

        public void RefreshTab(string tabKey)
        {
            if (string.IsNullOrEmpty(tabKey)) return;

            if (string.Equals(tabKey, "wardrobe", StringComparison.OrdinalIgnoreCase))
            {
                try { HubCosmetics.Load(); } catch (Exception ex) { Log("[Wardrobe] Load error: " + ex.Message); }
                if (wardrobeRoot != null)
                {
                    RefreshWardrobeUi();
                    RefreshCosmeticsPreview();
                }
            }
            else if (string.Equals(tabKey, "shots", StringComparison.OrdinalIgnoreCase))
            {
                ReloadShotsData();
                if (shotsRoot != null) RenderShotsGallery();
            }
            else if (string.Equals(tabKey, "schematics", StringComparison.OrdinalIgnoreCase))
            {
                try
                {
                    List<SchematicEntry> snap = HubSchematics.GetCatalogSnapshot();
                    if (snap == null || snap.Count == 0)
                    {
                        HubSchematics.Load();
                    }
                    else
                    {
                        HubSchematics.RefreshLocals();
                    }
                }
                catch (Exception ex)
                {
                    Log("[Schematics] Load error: " + ex.Message);
                }
                HydrateCustomReposOnceAsync();
                if (schemRoot != null) RenderSchematicsList();
            }
            else if (string.Equals(tabKey, "advent", StringComparison.OrdinalIgnoreCase))
            {
                try { HubCosmetics.Load(); } catch (Exception ex) { Log("[Advent] Load error: " + ex.Message); }
                if (adventRoot != null)
                {
                    RefreshAdventUi();
                    ScrollAdventToToday();
                }
            }
        }

        // =====================================================================
        // 1. WARDROBE VIEW (Гардероб PPL)
        // =====================================================================

        public Grid BuildWardrobeView()
        {
            Grid g = new Grid();
            wardrobeLeftCol = new ColumnDefinition { Width = new GridLength(250) };
            wardrobeRightCol = new ColumnDefinition { Width = new GridLength(340) };
            g.ColumnDefinitions.Add(wardrobeLeftCol);
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(14) });
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(14) });
            g.ColumnDefinitions.Add(wardrobeRightCol);

            // Col 0: Slots Card (Padding 16,16,16,16)
            Border leftCard = MakeCard(new Thickness(16, 16, 16, 16));
            Grid leftGrid = new Grid();
            leftGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            leftGrid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
            leftGrid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(10) });
            leftGrid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(34) });

            lblWardrobeHdr = MakeSectionHdr(Lang.T("ГАРДЕРОБ PPL", "PPL WARDROBE"));
            lblWardrobeHdr.Margin = new Thickness(0, 0, 0, 10);
            Grid.SetRow(lblWardrobeHdr, 0);
            leftGrid.Children.Add(lblWardrobeHdr);

            ScrollViewer slotsScroll = MakeScrollViewer();
            slotsScroll.Padding = new Thickness(0, 0, 4, 0);
            wardrobeSlotsPanel = new StackPanel();
            slotsScroll.Content = wardrobeSlotsPanel;
            Grid.SetRow(slotsScroll, 1);
            leftGrid.Children.Add(slotsScroll);

            // Bottom 2 equal parallel action buttons (1* | 8 | 1*, Height=34)
            Grid leftActions = new Grid();
            leftActions.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            leftActions.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(8) });
            leftActions.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

            btnImportCape = MakeActionBtn(Lang.T("+ Плащ PNG", "+ Cape PNG"), C_CARD_SOFT, C_TEXT, 34);
            btnImportCape.FontSize = 11.5;
            btnImportCape.Padding = new Thickness(6, 0, 6, 0);
            btnImportCape.Template = BuildRoundTemplate(8);
            btnImportCape.Click += OnImportCapeClick;
            Grid.SetColumn(btnImportCape, 0);
            leftActions.Children.Add(btnImportCape);

            btnClearWardrobe = MakeActionBtn(Lang.T("Снять всё", "Clear all"), C_CANCEL_BG, C_CANCEL_FG, 34);
            btnClearWardrobe.BorderBrush = new SolidColorBrush(C_CANCEL_BORDER);
            btnClearWardrobe.FontSize = 11.5;
            btnClearWardrobe.Padding = new Thickness(6, 0, 6, 0);
            btnClearWardrobe.Template = BuildRoundTemplate(8);
            btnClearWardrobe.Click += OnClearWardrobeClick;
            Grid.SetColumn(btnClearWardrobe, 2);
            leftActions.Children.Add(btnClearWardrobe);

            Grid.SetRow(leftActions, 3);
            leftGrid.Children.Add(leftActions);
            leftCard.Child = leftGrid;
            Grid.SetColumn(leftCard, 0);
            g.Children.Add(leftCard);

            // Col 2: Live 3D Skin Preview Stage (1* — expands smoothly in fullscreen!)
            LinearGradientBrush stageBg = new LinearGradientBrush();
            stageBg.StartPoint = new Point(0.5, 0.0);
            stageBg.EndPoint = new Point(0.5, 1.0);
            stageBg.GradientStops.Add(new GradientStop(Color.FromArgb(238, 15, 42, 35), 0.0));
            stageBg.GradientStops.Add(new GradientStop(Color.FromArgb(232, 13, 28, 30), 0.55));
            stageBg.GradientStops.Add(new GradientStop(Color.FromArgb(238, 10, 18, 22), 1.0));

            Border stageCard = new Border
            {
                CornerRadius = new CornerRadius(14),
                BorderBrush = new SolidColorBrush(Color.FromArgb(95, 34, 197, 94)),
                BorderThickness = new Thickness(1),
                Background = stageBg,
                Padding = new Thickness(10),
                ClipToBounds = true
            };

            wardrobeAvatar3D = new PplAvatar3DControl(true);
            wardrobeAvatar3D.Background = Brushes.Transparent;
            wardrobeAvatar3D.BorderBrush = Brushes.Transparent;
            wardrobeAvatar3D.BorderThickness = new Thickness(0);
            wardrobeAvatar3D.CornerRadius = new CornerRadius(0);
            wardrobeAvatar3D.HorizontalAlignment = HorizontalAlignment.Stretch;
            wardrobeAvatar3D.VerticalAlignment = VerticalAlignment.Stretch;
            wardrobeAvatar3D.SetYaw(18.0);
            if (hasPendingSkin)
            {
                try { wardrobeAvatar3D.SetPlayerSkin(pendingSkinUsername, pendingSkinUuid); } catch { }
            }
            stageCard.Child = wardrobeAvatar3D;
            Grid.SetColumn(stageCard, 2);
            g.Children.Add(stageCard);

            // Col 4: Active Slot Items Card (Padding 18,16,18,16)
            Border rightCard = MakeCard(new Thickness(18, 16, 18, 16));
            Grid rightGrid = new Grid();
            rightGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            rightGrid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

            StackPanel rightHdr = new StackPanel { Margin = new Thickness(0, 0, 0, 12) };
            lblWardrobeSlotTitle = new TextBlock
            {
                Text = "",
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 18,
                FontWeight = FontWeights.Bold,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            lblWardrobeSlotSub = new TextBlock
            {
                Text = Lang.T("Локальная косметика PPL", "Local PPL cosmetics"),
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 11.5,
                Margin = new Thickness(0, 3, 0, 0),
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            rightHdr.Children.Add(lblWardrobeSlotTitle);
            rightHdr.Children.Add(lblWardrobeSlotSub);
            Grid.SetRow(rightHdr, 0);
            rightGrid.Children.Add(rightHdr);

            ScrollViewer itemsScroll = MakeScrollViewer();
            itemsScroll.Padding = new Thickness(0, 0, 4, 0);
            wardrobeItemsPanel = new StackPanel();
            itemsScroll.Content = wardrobeItemsPanel;
            Grid.SetRow(itemsScroll, 1);
            rightGrid.Children.Add(itemsScroll);

            rightCard.Child = rightGrid;
            Grid.SetColumn(rightCard, 4);
            g.Children.Add(rightCard);

            wardrobeRoot = g;
            RefreshWardrobeUi();
            SetWardrobeYawForSlot(selectedWardrobeSlotKey);
            return g;
        }

        private void OnImportCapeClick(object sender, RoutedEventArgs e)
        {
            try
            {
                OpenFileDialog dlg = new OpenFileDialog();
                dlg.Title = Lang.T("Выберите PNG-текстуру плаща", "Select custom cape PNG texture");
                dlg.Filter = "PNG Images (*.png)|*.png";
                dlg.Multiselect = false;
                bool? ok = dlg.ShowDialog();
                if (ok == true && !string.IsNullOrEmpty(dlg.FileName))
                {
                    bool imported = HubCosmetics.ImportCustomCape(dlg.FileName);
                    if (imported)
                    {
                        Log("[Wardrobe] Imported custom cape: " + dlg.FileName);
                        Toast(Lang.T("Плащ PNG импортирован и надет!", "Custom PNG cape imported and equipped!"));
                        selectedWardrobeSlotKey = "CAPES";
                        SetWardrobeYawForSlot("CAPES");
                        RefreshWardrobeUi();
                        NotifyCosmeticsUpdated();
                    }
                    else
                    {
                        Toast(Lang.T("Не удалось прочитать PNG файл плаща", "Could not read cape PNG image"));
                    }
                }
            }
            catch (Exception ex)
            {
                Log("[Wardrobe] Cape import error: " + ex.Message);
                Toast(Lang.T("Ошибка импорта плаща: ", "Cape import error: ") + ex.Message);
            }
        }

        private void OnClearWardrobeClick(object sender, RoutedEventArgs e)
        {
            try
            {
                HubCosmetics.ClearAll();
                Log("[Wardrobe] Cleared all equipped cosmetics.");
                Toast(Lang.T("Вся косметика снята", "All cosmetics unequipped"));
                RefreshWardrobeUi();
                NotifyCosmeticsUpdated();
            }
            catch (Exception ex)
            {
                Log("[Wardrobe] ClearAll error: " + ex.Message);
                Toast(Lang.T("Ошибка очистки: ", "Clear error: ") + ex.Message);
            }
        }

        private void RefreshWardrobeUi()
        {
            if (wardrobeSlotsPanel == null || wardrobeItemsPanel == null) return;
            wardrobeSlotsPanel.Children.Clear();
            wardrobeItemsPanel.Children.Clear();

            List<CosmeticSlot> slots = HubCosmetics.Slots;
            if (slots == null || slots.Count == 0)
            {
                lblWardrobeSlotTitle.Text = Lang.T("Гардероб", "Wardrobe");
                wardrobeItemsPanel.Children.Add(MakeCenteredNotice(
                    Lang.T("Каталог косметики пуст", "Cosmetics catalog is empty")
                ));
                return;
            }

            CosmeticSlot activeSlot = null;
            for (int i = 0; i < slots.Count; i++)
            {
                if (slots[i] != null && string.Equals(slots[i].Key, selectedWardrobeSlotKey, StringComparison.OrdinalIgnoreCase))
                {
                    activeSlot = slots[i];
                    break;
                }
            }
            if (activeSlot == null)
            {
                activeSlot = slots[0];
                selectedWardrobeSlotKey = activeSlot.Key ?? "";
            }

            List<CosmeticSlot> mainSlots = new List<CosmeticSlot>();
            List<CosmeticSlot> accSlots = new List<CosmeticSlot>();
            for (int i = 0; i < slots.Count; i++)
            {
                CosmeticSlot s = slots[i];
                if (s == null) continue;
                if (s.IsMain) mainSlots.Add(s);
                else accSlots.Add(s);
            }

            if (mainSlots.Count > 0)
            {
                wardrobeSlotsPanel.Children.Add(MakeSubGroupHeader(Lang.T("Основное", "Main"), false));
                for (int i = 0; i < mainSlots.Count; i++)
                {
                    wardrobeSlotsPanel.Children.Add(BuildWardrobeSlotRow(mainSlots[i], activeSlot));
                }
            }

            if (accSlots.Count > 0)
            {
                wardrobeSlotsPanel.Children.Add(MakeSubGroupHeader(Lang.T("Аксессуары", "Accessories"), mainSlots.Count > 0));
                for (int i = 0; i < accSlots.Count; i++)
                {
                    wardrobeSlotsPanel.Children.Add(BuildWardrobeSlotRow(accSlots[i], activeSlot));
                }
            }

            // Right Column: Active slot header + item cards
            lblWardrobeSlotTitle.Text = string.IsNullOrEmpty(activeSlot.Title) ? activeSlot.Key : activeSlot.Title;
            string currentSelectedKey = "";
            try { currentSelectedKey = HubCosmetics.GetSelected(activeSlot.Key) ?? ""; } catch { }

            List<CosmeticItem> items = activeSlot.Items;
            if (items == null || items.Count == 0)
            {
                wardrobeItemsPanel.Children.Add(MakeCenteredNotice(
                    Lang.T("В этом слоте пока нет предметов", "No items in this slot yet")
                ));
                return;
            }

            for (int i = 0; i < items.Count; i++)
            {
                CosmeticItem item = items[i];
                if (item == null) continue;
                bool isActive = string.Equals(item.Key, currentSelectedKey, StringComparison.OrdinalIgnoreCase);
                wardrobeItemsPanel.Children.Add(BuildWardrobeItemCard(activeSlot.Key, item, isActive));
            }
        }

        private UIElement BuildWardrobeSlotRow(CosmeticSlot slot, CosmeticSlot activeSlot)
        {
            bool isSelectedSlot = (activeSlot != null && string.Equals(slot.Key, activeSlot.Key, StringComparison.OrdinalIgnoreCase));
            string selKey = "";
            CosmeticItem selItem = null;
            try
            {
                selKey = HubCosmetics.GetSelected(slot.Key) ?? "";
                selItem = HubCosmetics.GetSelectedItem(slot.Key);
            }
            catch { }

            bool hasEquipped = IsEquippedKey(selKey);

            Border row = new Border
            {
                Height = 46,
                CornerRadius = new CornerRadius(10),
                Background = new SolidColorBrush(isSelectedSlot ? C_SEL_BG : C_ITEM_BG),
                BorderBrush = new SolidColorBrush(isSelectedSlot ? C_SEL_BORDER : C_ITEM_BORDER),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(12, 6, 12, 6),
                Margin = new Thickness(0, 0, 0, 6),
                Cursor = Cursors.Hand
            };

            Grid rg = new Grid();
            rg.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            rg.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

            if (isSelectedSlot)
            {
                Border accent = new Border
                {
                    Width = 3,
                    Height = 24,
                    CornerRadius = new CornerRadius(1.5),
                    Background = new SolidColorBrush(C_EMERALD),
                    Margin = new Thickness(0, 0, 9, 0),
                    VerticalAlignment = VerticalAlignment.Center
                };
                Grid.SetColumn(accent, 0);
                rg.Children.Add(accent);
            }

            StackPanel txt = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            TextBlock title = new TextBlock
            {
                Text = string.IsNullOrEmpty(slot.Title) ? slot.Key : slot.Title,
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 13,
                FontWeight = FontWeights.SemiBold,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            string eqName = (selItem != null && !string.IsNullOrEmpty(selItem.Title))
                ? selItem.Title
                : Lang.T("Не выбрано", "None");
            TextBlock sub = new TextBlock
            {
                Text = eqName,
                Foreground = new SolidColorBrush(hasEquipped ? C_EMERALD : C_MUTED),
                FontSize = 11,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            txt.Children.Add(title);
            txt.Children.Add(sub);
            Grid.SetColumn(txt, 1);
            rg.Children.Add(txt);

            row.Child = rg;

            string capturedSlotKey = slot.Key;
            row.MouseLeftButtonDown += delegate(object s, MouseButtonEventArgs ev)
            {
                ev.Handled = true;
                selectedWardrobeSlotKey = capturedSlotKey;
                SetWardrobeYawForSlot(capturedSlotKey);
                RefreshWardrobeUi();
            };

            return row;
        }

        private UIElement BuildWardrobeItemCard(string slotKey, CosmeticItem item, bool isActive)
        {
            Border card = new Border
            {
                Height = 56,
                CornerRadius = new CornerRadius(10),
                Background = new SolidColorBrush(isActive ? C_SEL_BG : C_ITEM_BG),
                BorderBrush = new SolidColorBrush(isActive ? C_SEL_BORDER : C_ITEM_BORDER),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(14, 8, 12, 8),
                Margin = new Thickness(0, 0, 0, 8),
                Cursor = Cursors.Hand
            };

            Grid cg = new Grid();
            cg.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            cg.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(10) });
            cg.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(96) });

            string itemTitle = string.IsNullOrEmpty(item.Title) ? item.Key : item.Title;
            StackPanel info = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            TextBlock lblTitle = new TextBlock
            {
                Text = itemTitle,
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 13,
                FontWeight = FontWeights.SemiBold,
                TextTrimming = TextTrimming.CharacterEllipsis,
                ToolTip = itemTitle
            };
            TextBlock lblDesc = new TextBlock
            {
                Text = item.Desc ?? "",
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 11,
                Margin = new Thickness(0, 2, 0, 0),
                TextTrimming = TextTrimming.CharacterEllipsis,
                ToolTip = string.IsNullOrEmpty(item.Desc) ? null : item.Desc
            };
            info.Children.Add(lblTitle);
            info.Children.Add(lblDesc);
            Grid.SetColumn(info, 0);
            cg.Children.Add(info);

            string capturedSlotKey = slotKey;
            string capturedItemKey = item.Key;
            string capturedItemTitle = itemTitle;

            Action equipAction = delegate
            {
                try
                {
                    HubCosmetics.SetSelected(capturedSlotKey, capturedItemKey);
                    Log("[Wardrobe] Selected " + capturedSlotKey + " = " + capturedItemKey);
                    if (IsEquippedKey(capturedItemKey))
                        Toast(Lang.T("Надето: ", "Equipped: ") + capturedItemTitle);
                    else
                        Toast(Lang.T("Слот очищен", "Slot cleared"));
                    RefreshWardrobeUi();
                    NotifyCosmeticsUpdated();
                }
                catch (Exception ex)
                {
                    Log("[Wardrobe] Equip error: " + ex.Message);
                    Toast(Lang.T("Ошибка сохранения косметики", "Failed to save cosmetic"));
                }
            };

            if (isActive)
            {
                Border pill = new Border
                {
                    Width = 96,
                    Height = 32,
                    CornerRadius = new CornerRadius(8),
                    Background = new SolidColorBrush(C_EMERALD),
                    Padding = new Thickness(6, 0, 6, 0),
                    VerticalAlignment = VerticalAlignment.Center
                };
                TextBlock pillTxt = new TextBlock
                {
                    Text = Lang.T("✓ Надето", "✓ Equipped"),
                    Foreground = new SolidColorBrush(C_EMERALD_FG),
                    FontSize = 11.5,
                    FontWeight = FontWeights.Bold,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center
                };
                pill.Child = pillTxt;
                Grid.SetColumn(pill, 2);
                cg.Children.Add(pill);
            }
            else
            {
                Button btnEquip = MakeCompactBtn(Lang.T("Надеть", "Equip"), C_CARD_SOFT, C_TEXT);
                btnEquip.Width = 96;
                btnEquip.Height = 32;
                btnEquip.FontSize = 11.5;
                btnEquip.Padding = new Thickness(6, 0, 6, 0);
                btnEquip.Click += delegate(object s, RoutedEventArgs ev)
                {
                    ev.Handled = true;
                    equipAction();
                };
                Grid.SetColumn(btnEquip, 2);
                cg.Children.Add(btnEquip);
            }

            card.Child = cg;
            card.MouseLeftButtonDown += delegate(object s, MouseButtonEventArgs ev)
            {
                ev.Handled = true;
                equipAction();
            };

            return card;
        }

        private static bool IsEquippedKey(string key)
        {
            if (string.IsNullOrWhiteSpace(key)) return false;
            string u = key.Trim().ToUpperInvariant();
            return u != "NONE" && u != "OFF" && u != "EMPTY" && u != "FALSE";
        }

        // =====================================================================
        // 3. SCREENSHOTS VIEW (Снимки экрана)
        // =====================================================================

        public Grid BuildShotsView()
        {
            Grid g = new Grid();
            g.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            g.RowDefinitions.Add(new RowDefinition { Height = new GridLength(12) });
            g.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

            // Top Bar Card
            Border topCard = MakeCard(new Thickness(24, 16, 24, 16));
            Grid topGrid = new Grid();
            topGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            topGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            StackPanel leftInfo = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            lblShotsHdr = MakeSectionHdr(Lang.T("СНИМКИ ЭКРАНА", "SCREENSHOTS"));
            lblShotsCount = new TextBlock
            {
                Text = Lang.T("Всего снимков: 0", "Total screenshots: 0"),
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 13.5,
                FontWeight = FontWeights.SemiBold,
                Margin = new Thickness(0, 3, 0, 0),
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            leftInfo.Children.Add(lblShotsHdr);
            leftInfo.Children.Add(lblShotsCount);
            Grid.SetColumn(leftInfo, 0);
            topGrid.Children.Add(leftInfo);

            // 2 equal parallel buttons (Width=140 each, Height=36, gap=10)
            StackPanel rightBtns = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                VerticalAlignment = VerticalAlignment.Center
            };
            btnShotsRefresh = MakeActionBtn(Lang.T("Обновить", "Refresh"), C_CARD_SOFT, C_TEXT, 36);
            btnShotsRefresh.Width = 140;
            btnShotsRefresh.Click += delegate
            {
                ReloadShotsData();
                RenderShotsGallery();
                Toast(Lang.T("Галерея обновлена", "Screenshots refreshed"));
            };
            rightBtns.Children.Add(btnShotsRefresh);

            btnShotsFolder = MakeActionBtn(Lang.T("Папка снимков", "Shots folder"), C_EMERALD, C_EMERALD_FG, 36);
            btnShotsFolder.Width = 140;
            btnShotsFolder.FontWeight = FontWeights.Bold;
            btnShotsFolder.Margin = new Thickness(10, 0, 0, 0);
            btnShotsFolder.Click += delegate { OpenFolder(HubScreenshots.ShotsDir); };
            rightBtns.Children.Add(btnShotsFolder);

            Grid.SetColumn(rightBtns, 1);
            topGrid.Children.Add(rightBtns);
            topCard.Child = topGrid;
            Grid.SetRow(topCard, 0);
            g.Children.Add(topCard);

            // Main Gallery Card
            Border galCard = MakeCard(new Thickness(20, 18, 20, 18));
            Grid galHost = new Grid();

            shotsScroll = MakeScrollViewer();
            shotsWrap = new WrapPanel
            {
                Orientation = Orientation.Horizontal,
                HorizontalAlignment = HorizontalAlignment.Left
            };
            shotsScroll.Content = shotsWrap;
            galHost.Children.Add(shotsScroll);

            shotsEmptyBox = new Border
            {
                Visibility = Visibility.Collapsed,
                VerticalAlignment = VerticalAlignment.Center,
                HorizontalAlignment = HorizontalAlignment.Center,
                Padding = new Thickness(24, 18, 24, 18)
            };
            StackPanel emptyStack = new StackPanel
            {
                HorizontalAlignment = HorizontalAlignment.Center
            };
            lblShotsEmptyTitle = new TextBlock
            {
                Text = Lang.T(
                    "Снимков пока нет — сделай скриншот в игре клавишей F2",
                    "No screenshots yet — press F2 in-game to take one"
                ),
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 14,
                FontWeight = FontWeights.SemiBold,
                HorizontalAlignment = HorizontalAlignment.Center,
                TextAlignment = TextAlignment.Center,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            lblShotsEmptyHint = new TextBlock
            {
                Text = Lang.T(
                    "Папка снимков: instance\\screenshots",
                    "Screenshots folder: instance\\screenshots"
                ),
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 12,
                Margin = new Thickness(0, 6, 0, 0),
                HorizontalAlignment = HorizontalAlignment.Center,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            emptyStack.Children.Add(lblShotsEmptyTitle);
            emptyStack.Children.Add(lblShotsEmptyHint);
            shotsEmptyBox.Child = emptyStack;
            galHost.Children.Add(shotsEmptyBox);

            galCard.Child = galHost;
            Grid.SetRow(galCard, 2);
            g.Children.Add(galCard);

            shotsRoot = g;
            ReloadShotsData();
            return g;
        }

        private void ReloadShotsData()
        {
            try
            {
                List<ShotEntry> loaded = HubScreenshots.LoadShots();
                currentShots = loaded ?? new List<ShotEntry>();
            }
            catch (Exception ex)
            {
                Log("[Shots] Load error: " + ex.Message);
                currentShots = new List<ShotEntry>();
            }
        }

        private void RenderShotsGallery()
        {
            if (shotsWrap == null || lblShotsCount == null) return;
            lblShotsCount.Text = Lang.T("Всего снимков: ", "Total screenshots: ") + currentShots.Count;
            shotsWrap.Children.Clear();

            if (currentShots.Count == 0)
            {
                shotsScroll.Visibility = Visibility.Collapsed;
                shotsEmptyBox.Visibility = Visibility.Visible;
                return;
            }

            shotsScroll.Visibility = Visibility.Visible;
            shotsEmptyBox.Visibility = Visibility.Collapsed;

            for (int i = 0; i < currentShots.Count; i++)
            {
                ShotEntry shot = currentShots[i];
                if (shot == null) continue;
                shotsWrap.Children.Add(BuildShotCard(shot));
            }
        }

        private UIElement BuildShotCard(ShotEntry shot)
        {
            Border card = new Border
            {
                Width = 286,
                Height = 204,
                CornerRadius = new CornerRadius(12),
                Background = new SolidColorBrush(C_ITEM_BG),
                BorderBrush = new SolidColorBrush(C_ITEM_BORDER),
                BorderThickness = new Thickness(1),
                Margin = new Thickness(0, 0, 12, 12),
                Padding = new Thickness(10, 10, 10, 10)
            };

            Grid cg = new Grid();
            cg.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
            cg.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            cg.RowDefinitions.Add(new RowDefinition { Height = new GridLength(28) });

            string capturedPath = shot.FullPath;
            string capturedName = string.IsNullOrEmpty(shot.FileName) ? Path.GetFileName(capturedPath ?? "") : shot.FileName;

            // 16:9 thumbnail box
            Border imgWrap = new Border
            {
                CornerRadius = new CornerRadius(8),
                Background = new SolidColorBrush(C_INPUT_BG),
                BorderBrush = new SolidColorBrush(Color.FromArgb(45, 255, 255, 255)),
                BorderThickness = new Thickness(1),
                ClipToBounds = true,
                Cursor = Cursors.Hand
            };
            BitmapImage thumb = LoadBitmapSafe(capturedPath, 320);
            if (thumb != null)
            {
                imgWrap.Child = new Image
                {
                    Source = thumb,
                    Stretch = Stretch.UniformToFill
                };
            }
            else
            {
                imgWrap.Child = new TextBlock
                {
                    Text = "IMG",
                    Foreground = new SolidColorBrush(C_MUTED),
                    FontSize = 12,
                    FontWeight = FontWeights.SemiBold,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center
                };
            }
            imgWrap.MouseLeftButtonDown += delegate { OpenFileDefault(capturedPath); };
            Grid.SetRow(imgWrap, 0);
            cg.Children.Add(imgWrap);

            // Filename + meta
            StackPanel metaStack = new StackPanel { Margin = new Thickness(0, 6, 0, 6) };
            TextBlock lblName = new TextBlock
            {
                Text = capturedName,
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 12,
                FontWeight = FontWeights.SemiBold,
                TextTrimming = TextTrimming.CharacterEllipsis,
                ToolTip = capturedName
            };
            long kb = Math.Max(1, (shot.SizeBytes + 512) / 1024);
            string dateStr = shot.Modified.ToString("dd.MM.yyyy HH:mm");
            TextBlock lblMeta = new TextBlock
            {
                Text = JoinDot(dateStr, kb + " KB"),
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 10.5,
                Margin = new Thickness(0, 1, 0, 0),
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            metaStack.Children.Add(lblName);
            metaStack.Children.Add(lblMeta);
            Grid.SetRow(metaStack, 1);
            cg.Children.Add(metaStack);

            // 3 equal compact buttons (Height=28)
            Grid btnRow = new Grid();
            btnRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            btnRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(6) });
            btnRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            btnRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(6) });
            btnRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

            Button btnOpen = MakeMiniBtn(Lang.T("Открыть", "Open"), C_CARD_SOFT, C_TEXT);
            btnOpen.Click += delegate { OpenFileDefault(capturedPath); };
            Grid.SetColumn(btnOpen, 0);
            btnRow.Children.Add(btnOpen);

            Button btnCopy = MakeMiniBtn(Lang.T("Копировать", "Copy"), C_CARD_SOFT, C_TEXT);
            btnCopy.Click += delegate
            {
                try
                {
                    BitmapImage full = LoadBitmapSafe(capturedPath, 0);
                    if (full != null)
                    {
                        Clipboard.SetImage(full);
                        Toast(Lang.T("Снимок скопирован в буфер", "Screenshot copied to clipboard"));
                    }
                    else
                    {
                        Toast(Lang.T("Не удалось загрузить изображение", "Failed to load image"));
                    }
                }
                catch (Exception ex)
                {
                    Log("[Shots] Clipboard copy error: " + ex.Message);
                    Toast(Lang.T("Ошибка копирования снимка", "Clipboard copy failed"));
                }
            };
            Grid.SetColumn(btnCopy, 2);
            btnRow.Children.Add(btnCopy);

            Button btnDel = MakeMiniBtn(Lang.T("Удалить", "Delete"), C_CANCEL_BG, C_CANCEL_FG);
            btnDel.BorderBrush = new SolidColorBrush(C_CANCEL_BORDER);
            btnDel.Click += delegate
            {
                try
                {
                    bool deleted = HubScreenshots.DeleteShot(capturedPath);
                    ReloadShotsData();
                    RenderShotsGallery();
                    if (deleted)
                    {
                        Log("[Shots] Deleted: " + capturedName);
                        Toast(Lang.T("Снимок удалён", "Screenshot deleted"));
                    }
                    else
                    {
                        Toast(Lang.T("Не удалось удалить снимок", "Could not delete screenshot"));
                    }
                }
                catch (Exception ex)
                {
                    Log("[Shots] Delete error: " + ex.Message);
                    Toast(Lang.T("Ошибка удаления снимка", "Failed to delete screenshot"));
                }
            };
            Grid.SetColumn(btnDel, 4);
            btnRow.Children.Add(btnDel);

            Grid.SetRow(btnRow, 2);
            cg.Children.Add(btnRow);

            card.Child = cg;
            return card;
        }

        // =====================================================================
        // 4. SCHEMATICS VIEW (Схемы Litematica)
        // =====================================================================

        public Grid BuildSchematicsView()
        {
            Grid g = new Grid();
            g.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            g.RowDefinitions.Add(new RowDefinition { Height = new GridLength(12) });
            g.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

            // Top Search & Filter Card
            Border topCard = MakeCard(new Thickness(24, 16, 24, 16));
            StackPanel topStack = new StackPanel();

            // Row A: Search TextBox + 2 equal parallel buttons (Width=130 each, Height=36, gap=10)
            Grid rowA = new Grid { Height = 36 };
            rowA.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            rowA.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(10) });
            rowA.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(130) });
            rowA.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(10) });
            rowA.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(130) });

            Border searchWrap = MakeInputBox(
                Lang.T("Поиск схем (ферма, дом, redstone...)", "Search schematics (farm, house, redstone...)"),
                36,
                out txtSchemSearch,
                out phSchemSearch
            );
            txtSchemSearch.TextChanged += delegate { RenderSchematicsList(); };
            Grid.SetColumn(searchWrap, 0);
            rowA.Children.Add(searchWrap);

            btnSchemToggleImport = MakeActionBtn(Lang.T("+ URL / Репо", "+ URL / Repo"), C_EMERALD, C_EMERALD_FG, 36);
            btnSchemToggleImport.FontWeight = FontWeights.Bold;
            btnSchemToggleImport.Click += delegate
            {
                schemImportBar.Visibility = (schemImportBar.Visibility == Visibility.Visible)
                    ? Visibility.Collapsed
                    : Visibility.Visible;
                if (schemImportBar.Visibility == Visibility.Visible && txtSchemImportUrl != null)
                {
                    txtSchemImportUrl.Focus();
                }
            };
            Grid.SetColumn(btnSchemToggleImport, 2);
            rowA.Children.Add(btnSchemToggleImport);

            btnSchemFolder = MakeActionBtn(Lang.T("Папка", "Folder"), C_CARD_SOFT, C_TEXT, 36);
            btnSchemFolder.Click += delegate { OpenFolder(HubSchematics.SchematicsDir); };
            Grid.SetColumn(btnSchemFolder, 4);
            rowA.Children.Add(btnSchemFolder);
            topStack.Children.Add(rowA);

            // Row B: 4 equal parallel filter pills (Width=440 total, Height=32) + count summary on right
            Grid rowB = new Grid { Margin = new Thickness(0, 10, 0, 0) };
            rowB.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(440) });
            rowB.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

            Grid pills = new Grid { Width = 440, Height = 32 };
            pills.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            pills.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(6) });
            pills.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            pills.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(6) });
            pills.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            pills.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(6) });
            pills.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

            btnSchemFilterAll = MakeCompactBtn(Lang.T("Все", "All"), C_EMERALD, C_EMERALD_FG);
            btnSchemFilterAll.Click += delegate { SetSchemFilter("all"); };
            Grid.SetColumn(btnSchemFilterAll, 0);
            pills.Children.Add(btnSchemFilterAll);

            btnSchemFilterFav = MakeCompactBtn(Lang.T("Избранное ★", "Favorites ★"), C_CARD_SOFT, C_TEXT);
            btnSchemFilterFav.Click += delegate { SetSchemFilter("favorites"); };
            Grid.SetColumn(btnSchemFilterFav, 2);
            pills.Children.Add(btnSchemFilterFav);

            btnSchemFilterLikes = MakeCompactBtn(Lang.T("Лайки ♥", "Likes ♥"), C_CARD_SOFT, C_TEXT);
            btnSchemFilterLikes.Click += delegate { SetSchemFilter("likes"); };
            Grid.SetColumn(btnSchemFilterLikes, 4);
            pills.Children.Add(btnSchemFilterLikes);

            btnSchemFilterLocal = MakeCompactBtn(Lang.T("Локальные", "Local"), C_CARD_SOFT, C_TEXT);
            btnSchemFilterLocal.Click += delegate { SetSchemFilter("local"); };
            Grid.SetColumn(btnSchemFilterLocal, 6);
            pills.Children.Add(btnSchemFilterLocal);

            Grid.SetColumn(pills, 0);
            rowB.Children.Add(pills);

            lblSchemCount = new TextBlock
            {
                Text = Lang.T("Найдено: 0", "Found: 0"),
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 12,
                FontWeight = FontWeights.SemiBold,
                HorizontalAlignment = HorizontalAlignment.Right,
                VerticalAlignment = VerticalAlignment.Center,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            Grid.SetColumn(lblSchemCount, 1);
            rowB.Children.Add(lblSchemCount);
            topStack.Children.Add(rowB);

            // Collapsible inline "+ URL / Репо" bar
            schemImportBar = new Border
            {
                Visibility = Visibility.Collapsed,
                Margin = new Thickness(0, 10, 0, 0),
                CornerRadius = new CornerRadius(10),
                Background = new SolidColorBrush(Color.FromArgb(145, 11, 18, 22)),
                BorderBrush = new SolidColorBrush(C_ITEM_BORDER),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(10, 8, 10, 8)
            };
            Grid impGrid = new Grid { Height = 34 };
            impGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            impGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(8) });
            impGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(130) });
            impGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(8) });
            impGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(88) });

            Border impInput = MakeInputBox(
                Lang.T("GitHub owner/repo или прямая ссылка на .litematic...", "GitHub owner/repo or direct .litematic URL..."),
                34,
                out txtSchemImportUrl,
                out phSchemImportUrl
            );
            txtSchemImportUrl.KeyDown += delegate(object s, KeyEventArgs ev)
            {
                if (ev.Key == Key.Enter)
                {
                    ev.Handled = true;
                    RunSchemImportAsync();
                }
            };
            Grid.SetColumn(impInput, 0);
            impGrid.Children.Add(impInput);

            btnSchemDoImport = MakeCompactBtn(Lang.T("Импортировать", "Import"), C_EMERALD, C_EMERALD_FG);
            btnSchemDoImport.Height = 34;
            btnSchemDoImport.FontWeight = FontWeights.Bold;
            btnSchemDoImport.Click += delegate { RunSchemImportAsync(); };
            Grid.SetColumn(btnSchemDoImport, 2);
            impGrid.Children.Add(btnSchemDoImport);

            btnSchemHideImport = MakeCompactBtn(Lang.T("Скрыть", "Hide"), C_CARD_SOFT, C_TEXT);
            btnSchemHideImport.Height = 34;
            btnSchemHideImport.Click += delegate { schemImportBar.Visibility = Visibility.Collapsed; };
            Grid.SetColumn(btnSchemHideImport, 4);
            impGrid.Children.Add(btnSchemHideImport);

            schemImportBar.Child = impGrid;
            topStack.Children.Add(schemImportBar);

            topCard.Child = topStack;
            Grid.SetRow(topCard, 0);
            g.Children.Add(topCard);

            // Results List Card
            Border listCard = MakeCard(new Thickness(20, 16, 20, 16));
            ScrollViewer schemScroll = MakeScrollViewer();
            schemListPanel = new StackPanel();
            schemScroll.Content = schemListPanel;
            listCard.Child = schemScroll;
            Grid.SetRow(listCard, 2);
            g.Children.Add(listCard);

            schemRoot = g;
            UpdateSchemFilterVisuals();
            RenderSchematicsList();
            return g;
        }

        private async void HydrateCustomReposOnceAsync()
        {
            if (customReposHydrated) return;
            customReposHydrated = true;
            try
            {
                List<string> repos = HubSchematics.GetCustomReposSnapshot();
                if (repos == null || repos.Count == 0) return;
                int added = await HubSchematics.LoadCustomReposAsync();
                if (added > 0)
                {
                    Log("[Schematics] Restored " + added + " schematics from saved custom repos.");
                    RenderSchematicsList();
                }
            }
            catch (Exception ex)
            {
                Log("[Schematics] Custom repo restore error: " + ex.Message);
            }
        }

        private void SetSchemFilter(string filter)
        {
            schemFilter = filter;
            if (filter == "local")
            {
                try { HubSchematics.RefreshLocals(); } catch { }
            }
            UpdateSchemFilterVisuals();
            RenderSchematicsList();
        }

        private void UpdateSchemFilterVisuals()
        {
            if (btnSchemFilterAll == null) return;
            StyleTabPill(btnSchemFilterAll, schemFilter == "all");
            StyleTabPill(btnSchemFilterFav, schemFilter == "favorites");
            StyleTabPill(btnSchemFilterLikes, schemFilter == "likes");
            StyleTabPill(btnSchemFilterLocal, schemFilter == "local");
        }

        private async void RunSchemImportAsync()
        {
            if (isSchemImporting) return;
            string input = (txtSchemImportUrl != null ? txtSchemImportUrl.Text : "").Trim();
            if (string.IsNullOrEmpty(input))
            {
                Toast(Lang.T("Введите GitHub owner/repo или ссылку на .litematic", "Enter GitHub owner/repo or .litematic URL"));
                return;
            }

            isSchemImporting = true;
            if (btnSchemDoImport != null)
            {
                btnSchemDoImport.IsEnabled = false;
                btnSchemDoImport.Content = Lang.T("Импорт...", "Importing...");
            }

            try
            {
                int added = await HubSchematics.ImportFromUrlOrRepoAsync(input);
                HubSchematics.RefreshLocals();
                if (added > 0 && txtSchemImportUrl != null) txtSchemImportUrl.Text = "";
                Log("[Schematics] Imported from '" + input + "': " + added);
                Toast(added > 0
                    ? (Lang.T("Импортировано схем: ", "Schematics imported: ") + added)
                    : Lang.T("Новых .litematic не найдено", "No new .litematic files found"));
                RenderSchematicsList();
            }
            catch (Exception ex)
            {
                Log("[Schematics] Import error: " + ex.Message);
                Toast(Lang.T("Ошибка импорта: ", "Import error: ") + ex.Message);
            }
            finally
            {
                isSchemImporting = false;
                if (btnSchemDoImport != null)
                {
                    btnSchemDoImport.IsEnabled = true;
                    btnSchemDoImport.Content = Lang.T("Импортировать", "Import");
                }
            }
        }

        private void RenderSchematicsList()
        {
            if (schemListPanel == null || lblSchemCount == null) return;
            schemListPanel.Children.Clear();

            string query = (txtSchemSearch != null ? txtSchemSearch.Text : "").Trim().ToLowerInvariant();
            const int MaxVisible = 60;

            if (schemFilter == "local")
            {
                int totalLocal = 0;
                int shownLocal = 0;
                List<SchematicEntry> locals = HubSchematics.GetLocalsSnapshot();
                if (locals != null)
                {
                    for (int i = 0; i < locals.Count; i++)
                    {
                        SchematicEntry loc = locals[i];
                        if (loc == null) continue;
                        string fn = string.IsNullOrEmpty(loc.FileName) ? (loc.Name ?? "") : loc.FileName;
                        if (!MatchesQuery(query, loc.Name, fn, loc.Category, loc.Repo)) continue;
                        totalLocal++;
                        if (shownLocal < MaxVisible)
                        {
                            schemListPanel.Children.Add(BuildLocalSchematicRow(loc));
                            shownLocal++;
                        }
                    }
                }
                UpdateSchemCountLabel(totalLocal, shownLocal);
                if (totalLocal == 0)
                {
                    schemListPanel.Children.Add(MakeCenteredNotice(
                        Lang.T("Локальных схем в instance\\schematics пока нет", "No local schematics in instance\\schematics yet")
                    ));
                }
                return;
            }

            int totalMatched = 0;
            int shownCount = 0;
            List<SchematicEntry> catalog = HubSchematics.GetCatalogSnapshot();
            HashSet<string> likedIds = HubSchematics.GetLikedIdsSnapshot();
            HashSet<string> favIds = HubSchematics.GetFavoriteIdsSnapshot();
            HashSet<string> downloadedFiles = HubSchematics.GetDownloadedFilesSnapshot();

            if (catalog != null)
            {
                for (int i = 0; i < catalog.Count; i++)
                {
                    SchematicEntry entry = catalog[i];
                    if (entry == null) continue;
                    string id = entry.Id ?? "";
                    bool isLiked = likedIds != null && likedIds.Contains(id);
                    bool isFav = favIds != null && favIds.Contains(id);

                    if (schemFilter == "favorites" && !isFav) continue;
                    if (schemFilter == "likes" && !isLiked) continue;
                    if (!MatchesQuery(query, entry.Name, entry.Category, entry.Repo, entry.FileName)) continue;

                    totalMatched++;
                    if (shownCount < MaxVisible)
                    {
                        bool isDownloaded = !string.IsNullOrEmpty(entry.FileName)
                            && downloadedFiles != null
                            && downloadedFiles.Contains(entry.FileName);
                        schemListPanel.Children.Add(BuildCatalogSchematicRow(entry, isDownloaded, isLiked, isFav));
                        shownCount++;
                    }
                }
            }

            UpdateSchemCountLabel(totalMatched, shownCount);
            if (totalMatched == 0)
            {
                schemListPanel.Children.Add(MakeCenteredNotice(
                    Lang.T("Схемы по заданному фильтру не найдены", "No schematics matched your filter")
                ));
            }
        }

        private void UpdateSchemCountLabel(int total, int shown)
        {
            if (lblSchemCount == null) return;
            if (total > shown)
            {
                lblSchemCount.Text = Lang.T("Найдено: ", "Found: ") + total
                    + Lang.T(" (показано ", " (showing ") + shown + ")";
            }
            else
            {
                lblSchemCount.Text = Lang.T("Найдено: ", "Found: ") + total;
            }
        }

        private UIElement BuildCatalogSchematicRow(SchematicEntry entry, bool isDownloaded, bool isLiked, bool isFav)
        {
            Border row = new Border
            {
                Height = 56,
                CornerRadius = new CornerRadius(10),
                Background = new SolidColorBrush(C_ITEM_BG),
                BorderBrush = new SolidColorBrush(isDownloaded ? Color.FromArgb(115, 34, 197, 94) : C_ITEM_BORDER),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(14, 8, 14, 8),
                Margin = new Thickness(0, 0, 0, 8)
            };

            Grid rg = new Grid();
            rg.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            rg.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(12) });
            rg.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            string displayName = string.IsNullOrEmpty(entry.Name) ? (entry.FileName ?? entry.Id ?? "") : entry.Name;
            long sizeKb = entry.Size > 0 ? Math.Max(1, (entry.Size + 512) / 1024) : 0;
            string sizeLabel = sizeKb > 0 ? (sizeKb + " KB") : "";
            string meta = JoinDot(JoinDot(entry.Category, entry.Repo), sizeLabel);

            StackPanel info = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            TextBlock lblName = new TextBlock
            {
                Text = displayName,
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 13,
                FontWeight = FontWeights.SemiBold,
                TextTrimming = TextTrimming.CharacterEllipsis,
                ToolTip = displayName
            };
            TextBlock lblMeta = new TextBlock
            {
                Text = meta,
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 11,
                Margin = new Thickness(0, 2, 0, 0),
                TextTrimming = TextTrimming.CharacterEllipsis,
                ToolTip = string.IsNullOrEmpty(meta) ? null : meta
            };
            info.Children.Add(lblName);
            info.Children.Add(lblMeta);
            Grid.SetColumn(info, 0);
            rg.Children.Add(info);

            StackPanel btns = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                VerticalAlignment = VerticalAlignment.Center
            };

            SchematicEntry capturedEntry = entry;
            string capturedId = entry.Id ?? "";
            string capturedName = displayName;

            // Download button (Width=96)
            string dlKey = !string.IsNullOrEmpty(capturedId) ? capturedId : (entry.FileName ?? "");
            bool isDownloading = !string.IsNullOrEmpty(dlKey) && downloadingSchematicIds.Contains(dlKey);
            Button btnDl = MakeCompactBtn(
                isDownloading ? "..." : (isDownloaded ? Lang.T("✓ Скачано", "✓ Saved") : Lang.T("Скачать", "Download")),
                isDownloaded ? C_SEL_BG : C_EMERALD,
                isDownloaded ? C_EMERALD : C_EMERALD_FG
            );
            btnDl.Width = 96;
            btnDl.FontWeight = FontWeights.Bold;
            btnDl.IsEnabled = !isDownloading;
            if (isDownloaded) btnDl.BorderBrush = new SolidColorBrush(C_SEL_BORDER);
            btnDl.Click += async delegate
            {
                if (!string.IsNullOrEmpty(dlKey) && !downloadingSchematicIds.Add(dlKey)) return;
                btnDl.IsEnabled = false;
                btnDl.Content = "...";
                try
                {
                    bool ok = await HubSchematics.DownloadAsync(capturedEntry);
                    if (ok)
                    {
                        Log("[Schematics] Downloaded: " + capturedName);
                        Toast(Lang.T("Скачано: ", "Downloaded: ") + capturedName);
                    }
                    else
                    {
                        Toast(Lang.T("Не удалось скачать схему", "Failed to download schematic"));
                    }
                }
                catch (Exception ex)
                {
                    Log("[Schematics] Download error: " + ex.Message);
                    Toast(Lang.T("Ошибка скачивания: ", "Download error: ") + ex.Message);
                }
                finally
                {
                    if (!string.IsNullOrEmpty(dlKey)) downloadingSchematicIds.Remove(dlKey);
                }
                RenderSchematicsList();
            };
            btns.Children.Add(btnDl);

            // Like button ♥ (Width=34)
            Button btnLike = MakeCompactBtn(
                "♥",
                isLiked ? Color.FromArgb(60, C_ROSE.R, C_ROSE.G, C_ROSE.B) : C_CARD_SOFT,
                isLiked ? C_ROSE : C_MUTED
            );
            btnLike.Width = 34;
            btnLike.Padding = new Thickness(0);
            btnLike.Margin = new Thickness(6, 0, 0, 0);
            if (isLiked) btnLike.BorderBrush = new SolidColorBrush(Color.FromArgb(150, C_ROSE.R, C_ROSE.G, C_ROSE.B));
            btnLike.ToolTip = Lang.T("Лайк", "Like");
            btnLike.Click += delegate
            {
                try
                {
                    HubSchematics.ToggleLike(capturedId);
                    RenderSchematicsList();
                }
                catch (Exception ex) { Log("[Schematics] Like error: " + ex.Message); }
            };
            btns.Children.Add(btnLike);

            // Favorite button ★ (Width=34)
            Button btnFav = MakeCompactBtn(
                "★",
                isFav ? Color.FromArgb(60, C_WARN.R, C_WARN.G, C_WARN.B) : C_CARD_SOFT,
                isFav ? C_WARN : C_MUTED
            );
            btnFav.Width = 34;
            btnFav.Padding = new Thickness(0);
            btnFav.Margin = new Thickness(6, 0, 0, 0);
            if (isFav) btnFav.BorderBrush = new SolidColorBrush(Color.FromArgb(150, C_WARN.R, C_WARN.G, C_WARN.B));
            btnFav.ToolTip = Lang.T("В избранное", "Favorite");
            btnFav.Click += delegate
            {
                try
                {
                    HubSchematics.ToggleFavorite(capturedId);
                    RenderSchematicsList();
                }
                catch (Exception ex) { Log("[Schematics] Favorite error: " + ex.Message); }
            };
            btns.Children.Add(btnFav);

            // Share button (Width=104)
            string sharePayload = !string.IsNullOrEmpty(entry.Url) ? entry.Url : displayName;
            Button btnShare = MakeCompactBtn(Lang.T("Поделиться", "Share"), C_CARD_SOFT, C_TEXT);
            btnShare.Width = 104;
            btnShare.Margin = new Thickness(6, 0, 0, 0);
            btnShare.Click += delegate
            {
                CopyText(sharePayload);
                Toast(Lang.T("Скопировано: ", "Copied: ") + capturedName);
            };
            btns.Children.Add(btnShare);

            // Report button ! (Width=34)
            Button btnReport = MakeCompactBtn("!", C_CARD_SOFT, C_MUTED);
            btnReport.Width = 34;
            btnReport.Padding = new Thickness(0);
            btnReport.Margin = new Thickness(6, 0, 0, 0);
            btnReport.FontWeight = FontWeights.Bold;
            btnReport.ToolTip = Lang.T("Пожаловаться (reports.json)", "Report schematic (reports.json)");
            btnReport.Click += delegate
            {
                try
                {
                    HubSchematics.ReportSchematic(capturedEntry, "user_report");
                    Log("[Schematics] Reported: " + capturedName);
                    Toast(Lang.T("Жалоба сохранена в reports.json", "Report saved to reports.json"));
                }
                catch (Exception ex)
                {
                    Log("[Schematics] Report error: " + ex.Message);
                    Toast(Lang.T("Ошибка отправки жалобы", "Failed to save report"));
                }
            };
            btns.Children.Add(btnReport);

            Grid.SetColumn(btns, 2);
            rg.Children.Add(btns);

            row.Child = rg;
            return row;
        }

        private UIElement BuildLocalSchematicRow(SchematicEntry loc)
        {
            string fileName = string.IsNullOrEmpty(loc.FileName) ? (loc.Name ?? "") : loc.FileName;
            string fullPath = Path.Combine(HubSchematics.SchematicsDir ?? "", fileName);

            Border row = new Border
            {
                Height = 56,
                CornerRadius = new CornerRadius(10),
                Background = new SolidColorBrush(C_ITEM_BG),
                BorderBrush = new SolidColorBrush(Color.FromArgb(100, 34, 197, 94)),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(14, 8, 14, 8),
                Margin = new Thickness(0, 0, 0, 8)
            };

            Grid rg = new Grid();
            rg.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            rg.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(12) });
            rg.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            StackPanel info = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            TextBlock lblName = new TextBlock
            {
                Text = fileName,
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 13,
                FontWeight = FontWeights.SemiBold,
                TextTrimming = TextTrimming.CharacterEllipsis,
                ToolTip = fullPath
            };
            long kb = loc.Size > 0 ? Math.Max(1, (loc.Size + 512) / 1024) : 0;
            string meta = JoinDot(Lang.T("Локальный файл", "Local file"), kb > 0 ? (kb + " KB") : "");
            TextBlock lblMeta = new TextBlock
            {
                Text = meta,
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 11,
                Margin = new Thickness(0, 2, 0, 0),
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            info.Children.Add(lblName);
            info.Children.Add(lblMeta);
            Grid.SetColumn(info, 0);
            rg.Children.Add(info);

            StackPanel btns = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                VerticalAlignment = VerticalAlignment.Center
            };

            string capturedFull = fullPath;
            string capturedName = fileName;

            Button btnReveal = MakeCompactBtn(Lang.T("В папке", "Reveal"), C_CARD_SOFT, C_TEXT);
            btnReveal.Width = 96;
            btnReveal.Click += delegate { RevealInExplorer(capturedFull, HubSchematics.SchematicsDir); };
            btns.Children.Add(btnReveal);

            Button btnShare = MakeCompactBtn(Lang.T("Поделиться", "Share"), C_CARD_SOFT, C_TEXT);
            btnShare.Width = 104;
            btnShare.Margin = new Thickness(6, 0, 0, 0);
            btnShare.Click += delegate
            {
                CopyText(capturedName);
                Toast(Lang.T("Имя файла скопировано: ", "Filename copied: ") + capturedName);
            };
            btns.Children.Add(btnShare);

            Grid.SetColumn(btns, 2);
            rg.Children.Add(btns);

            row.Child = rg;
            return row;
        }

        private static bool MatchesQuery(string queryLower, string a, string b, string c, string d)
        {
            if (string.IsNullOrEmpty(queryLower)) return true;
            if (!string.IsNullOrEmpty(a) && a.ToLowerInvariant().IndexOf(queryLower, StringComparison.Ordinal) >= 0) return true;
            if (!string.IsNullOrEmpty(b) && b.ToLowerInvariant().IndexOf(queryLower, StringComparison.Ordinal) >= 0) return true;
            if (!string.IsNullOrEmpty(c) && c.ToLowerInvariant().IndexOf(queryLower, StringComparison.Ordinal) >= 0) return true;
            if (!string.IsNullOrEmpty(d) && d.ToLowerInvariant().IndexOf(queryLower, StringComparison.Ordinal) >= 0) return true;
            return false;
        }

        // =====================================================================
        // 5. ADVENT VIEW (Адвент-календарь PPL — 1 дек — 10 янв, по времени)
        // =====================================================================

        public Grid BuildAdventView()
        {
            Grid g = new Grid();

            Border card = MakeCard(new Thickness(24, 18, 24, 18));
            Grid inner = new Grid();
            inner.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            inner.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
            inner.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

            // Row 0: Header with big dynamic 2026 -> 2027 year display + Claim Available button
            Grid hdr = new Grid { Margin = new Thickness(0, 0, 0, 12) };
            hdr.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            hdr.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            StackPanel hdrLeft = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            lblAdventTitle = new TextBlock
            {
                Text = Lang.T("АДВЕНТ-КАЛЕНДАРЬ PPL", "PPL ADVENT CALENDAR"),
                Foreground = new SolidColorBrush(C_EMERALD),
                FontSize = 18,
                FontWeight = FontWeights.Bold,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            lblAdventSub = new TextBlock
            {
                Text = "",
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 12,
                Margin = new Thickness(0, 2, 0, 0),
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            lblAdventCountdown = new TextBlock
            {
                Text = "",
                Foreground = new SolidColorBrush(Color.FromRgb(187, 247, 208)),
                FontSize = 11.5,
                FontWeight = FontWeights.SemiBold,
                Margin = new Thickness(0, 3, 0, 0),
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            hdrLeft.Children.Add(lblAdventTitle);
            hdrLeft.Children.Add(lblAdventSub);
            hdrLeft.Children.Add(lblAdventCountdown);
            Grid.SetColumn(hdrLeft, 0);
            hdr.Children.Add(hdrLeft);

            StackPanel hdrRight = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                VerticalAlignment = VerticalAlignment.Center
            };

            lblAdventYear = new TextBlock
            {
                Text = HolidayClock.DisplayYear.ToString(),
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 36,
                FontWeight = FontWeights.Bold,
                VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(12, 0, 18, 0)
            };
            hdrRight.Children.Add(lblAdventYear);

            btnAdventClaimAll = MakeActionBtn(Lang.T("Открыть доступные", "Claim available"), C_CARD_SOFT, C_TEXT, 36);
            btnAdventClaimAll.Width = 178;
            btnAdventClaimAll.VerticalAlignment = VerticalAlignment.Center;
            btnAdventClaimAll.Click += OnClaimAllAdventClick;
            hdrRight.Children.Add(btnAdventClaimAll);

            Grid.SetColumn(hdrRight, 1);
            hdr.Children.Add(hdrRight);

            Grid.SetRow(hdr, 0);
            inner.Children.Add(hdr);

            // Row 1: Smooth dark-scrolled 5-column UniformGrid (41 days: Dec 1 - Jan 10, strictly time-locked)
            adventScroll = new ScrollViewer
            {
                HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                Padding = new Thickness(0, 0, 4, 0)
            };
            adventGrid = new UniformGrid
            {
                Columns = 5,
                Margin = new Thickness(-4),
                VerticalAlignment = VerticalAlignment.Top
            };
            adventScroll.Content = adventGrid;
            Grid.SetRow(adventScroll, 1);
            inner.Children.Add(adventScroll);

            // Row 2: Bottom Action Strip (clean monochrome date pill — zero random color swatches!)
            Border strip = new Border
            {
                Margin = new Thickness(0, 12, 0, 0),
                CornerRadius = new CornerRadius(12),
                Background = new SolidColorBrush(C_ITEM_BG),
                BorderBrush = new SolidColorBrush(C_BORDER),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(16, 12, 16, 12)
            };
            Grid sg = new Grid();
            sg.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            sg.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(12) });
            sg.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            sg.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(16) });
            sg.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            adventStripDateBadge = new Border
            {
                MinWidth = 64,
                Height = 36,
                CornerRadius = new CornerRadius(9),
                Background = new SolidColorBrush(C_CARD_SOFT),
                BorderBrush = new SolidColorBrush(C_BORDER),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(10, 0, 10, 0),
                VerticalAlignment = VerticalAlignment.Center
            };
            lblAdventStripDate = new TextBlock
            {
                Text = "1 дек",
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 12.5,
                FontWeight = FontWeights.Bold,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center
            };
            adventStripDateBadge.Child = lblAdventStripDate;
            Grid.SetColumn(adventStripDateBadge, 0);
            sg.Children.Add(adventStripDateBadge);

            StackPanel selInfo = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            lblAdventSelTitle = new TextBlock
            {
                Text = "",
                Foreground = new SolidColorBrush(C_TEXT),
                FontSize = 14,
                FontWeight = FontWeights.Bold,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            lblAdventSelDesc = new TextBlock
            {
                Text = "",
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 11.5,
                Margin = new Thickness(0, 2, 0, 0),
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            selInfo.Children.Add(lblAdventSelTitle);
            selInfo.Children.Add(lblAdventSelDesc);
            Grid.SetColumn(selInfo, 2);
            sg.Children.Add(selInfo);

            btnAdventEquip = MakeActionBtn(Lang.T("Надеть подарок", "Equip gift"), C_EMERALD, C_EMERALD_FG, 38);
            btnAdventEquip.Width = 190;
            btnAdventEquip.FontWeight = FontWeights.Bold;
            btnAdventEquip.VerticalAlignment = VerticalAlignment.Center;
            btnAdventEquip.Click += OnEquipAdventClick;
            Grid.SetColumn(btnAdventEquip, 4);
            sg.Children.Add(btnAdventEquip);

            strip.Child = sg;
            Grid.SetRow(strip, 2);
            inner.Children.Add(strip);

            card.Child = inner;
            g.Children.Add(card);

            adventRoot = g;
            selectedAdventDay = HolidayClock.GetCurrentAdventDay(HubCosmetics.AdventGifts.Count);
            RefreshAdventUi();
            ScrollAdventToToday();
            return g;
        }

        public void ScrollAdventToToday()
        {
            if (adventScroll == null || adventScrolledToToday) return;
            adventScrolledToToday = true;
            int todayDay = HolidayClock.GetCurrentAdventDay(HubCosmetics.AdventGifts.Count);
            int rowIndex = Math.Max(0, (todayDay - 1) / 5);
            // Center today's row so both unlocked past days above AND locked future days below are visible immediately
            double targetOffset = Math.Max(0.0, (rowIndex - 2) * 76.0);
            adventScroll.Dispatcher.BeginInvoke(new Action(delegate
            {
                try { adventScroll.ScrollToVerticalOffset(targetOffset); } catch { }
            }), DispatcherPriority.Loaded);
        }

        public void TickHolidayClock()
        {
            if (adventRoot == null) return;
            int unlockedNow = HubCosmetics.AdventUnlockedCount();
            int yearNow = HolidayClock.DisplayYear;
            if (unlockedNow != lastAdventUnlockedCount || yearNow != lastAdventDisplayYear)
            {
                RefreshAdventUi();
                return;
            }
            if (adventRoot.Visibility == Visibility.Visible)
            {
                UpdateAdventLiveTexts();
            }
        }

        private void UpdateAdventLiveTexts()
        {
            if (lblAdventCountdown == null || lblAdventYear == null) return;
            int year = HolidayClock.DisplayYear;
            bool ny = HolidayClock.IsNewYearCelebration;
            int nyMode = ny ? 1 : 0;
            bool styleChanged = (nyMode != lastAdventNyMode);
            lastAdventNyMode = nyMode;

            string yearText = year.ToString();
            if (lblAdventYear.Text != yearText) lblAdventYear.Text = yearText;
            if (styleChanged)
            {
                lblAdventYear.Foreground = ny ? BrushAdvGold : BrushAdvText;
                lblAdventYear.Effect = ny ? EffectAdvGold : EffectAdvEmerald;
            }

            int total = (HubCosmetics.AdventGifts != null && HubCosmetics.AdventGifts.Count > 0) ? HubCosmetics.AdventGifts.Count : 41;
            int nextLocked = HolidayClock.GetNextLockedAdventDay(total);
            if (nextLocked > 0)
            {
                AdventGift ng = FindAdventGift(nextLocked);
                string nextLabel = (ng != null) ? ng.DateLabel : (nextLocked.ToString());
                string wait = HolidayClock.FormatCountdown(HolidayClock.TimeUntilAdventDay(nextLocked), Lang.IsRu);
                if (ny)
                {
                    lblAdventCountdown.Text = Lang.T(
                        "С Новым " + year + " годом!  •  Следующий подарок (" + nextLabel + ") через " + wait,
                        "Happy New Year " + year + "!  •  Next gift (" + nextLabel + ") in " + wait
                    );
                    lblAdventCountdown.Foreground = BrushAdvGoldTag;
                }
                else
                {
                    lblAdventCountdown.Text = Lang.T(
                        "Следующий день (" + nextLabel + ") откроется через " + wait,
                        "Next day (" + nextLabel + ") unlocks in " + wait
                    );
                    lblAdventCountdown.Foreground = BrushAdvMint;
                }
            }
            else
            {
                lblAdventCountdown.Text = ny
                    ? Lang.T("С Новым " + year + " годом! Все праздничные дни открыты", "Happy New Year " + year + "! All holiday gifts unlocked")
                    : Lang.T("Все дни календаря уже открыты", "All calendar days are unlocked");
                lblAdventCountdown.Foreground = ny ? BrushAdvGoldTag : BrushAdvEmerald;
            }

            // Refresh locked bottom-strip countdown if currently viewing a locked future day
            AdventGift sel = FindAdventGift(selectedAdventDay);
            if (sel != null && !HubCosmetics.IsAdventUnlocked(sel.Day) && lblAdventSelDesc != null)
            {
                string left = HolidayClock.FormatCountdown(HolidayClock.TimeUntilAdventDay(sel.Day), Lang.IsRu);
                lblAdventSelDesc.Text = Lang.T(
                    "Откроется " + sel.DateLabel + " в 00:00  •  осталось " + left,
                    "Unlocks " + sel.DateLabel + " at 00:00  •  in " + left
                );
            }
        }

        private void OnClaimAllAdventClick(object sender, RoutedEventArgs e)
        {
            try
            {
                int added = HubCosmetics.ClaimAllAdvent();
                int unlocked = HubCosmetics.AdventUnlockedCount();
                Log("[Advent] Claimed available advent gifts (newly opened: " + added + ", unlocked=" + unlocked + ").");
                Toast(added > 0
                    ? Lang.T("Открыто доступных подарков: ", "Claimed available gifts: ") + added
                    : Lang.T("Все " + unlocked + " доступных на сегодня подарков уже открыты", "All " + unlocked + " currently available gifts are already claimed"));
                RefreshAdventUi();
                if (wardrobeRoot != null) RefreshWardrobeUi();
            }
            catch (Exception ex)
            {
                Log("[Advent] ClaimAll error: " + ex.Message);
                Toast(Lang.T("Ошибка открытия подарков", "Failed to claim gifts"));
            }
        }

        private void OnEquipAdventClick(object sender, RoutedEventArgs e)
        {
            AdventGift gift = FindAdventGift(selectedAdventDay);
            if (gift == null) return;
            if (!HubCosmetics.IsAdventUnlocked(gift.Day))
            {
                string left = HolidayClock.FormatCountdown(HolidayClock.TimeUntilAdventDay(gift.Day), Lang.IsRu);
                Toast(Lang.T("Откроется ", "Unlocks ") + gift.DateLabel + " (" + left + ")");
                return;
            }
            try
            {
                bool ok = HubCosmetics.EquipAdventGift(gift.Day);
                if (ok)
                {
                    Log("[Advent] Equipped day " + gift.Day + ": " + gift.Title);
                    Toast(Lang.T("Подарок надет: ", "Gift equipped: ") + gift.Title);
                    RefreshAdventUi();
                    if (wardrobeRoot != null) RefreshWardrobeUi();
                    NotifyCosmeticsUpdated();
                }
                else
                {
                    Toast(Lang.T("Не удалось надеть подарок", "Could not equip gift"));
                }
            }
            catch (Exception ex)
            {
                Log("[Advent] Equip error: " + ex.Message);
                Toast(Lang.T("Ошибка применения подарка", "Failed to equip gift"));
            }
        }

        private void RefreshAdventUi()
        {
            if (adventGrid == null || lblAdventSub == null) return;
            adventGrid.Children.Clear();

            List<AdventGift> gifts = HubCosmetics.AdventGifts;
            int total = (gifts != null && gifts.Count > 0) ? gifts.Count : 41;
            int unlocked = 0;
            int claimed = 0;
            try
            {
                unlocked = HubCosmetics.AdventUnlockedCount();
                claimed = HubCosmetics.AdventClaimedCount();
            }
            catch { }

            lastAdventUnlockedCount = unlocked;
            lastAdventDisplayYear = HolidayClock.DisplayYear;

            lblAdventSub.Text = Lang.T(
                "1 дек — 10 янв • по дате • пропущенные дни доступны (" + claimed + "/" + unlocked + " доступных, всего " + total + ")",
                "Dec 1 — Jan 10 • time-locked • missed days stay open (" + claimed + "/" + unlocked + " available, " + total + " total)"
            );

            if (btnAdventClaimAll != null)
            {
                bool hasUnclaimedUnlocked = claimed < unlocked;
                btnAdventClaimAll.Content = Lang.T("Открыть доступные", "Claim available");
                btnAdventClaimAll.IsEnabled = hasUnclaimedUnlocked;
            }

            if (gifts == null || gifts.Count == 0)
            {
                lblAdventSelTitle.Text = Lang.T("Подарки не загружены", "No gifts loaded");
                lblAdventSelDesc.Text = "";
                btnAdventEquip.IsEnabled = false;
                return;
            }

            AdventGift selectedGift = FindAdventGift(selectedAdventDay);
            if (selectedGift == null)
            {
                selectedGift = gifts[0];
                selectedAdventDay = selectedGift.Day;
            }

            for (int i = 0; i < gifts.Count; i++)
            {
                AdventGift gift = gifts[i];
                if (gift == null) continue;
                bool isUnlocked = HubCosmetics.IsAdventUnlocked(gift.Day);
                bool isToday = HubCosmetics.IsAdventToday(gift.Day);
                bool isClaimed = isUnlocked && HubCosmetics.IsAdventClaimed(gift.Day);
                bool isSel = (gift.Day == selectedGift.Day);
                adventGrid.Children.Add(BuildAdventTile(gift, isUnlocked, isToday, isClaimed, isSel));
            }

            // Update bottom strip (clean dark-glass date pill, zero color swatches!)
            bool selUnlocked = HubCosmetics.IsAdventUnlocked(selectedGift.Day);
            bool selClaimed = selUnlocked && HubCosmetics.IsAdventClaimed(selectedGift.Day);
            lblAdventStripDate.Text = selectedGift.DateLabel;
            if (selUnlocked)
            {
                adventStripDateBadge.Background = new SolidColorBrush(Color.FromArgb(46, 34, 197, 94));
                adventStripDateBadge.BorderBrush = new SolidColorBrush(Color.FromArgb(140, 34, 197, 94));
                lblAdventStripDate.Foreground = new SolidColorBrush(C_EMERALD);

                lblAdventSelTitle.Text = selectedGift.DateLabel + ": " + (selectedGift.Title ?? "");
                lblAdventSelDesc.Text = selectedGift.Desc ?? "";
                lblAdventSelDesc.ToolTip = string.IsNullOrEmpty(selectedGift.Desc) ? null : selectedGift.Desc;
                btnAdventEquip.Content = selClaimed
                    ? Lang.T("Надеть подарок", "Equip gift")
                    : Lang.T("Забрать и надеть", "Claim & equip");
                btnAdventEquip.Background = new SolidColorBrush(C_EMERALD);
                btnAdventEquip.Foreground = new SolidColorBrush(C_EMERALD_FG);
                btnAdventEquip.IsEnabled = true;
            }
            else
            {
                adventStripDateBadge.Background = new SolidColorBrush(Color.FromArgb(150, 14, 22, 27));
                adventStripDateBadge.BorderBrush = new SolidColorBrush(C_ITEM_BORDER);
                lblAdventStripDate.Foreground = new SolidColorBrush(C_MUTED);

                lblAdventSelTitle.Text = selectedGift.DateLabel + ": " + Lang.T("Подарок ещё закрыт", "Gift locked until date");
                string left = HolidayClock.FormatCountdown(HolidayClock.TimeUntilAdventDay(selectedGift.Day), Lang.IsRu);
                lblAdventSelDesc.Text = Lang.T(
                    "Откроется " + selectedGift.DateLabel + " в 00:00  •  осталось " + left,
                    "Unlocks " + selectedGift.DateLabel + " at 00:00  •  in " + left
                );
                lblAdventSelDesc.ToolTip = lblAdventSelDesc.Text;
                btnAdventEquip.Content = Lang.T("Закрыто", "Locked");
                btnAdventEquip.Background = new SolidColorBrush(C_CARD_SOFT);
                btnAdventEquip.Foreground = new SolidColorBrush(C_MUTED);
                btnAdventEquip.IsEnabled = false;
            }

            UpdateAdventLiveTexts();
        }

        private static UIElement CreateLockGlyph(Color c)
        {
            System.Windows.Shapes.Path p = new System.Windows.Shapes.Path
            {
                Data = Geometry.Parse("M 3,5.5 V 3.8 A 2.5,2.5 0 0 1 8,3.8 V 5.5 M 2,5.5 H 9 A 1,1 0 0 1 10,6.5 V 10.5 A 1,1 0 0 1 9,11.5 H 2 A 1,1 0 0 1 1,10.5 V 6.5 A 1,1 0 0 1 2,5.5 Z"),
                Stroke = new SolidColorBrush(c),
                StrokeThickness = 1.25,
                StrokeLineJoin = PenLineJoin.Round,
                StrokeStartLineCap = PenLineCap.Round,
                StrokeEndLineCap = PenLineCap.Round,
                Width = 11,
                Height = 12,
                Stretch = Stretch.None,
                VerticalAlignment = VerticalAlignment.Center,
                SnapsToDevicePixels = true
            };
            return p;
        }

        private UIElement BuildAdventTile(AdventGift gift, bool isUnlocked, bool isToday, bool isClaimed, bool isSelected)
        {
            // Unified PPL dark-glass + emerald palette ONLY — zero per-day colors or swatch circles!
            Color bg;
            Color bd;
            if (!isUnlocked)
            {
                bg = isSelected ? Color.FromArgb(170, 22, 34, 40) : Color.FromArgb(132, 13, 21, 26);
                bd = isSelected ? Color.FromArgb(130, 148, 179, 170) : Color.FromArgb(44, 148, 179, 170);
            }
            else if (isSelected)
            {
                bg = C_SEL_BG;
                bd = C_EMERALD;
            }
            else if (isClaimed)
            {
                bg = Color.FromArgb(38, 34, 197, 94);
                bd = Color.FromArgb(115, 34, 197, 94);
            }
            else if (isToday)
            {
                bg = Color.FromArgb(52, 34, 197, 94);
                bd = Color.FromArgb(190, 34, 197, 94);
            }
            else
            {
                bg = C_ITEM_BG;
                bd = Color.FromArgb(88, 148, 179, 170);
            }

            string tip = isUnlocked
                ? (gift.DateLabel + ": " + (gift.Title ?? ""))
                : (gift.DateLabel + " — " + Lang.T("Откроется ", "Unlocks ") + gift.DateLabel + " (00:00)");

            Border tile = new Border
            {
                Height = 68,
                CornerRadius = new CornerRadius(10),
                Background = new SolidColorBrush(bg),
                BorderBrush = new SolidColorBrush(bd),
                BorderThickness = new Thickness(isSelected || isToday ? 1.5 : 1),
                Padding = new Thickness(10, 8, 10, 8),
                Margin = new Thickness(4),
                Opacity = isUnlocked ? 1.0 : 0.68,
                Cursor = Cursors.Hand,
                ToolTip = tip
            };

            Grid tg = new Grid();
            tg.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            tg.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

            // Top row: Calendar date left (1 дек..10 янв), clean status right (NO color swatch dot!)
            Grid topRow = new Grid();
            topRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            topRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            Color dayTextColor = !isUnlocked
                ? C_MUTED
                : ((isSelected || isToday) ? C_EMERALD : C_TEXT);

            TextBlock lblDay = new TextBlock
            {
                Text = gift.DateLabel,
                Foreground = new SolidColorBrush(dayTextColor),
                FontSize = 13,
                FontWeight = FontWeights.Bold,
                VerticalAlignment = VerticalAlignment.Center
            };
            Grid.SetColumn(lblDay, 0);
            topRow.Children.Add(lblDay);

            StackPanel topRight = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                VerticalAlignment = VerticalAlignment.Center
            };
            if (!isUnlocked)
            {
                topRight.Children.Add(CreateLockGlyph(C_MUTED));
            }
            else if (isClaimed)
            {
                topRight.Children.Add(new TextBlock
                {
                    Text = "✓",
                    Foreground = new SolidColorBrush(C_EMERALD),
                    FontSize = 13,
                    FontWeight = FontWeights.Bold,
                    VerticalAlignment = VerticalAlignment.Center
                });
            }
            else if (isToday)
            {
                Border todayPill = new Border
                {
                    CornerRadius = new CornerRadius(4),
                    Background = new SolidColorBrush(Color.FromArgb(55, 34, 197, 94)),
                    BorderBrush = new SolidColorBrush(Color.FromArgb(145, 34, 197, 94)),
                    BorderThickness = new Thickness(1),
                    Padding = new Thickness(5, 1, 5, 1)
                };
                todayPill.Child = new TextBlock
                {
                    Text = Lang.T("Сегодня", "Today"),
                    Foreground = new SolidColorBrush(Color.FromRgb(187, 247, 208)),
                    FontSize = 9.5,
                    FontWeight = FontWeights.Bold
                };
                topRight.Children.Add(todayPill);
            }
            else
            {
                topRight.Children.Add(new TextBlock
                {
                    Text = Lang.T("Доступно", "Open"),
                    Foreground = new SolidColorBrush(Color.FromRgb(134, 239, 172)),
                    FontSize = 10,
                    FontWeight = FontWeights.SemiBold,
                    VerticalAlignment = VerticalAlignment.Center
                });
            }
            Grid.SetColumn(topRight, 1);
            topRow.Children.Add(topRight);

            Grid.SetRow(topRow, 0);
            tg.Children.Add(topRow);

            // Bottom row: Gift title when unlocked, clean unlock date label when locked
            TextBlock lblTitle = new TextBlock
            {
                Text = isUnlocked ? (gift.Title ?? "") : Lang.T("Откроется " + gift.DateLabel, "Unlocks " + gift.DateLabel),
                Foreground = new SolidColorBrush(isUnlocked ? ((isClaimed || isSelected || isToday) ? C_TEXT : C_MUTED) : Color.FromRgb(100, 116, 139)),
                FontSize = 11,
                FontWeight = (isUnlocked && (isSelected || isToday)) ? FontWeights.SemiBold : FontWeights.Normal,
                VerticalAlignment = VerticalAlignment.Bottom,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            Grid.SetRow(lblTitle, 1);
            tg.Children.Add(lblTitle);

            tile.Child = tg;

            int capturedDay = gift.Day;
            string capturedDate = gift.DateLabel;
            string capturedTitle = gift.Title ?? "";
            tile.MouseLeftButtonDown += delegate(object s, MouseButtonEventArgs ev)
            {
                ev.Handled = true;
                selectedAdventDay = capturedDay;
                try
                {
                    if (!HubCosmetics.IsAdventUnlocked(capturedDay))
                    {
                        string left = HolidayClock.FormatCountdown(HolidayClock.TimeUntilAdventDay(capturedDay), Lang.IsRu);
                        Toast(Lang.T("Откроется ", "Unlocks ") + capturedDate + " (" + left + ")");
                    }
                    else if (!HubCosmetics.IsAdventClaimed(capturedDay))
                    {
                        HubCosmetics.ClaimAdvent(capturedDay);
                        Log("[Advent] Claimed day " + capturedDay + ": " + capturedTitle);
                        Toast(Lang.T("Открыт подарок (", "Claimed gift (") + capturedDate + "): " + capturedTitle);
                    }
                }
                catch (Exception ex)
                {
                    Log("[Advent] Claim error: " + ex.Message);
                }
                RefreshAdventUi();
            };

            return tile;
        }

        private static AdventGift FindAdventGift(int day)
        {
            List<AdventGift> gifts = HubCosmetics.AdventGifts;
            if (gifts == null) return null;
            for (int i = 0; i < gifts.Count; i++)
            {
                if (gifts[i] != null && gifts[i].Day == day) return gifts[i];
            }
            return null;
        }

        // =====================================================================
        // SHARED UI & UTILITY HELPERS
        // =====================================================================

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

        private static TextBlock MakeSubGroupHeader(string text, bool addTopMargin)
        {
            return new TextBlock
            {
                Text = text,
                Foreground = new SolidColorBrush(C_MUTED),
                FontSize = 11,
                FontWeight = FontWeights.SemiBold,
                Margin = new Thickness(2, addTopMargin ? 10 : 0, 0, 6),
                TextTrimming = TextTrimming.CharacterEllipsis
            };
        }

        private static ScrollViewer MakeScrollViewer()
        {
            return new ScrollViewer
            {
                HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                PanningMode = PanningMode.VerticalOnly,
                CanContentScroll = false
            };
        }

        private static Border MakeInputBox(string placeholder, double height, out TextBox tb, out TextBlock ph)
        {
            Border wrap = new Border
            {
                Height = height,
                CornerRadius = new CornerRadius(8),
                Background = new SolidColorBrush(C_INPUT_BG),
                BorderBrush = new SolidColorBrush(C_BORDER),
                BorderThickness = new Thickness(1)
            };

            Grid host = new Grid();
            ph = new TextBlock
            {
                Text = placeholder,
                Foreground = new SolidColorBrush(Color.FromArgb(150, 148, 163, 184)),
                FontSize = 12.5,
                Margin = new Thickness(11, 0, 11, 0),
                VerticalAlignment = VerticalAlignment.Center,
                IsHitTestVisible = false,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            tb = new TextBox
            {
                Text = "",
                Background = Brushes.Transparent,
                Foreground = new SolidColorBrush(C_TEXT),
                CaretBrush = Brushes.White,
                BorderThickness = new Thickness(0),
                Padding = new Thickness(10, 0, 10, 0),
                FontSize = 12.5,
                VerticalContentAlignment = VerticalAlignment.Center,
                HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden
            };

            TextBlock capturedPh = ph;
            TextBox capturedTb = tb;
            tb.TextChanged += delegate
            {
                capturedPh.Visibility = string.IsNullOrEmpty(capturedTb.Text)
                    ? Visibility.Visible
                    : Visibility.Collapsed;
            };

            host.Children.Add(ph);
            host.Children.Add(tb);
            wrap.Child = host;
            return wrap;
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
                Padding = new Thickness(12, 0, 12, 0),
                FontWeight = FontWeights.SemiBold,
                FontSize = 12.5,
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
                Height = 32,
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

        private static Button MakeMiniBtn(string text, Color bg, Color fg)
        {
            Button b = new Button
            {
                Content = text,
                Height = 28,
                Background = new SolidColorBrush(bg),
                Foreground = new SolidColorBrush(fg),
                BorderBrush = new SolidColorBrush(Color.FromArgb(60, 255, 255, 255)),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(6, 0, 6, 0),
                FontWeight = FontWeights.SemiBold,
                FontSize = 11,
                Cursor = Cursors.Hand
            };
            b.Template = BuildRoundTemplate(7);
            return b;
        }

        private static void StyleTabPill(Button btn, bool active)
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

        private static Border MakeTinyBadge(string text, Color accent)
        {
            Border b = new Border
            {
                CornerRadius = new CornerRadius(5),
                Background = new SolidColorBrush(Color.FromArgb(42, accent.R, accent.G, accent.B)),
                BorderBrush = new SolidColorBrush(Color.FromArgb(120, accent.R, accent.G, accent.B)),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(6, 1, 6, 1),
                Margin = new Thickness(8, 0, 0, 0),
                VerticalAlignment = VerticalAlignment.Center
            };
            b.Child = new TextBlock
            {
                Text = text,
                Foreground = new SolidColorBrush(accent),
                FontSize = 10,
                FontWeight = FontWeights.Bold,
                VerticalAlignment = VerticalAlignment.Center
            };
            return b;
        }

        private static UIElement MakeCenteredNotice(string text)
        {
            return new Border
            {
                Padding = new Thickness(16, 36, 16, 36),
                Child = new TextBlock
                {
                    Text = text,
                    Foreground = new SolidColorBrush(C_MUTED),
                    FontSize = 13,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    TextAlignment = TextAlignment.Center,
                    TextWrapping = TextWrapping.Wrap
                }
            };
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

            Trigger pressed = new Trigger { Property = ButtonBase.IsPressedProperty, Value = true };
            pressed.Setters.Add(new Setter(UIElement.OpacityProperty, 0.76, "bd"));
            tpl.Triggers.Add(pressed);

            Trigger disabled = new Trigger { Property = UIElement.IsEnabledProperty, Value = false };
            disabled.Setters.Add(new Setter(UIElement.OpacityProperty, 0.45, "bd"));
            tpl.Triggers.Add(disabled);

            return tpl;
        }

        private static BitmapImage LoadImageNoLock(string path, int decodeWidth)
        {
            if (string.IsNullOrEmpty(path) || !File.Exists(path)) return null;
            try
            {
                byte[] bytes = File.ReadAllBytes(path);
                if (bytes == null || bytes.Length == 0) return null;
                using (MemoryStream ms = new MemoryStream(bytes))
                {
                    BitmapImage bi = new BitmapImage();
                    bi.BeginInit();
                    bi.StreamSource = ms;
                    if (decodeWidth > 0) bi.DecodePixelWidth = decodeWidth;
                    bi.CacheOption = BitmapCacheOption.OnLoad;
                    bi.EndInit();
                    bi.Freeze();
                    return bi;
                }
            }
            catch
            {
                return null;
            }
        }

        private static BitmapImage LoadBitmapSafe(string path, int decodeWidth)
        {
            return LoadImageNoLock(path, decodeWidth);
        }

        private static string JoinDot(string a, string b)
        {
            if (string.IsNullOrEmpty(a)) return b ?? "";
            if (string.IsNullOrEmpty(b)) return a;
            return a + "  •  " + b;
        }

        private static void CopyText(string text)
        {
            try
            {
                if (!string.IsNullOrEmpty(text)) Clipboard.SetText(text);
            }
            catch { }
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

        private static void OpenFileDefault(string path)
        {
            if (string.IsNullOrEmpty(path) || !File.Exists(path)) return;
            try { Process.Start(new ProcessStartInfo { FileName = path, UseShellExecute = true }); } catch { }
        }

        private static void OpenFolder(string dir)
        {
            if (string.IsNullOrEmpty(dir)) return;
            try
            {
                if (!Directory.Exists(dir)) Directory.CreateDirectory(dir);
                Process.Start(new ProcessStartInfo { FileName = dir, UseShellExecute = true });
            }
            catch { }
        }

        private static void RevealInExplorer(string filePath, string fallbackDir)
        {
            try
            {
                if (!string.IsNullOrEmpty(filePath) && File.Exists(filePath))
                {
                    Process.Start("explorer.exe", "/select,\"" + filePath + "\"");
                    return;
                }
            }
            catch { }
            OpenFolder(fallbackDir);
        }
    }
}
