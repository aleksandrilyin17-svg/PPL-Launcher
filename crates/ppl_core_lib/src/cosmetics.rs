//! Wardrobe cosmetics (8 slots / 40 items) and 41-day Advent Calendar (Dec 1 – Jan 10).
//! 100% compatible with `instance/config/ppl-cosmetics/{cosmetics.json, advent.json, language.json, custom_cape.png}`.

use crate::config_tune;
use crate::holiday;
use crate::lang;
use crate::pack;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone)]
pub struct CosmeticItem {
    pub key: &'static str,
    pub title_ru: &'static str,
    pub title_en: &'static str,
    pub desc_ru: &'static str,
    pub desc_en: &'static str,
    pub swatch_rgb: [u8; 3],
}

impl CosmeticItem {
    pub fn title(&self) -> &'static str {
        if lang::is_ru() { self.title_ru } else { self.title_en }
    }
    pub fn desc(&self) -> &'static str {
        if lang::is_ru() { self.desc_ru } else { self.desc_en }
    }
}

#[derive(Debug, Clone)]
pub struct CosmeticSlot {
    pub key: &'static str,
    pub title_ru: &'static str,
    pub title_en: &'static str,
    pub is_main: bool,
    pub items: Vec<CosmeticItem>,
}

impl CosmeticSlot {
    pub fn title(&self) -> &'static str {
        if lang::is_ru() { self.title_ru } else { self.title_en }
    }
}

#[derive(Debug, Clone)]
pub struct AdventGift {
    pub day: i32,
    pub title_ru: &'static str,
    pub title_en: &'static str,
    pub desc_ru: &'static str,
    pub desc_en: &'static str,
    pub swatch_rgb: [u8; 3],
    pub slot_key: &'static str,
    pub item_key: &'static str,
    pub extra_equips: Vec<(&'static str, &'static str)>,
}

impl AdventGift {
    pub fn title(&self) -> &'static str {
        if lang::is_ru() { self.title_ru } else { self.title_en }
    }
    pub fn desc(&self) -> &'static str {
        if lang::is_ru() { self.desc_ru } else { self.desc_en }
    }
    pub fn date_label(&self) -> String {
        if self.day <= 31 {
            if lang::is_ru() { format!("{} дек", self.day) } else { format!("Dec {}", self.day) }
        } else {
            let jan = self.day - 31;
            if lang::is_ru() { format!("{} янв", jan) } else { format!("Jan {}", jan) }
        }
    }
    pub fn is_january(&self) -> bool {
        self.day > 31
    }
}

const fn rgb(hex: u32) -> [u8; 3] {
    [((hex >> 16) & 0xFF) as u8, ((hex >> 8) & 0xFF) as u8, (hex & 0xFF) as u8]
}

fn item(key: &'static str, tr: &'static str, te: &'static str, dr: &'static str, de: &'static str, hex: u32) -> CosmeticItem {
    CosmeticItem { key, title_ru: tr, title_en: te, desc_ru: dr, desc_en: de, swatch_rgb: rgb(hex) }
}

fn gift(day: i32, tr: &'static str, te: &'static str, dr: &'static str, de: &'static str, hex: u32, slot_key: &'static str, item_key: &'static str) -> AdventGift {
    AdventGift { day, title_ru: tr, title_en: te, desc_ru: dr, desc_en: de, swatch_rgb: rgb(hex), slot_key, item_key, extra_equips: Vec::new() }
}

fn set_gift(day: i32, tr: &'static str, te: &'static str, dr: &'static str, de: &'static str, hex: u32, slot_key: &'static str, item_key: &'static str, extras: &[(&'static str, &'static str)]) -> AdventGift {
    AdventGift { day, title_ru: tr, title_en: te, desc_ru: dr, desc_en: de, swatch_rgb: rgb(hex), slot_key, item_key, extra_equips: extras.to_vec() }
}

