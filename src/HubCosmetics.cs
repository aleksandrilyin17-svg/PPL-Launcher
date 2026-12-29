using System;
using System.Collections;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Text;
using System.Windows.Media;

namespace PplLauncher
{
    public class CosmeticItem
    {
        public string Key;
        public string TitleRu;
        public string TitleEn;
        public string DescRu;
        public string DescEn;
        public System.Windows.Media.Color Swatch;
        public string Title { get { return Lang.IsRu ? TitleRu : TitleEn; } }
        public string Desc { get { return Lang.IsRu ? DescRu : DescEn; } }
    }

    public class CosmeticSlot
    {
        public string Key;
        public string TitleRu;
        public string TitleEn;
        public bool IsMain;
        public List<CosmeticItem> Items;
        public string Title { get { return Lang.IsRu ? TitleRu : TitleEn; } }
    }

    public class AdventGift
    {
        public int Day;
        public string TitleRu;
        public string TitleEn;
        public string DescRu;
        public string DescEn;
        public System.Windows.Media.Color Swatch;
        public string SlotKey;
        public string ItemKey;
        public Dictionary<string, string> ExtraEquips;
        public string Title { get { return Lang.IsRu ? TitleRu : TitleEn; } }
        public string Desc { get { return Lang.IsRu ? DescRu : DescEn; } }
        public string DateLabel
        {
            get
            {
                if (Day <= 31) return Lang.IsRu ? (Day + " дек") : ("Dec " + Day);
                int jan = Day - 31;
                return Lang.IsRu ? (jan + " янв") : ("Jan " + jan);
            }
        }
        public bool IsJanuary { get { return Day > 31; } }
    }

    public static class HubCosmetics
    {
        private static readonly object Sync = new object();
        private static readonly Dictionary<string, string> Selected = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        private static readonly HashSet<int> ClaimedDays = new HashSet<int>();
        private static int adventSeasonYear = 0;
        private static string customCapePath = "";
        private static bool loaded = false;

        public static readonly List<CosmeticSlot> Slots = BuildSlots();
        public static readonly List<AdventGift> AdventGifts = BuildAdventGifts();

        private static string ConfigDir
        {
            get { return Path.Combine(PackInstaller.InstanceDir, "config", "ppl-cosmetics"); }
        }

        private static string CosmeticsJsonPath
        {
            get { return Path.Combine(ConfigDir, "cosmetics.json"); }
        }

        private static string AdventJsonPath
        {
            get { return Path.Combine(ConfigDir, "advent.json"); }
        }

        private static string LanguageJsonPath
        {
            get { return Path.Combine(ConfigDir, "language.json"); }
        }

        private static string CustomCapeDestPath
        {
            get { return Path.Combine(ConfigDir, "custom_cape.png"); }
        }

        private static System.Windows.Media.Color Rgb(int hex)
        {
            byte r = (byte)((hex >> 16) & 0xFF);
            byte g = (byte)((hex >> 8) & 0xFF);
            byte b = (byte)(hex & 0xFF);
            return System.Windows.Media.Color.FromRgb(r, g, b);
        }

        private static CosmeticItem MakeItem(string key, string titleRu, string titleEn, string descRu, string descEn, int hex)
        {
            CosmeticItem item = new CosmeticItem();
            item.Key = key;
            item.TitleRu = titleRu;
            item.TitleEn = titleEn;
            item.DescRu = descRu;
            item.DescEn = descEn;
            item.Swatch = Rgb(hex);
            return item;
        }

        private static CosmeticSlot MakeSlot(string key, string titleRu, string titleEn, bool isMain, List<CosmeticItem> items)
        {
            CosmeticSlot slot = new CosmeticSlot();
            slot.Key = key;
            slot.TitleRu = titleRu;
            slot.TitleEn = titleEn;
            slot.IsMain = isMain;
            slot.Items = items;
            return slot;
        }

        private static AdventGift MakeGift(int day, string titleRu, string titleEn, string descRu, string descEn, int hex, string slotKey, string itemKey)
        {
            AdventGift gift = new AdventGift();
            gift.Day = day;
            gift.TitleRu = titleRu;
            gift.TitleEn = titleEn;
            gift.DescRu = descRu;
            gift.DescEn = descEn;
            gift.Swatch = Rgb(hex);
            gift.SlotKey = slotKey;
            gift.ItemKey = itemKey;
            return gift;
        }

        private static AdventGift MakeSetGift(int day, string titleRu, string titleEn, string descRu, string descEn, int hex, string slotKey, string itemKey, params string[] extraPairs)
        {
            AdventGift g = MakeGift(day, titleRu, titleEn, descRu, descEn, hex, slotKey, itemKey);
            if (extraPairs != null && extraPairs.Length >= 2)
            {
                g.ExtraEquips = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                for (int i = 0; i + 1 < extraPairs.Length; i += 2)
                {
                    g.ExtraEquips[extraPairs[i]] = extraPairs[i + 1];
                }
            }
            return g;
        }