pub fn slots() -> &'static [CosmeticSlot] {
    static SLOTS: OnceLock<Vec<CosmeticSlot>> = OnceLock::new();
    SLOTS.get_or_init(|| {
        vec![
            CosmeticSlot {
                key: "HEAD", title_ru: "Голова", title_en: "Head", is_main: true,
                items: vec![
                    item("NONE", "Пусто", "Empty", "Без головного убора", "No headwear", 0x3F3F46),
                    item("PPL_CROWN", "Корона PPL", "PPL Crown", "Золотая 3D-корона с изумрудами", "Sculpted gold & emerald crown", 0xF59E0B),
                    item("PEPE_HAT", "Шляпа Pepe", "Pepe Hat", "Пиксельная лягушачья шапка", "Plush pixel frog hat", 0x558336),
                    item("EMERALD_HALO", "Изумрудный нимб", "Emerald Halo", "Вращающийся светящийся нимб", "Rotating crystal halo", 0x10B981),
                    item("WINTER_HAT", "Новогодний колпак", "Winter Hat", "Праздничная зимняя шапка с помпоном", "Festive hat with swaying pom-pom", 0xDC2626),
                    item("CAT_EARS", "Ушки кота PPL", "PPL Cat Ears", "Стильные тёмные ушки с изумрудом", "Sleek dark ears with emerald", 0x1F2937),
                ],
            },
            CosmeticSlot {
                key: "CAPES", title_ru: "Плащи", title_en: "Capes", is_main: true,
                items: vec![
                    item("NONE", "Без плаща", "No Cape", "Стандартный плащ аккаунта", "Default account cape", 0x3F3F46),
                    item("PEPE_CLASSIC", "PepeLand Classic", "PepeLand Classic", "Тёмно-бирюзовый + пиксельный Pepe", "Dark teal with pixel Pepe", 0x134E4A),
                    item("PEPE_SUNSET", "PepeLand Sunset 11", "PepeLand Sunset 11", "Закат сезона 11 и золотой Pepe", "Season 11 sunset & gold Pepe", 0xEA580C),
                    item("EMERALD_AURORA", "Emerald Aurora", "Emerald Aurora", "Минималистичное изумрудное сияние", "Minimal emerald aurora", 0x10B981),
                    item("MIDNIGHT_MINIMAL", "Midnight Minimal", "Midnight Minimal", "Графит и логотип PPL", "Graphite & PPL emblem", 0x27272A),
                    item("PEPE_GOLD", "Pepe Gold Crown", "Pepe Gold Crown", "Обсидиан, золото и коронованный Pepe", "Obsidian, gold & crowned Pepe", 0xF59E0B),
                    item("WINTER_FROST", "Winter Frost PPL", "Winter Frost PPL", "Зимний градиент и снежинки PPL", "Winter frost & PPL snowflakes", 0x38BDF8),
                    item("CUSTOM", "Свой PNG плащ", "Custom PNG Cape", "Локальный 64×32 PNG из файла", "Local 64×32 PNG file", 0x6366F1),
                ],
            },
            CosmeticSlot {
                key: "WINGS", title_ru: "Крылья", title_en: "Wings", is_main: true,
                items: vec![
                    item("NONE", "Пусто", "Empty", "Без крыльев", "No wings", 0x3F3F46),
                    item("EMERALD_WINGS", "Крылья PPL", "PPL Wings", "Анимированные изумрудные крылья", "Articulated emerald feathers", 0x10B981),
                    item("SUNSET_WINGS", "Крылья Заката 11", "Sunset 11 Wings", "Золотисто-оранжевые крылья сезона 11", "Season 11 sunset feather wings", 0xF97316),
                    item("WINTER_WINGS", "Зимние крылья", "Frost Wings", "Ледяные кристальные крылья", "Icy crystal feather wings", 0x38BDF8),
                    item("ENDER_WINGS", "Крылья Эндера", "Ender Wings", "Тёмный обсидиан с неоновым краем", "Obsidian wings with neon edge", 0xA855F7),
                ],
            },
            CosmeticSlot {
                key: "AURA", title_ru: "Аура", title_en: "Aura", is_main: true,
                items: vec![
                    item("NONE", "Пусто", "Empty", "Без ауры", "No aura", 0x3F3F46),
                    item("FIREFLIES", "Светлячки PPL", "PPL Fireflies", "Изумрудно-золотые огоньки вокруг игрока", "Emerald-gold glowing fireflies", 0x34D399),
                    item("SNOWFLAKES", "Зимние снежинки", "Snowflakes", "Кружит мягкий праздничный снег", "Soft winter snow orbit", 0xBAE6FD),
                    item("EMERALD_ORBIT", "Изумрудная орбита", "Emerald Orbit", "Вращающиеся 3D-кристаллы в лобби", "Floating crystal shards", 0x10B981),
                    item("GOLD_STARS", "Золотые звёзды", "Gold Stars", "Сияющее золотое кольцо вокруг тебя", "Spinning golden star ring", 0xFBBF24),
                ],
            },
            CosmeticSlot {
                key: "FACE", title_ru: "Лицо", title_en: "Face", is_main: false,
                items: vec![
                    item("NONE", "Пусто", "Empty", "Без аксессуара для лица", "No face item", 0x3F3F46),
                    item("PEPE_GLASSES", "Очки Pepe", "Pepe Shades", "Пиксельные солнцезащитные очки", "Retro pixel sunglasses", 0x18181B),
                    item("GOLD_MONOCLE", "Золотой монокль", "Gold Monocle", "Элегантный золотой монокль", "Gold monocle with chain", 0xF59E0B),
                    item("EMERALD_VISOR", "Изумрудный визор", "Emerald Visor", "Футуристичный полупрозрачный визор", "Glowing HUD scanline visor", 0x10B981),
                ],
            },
            CosmeticSlot {
                key: "BACK", title_ru: "Спина", title_en: "Back", is_main: false,
                items: vec![
                    item("NONE", "Пусто", "Empty", "Ничего на спине", "Nothing on back", 0x3F3F46),
                    item("EMERALD_SWORD", "Изумрудный меч", "Emerald Sword", "3D-меч за спиной", "Beveled 3D greatsword", 0x10B981),
                    item("TRAVEL_PACK", "Рюкзак путника", "Explorer Pack", "Компактный походный рюкзак", "Leather pack with bedroll", 0x92400E),
                    item("PEPE_SHIELD", "Щит PepeLand", "PepeLand Shield", "Щит с фирменным знаком Pepe", "Kite shield with Pepe crest", 0x134E4A),
                ],
            },
            CosmeticSlot {
                key: "SHOULDERS", title_ru: "Плечи", title_en: "Shoulders", is_main: false,
                items: vec![
                    item("NONE", "Пусто", "Empty", "Без наплечников", "No shoulder item", 0x3F3F46),
                    item("MINI_PEPE", "Мини-Пепе", "Mini-Pepe", "Маленький пиксельный Pepe на плече", "Bobbing Mini-Pepe plushie", 0x558336),
                    item("EMERALD_CRYSTALS", "Кристаллы PPL", "PPL Crystals", "Парящие изумруды над плечами", "Spinning emerald crystals", 0x10B981),
                    item("GUARD_PAULDRONS", "Наплечники стража", "Guard Pauldrons", "Тёмные золотые наплечники", "Steel & gold arm plates", 0xF59E0B),
                ],
            },
            CosmeticSlot {
                key: "FEET", title_ru: "Обувь", title_en: "Feet", is_main: false,
                items: vec![
                    item("NONE", "Пусто", "Empty", "Стандартная обувь", "Default footwear", 0x3F3F46),
                    item("EMERALD_BOOTS", "Изумрудные сапоги", "Emerald Boots", "Стильные сапоги в цветах PepeLand", "Cuffed PepeLand boots", 0x10B981),
                    item("SUNSET_BOOTS", "Сапоги Заката", "Sunset Boots", "Оранжево-золотые акценты сезона 11", "Season 11 sunset boots", 0xEA580C),
                    item("ICE_SKATES", "Ледяные коньки", "Ice Skates", "Зимние коньки для снежного лобби", "Winter skates with blades", 0x38BDF8),
                ],
            },
        ]
    })
}

pub fn advent_gifts() -> &'static [AdventGift] {
    static GIFTS: OnceLock<Vec<AdventGift>> = OnceLock::new();
    GIFTS.get_or_init(|| {
        vec![
            gift(1, "Плащ PepeLand Classic", "PepeLand Classic Cape", "Тёмно-бирюзовый фирменный плащ", "Dark teal signature cape", 0x134E4A, "CAPES", "PEPE_CLASSIC"),
            gift(2, "Шляпа Pepe", "Pepe Hat", "Пиксельная лягушачья шапка", "Plush pixel frog hat", 0x558336, "HEAD", "PEPE_HAT"),
            gift(3, "Аура светлячков", "Fireflies Aura", "Изумрудные огоньки вокруг игрока", "Emerald glowing fireflies around you", 0x34D399, "AURA", "FIREFLIES"),
            gift(4, "Очки Pepe", "Pepe Shades", "Стильные пиксельные очки", "Stylish pixel sunglasses", 0x27272A, "FACE", "PEPE_GLASSES"),
            gift(5, "Крылья PPL", "PPL Wings", "Анимированные изумрудные крылья", "Animated emerald wings", 0x10B981, "WINGS", "EMERALD_WINGS"),
            gift(6, "Зимние снежинки", "Winter Snowflakes", "Мягкий снег в лобби и мире", "Soft snow in lobby and world", 0xBAE6FD, "AURA", "SNOWFLAKES"),
            gift(7, "Новогодний колпак", "Winter Hat", "Праздничная шапка с помпоном", "Festive hat with pom-pom", 0xDC2626, "HEAD", "WINTER_HAT"),
            gift(8, "Плащ Sunset 11", "Sunset 11 Cape", "Закатный градиент сезона 11", "Season 11 sunset gradient", 0xEA580C, "CAPES", "PEPE_SUNSET"),
            gift(9, "Изумрудные сапоги", "Emerald Boots", "Фирменная обувь PepeLand", "Signature PepeLand footwear", 0x10B981, "FEET", "EMERALD_BOOTS"),
            gift(10, "Мини-Пепе на плечо", "Shoulder Mini-Pepe", "Твой карманный лягушонок", "Your pocket frog companion", 0x6B9E44, "SHOULDERS", "MINI_PEPE"),
            gift(11, "Золотой монокль", "Gold Monocle", "Элегантный золотой акцент", "Elegant gold accent", 0xF59E0B, "FACE", "GOLD_MONOCLE"),
            gift(12, "Изумрудный меч", "Emerald Sword", "3D-меч за спиной в лобби", "3D greatsword on your back", 0x10B981, "BACK", "EMERALD_SWORD"),
            gift(13, "Плащ Emerald Aurora", "Emerald Aurora Cape", "Минималистичное северное сияние", "Minimal northern aurora", 0x059669, "CAPES", "EMERALD_AURORA"),
            gift(14, "Крылья Заката 11", "Sunset 11 Wings", "Оранжево-золотые крылья", "Orange-gold feather wings", 0xF97316, "WINGS", "SUNSET_WINGS"),
            gift(15, "Корона PPL", "PPL Crown", "Золотая корона с изумрудами", "Gold crown with emeralds", 0xFBBF24, "HEAD", "PPL_CROWN"),
            gift(16, "Рюкзак путника", "Explorer Pack", "Компактный походный рюкзак", "Compact explorer backpack", 0x92400E, "BACK", "TRAVEL_PACK"),
            gift(17, "Ледяные коньки", "Ice Skates", "Коньки для зимнего лобби", "Skates for the winter lobby", 0x38BDF8, "FEET", "ICE_SKATES"),
            gift(18, "Изумрудный визор", "Emerald Visor", "Неоновый визор будущего", "Neon futuristic HUD visor", 0x10B981, "FACE", "EMERALD_VISOR"),
            gift(19, "Плащ Midnight", "Midnight Cape", "Графитовый минимализм PPL", "Graphite PPL minimalism", 0x3F3F46, "CAPES", "MIDNIGHT_MINIMAL"),
            gift(20, "Крылья Эндера", "Ender Wings", "Обсидиан с неоновым краем", "Obsidian with neon edge", 0xA855F7, "WINGS", "ENDER_WINGS"),
            gift(21, "Кристаллы PPL", "PPL Crystals", "Парящие изумруды над плечами", "Floating emeralds over shoulders", 0x10B981, "SHOULDERS", "EMERALD_CRYSTALS"),
            gift(22, "Щит PepeLand", "PepeLand Shield", "Щит с фирменным знаком Pepe", "Shield with Pepe crest", 0x134E4A, "BACK", "PEPE_SHIELD"),
            gift(23, "Ушки кота PPL", "PPL Cat Ears", "Тёмные ушки с изумрудным бликом", "Dark ears with emerald glint", 0x1F2937, "HEAD", "CAT_EARS"),
            gift(24, "Плащ Winter Frost", "Winter Frost Cape", "Снежный градиент PepeLand", "Snowy PepeLand gradient", 0x38BDF8, "CAPES", "WINTER_FROST"),
            gift(25, "Плащ Pepe Gold", "Pepe Gold Cape", "Золотой рождественский подарок", "Golden holiday cape", 0xF59E0B, "CAPES", "PEPE_GOLD"),
            gift(26, "Изумрудный нимб", "Emerald Halo", "Вращающийся светящийся нимб", "Rotating crystal halo", 0x10B981, "HEAD", "EMERALD_HALO"),
            gift(27, "Зимние крылья", "Frost Wings", "Ледяные кристальные крылья", "Icy crystal feather wings", 0x38BDF8, "WINGS", "WINTER_WINGS"),
            gift(28, "Изумрудная орбита", "Emerald Orbit", "Вращающиеся 3D-кристаллы в лобби", "Floating 3D crystal shards", 0x10B981, "AURA", "EMERALD_ORBIT"),
            gift(29, "Наплечники стража", "Guard Pauldrons", "Тёмные золотые наплечники", "Steel & gold arm plates", 0xF59E0B, "SHOULDERS", "GUARD_PAULDRONS"),
            gift(30, "Сапоги Заката", "Sunset Boots", "Оранжево-золотые сапоги сезона 11", "Season 11 sunset boots", 0xEA580C, "FEET", "SUNSET_BOOTS"),
            gift(31, "Золотые звёзды", "Gold Stars", "Праздничное золотое кольцо к Новому году!", "New Year's Eve spinning golden stars!", 0xFBBF24, "AURA", "GOLD_STARS"),
            set_gift(32, "Новогодний образ", "New Year Outfit", "Колпак + плащ Frost + зимние крылья + коньки", "Winter Hat + Frost Cape + Frost Wings + Skates", 0xDC2626,
                "HEAD", "WINTER_HAT", &[("CAPES", "WINTER_FROST"), ("WINGS", "WINTER_WINGS"), ("AURA", "SNOWFLAKES"), ("FEET", "ICE_SKATES")]),
            set_gift(33, "Сет Ледяного лобби", "Ice Lobby Set", "Зимние крылья + снежинки + коньки + визор", "Frost Wings + Snowflakes + Skates + Visor", 0x38BDF8,
                "WINGS", "WINTER_WINGS", &[("AURA", "SNOWFLAKES"), ("FEET", "ICE_SKATES"), ("FACE", "EMERALD_VISOR")]),
            set_gift(34, "Сет Заката 11", "Sunset 11 Set", "Крылья, плащ и сапоги Заката + корона", "Sunset Wings, Cape & Boots + PPL Crown", 0xF97316,
                "CAPES", "PEPE_SUNSET", &[("WINGS", "SUNSET_WINGS"), ("FEET", "SUNSET_BOOTS"), ("HEAD", "PPL_CROWN")]),
            set_gift(35, "Сет Стража PPL", "PPL Guard Set", "Наплечники стража + щит PepeLand + изумрудный меч", "Guard Pauldrons + Shield + Emerald Sword", 0x10B981,
                "SHOULDERS", "GUARD_PAULDRONS", &[("BACK", "PEPE_SHIELD"), ("FEET", "EMERALD_BOOTS"), ("CAPES", "PEPE_CLASSIC")]),
            set_gift(36, "Сет Милого Pepe", "Cozy Pepe Set", "Шляпа Pepe + очки Pepe + Мини-Пепе на плечо", "Pepe Hat + Shades + Shoulder Mini-Pepe", 0x558336,
                "HEAD", "PEPE_HAT", &[("FACE", "PEPE_GLASSES"), ("SHOULDERS", "MINI_PEPE"), ("AURA", "FIREFLIES")]),
            set_gift(37, "Сет Кибер-визора", "Cyber Visor Set", "Изумрудный визор + орбита + плащ Aurora", "Emerald Visor + Orbit + Aurora Cape", 0x059669,
                "FACE", "EMERALD_VISOR", &[("AURA", "EMERALD_ORBIT"), ("CAPES", "EMERALD_AURORA"), ("SHOULDERS", "EMERALD_CRYSTALS")]),
            set_gift(38, "Рождественский сет", "Christmas Cozy Set", "Изумрудный нимб + звёзды + плащ Winter Frost", "Emerald Halo + Gold Stars + Winter Frost", 0xFBBF24,
                "HEAD", "EMERALD_HALO", &[("AURA", "GOLD_STARS"), ("CAPES", "WINTER_FROST"), ("WINGS", "WINTER_WINGS")]),
            set_gift(39, "Сет Тёмного Эндера", "Dark Ender Set", "Крылья Эндера + ушки кота + плащ Midnight", "Ender Wings + Cat Ears + Midnight Cape", 0xA855F7,
                "WINGS", "ENDER_WINGS", &[("HEAD", "CAT_EARS"), ("CAPES", "MIDNIGHT_MINIMAL"), ("AURA", "EMERALD_ORBIT")]),
            set_gift(40, "Сет Путника", "Explorer Set", "Рюкзак путника + золотой монокль + сапоги", "Explorer Pack + Gold Monocle + Boots", 0x92400E,
                "BACK", "TRAVEL_PACK", &[("FACE", "GOLD_MONOCLE"), ("FEET", "EMERALD_BOOTS"), ("SHOULDERS", "MINI_PEPE")]),
            set_gift(41, "Финал — Король PPL", "Finale — PPL King", "Корона + плащ Pepe Gold + крылья + звёзды!", "PPL Crown + Pepe Gold + Wings + Gold Stars!", 0xF59E0B,
                "HEAD", "PPL_CROWN", &[("CAPES", "PEPE_GOLD"), ("WINGS", "EMERALD_WINGS"), ("AURA", "GOLD_STARS"), ("SHOULDERS", "GUARD_PAULDRONS"), ("FEET", "EMERALD_BOOTS")]),
        ]
    })
}