        private static List<CosmeticSlot> BuildSlots()
        {
            List<CosmeticSlot> list = new List<CosmeticSlot>();

            list.Add(MakeSlot("HEAD", "Голова", "Head", true, new List<CosmeticItem>
            {
                MakeItem("NONE", "Пусто", "Empty", "Без головного убора", "No headwear", 0x3F3F46),
                MakeItem("PPL_CROWN", "Корона PPL", "PPL Crown", "Золотая 3D-корона с изумрудами", "Sculpted gold & emerald crown", 0xF59E0B),
                MakeItem("PEPE_HAT", "Шляпа Pepe", "Pepe Hat", "Пиксельная лягушачья шапка", "Plush pixel frog hat", 0x558336),
                MakeItem("EMERALD_HALO", "Изумрудный нимб", "Emerald Halo", "Вращающийся светящийся нимб", "Rotating crystal halo", 0x10B981),
                MakeItem("WINTER_HAT", "Новогодний колпак", "Winter Hat", "Праздничная зимняя шапка с помпоном", "Festive hat with swaying pom-pom", 0xDC2626),
                MakeItem("CAT_EARS", "Ушки кота PPL", "PPL Cat Ears", "Стильные тёмные ушки с изумрудом", "Sleek dark ears with emerald", 0x1F2937)
            }));

            list.Add(MakeSlot("CAPES", "Плащи", "Capes", true, new List<CosmeticItem>
            {
                MakeItem("NONE", "Без плаща", "No Cape", "Стандартный плащ аккаунта", "Default account cape", 0x3F3F46),
                MakeItem("PEPE_CLASSIC", "PepeLand Classic", "PepeLand Classic", "Тёмно-бирюзовый + пиксельный Pepe", "Dark teal with pixel Pepe", 0x134E4A),
                MakeItem("PEPE_SUNSET", "PepeLand Sunset 11", "PepeLand Sunset 11", "Закат сезона 11 и золотой Pepe", "Season 11 sunset & gold Pepe", 0xEA580C),
                MakeItem("EMERALD_AURORA", "Emerald Aurora", "Emerald Aurora", "Минималистичное изумрудное сияние", "Minimal emerald aurora", 0x10B981),
                MakeItem("MIDNIGHT_MINIMAL", "Midnight Minimal", "Midnight Minimal", "Графит и логотип PPL", "Graphite & PPL emblem", 0x27272A),
                MakeItem("PEPE_GOLD", "Pepe Gold Crown", "Pepe Gold Crown", "Обсидиан, золото и коронованный Pepe", "Obsidian, gold & crowned Pepe", 0xF59E0B),
                MakeItem("WINTER_FROST", "Winter Frost PPL", "Winter Frost PPL", "Зимний градиент и снежинки PPL", "Winter frost & PPL snowflakes", 0x38BDF8),
                MakeItem("CUSTOM", "Свой PNG плащ", "Custom PNG Cape", "Локальный 64×32 PNG из файла", "Local 64×32 PNG file", 0x6366F1)
            }));

            list.Add(MakeSlot("WINGS", "Крылья", "Wings", true, new List<CosmeticItem>
            {
                MakeItem("NONE", "Пусто", "Empty", "Без крыльев", "No wings", 0x3F3F46),
                MakeItem("EMERALD_WINGS", "Крылья PPL", "PPL Wings", "Анимированные изумрудные крылья", "Articulated emerald feathers", 0x10B981),
                MakeItem("SUNSET_WINGS", "Крылья Заката 11", "Sunset 11 Wings", "Золотисто-оранжевые крылья сезона 11", "Season 11 sunset feather wings", 0xF97316),
                MakeItem("WINTER_WINGS", "Зимние крылья", "Frost Wings", "Ледяные кристальные крылья", "Icy crystal feather wings", 0x38BDF8),
                MakeItem("ENDER_WINGS", "Крылья Эндера", "Ender Wings", "Тёмный обсидиан с неоновым краем", "Obsidian wings with neon edge", 0xA855F7)
            }));

            list.Add(MakeSlot("AURA", "Аура", "Aura", true, new List<CosmeticItem>
            {
                MakeItem("NONE", "Пусто", "Empty", "Без ауры", "No aura", 0x3F3F46),
                MakeItem("FIREFLIES", "Светлячки PPL", "PPL Fireflies", "Изумрудно-золотые огоньки вокруг игрока", "Emerald-gold glowing fireflies", 0x34D399),
                MakeItem("SNOWFLAKES", "Зимние снежинки", "Snowflakes", "Кружит мягкий праздничный снег", "Soft winter snow orbit", 0xBAE6FD),
                MakeItem("EMERALD_ORBIT", "Изумрудная орбита", "Emerald Orbit", "Вращающиеся 3D-кристаллы в лобби", "Floating crystal shards", 0x10B981),
                MakeItem("GOLD_STARS", "Золотые звёзды", "Gold Stars", "Сияющее золотое кольцо вокруг тебя", "Spinning golden star ring", 0xFBBF24)
            }));

            list.Add(MakeSlot("FACE", "Лицо", "Face", false, new List<CosmeticItem>
            {
                MakeItem("NONE", "Пусто", "Empty", "Без аксессуара для лица", "No face item", 0x3F3F46),
                MakeItem("PEPE_GLASSES", "Очки Pepe", "Pepe Shades", "Пиксельные солнцезащитные очки", "Retro pixel sunglasses", 0x18181B),
                MakeItem("GOLD_MONOCLE", "Золотой монокль", "Gold Monocle", "Элегантный золотой монокль", "Gold monocle with chain", 0xF59E0B),
                MakeItem("EMERALD_VISOR", "Изумрудный визор", "Emerald Visor", "Футуристичный полупрозрачный визор", "Glowing HUD scanline visor", 0x10B981)
            }));

            list.Add(MakeSlot("BACK", "Спина", "Back", false, new List<CosmeticItem>
            {
                MakeItem("NONE", "Пусто", "Empty", "Ничего на спине", "Nothing on back", 0x3F3F46),
                MakeItem("EMERALD_SWORD", "Изумрудный меч", "Emerald Sword", "3D-меч за спиной", "Beveled 3D greatsword", 0x10B981),
                MakeItem("TRAVEL_PACK", "Рюкзак путника", "Explorer Pack", "Компактный походный рюкзак", "Leather pack with bedroll", 0x92400E),
                MakeItem("PEPE_SHIELD", "Щит PepeLand", "PepeLand Shield", "Щит с фирменным знаком Pepe", "Kite shield with Pepe crest", 0x134E4A)
            }));

            list.Add(MakeSlot("SHOULDERS", "Плечи", "Shoulders", false, new List<CosmeticItem>
            {
                MakeItem("NONE", "Пусто", "Empty", "Без наплечников", "No shoulder item", 0x3F3F46),
                MakeItem("MINI_PEPE", "Мини-Пепе", "Mini-Pepe", "Маленький пиксельный Pepe на плече", "Bobbing Mini-Pepe plushie", 0x558336),
                MakeItem("EMERALD_CRYSTALS", "Кристаллы PPL", "PPL Crystals", "Парящие изумруды над плечами", "Spinning emerald crystals", 0x10B981),
                MakeItem("GUARD_PAULDRONS", "Наплечники стража", "Guard Pauldrons", "Тёмные золотые наплечники", "Steel & gold arm plates", 0xF59E0B)
            }));

            list.Add(MakeSlot("FEET", "Обувь", "Feet", false, new List<CosmeticItem>
            {
                MakeItem("NONE", "Пусто", "Empty", "Стандартная обувь", "Default footwear", 0x3F3F46),
                MakeItem("EMERALD_BOOTS", "Изумрудные сапоги", "Emerald Boots", "Стильные сапоги в цветах PepeLand", "Cuffed PepeLand boots", 0x10B981),
                MakeItem("SUNSET_BOOTS", "Сапоги Заката", "Sunset Boots", "Оранжево-золотые акценты сезона 11", "Season 11 sunset boots", 0xEA580C),
                MakeItem("ICE_SKATES", "Ледяные коньки", "Ice Skates", "Зимние коньки для снежного лобби", "Winter skates with blades", 0x38BDF8)
            }));

            return list;
        }