#[derive(Default)]
struct CosmeticsState {
    loaded: bool,
    selected: HashMap<String, String>,
    claimed_days: HashSet<i32>,
    advent_season_year: i32,
    custom_cape_path: String,
}

static COS_STATE: OnceLock<Mutex<CosmeticsState>> = OnceLock::new();

fn state() -> &'static Mutex<CosmeticsState> {
    COS_STATE.get_or_init(|| Mutex::new(CosmeticsState::default()))
}

fn config_dir() -> PathBuf {
    pack::instance_dir().join("config").join("ppl-cosmetics")
}

fn normalize_item_key(slot_key: &str, candidate: &str) -> String {
    let sk = slot_key.to_ascii_uppercase();
    if let Some(slot) = slots().iter().find(|s| s.key == sk) {
        let trimmed = candidate.trim();
        if let Some(it) = slot.items.iter().find(|i| i.key.eq_ignore_ascii_case(trimmed)) {
            return it.key.to_string();
        }
    }
    "NONE".to_string()
}

fn init_defaults(st: &mut CosmeticsState) {
    st.selected.clear();
    for s in slots() {
        st.selected.insert(s.key.to_string(), "NONE".to_string());
    }
    st.claimed_days.clear();
    st.advent_season_year = 0;
    st.custom_cape_path.clear();
}

fn load_locked(st: &mut CosmeticsState) {
    init_defaults(st);
    let cdir = config_dir();
    if let Ok(txt) = fs::read_to_string(cdir.join("cosmetics.json")) {
        if let Ok(v) = serde_json::from_str::<Value>(&txt) {
            st.selected.insert("CAPES".into(), normalize_item_key("CAPES", v.get("cape").and_then(|x| x.as_str()).unwrap_or("NONE")));
            st.selected.insert("HEAD".into(), normalize_item_key("HEAD", v.get("head").and_then(|x| x.as_str()).unwrap_or("NONE")));
            let wc = v.get("wingsChoice").and_then(|x| x.as_str()).unwrap_or("").trim();
            if !wc.is_empty() {
                st.selected.insert("WINGS".into(), normalize_item_key("WINGS", wc));
            } else if v.get("wings").and_then(|x| x.as_bool()).unwrap_or(false) {
                st.selected.insert("WINGS".into(), "EMERALD_WINGS".into());
            }
            let ac = v.get("auraChoice").and_then(|x| x.as_str()).unwrap_or("").trim();
            if !ac.is_empty() {
                st.selected.insert("AURA".into(), normalize_item_key("AURA", ac));
            } else if v.get("aura").and_then(|x| x.as_bool()).unwrap_or(false) {
                st.selected.insert("AURA".into(), "FIREFLIES".into());
            }
            st.selected.insert("FACE".into(), normalize_item_key("FACE", v.get("face").and_then(|x| x.as_str()).unwrap_or("NONE")));
            st.selected.insert("BACK".into(), normalize_item_key("BACK", v.get("back").and_then(|x| x.as_str()).unwrap_or("NONE")));
            st.selected.insert("SHOULDERS".into(), normalize_item_key("SHOULDERS", v.get("shoulders").and_then(|x| x.as_str()).unwrap_or("NONE")));
            st.selected.insert("FEET".into(), normalize_item_key("FEET", v.get("feet").and_then(|x| x.as_str()).unwrap_or("NONE")));
            st.custom_cape_path = v.get("customCapePath").and_then(|x| x.as_str()).unwrap_or("").to_string();
        }
    }

    if let Ok(txt) = fs::read_to_string(cdir.join("advent.json")) {
        if let Ok(v) = serde_json::from_str::<Value>(&txt) {
            let max_day = advent_gifts().len() as i32;
            if let Some(arr) = v.get("claimed").and_then(|x| x.as_array()) {
                for item in arr {
                    if let Some(d) = item.as_i64() {
                        let di = d as i32;
                        if (1..=max_day).contains(&di) {
                            st.claimed_days.insert(di);
                        }
                    }
                }
            }
            st.advent_season_year = v.get("seasonYear").and_then(|x| x.as_i64()).unwrap_or(0) as i32;

            let now = holiday::now();
            let cur_season = holiday::get_season_start_year(now);
            let in_winter = now.month >= 11 || now.month <= 2;
            if in_winter && (st.advent_season_year == 0 || st.advent_season_year == cur_season) {
                let before = st.claimed_days.len();
                st.claimed_days.retain(|&d| holiday::is_advent_unlocked_at(d, now));
                if st.claimed_days.len() != before && !holiday::is_simulated() {
                    save_advent_locked(st);
                }
            }
        }
    }

    st.loaded = true;
}