        private static List<AdventGift> BuildAdventGifts()
        {
            List<AdventGift> list = new List<AdventGift>();
            list.Add(MakeGift(1, "Плащ PepeLand Classic", "PepeLand Classic Cape", "Тёмно-бирюзовый фирменный плащ", "Dark teal signature cape", 0x134E4A, "CAPES", "PEPE_CLASSIC"));
            list.Add(MakeGift(2, "Шляпа Pepe", "Pepe Hat", "Пиксельная лягушачья шапка", "Plush pixel frog hat", 0x558336, "HEAD", "PEPE_HAT"));
            list.Add(MakeGift(3, "Аура светлячков", "Fireflies Aura", "Изумрудные огоньки вокруг игрока", "Emerald glowing fireflies around you", 0x34D399, "AURA", "FIREFLIES"));
            list.Add(MakeGift(4, "Очки Pepe", "Pepe Shades", "Стильные пиксельные очки", "Stylish pixel sunglasses", 0x27272A, "FACE", "PEPE_GLASSES"));
            list.Add(MakeGift(5, "Крылья PPL", "PPL Wings", "Анимированные изумрудные крылья", "Animated emerald wings", 0x10B981, "WINGS", "EMERALD_WINGS"));
            list.Add(MakeGift(6, "Зимние снежинки", "Winter Snowflakes", "Мягкий снег в лобби и мире", "Soft snow in lobby and world", 0xBAE6FD, "AURA", "SNOWFLAKES"));
            list.Add(MakeGift(7, "Новогодний колпак", "Winter Hat", "Праздничная шапка с помпоном", "Festive hat with pom-pom", 0xDC2626, "HEAD", "WINTER_HAT"));
            list.Add(MakeGift(8, "Плащ Sunset 11", "Sunset 11 Cape", "Закатный градиент сезона 11", "Season 11 sunset gradient", 0xEA580C, "CAPES", "PEPE_SUNSET"));
            list.Add(MakeGift(9, "Изумрудные сапоги", "Emerald Boots", "Фирменная обувь PepeLand", "Signature PepeLand footwear", 0x10B981, "FEET", "EMERALD_BOOTS"));
            list.Add(MakeGift(10, "Мини-Пепе на плечо", "Shoulder Mini-Pepe", "Твой карманный лягушонок", "Your pocket frog companion", 0x6B9E44, "SHOULDERS", "MINI_PEPE"));
            list.Add(MakeGift(11, "Золотой монокль", "Gold Monocle", "Элегантный золотой акцент", "Elegant gold accent", 0xF59E0B, "FACE", "GOLD_MONOCLE"));
            list.Add(MakeGift(12, "Изумрудный меч", "Emerald Sword", "3D-меч за спиной в лобби", "3D greatsword on your back", 0x10B981, "BACK", "EMERALD_SWORD"));
            list.Add(MakeGift(13, "Плащ Emerald Aurora", "Emerald Aurora Cape", "Минималистичное северное сияние", "Minimal northern aurora", 0x059669, "CAPES", "EMERALD_AURORA"));
            list.Add(MakeGift(14, "Крылья Заката 11", "Sunset 11 Wings", "Оранжево-золотые крылья", "Orange-gold feather wings", 0xF97316, "WINGS", "SUNSET_WINGS"));
            list.Add(MakeGift(15, "Корона PPL", "PPL Crown", "Золотая корона с изумрудами", "Gold crown with emeralds", 0xFBBF24, "HEAD", "PPL_CROWN"));
            list.Add(MakeGift(16, "Рюкзак путника", "Explorer Pack", "Компактный походный рюкзак", "Compact explorer backpack", 0x92400E, "BACK", "TRAVEL_PACK"));
            list.Add(MakeGift(17, "Ледяные коньки", "Ice Skates", "Коньки для зимнего лобби", "Skates for the winter lobby", 0x38BDF8, "FEET", "ICE_SKATES"));
            list.Add(MakeGift(18, "Изумрудный визор", "Emerald Visor", "Неоновый визор будущего", "Neon futuristic HUD visor", 0x10B981, "FACE", "EMERALD_VISOR"));
            list.Add(MakeGift(19, "Плащ Midnight", "Midnight Cape", "Графитовый минимализм PPL", "Graphite PPL minimalism", 0x3F3F46, "CAPES", "MIDNIGHT_MINIMAL"));
            list.Add(MakeGift(20, "Крылья Эндера", "Ender Wings", "Обсидиан с неоновым краем", "Obsidian with neon edge", 0xA855F7, "WINGS", "ENDER_WINGS"));
            list.Add(MakeGift(21, "Кристаллы PPL", "PPL Crystals", "Парящие изумруды над плечами", "Floating emeralds over shoulders", 0x10B981, "SHOULDERS", "EMERALD_CRYSTALS"));
            list.Add(MakeGift(22, "Щит PepeLand", "PepeLand Shield", "Щит с фирменным знаком Pepe", "Shield with Pepe crest", 0x134E4A, "BACK", "PEPE_SHIELD"));
            list.Add(MakeGift(23, "Ушки кота PPL", "PPL Cat Ears", "Тёмные ушки с изумрудным бликом", "Dark ears with emerald glint", 0x1F2937, "HEAD", "CAT_EARS"));
            list.Add(MakeGift(24, "Плащ Winter Frost", "Winter Frost Cape", "Снежный градиент PepeLand", "Snowy PepeLand gradient", 0x38BDF8, "CAPES", "WINTER_FROST"));
            list.Add(MakeGift(25, "Плащ Pepe Gold", "Pepe Gold Cape", "Золотой рождественский подарок", "Golden holiday cape", 0xF59E0B, "CAPES", "PEPE_GOLD"));
            // Dec 26 - Dec 31: Remaining individual cosmetics
            list.Add(MakeGift(26, "Изумрудный нимб", "Emerald Halo", "Вращающийся светящийся нимб", "Rotating crystal halo", 0x10B981, "HEAD", "EMERALD_HALO"));
            list.Add(MakeGift(27, "Зимние крылья", "Frost Wings", "Ледяные кристальные крылья", "Icy crystal feather wings", 0x38BDF8, "WINGS", "WINTER_WINGS"));
            list.Add(MakeGift(28, "Изумрудная орбита", "Emerald Orbit", "Вращающиеся 3D-кристаллы в лобби", "Floating 3D crystal shards", 0x10B981, "AURA", "EMERALD_ORBIT"));
            list.Add(MakeGift(29, "Наплечники стража", "Guard Pauldrons", "Тёмные золотые наплечники", "Steel & gold arm plates", 0xF59E0B, "SHOULDERS", "GUARD_PAULDRONS"));
            list.Add(MakeGift(30, "Сапоги Заката", "Sunset Boots", "Оранжево-золотые сапоги сезона 11", "Season 11 sunset boots", 0xEA580C, "FEET", "SUNSET_BOOTS"));
            list.Add(MakeGift(31, "Золотые звёзды", "Gold Stars", "Праздничное золотое кольцо к Новому году!", "New Year's Eve spinning golden stars!", 0xFBBF24, "AURA", "GOLD_STARS"));
            // Jan 1 - Jan 10: New Year Holiday Full Sets (41 days total!)
            list.Add(MakeSetGift(32, "Новогодний образ", "New Year Outfit", "Колпак + плащ Frost + зимние крылья + коньки", "Winter Hat + Frost Cape + Frost Wings + Skates", 0xDC2626,
                "HEAD", "WINTER_HAT", "CAPES", "WINTER_FROST", "WINGS", "WINTER_WINGS", "AURA", "SNOWFLAKES", "FEET", "ICE_SKATES"));
            list.Add(MakeSetGift(33, "Сет Ледяного лобби", "Ice Lobby Set", "Зимние крылья + снежинки + коньки + визор", "Frost Wings + Snowflakes + Skates + Visor", 0x38BDF8,
                "WINGS", "WINTER_WINGS", "AURA", "SNOWFLAKES", "FEET", "ICE_SKATES", "FACE", "EMERALD_VISOR"));
            list.Add(MakeSetGift(34, "Сет Заката 11", "Sunset 11 Set", "Крылья, плащ и сапоги Заката + корона", "Sunset Wings, Cape & Boots + PPL Crown", 0xF97316,
                "CAPES", "PEPE_SUNSET", "WINGS", "SUNSET_WINGS", "FEET", "SUNSET_BOOTS", "HEAD", "PPL_CROWN"));
            list.Add(MakeSetGift(35, "Сет Стража PPL", "PPL Guard Set", "Наплечники стража + щит PepeLand + изумрудный меч", "Guard Pauldrons + Shield + Emerald Sword", 0x10B981,
                "SHOULDERS", "GUARD_PAULDRONS", "BACK", "PEPE_SHIELD", "FEET", "EMERALD_BOOTS", "CAPES", "PEPE_CLASSIC"));
            list.Add(MakeSetGift(36, "Сет Милого Pepe", "Cozy Pepe Set", "Шляпа Pepe + очки Pepe + Мини-Пепе на плечо", "Pepe Hat + Shades + Shoulder Mini-Pepe", 0x558336,
                "HEAD", "PEPE_HAT", "FACE", "PEPE_GLASSES", "SHOULDERS", "MINI_PEPE", "AURA", "FIREFLIES"));
            list.Add(MakeSetGift(37, "Сет Кибер-визора", "Cyber Visor Set", "Изумрудный визор + орбита + плащ Aurora", "Emerald Visor + Orbit + Aurora Cape", 0x059669,
                "FACE", "EMERALD_VISOR", "AURA", "EMERALD_ORBIT", "CAPES", "EMERALD_AURORA", "SHOULDERS", "EMERALD_CRYSTALS"));
            list.Add(MakeSetGift(38, "Рождественский сет", "Christmas Cozy Set", "Изумрудный нимб + звёзды + плащ Winter Frost", "Emerald Halo + Gold Stars + Winter Frost", 0xFBBF24,
                "HEAD", "EMERALD_HALO", "AURA", "GOLD_STARS", "CAPES", "WINTER_FROST", "WINGS", "WINTER_WINGS"));
            list.Add(MakeSetGift(39, "Сет Тёмного Эндера", "Dark Ender Set", "Крылья Эндера + ушки кота + плащ Midnight", "Ender Wings + Cat Ears + Midnight Cape", 0xA855F7,
                "WINGS", "ENDER_WINGS", "HEAD", "CAT_EARS", "CAPES", "MIDNIGHT_MINIMAL", "AURA", "EMERALD_ORBIT"));
            list.Add(MakeSetGift(40, "Сет Путника", "Explorer Set", "Рюкзак путника + золотой монокль + сапоги", "Explorer Pack + Gold Monocle + Boots", 0x92400E,
                "BACK", "TRAVEL_PACK", "FACE", "GOLD_MONOCLE", "FEET", "EMERALD_BOOTS", "SHOULDERS", "MINI_PEPE"));
            list.Add(MakeSetGift(41, "Финал — Король PPL", "Finale — PPL King", "Корона + плащ Pepe Gold + крылья + звёзды!", "PPL Crown + Pepe Gold + Wings + Gold Stars!", 0xF59E0B,
                "HEAD", "PPL_CROWN", "CAPES", "PEPE_GOLD", "WINGS", "EMERALD_WINGS", "AURA", "GOLD_STARS", "SHOULDERS", "GUARD_PAULDRONS", "FEET", "EMERALD_BOOTS"));
            return list;
        }

        private static void InitDefaultsLocked()
        {
            Selected.Clear();
            for (int i = 0; i < Slots.Count; i++)
            {
                Selected[Slots[i].Key] = "NONE";
            }
            customCapePath = "";
            ClaimedDays.Clear();
            adventSeasonYear = 0;
        }

        private static CosmeticSlot FindSlot(string slotKey)
        {
            if (string.IsNullOrEmpty(slotKey)) return null;
            for (int i = 0; i < Slots.Count; i++)
            {
                if (string.Equals(Slots[i].Key, slotKey, StringComparison.OrdinalIgnoreCase))
                {
                    return Slots[i];
                }
            }
            return null;
        }

        private static string NormalizeItemKey(string slotKey, string candidate)
        {
            CosmeticSlot slot = FindSlot(slotKey);
            if (slot == null || slot.Items == null) return "NONE";
            if (!string.IsNullOrWhiteSpace(candidate))
            {
                string trimmed = candidate.Trim();
                for (int i = 0; i < slot.Items.Count; i++)
                {
                    if (string.Equals(slot.Items[i].Key, trimmed, StringComparison.OrdinalIgnoreCase))
                    {
                        return slot.Items[i].Key;
                    }
                }
            }
            return "NONE";
        }

        private static void ApplyCosmeticsDict(IDictionary<string, object> d, Dictionary<string, string> target, out string capePathOut)
        {
            capePathOut = "";
            for (int i = 0; i < Slots.Count; i++)
            {
                target[Slots[i].Key] = "NONE";
            }
            if (d == null) return;

            target["CAPES"] = NormalizeItemKey("CAPES", JsonUtil.GetStr(d, "cape", "NONE"));
            target["HEAD"] = NormalizeItemKey("HEAD", JsonUtil.GetStr(d, "head", "NONE"));

            string wingsChoice = JsonUtil.GetStr(d, "wingsChoice", "").Trim();
            if (!string.IsNullOrEmpty(wingsChoice))
            {
                target["WINGS"] = NormalizeItemKey("WINGS", wingsChoice);
            }
            else if (JsonUtil.GetBool(d, "wings", false))
            {
                target["WINGS"] = "EMERALD_WINGS";
            }

            string auraChoice = JsonUtil.GetStr(d, "auraChoice", "").Trim();
            if (!string.IsNullOrEmpty(auraChoice))
            {
                target["AURA"] = NormalizeItemKey("AURA", auraChoice);
            }
            else if (JsonUtil.GetBool(d, "aura", false))
            {
                target["AURA"] = "FIREFLIES";
            }

            target["FACE"] = NormalizeItemKey("FACE", JsonUtil.GetStr(d, "face", "NONE"));
            target["BACK"] = NormalizeItemKey("BACK", JsonUtil.GetStr(d, "back", "NONE"));
            target["SHOULDERS"] = NormalizeItemKey("SHOULDERS", JsonUtil.GetStr(d, "shoulders", "NONE"));
            target["FEET"] = NormalizeItemKey("FEET", JsonUtil.GetStr(d, "feet", "NONE"));
            capePathOut = JsonUtil.GetStr(d, "customCapePath", "");
        }