fn ensure_loaded(st: &mut CosmeticsState) {
    if !st.loaded {
        load_locked(st);
    }
}

fn save_cosmetics_locked(st: &CosmeticsState) {
    let get = |k: &str| st.selected.get(k).cloned().unwrap_or_else(|| "NONE".into());
    let wings = get("WINGS");
    let aura = get("AURA");
    let payload = json!({
        "cape": get("CAPES"),
        "head": get("HEAD"),
        "wingsChoice": wings,
        "wings": !wings.eq_ignore_ascii_case("NONE"),
        "auraChoice": aura,
        "aura": !aura.eq_ignore_ascii_case("NONE"),
        "face": get("FACE"),
        "back": get("BACK"),
        "shoulders": get("SHOULDERS"),
        "feet": get("FEET"),
        "customCapePath": st.custom_cape_path
    });
    if let Ok(s) = serde_json::to_string_pretty(&payload) {
        let _ = config_tune::atomic_write_bytes(&config_dir().join("cosmetics.json"), s.as_bytes());
    }
}

fn save_advent_locked(st: &CosmeticsState) {
    let mut sorted: Vec<i32> = st.claimed_days.iter().copied().collect();
    sorted.sort();
    let sy = if st.advent_season_year > 0 {
        st.advent_season_year
    } else {
        holiday::get_season_start_year(holiday::now())
    };
    let payload = json!({
        "claimed": sorted,
        "seasonYear": sy,
        "noQuests": true,
        "missedDaysClaimable": true,
        "timeLocked": true,
        "extendedUntil": format!("{}-01-10", sy + 1)
    });
    if let Ok(s) = serde_json::to_string_pretty(&payload) {
        let _ = config_tune::atomic_write_bytes(&config_dir().join("advent.json"), s.as_bytes());
    }
}