        private static Dictionary<string, object> BuildCosmeticsPayload(Dictionary<string, string> state, string capePath)
        {
            string cape = state.ContainsKey("CAPES") ? state["CAPES"] : "NONE";
            string head = state.ContainsKey("HEAD") ? state["HEAD"] : "NONE";
            string wingsChoice = state.ContainsKey("WINGS") ? state["WINGS"] : "NONE";
            string auraChoice = state.ContainsKey("AURA") ? state["AURA"] : "NONE";
            string face = state.ContainsKey("FACE") ? state["FACE"] : "NONE";
            string back = state.ContainsKey("BACK") ? state["BACK"] : "NONE";
            string shoulders = state.ContainsKey("SHOULDERS") ? state["SHOULDERS"] : "NONE";
            string feet = state.ContainsKey("FEET") ? state["FEET"] : "NONE";

            Dictionary<string, object> o = new Dictionary<string, object>();
            o["cape"] = cape;
            o["head"] = head;
            o["wingsChoice"] = wingsChoice;
            o["wings"] = !string.Equals(wingsChoice, "NONE", StringComparison.OrdinalIgnoreCase);
            o["auraChoice"] = auraChoice;
            o["aura"] = !string.Equals(auraChoice, "NONE", StringComparison.OrdinalIgnoreCase);
            o["face"] = face;
            o["back"] = back;
            o["shoulders"] = shoulders;
            o["feet"] = feet;
            o["customCapePath"] = capePath ?? "";
            return o;
        }

        private static Dictionary<string, object> BuildAdventPayload(HashSet<int> claimed)
        {
            List<int> sorted = new List<int>();
            int maxDay = AdventGifts.Count;
            foreach (int day in claimed)
            {
                if (day >= 1 && day <= maxDay) sorted.Add(day);
            }
            sorted.Sort();

            int sy = adventSeasonYear > 0 ? adventSeasonYear : HolidayClock.GetSeasonStartYear(HolidayClock.Now);
            Dictionary<string, object> o = new Dictionary<string, object>();
            o["claimed"] = sorted;
            o["seasonYear"] = sy;
            o["noQuests"] = true;
            o["missedDaysClaimable"] = true;
            o["timeLocked"] = true;
            o["extendedUntil"] = (sy + 1) + "-01-10";
            return o;
        }

        private static void ApplyAdventDict(IDictionary<string, object> d, HashSet<int> target)
        {
            target.Clear();
            if (d == null || !d.ContainsKey("claimed")) return;
            IList arr = JsonUtil.AsList(d["claimed"]);
            if (arr == null) return;
            int maxDay = AdventGifts.Count;
            for (int i = 0; i < arr.Count; i++)
            {
                if (arr[i] == null) continue;
                int day;
                if (int.TryParse(arr[i].ToString(), out day) && day >= 1 && day <= maxDay)
                {
                    target.Add(day);
                }
            }
        }

        private static void EnsureLoadedLocked()
        {
            if (!loaded)
            {
                LoadLocked();
            }
        }

        private static void LoadLocked()
        {
            InitDefaultsLocked();
            try
            {
                string cosPath = CosmeticsJsonPath;
                if (File.Exists(cosPath))
                {
                    string json = File.ReadAllText(cosPath, Encoding.UTF8);
                    IDictionary<string, object> d = JsonUtil.ParseDict(json);
                    string loadedCapePath;
                    ApplyCosmeticsDict(d, Selected, out loadedCapePath);
                    customCapePath = loadedCapePath;
                }
            }
            catch { }

            try
            {
                string advPath = AdventJsonPath;
                if (File.Exists(advPath))
                {
                    string json = File.ReadAllText(advPath, Encoding.UTF8);
                    IDictionary<string, object> d = JsonUtil.ParseDict(json);
                    ApplyAdventDict(d, ClaimedDays);
                    adventSeasonYear = JsonUtil.GetInt(d, "seasonYear", 0);

                    // Only enforce future-day pruning within the SAME active winter season (Nov-Feb),
                    // never wiping saved progress when the calendar rolls over into March-October or a new year!
                    DateTime now = HolidayClock.Now;
                    int currentSeason = HolidayClock.GetSeasonStartYear(now);
                    bool inWinterWindow = (now.Month >= 11 || now.Month <= 2);
                    if (inWinterWindow && (adventSeasonYear == 0 || adventSeasonYear == currentSeason))
                    {
                        List<int> lockedToPrune = new List<int>();
                        foreach (int day in ClaimedDays)
                        {
                            if (!HolidayClock.IsAdventUnlocked(day, now))
                            {
                                lockedToPrune.Add(day);
                            }
                        }
                        if (lockedToPrune.Count > 0)
                        {
                            for (int i = 0; i < lockedToPrune.Count; i++)
                            {
                                ClaimedDays.Remove(lockedToPrune[i]);
                            }
                            if (!HolidayClock.IsSimulated)
                            {
                                SaveAdventLocked();
                            }
                        }
                    }
                }
            }
            catch { }

            loaded = true;
        }

        private static void SaveCosmeticsLocked()
        {
            Dictionary<string, object> payload = BuildCosmeticsPayload(Selected, customCapePath);
            WriteTextAtomically(CosmeticsJsonPath, JsonUtil.Serialize(payload));
        }

        private static void SaveAdventLocked()
        {
            Dictionary<string, object> payload = BuildAdventPayload(ClaimedDays);
            WriteTextAtomically(AdventJsonPath, JsonUtil.Serialize(payload));
        }