pub fn load() {
    if let Ok(mut st) = state().lock() {
        load_locked(&mut st);
    }
}

pub fn get_selected(slot_key: &str) -> String {
    let sk = slot_key.to_ascii_uppercase();
    if let Ok(mut st) = state().lock() {
        ensure_loaded(&mut st);
        return st.selected.get(&sk).cloned().unwrap_or_else(|| "NONE".into());
    }
    "NONE".into()
}

pub fn set_selected(slot_key: &str, item_key: &str) {
    let sk = slot_key.to_ascii_uppercase();
    if let Ok(mut st) = state().lock() {
        ensure_loaded(&mut st);
        let norm = normalize_item_key(&sk, item_key);
        st.selected.insert(sk, norm);
        save_cosmetics_locked(&st);
    }
}

pub fn clear_all() {
    if let Ok(mut st) = state().lock() {
        ensure_loaded(&mut st);
        for s in slots() {
            st.selected.insert(s.key.to_string(), "NONE".into());
        }
        save_cosmetics_locked(&st);
    }
}

pub fn get_custom_cape_path() -> PathBuf {
    if let Ok(mut st) = state().lock() {
        ensure_loaded(&mut st);
        if !st.custom_cape_path.trim().is_empty() {
            let p = PathBuf::from(&st.custom_cape_path);
            if p.exists() {
                return p;
            }
        }
    }
    config_dir().join("custom_cape.png")
}