        private static void WriteTextAtomically(string targetPath, string content)
        {
            string tmp = null;
            try
            {
                string dir = Path.GetDirectoryName(targetPath);
                if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
                {
                    Directory.CreateDirectory(dir);
                }
                tmp = targetPath + ".tmp." + Guid.NewGuid().ToString("N");
                File.WriteAllText(tmp, content, new UTF8Encoding(false));

                if (File.Exists(targetPath))
                {
                    try
                    {
                        File.Replace(tmp, targetPath, null, true);
                        tmp = null;
                    }
                    catch
                    {
                        File.Copy(tmp, targetPath, true);
                    }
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

        public static void Load()
        {
            lock (Sync)
            {
                LoadLocked();
            }
        }

        public static string GetSelected(string slotKey)
        {
            lock (Sync)
            {
                EnsureLoadedLocked();
                CosmeticSlot slot = FindSlot(slotKey);
                if (slot == null) return "NONE";
                string val;
                if (Selected.TryGetValue(slot.Key, out val) && !string.IsNullOrEmpty(val))
                {
                    return val;
                }
                return "NONE";
            }
        }

        public static CosmeticItem GetSelectedItem(string slotKey)
        {
            CosmeticSlot slot = FindSlot(slotKey);
            if (slot == null || slot.Items == null || slot.Items.Count == 0) return null;
            string selectedKey = GetSelected(slot.Key);
            for (int i = 0; i < slot.Items.Count; i++)
            {
                if (string.Equals(slot.Items[i].Key, selectedKey, StringComparison.OrdinalIgnoreCase))
                {
                    return slot.Items[i];
                }
            }
            return slot.Items[0];
        }

        public static void SetSelected(string slotKey, string itemKey)
        {
            lock (Sync)
            {
                EnsureLoadedLocked();
                CosmeticSlot slot = FindSlot(slotKey);
                if (slot == null) return;
                string normalized = NormalizeItemKey(slot.Key, itemKey);
                Selected[slot.Key] = normalized;
                SaveCosmeticsLocked();
            }
        }

        public static void ClearAll()
        {
            lock (Sync)
            {
                EnsureLoadedLocked();
                for (int i = 0; i < Slots.Count; i++)
                {
                    Selected[Slots[i].Key] = "NONE";
                }
                SaveCosmeticsLocked();
            }
        }

        public static string GetCustomCapePath()
        {
            lock (Sync)
            {
                EnsureLoadedLocked();
                if (!string.IsNullOrWhiteSpace(customCapePath) && File.Exists(customCapePath))
                {
                    return customCapePath;
                }
                return CustomCapeDestPath;
            }
        }

        public static bool ImportCustomCape(string srcPngPath)
        {
            if (string.IsNullOrWhiteSpace(srcPngPath) || !File.Exists(srcPngPath))
            {
                return false;
            }

            // Decode and re-encode strictly as PNG so JPEG/BMP/GIF files renamed to .png never break Minecraft
            byte[] pngBytes;
            try
            {
                using (Image img = Image.FromFile(srcPngPath))
                {
                    if (img.Width <= 0 || img.Height <= 0 || img.Width > 4096 || img.Height > 4096)
                    {
                        return false;
                    }
                    using (MemoryStream ms = new MemoryStream())
                    {
                        img.Save(ms, ImageFormat.Png);
                        pngBytes = ms.ToArray();
                    }
                }
            }
            catch
            {
                return false;
            }

            lock (Sync)
            {
                EnsureLoadedLocked();
                string tmp = null;
                try
                {
                    string dst = CustomCapeDestPath;
                    string dir = Path.GetDirectoryName(dst);
                    if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
                    {
                        Directory.CreateDirectory(dir);
                    }

                    string dstFull = Path.GetFullPath(dst);
                    tmp = dst + ".tmp." + Guid.NewGuid().ToString("N");
                    File.WriteAllBytes(tmp, pngBytes);
                    if (File.Exists(dst))
                    {
                        try
                        {
                            File.Replace(tmp, dst, null, true);
                            tmp = null;
                        }
                        catch
                        {
                            File.Copy(tmp, dst, true);
                        }
                    }
                    else
                    {
                        File.Move(tmp, dst);
                        tmp = null;
                    }

                    customCapePath = dstFull;
                    Selected["CAPES"] = "CUSTOM";
                    SaveCosmeticsLocked();
                    return true;
                }
                catch
                {
                    return false;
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

        public static void SyncGameLanguage(bool isRu)
        {
            lock (Sync)
            {
                Dictionary<string, object> o = new Dictionary<string, object>();
                o["lang"] = isRu ? "ru" : "en";
                o["chosen"] = true;
                WriteTextAtomically(LanguageJsonPath, JsonUtil.Serialize(o));
            }
        }

        public static bool IsAdventUnlocked(int day)
        {
            if (day < 1 || day > AdventGifts.Count) return false;
            return HolidayClock.IsAdventUnlocked(day);
        }

        public static bool IsAdventToday(int day)
        {
            if (day < 1 || day > AdventGifts.Count) return false;
            return HolidayClock.IsAdventToday(day);
        }

        public static int AdventUnlockedCount()
        {
            DateTime now = HolidayClock.Now;
            int count = 0;
            for (int i = 0; i < AdventGifts.Count; i++)
            {
                if (HolidayClock.IsAdventUnlocked(AdventGifts[i].Day, now)) count++;
            }
            return count;
        }

        public static bool IsAdventClaimed(int day)
        {
            if (!IsAdventUnlocked(day)) return false;
            lock (Sync)
            {
                EnsureLoadedLocked();
                return ClaimedDays.Contains(day);
            }
        }

        public static int AdventClaimedCount()
        {
            DateTime now = HolidayClock.Now;
            lock (Sync)
            {
                EnsureLoadedLocked();
                int count = 0;
                foreach (int d in ClaimedDays)
                {
                    if (HolidayClock.IsAdventUnlocked(d, now)) count++;
                }
                return count;
            }
        }

        private static AdventGift FindGift(int day)
        {
            for (int i = 0; i < AdventGifts.Count; i++)
            {
                if (AdventGifts[i].Day == day) return AdventGifts[i];
            }
            return null;
        }

        public static AdventGift ClaimAdvent(int day)
        {
            AdventGift gift = FindGift(day);
            if (gift == null) return null;
            if (!HolidayClock.IsAdventUnlocked(day)) return null;

            lock (Sync)
            {
                EnsureLoadedLocked();
                adventSeasonYear = HolidayClock.GetSeasonStartYear(HolidayClock.Now);
                if (ClaimedDays.Add(day))
                {
                    if (!HolidayClock.IsSimulated) SaveAdventLocked();
                }
                else if (!File.Exists(AdventJsonPath) && !HolidayClock.IsSimulated)
                {
                    SaveAdventLocked();
                }
            }
            return gift;
        }

        public static int ClaimAllAdvent()
        {
            DateTime now = HolidayClock.Now;
            lock (Sync)
            {
                EnsureLoadedLocked();
                adventSeasonYear = HolidayClock.GetSeasonStartYear(now);
                int added = 0;
                for (int i = 0; i < AdventGifts.Count; i++)
                {
                    int day = AdventGifts[i].Day;
                    if (!HolidayClock.IsAdventUnlocked(day, now)) continue;
                    if (ClaimedDays.Add(day))
                    {
                        added++;
                    }
                }
                if ((added > 0 || !File.Exists(AdventJsonPath)) && !HolidayClock.IsSimulated)
                {
                    SaveAdventLocked();
                }
                return added;
            }
        }

        public static bool EquipAdventGift(int day)
        {
            AdventGift gift = FindGift(day);
            if (gift == null) return false;
            if (!HolidayClock.IsAdventUnlocked(day)) return false;

            lock (Sync)
            {
                EnsureLoadedLocked();
                adventSeasonYear = HolidayClock.GetSeasonStartYear(HolidayClock.Now);
                if ((ClaimedDays.Add(day) || !File.Exists(AdventJsonPath)) && !HolidayClock.IsSimulated)
                {
                    SaveAdventLocked();
                }
                CosmeticSlot slot = FindSlot(gift.SlotKey);
                if (slot == null) return false;
                Selected[slot.Key] = NormalizeItemKey(slot.Key, gift.ItemKey);
                if (gift.ExtraEquips != null)
                {
                    foreach (KeyValuePair<string, string> kv in gift.ExtraEquips)
                    {
                        CosmeticSlot extraSlot = FindSlot(kv.Key);
                        if (extraSlot != null)
                        {
                            Selected[extraSlot.Key] = NormalizeItemKey(extraSlot.Key, kv.Value);
                        }
                    }
                }
                if (!HolidayClock.IsSimulated) SaveCosmeticsLocked();
                return true;
            }
        }

        public static string SelfTest()
        {
            try
            {
                if (Slots.Count != 8) return "FAIL expected 8 slots, got " + Slots.Count;
                if (AdventGifts.Count != 41) return "FAIL expected 41 advent gifts (Dec 1 - Jan 10), got " + AdventGifts.Count;

                int mainCount = 0;
                int totalItems = 0;
                for (int i = 0; i < Slots.Count; i++)
                {
                    if (Slots[i].IsMain) mainCount++;
                    totalItems += Slots[i].Items.Count;
                }
                if (mainCount != 4) return "FAIL expected 4 main slots, got " + mainCount;

                HashSet<int> seenDays = new HashSet<int>();
                for (int i = 0; i < AdventGifts.Count; i++)
                {
                    AdventGift g = AdventGifts[i];
                    if (g.Day < 1 || g.Day > 41 || !seenDays.Add(g.Day))
                    {
                        return "FAIL invalid advent day " + g.Day;
                    }
                    string norm = NormalizeItemKey(g.SlotKey, g.ItemKey);
                    if (!string.Equals(norm, g.ItemKey, StringComparison.OrdinalIgnoreCase) || norm == "NONE")
                    {
                        return "FAIL advent day " + g.Day + " maps to unknown item " + g.SlotKey + "/" + g.ItemKey;
                    }
                    if (g.ExtraEquips != null)
                    {
                        foreach (KeyValuePair<string, string> kv in g.ExtraEquips)
                        {
                            string en = NormalizeItemKey(kv.Key, kv.Value);
                            if (!string.Equals(en, kv.Value, StringComparison.OrdinalIgnoreCase) || en == "NONE")
                            {
                                return "FAIL advent day " + g.Day + " extra equip unknown: " + kv.Key + "/" + kv.Value;
                            }
                        }
                    }
                }

                // Pure in-memory JSON round-trip (does not touch any user file on disk)
                Dictionary<string, string> sample = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                sample["HEAD"] = "PPL_CROWN";
                sample["CAPES"] = "PEPE_GOLD";
                sample["WINGS"] = "ENDER_WINGS";
                sample["AURA"] = "GOLD_STARS";
                sample["FACE"] = "EMERALD_VISOR";
                sample["BACK"] = "EMERALD_SWORD";
                sample["SHOULDERS"] = "MINI_PEPE";
                sample["FEET"] = "ICE_SKATES";

                string cosJson = JsonUtil.Serialize(BuildCosmeticsPayload(sample, "C:\\test\\custom_cape.png"));
                IDictionary<string, object> cosDict = JsonUtil.ParseDict(cosJson);
                if (cosDict == null) return "FAIL cosmetics round-trip parse returned null";
                if (!JsonUtil.GetBool(cosDict, "wings", false) || !JsonUtil.GetBool(cosDict, "aura", false))
                {
                    return "FAIL cosmetics bool flags mismatch";
                }

                Dictionary<string, string> restored = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                string restoredCapePath;
                ApplyCosmeticsDict(cosDict, restored, out restoredCapePath);
                foreach (KeyValuePair<string, string> kv in sample)
                {
                    if (!restored.ContainsKey(kv.Key) || restored[kv.Key] != kv.Value)
                    {
                        return "FAIL cosmetics round-trip mismatch on " + kv.Key;
                    }
                }
                if (restoredCapePath != "C:\\test\\custom_cape.png")
                {
                    return "FAIL customCapePath round-trip mismatch";
                }

                HashSet<int> sampleDays = new HashSet<int>();
                sampleDays.Add(1);
                sampleDays.Add(25);
                sampleDays.Add(41);
                string advJson = JsonUtil.Serialize(BuildAdventPayload(sampleDays));
                IDictionary<string, object> advDict = JsonUtil.ParseDict(advJson);
                if (advDict == null || !JsonUtil.GetBool(advDict, "noQuests", false) || !JsonUtil.GetBool(advDict, "missedDaysClaimable", false))
                {
                    return "FAIL advent round-trip flags mismatch";
                }
                HashSet<int> restoredDays = new HashSet<int>();
                ApplyAdventDict(advDict, restoredDays);
                if (restoredDays.Count != 3 || !restoredDays.Contains(1) || !restoredDays.Contains(25) || !restoredDays.Contains(41))
                {
                    return "FAIL advent round-trip days mismatch";
                }

                // Verify time-lock & New Year 2026->2027 rollover math
                DateTime dec28 = new DateTime(2026, 12, 28, 12, 0, 0);
                if (!HolidayClock.IsAdventUnlocked(1, dec28) || !HolidayClock.IsAdventUnlocked(28, dec28) || HolidayClock.IsAdventUnlocked(29, dec28) || HolidayClock.IsAdventUnlocked(32, dec28))
                {
                    return "FAIL advent time-lock mismatch for 2026-12-28";
                }
                DateTime jan01 = new DateTime(2027, 1, 1, 0, 0, 5);
                if (!HolidayClock.IsAdventUnlocked(31, jan01) || !HolidayClock.IsAdventUnlocked(32, jan01) || !HolidayClock.IsAdventToday(32, jan01) || HolidayClock.IsAdventUnlocked(33, jan01))
                {
                    return "FAIL advent time-lock mismatch for 2027-01-01";
                }
                if (HolidayClock.GetAdventDayDate(41, jan01) != new DateTime(2027, 1, 10))
                {
                    return "FAIL advent day 41 date mismatch";
                }

                return "PASS slots=" + Slots.Count + " items=" + totalItems + " advent=" + AdventGifts.Count + " timeLock=OK roundtrip=OK";
            }
            catch (Exception ex)
            {
                return "FAIL " + ex.Message;
            }
        }
    }
}