/// Validates PNG header/dimensions and saves custom cape atomically as `custom_cape.png`.
pub fn import_custom_cape(src_png: &Path) -> bool {
    if !src_png.exists() {
        return false;
    }
    let bytes = match fs::read(src_png) {
        Ok(b) if !b.is_empty() && b.len() <= 16 * 1024 * 1024 => b,
        _ => return false,
    };
    let decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
    let reader = match decoder.read_info() {
        Ok(r) => r,
        Err(_) => return false,
    };
    let info = reader.info();
    if info.width == 0 || info.height == 0 || info.width > 4096 || info.height > 4096 {
        return false;
    }
    let dst = config_dir().join("custom_cape.png");
    if config_tune::atomic_write_bytes(&dst, &bytes).is_err() {
        return false;
    }
    if let Ok(mut st) = state().lock() {
        ensure_loaded(&mut st);
        st.custom_cape_path = dst.to_string_lossy().into_owned();
        st.selected.insert("CAPES".into(), "CUSTOM".into());
        save_cosmetics_locked(&st);
    }
    true
}

pub fn sync_game_language(is_ru: bool) {
    let payload = json!({ "lang": if is_ru { "ru" } else { "en" }, "chosen": true });
    if let Ok(s) = serde_json::to_string_pretty(&payload) {
        let _ = config_tune::atomic_write_bytes(&config_dir().join("language.json"), s.as_bytes());
    }
}

pub fn is_advent_unlocked(day: i32) -> bool {
    (1..=advent_gifts().len() as i32).contains(&day) && holiday::is_advent_unlocked(day)
}

pub fn is_advent_today(day: i32) -> bool {
    (1..=advent_gifts().len() as i32).contains(&day) && holiday::is_advent_today(day)
}

pub fn advent_unlocked_count() -> usize {
    let now = holiday::now();
    advent_gifts()
        .iter()
        .filter(|g| holiday::is_advent_unlocked_at(g.day, now))
        .count()
}

pub fn is_advent_claimed(day: i32) -> bool {
    if !is_advent_unlocked(day) {
        return false;
    }
    if let Ok(mut st) = state().lock() {
        ensure_loaded(&mut st);
        return st.claimed_days.contains(&day);
    }
    false
}

pub fn advent_claimed_count() -> usize {
    let now = holiday::now();
    if let Ok(mut st) = state().lock() {
        ensure_loaded(&mut st);
        return st
            .claimed_days
            .iter()
            .filter(|&&d| holiday::is_advent_unlocked_at(d, now))
            .count();
    }
    0
}

pub fn claim_advent(day: i32) -> Option<&'static AdventGift> {
    let gift = advent_gifts().iter().find(|g| g.day == day)?;
    if !holiday::is_advent_unlocked(day) {
        return None;
    }
    if let Ok(mut st) = state().lock() {
        ensure_loaded(&mut st);
        st.advent_season_year = holiday::get_season_start_year(holiday::now());
        st.claimed_days.insert(day);
        save_advent_locked(&st);
    }
    Some(gift)
}

pub fn equip_advent_gift(gift: &AdventGift) {
    if let Ok(mut st) = state().lock() {
        ensure_loaded(&mut st);
        let norm = normalize_item_key(gift.slot_key, gift.item_key);
        st.selected.insert(gift.slot_key.to_string(), norm);
        for (ek, ev) in &gift.extra_equips {
            let n2 = normalize_item_key(ek, ev);
            st.selected.insert((*ek).to_string(), n2);
        }
        save_cosmetics_locked(&st);
    }
}

pub fn self_test() -> String {
    let slot_count = slots().len();
    let item_count: usize = slots().iter().map(|s| s.items.len()).sum();
    let advent_count = advent_gifts().len();
    let ok = slot_count == 8 && item_count == 40 && advent_count == 41;
    format!(
        "{} slots={} items={} adventDays={} unlockedToday={}",
        if ok { "PASS" } else { "FAIL" },
        slot_count,
        item_count,
        advent_count,
        advent_unlocked_count()
    )
}
