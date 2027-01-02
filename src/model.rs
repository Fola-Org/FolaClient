//! Data model for Fola Client: the module catalogue, saved configuration, style, waypoints,
//! profiles and transient UI state. No game API is used here so the model can be reasoned about
//! (and unit tested) on its own.

use mod_api::serde_json::{Map, Value};
use std::collections::BTreeMap;

pub const MOD_ID: &str = "folaclient";
pub const MOD_VERSION: &str = "1.0.0";
pub const CONFIG_FILE: &str = "config.json";
pub const CONFIG_VERSION: i64 = 1;

/// The virtual design canvas every screen and HUD widget is laid out on. It is scaled uniformly
/// to fit the real GUI size, so the menu looks the same at any resolution or GUI scale.
pub const DESIGN_W: f32 = 640.0;
pub const DESIGN_H: f32 = 360.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Hud,
    Visual,
    Gameplay,
    ChatTab,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::Hud => "HUD",
            Category::Visual => "Visual",
            Category::Gameplay => "Gameplay",
            Category::ChatTab => "Chat & Tab",
        }
    }

    pub fn tint(self) -> u32 {
        match self {
            Category::Hud => 0xB79CFF,
            Category::Visual => 0x7DD3FC,
            Category::Gameplay => 0x6EE7B7,
            Category::ChatTab => 0xFCD34D,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    All,
    Category(Category),
    Enabled,
}

impl Filter {
    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Category(c) => c.label(),
            Filter::Enabled => "Enabled",
        }
    }

    pub fn matches(self, def: &ModuleDef, state: &ModuleState) -> bool {
        match self {
            Filter::All => true,
            Filter::Category(c) => def.category == c,
            Filter::Enabled => state.enabled,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum OptionKind {
    /// 0 = off, 1 = on.
    Toggle,
    /// Index into the choice labels.
    Choice(&'static [&'static str]),
    /// Free text (short, single line).
    Text,
}

#[derive(Clone, Copy, Debug)]
pub struct OptionDef {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: OptionKind,
    pub default_int: i32,
    pub default_text: &'static str,
}

pub const fn opt_toggle(key: &'static str, label: &'static str, on: bool) -> OptionDef {
    OptionDef {
        key,
        label,
        kind: OptionKind::Toggle,
        default_int: if on { 1 } else { 0 },
        default_text: "",
    }
}

pub const fn opt_choice(
    key: &'static str,
    label: &'static str,
    choices: &'static [&'static str],
    default_index: i32,
) -> OptionDef {
    OptionDef {
        key,
        label,
        kind: OptionKind::Choice(choices),
        default_int: default_index,
        default_text: "",
    }
}

pub const fn opt_text(key: &'static str, label: &'static str, default: &'static str) -> OptionDef {
    OptionDef {
        key,
        label,
        kind: OptionKind::Text,
        default_int: 0,
        default_text: default,
    }
}

pub struct ModuleDef {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub category: Category,
    /// Short glyph shown on the module's icon tile (one or two ASCII characters).
    pub glyph: &'static str,
    /// Whether the module is a movable HUD widget.
    pub hud: bool,
    pub default_enabled: bool,
    pub default_pos: [f32; 2],
    pub options: &'static [OptionDef],
}

const NONE: &[OptionDef] = &[];

/// Every module Fola Client offers. The order is the order shown in the Modules page.
pub static MODULES: &[ModuleDef] = &[
    ModuleDef {
        id: "watermark",
        name: "Watermark",
        desc: "Fola Client badge with an optional version tag.",
        category: Category::Hud,
        glyph: "F",
        hud: true,
        default_enabled: true,
        default_pos: [8.0, 8.0],
        options: &[opt_toggle("show_version", "Show version", true)],
    },
    ModuleDef {
        id: "fps",
        name: "FPS Counter",
        desc: "Frames per second with optional frame time.",
        category: Category::Hud,
        glyph: "FP",
        hud: true,
        default_enabled: true,
        default_pos: [8.0, 28.0],
        options: &[
            opt_toggle("show_label", "Show label", true),
            opt_toggle("show_frametime", "Show frame time", false),
        ],
    },
    ModuleDef {
        id: "coords",
        name: "Coordinates",
        desc: "Position, facing and optional Nether conversion.",
        category: Category::Hud,
        glyph: "XZ",
        hud: true,
        default_enabled: true,
        default_pos: [8.0, 46.0],
        options: &[
            opt_toggle("show_label", "Show label", true),
            opt_toggle("show_nether", "Show Nether coords", false),
            opt_choice("decimals", "Decimals", &["0", "1", "2", "3"], 1),
        ],
    },
    ModuleDef {
        id: "direction",
        name: "Direction",
        desc: "Cardinal facing with optional yaw and pitch.",
        category: Category::Hud,
        glyph: "DR",
        hud: true,
        default_enabled: false,
        default_pos: [8.0, 64.0],
        options: &[
            opt_toggle("show_yaw", "Show yaw", true),
            opt_toggle("show_pitch", "Show pitch", false),
        ],
    },
    ModuleDef {
        id: "speed",
        name: "Speed",
        desc: "Movement speed in blocks per second or km/h.",
        category: Category::Hud,
        glyph: "SP",
        hud: true,
        default_enabled: false,
        default_pos: [8.0, 82.0],
        options: &[opt_choice("units", "Units", &["b/s", "km/h"], 0)],
    },
    ModuleDef {
        id: "biome",
        name: "Biome",
        desc: "Biome you are standing in, with optional dimension.",
        category: Category::Hud,
        glyph: "BI",
        hud: true,
        default_enabled: false,
        default_pos: [8.0, 100.0],
        options: &[
            opt_toggle("show_label", "Show label", true),
            opt_toggle("show_dimension", "Show dimension", false),
        ],
    },
    ModuleDef {
        id: "time",
        name: "World Time",
        desc: "In-game clock and day counter.",
        category: Category::Hud,
        glyph: "TM",
        hud: true,
        default_enabled: false,
        default_pos: [8.0, 118.0],
        options: &[
            opt_toggle("format_24h", "24-hour clock", true),
            opt_toggle("show_day", "Show day counter", true),
        ],
    },
    ModuleDef {
        id: "ping",
        name: "Ping",
        desc: "Connection latency to the server.",
        category: Category::Hud,
        glyph: "PG",
        hud: true,
        default_enabled: false,
        default_pos: [8.0, 136.0],
        options: &[opt_toggle("show_label", "Show label", true)],
    },
    ModuleDef {
        id: "tps",
        name: "Tick Rate",
        desc: "Server tick rate and frozen state.",
        category: Category::Hud,
        glyph: "TP",
        hud: true,
        default_enabled: false,
        default_pos: [8.0, 154.0],
        options: &[opt_toggle("show_frozen", "Show frozen state", true)],
    },
    ModuleDef {
        id: "health",
        name: "Health & Food",
        desc: "Health, absorption, food and experience level.",
        category: Category::Hud,
        glyph: "HP",
        hud: true,
        default_enabled: false,
        default_pos: [8.0, 172.0],
        options: &[
            opt_toggle("show_absorption", "Show absorption", true),
            opt_toggle("show_food", "Show food", true),
            opt_toggle("show_xp", "Show XP level", true),
        ],
    },
    ModuleDef {
        id: "effects",
        name: "Potion Effects",
        desc: "Active effects with amplifier and time left.",
        category: Category::Hud,
        glyph: "EF",
        hud: true,
        default_enabled: true,
        default_pos: [520.0, 8.0],
        options: &[
            opt_toggle("show_duration", "Show duration", true),
            opt_toggle("hide_ambient", "Hide ambient effects", false),
        ],
    },
    ModuleDef {
        id: "armor",
        name: "Armor Status",
        desc: "Worn armor with durability percentages.",
        category: Category::Hud,
        glyph: "AR",
        hud: true,
        default_enabled: true,
        default_pos: [540.0, 44.0],
        options: &[
            opt_toggle("show_percent", "Show durability %", true),
            opt_toggle("show_names", "Show item names", false),
        ],
    },
    ModuleDef {
        id: "keystrokes",
        name: "Keystrokes",
        desc: "WASD, Space and Shift key display.",
        category: Category::Hud,
        glyph: "KS",
        hud: true,
        default_enabled: true,
        default_pos: [8.0, 250.0],
        options: &[
            opt_toggle("show_space", "Show Space", true),
            opt_toggle("show_shift", "Show Shift", true),
        ],
    },
    ModuleDef {
        id: "target",
        name: "Block Info",
        desc: "Block or entity you are looking at.",
        category: Category::Hud,
        glyph: "BL",
        hud: true,
        default_enabled: false,
        default_pos: [250.0, 8.0],
        options: &[
            opt_toggle("show_coords", "Show block coords", true),
            opt_toggle("raw_id", "Show raw block id", false),
            opt_toggle("show_entity_health", "Show entity health", true),
        ],
    },
    ModuleDef {
        id: "inventory",
        name: "Inventory HUD",
        desc: "Compact preview of your inventory and hotbar.",
        category: Category::Hud,
        glyph: "IN",
        hud: true,
        default_enabled: false,
        default_pos: [470.0, 296.0],
        options: &[
            opt_toggle("show_counts", "Show stack counts", true),
            opt_toggle("highlight_selected", "Highlight selected slot", true),
        ],
    },
    ModuleDef {
        id: "durability",
        name: "Held Item",
        desc: "Name and durability of the item in your main hand.",
        category: Category::Hud,
        glyph: "HD",
        hud: true,
        default_enabled: false,
        default_pos: [530.0, 180.0],
        options: &[
            opt_toggle("show_name", "Show item name", true),
            opt_toggle("show_count", "Show stack count", true),
            opt_toggle("show_percent", "Show durability %", true),
        ],
    },
    ModuleDef {
        id: "tab_info",
        name: "Tab List Info",
        desc: "Server tab list header, footer and player count.",
        category: Category::Hud,
        glyph: "TB",
        hud: true,
        default_enabled: false,
        default_pos: [250.0, 26.0],
        options: &[
            opt_toggle("show_header", "Show header", true),
            opt_toggle("show_footer", "Show footer", true),
            opt_toggle("show_count", "Show player count", true),
        ],
    },
    ModuleDef {
        id: "fullbright",
        name: "Fullbright",
        desc: "Lights up dark places through the client gamma option.",
        category: Category::Visual,
        glyph: "FB",
        hud: false,
        default_enabled: false,
        default_pos: [0.0, 0.0],
        options: NONE,
    },
    ModuleDef {
        id: "menu_blur",
        name: "Menu Blur",
        desc: "Blurs the world behind the Fola Client menu.",
        category: Category::Visual,
        glyph: "MB",
        hud: false,
        default_enabled: true,
        default_pos: [0.0, 0.0],
        options: NONE,
    },
    ModuleDef {
        id: "copy_coords",
        name: "Copy Coordinates",
        desc: "Press Z in-game to copy your coordinates to the clipboard.",
        category: Category::Gameplay,
        glyph: "CC",
        hud: false,
        default_enabled: true,
        default_pos: [0.0, 0.0],
        options: NONE,
    },
    ModuleDef {
        id: "chat_prefix",
        name: "Chat Prefix",
        desc: "Prepends a prefix to your outgoing chat messages (not commands).",
        category: Category::ChatTab,
        glyph: "CP",
        hud: false,
        default_enabled: false,
        default_pos: [0.0, 0.0],
        options: &[opt_text("prefix", "Prefix", "[Fola] ")],
    },
    ModuleDef {
        id: "longer_chat",
        name: "Longer Chat History",
        desc: "Keeps far more chat lines. Changing this takes effect after restarting the client.",
        category: Category::ChatTab,
        glyph: "CH",
        hud: false,
        default_enabled: false,
        default_pos: [0.0, 0.0],
        options: &[opt_choice("capacity", "Capacity", &["512", "1024", "2048"], 1)],
    },
    ModuleDef {
        id: "wide_ping",
        name: "Wide Tab Ping",
        desc: "Widens the ping column of the player tab list so high latency fits.",
        category: Category::ChatTab,
        glyph: "WP",
        hud: false,
        default_enabled: false,
        default_pos: [0.0, 0.0],
        options: &[opt_choice("width", "Column width", &["40 px", "56 px", "72 px"], 0)],
    },
];

/// Width choices for the Wide Tab Ping module, in GUI pixels.
pub const WIDE_PING_WIDTHS: [i32; 3] = [40, 56, 72];
/// Capacities for the Longer Chat History module.
pub const LONGER_CHAT_CAPACITIES: [u32; 3] = [512, 1024, 2048];

#[derive(Clone, Debug)]
pub struct ModuleState {
    pub enabled: bool,
    /// HUD widget position (top-left, virtual canvas units).
    pub x: f32,
    pub y: f32,
    /// Per-widget scale multiplier (0.5 .. 2.0).
    pub scale: f32,
    pub opts: BTreeMap<String, i32>,
    pub texts: BTreeMap<String, String>,
}

impl ModuleState {
    pub fn defaults(def: &ModuleDef) -> Self {
        let mut opts = BTreeMap::new();
        let mut texts = BTreeMap::new();
        for o in def.options {
            match o.kind {
                OptionKind::Text => {
                    texts.insert(o.key.to_owned(), o.default_text.to_owned());
                }
                _ => {
                    opts.insert(o.key.to_owned(), o.default_int);
                }
            }
        }
        Self {
            enabled: def.default_enabled,
            x: def.default_pos[0],
            y: def.default_pos[1],
            scale: 1.0,
            opts,
            texts,
        }
    }

    pub fn opt(&self, key: &str) -> i32 {
        self.opts.get(key).copied().unwrap_or(0)
    }

    pub fn flag(&self, key: &str) -> bool {
        self.opt(key) != 0
    }

    pub fn text(&self, key: &str) -> &str {
        self.texts.get(key).map(String::as_str).unwrap_or("")
    }

    pub fn to_json(&self, def: &ModuleDef) -> Value {
        let mut m = Map::new();
        m.insert("enabled".into(), Value::Bool(self.enabled));
        m.insert("x".into(), num_f(self.x));
        m.insert("y".into(), num_f(self.y));
        m.insert("scale".into(), num_f(self.scale));
        let mut opts = Map::new();
        let mut texts = Map::new();
        for o in def.options {
            match o.kind {
                OptionKind::Text => {
                    texts.insert(o.key.into(), Value::String(self.text(o.key).to_owned()));
                }
                _ => {
                    opts.insert(o.key.into(), Value::from(self.opt(o.key)));
                }
            }
        }
        m.insert("opts".into(), Value::Object(opts));
        m.insert("texts".into(), Value::Object(texts));
        Value::Object(m)
    }

    /// Applies a saved JSON object on top of the defaults; unknown fields are ignored and every
    /// value is clamped so a hand-edited config can never put the UI in an impossible state.
    pub fn apply_json(&mut self, v: &Value, def: &ModuleDef) {
        if let Some(b) = v.get("enabled").and_then(Value::as_bool) {
            self.enabled = b;
        }
        if let Some(x) = v.get("x").and_then(Value::as_f64) {
            self.x = (x as f32).clamp(0.0, DESIGN_W);
        }
        if let Some(y) = v.get("y").and_then(Value::as_f64) {
            self.y = (y as f32).clamp(0.0, DESIGN_H);
        }
        if let Some(s) = v.get("scale").and_then(Value::as_f64) {
            self.scale = (s as f32).clamp(0.5, 2.0);
        }
        if let Some(opts) = v.get("opts").and_then(Value::as_object) {
            for o in def.options {
                match o.kind {
                    OptionKind::Toggle => {
                        if let Some(n) = opts.get(o.key).and_then(Value::as_i64) {
                            self.opts.insert(o.key.into(), if n != 0 { 1 } else { 0 });
                        }
                    }
                    OptionKind::Choice(choices) => {
                        if let Some(n) = opts.get(o.key).and_then(Value::as_i64) {
                            let max = choices.len().saturating_sub(1) as i64;
                            self.opts
                                .insert(o.key.into(), n.clamp(0, max) as i32);
                        }
                    }
                    OptionKind::Text => {}
                }
            }
        }
        if let Some(texts) = v.get("texts").and_then(Value::as_object) {
            for o in def.options {
                if matches!(o.kind, OptionKind::Text) {
                    if let Some(s) = texts.get(o.key).and_then(Value::as_str) {
                        self.texts
                            .insert(o.key.into(), s.chars().take(32).collect());
                    }
                }
            }
        }
    }
}

pub const ACCENTS: [(u32, &'static str); 6] = [
    (0xB79CFF, "Lavender"),
    (0xFF8FC7, "Pink"),
    (0x7DD3FC, "Cyan"),
    (0x6EE7B7, "Mint"),
    (0xFCD34D, "Amber"),
    (0xFB7185, "Coral"),
];

pub const WAYPOINT_COLORS: [u32; 6] = [0xB79CFF, 0xFF8FC7, 0x7DD3FC, 0x6EE7B7, 0xFCD34D, 0xFB7185];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// Accent colour as 0xRRGGBB.
    pub accent: u32,
    /// Panel opacity multiplier, 0.55 .. 1.0.
    pub opacity: f32,
    /// Corner radius in virtual pixels, 4 .. 18.
    pub radius: f32,
    /// Draw translucent pill backgrounds behind HUD widgets.
    pub hud_bg: bool,
    /// Drop shadows behind HUD text.
    pub hud_shadow: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            accent: 0xB79CFF,
            opacity: 1.0,
            radius: 12.0,
            hud_bg: true,
            hud_shadow: true,
        }
    }
}

impl Style {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("accent".into(), Value::from(self.accent));
        m.insert("opacity".into(), num_f(self.opacity));
        m.insert("radius".into(), num_f(self.radius));
        m.insert("hud_bg".into(), Value::Bool(self.hud_bg));
        m.insert("hud_shadow".into(), Value::Bool(self.hud_shadow));
        Value::Object(m)
    }

    pub fn apply_json(&mut self, v: &Value) {
        if let Some(a) = v.get("accent").and_then(Value::as_u64) {
            self.accent = (a as u32) & 0x00FF_FFFF;
        }
        if let Some(o) = v.get("opacity").and_then(Value::as_f64) {
            self.opacity = (o as f32).clamp(0.55, 1.0);
        }
        if let Some(r) = v.get("radius").and_then(Value::as_f64) {
            self.radius = (r as f32).clamp(4.0, 18.0);
        }
        if let Some(b) = v.get("hud_bg").and_then(Value::as_bool) {
            self.hud_bg = b;
        }
        if let Some(b) = v.get("hud_shadow").and_then(Value::as_bool) {
            self.hud_shadow = b;
        }
    }
}

#[derive(Clone, Debug)]
pub struct Waypoint {
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Index into `WAYPOINT_COLORS`.
    pub color: usize,
    pub visible: bool,
}

impl Waypoint {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("name".into(), Value::String(self.name.clone()));
        m.insert("x".into(), num_f64(self.x));
        m.insert("y".into(), num_f64(self.y));
        m.insert("z".into(), num_f64(self.z));
        m.insert("color".into(), Value::from(self.color as u64));
        m.insert("visible".into(), Value::Bool(self.visible));
        Value::Object(m)
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        let name = v.get("name")?.as_str()?.chars().take(24).collect::<String>();
        let x = v.get("x")?.as_f64()?;
        let y = v.get("y")?.as_f64()?;
        let z = v.get("z")?.as_f64()?;
        if !(x.is_finite() && y.is_finite() && z.is_finite()) {
            return None;
        }
        let color = v
            .get("color")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize
            % WAYPOINT_COLORS.len();
        let visible = v.get("visible").and_then(Value::as_bool).unwrap_or(true);
        Some(Self {
            name,
            x,
            y,
            z,
            color,
            visible,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Modules,
    Wardrobe,
    Waypoints,
    Browser,
    Profiles,
    Settings,
    HudEditor,
}

impl Page {
    /// Sidebar entries: (page, glyph, label).
    pub const NAV: [(Page, &'static str, &'static str); 6] = [
        (Page::Modules, "M", "Modules"),
        (Page::Wardrobe, "W", "Wardrobe"),
        (Page::Waypoints, "Y", "Waypoints"),
        (Page::Browser, "B", "Browser"),
        (Page::Profiles, "P", "Profiles"),
        (Page::Settings, "S", "Settings"),
    ];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Search,
    WpName,
    WpX,
    WpY,
    WpZ,
    Url,
    ProfileName,
    OptText(usize, usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SliderId {
    Opacity,
    Radius,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Drag {
    Slider(SliderId),
}

#[derive(Clone, Debug)]
pub struct Ui {
    pub page: Page,
    pub search: String,
    pub filter: Filter,
    pub scroll: f32,
    pub list_scroll: f32,
    pub focus: Option<Field>,
    pub drag: Option<Drag>,
    /// Index of the module whose settings modal is open.
    pub detail: Option<usize>,
    pub wp_name: String,
    pub wp_x: String,
    pub wp_y: String,
    pub wp_z: String,
    pub url: String,
    pub profile_name: String,
    pub hud_selected: Option<usize>,
    pub hud_drag: Option<usize>,
    /// Offset from the dragged widget's top-left to the mouse, virtual units.
    pub hud_off: [f32; 2],
    pub hud_snap: bool,
    /// Keybind id waiting for a new key in Settings.
    pub capturing: Option<&'static str>,
    pub confirm_reset: bool,
    pub toast: Option<(String, u64)>,
    /// Deferred `set_keybind` call (applied in the next tick with a mutable host).
    pub pending_bind: Option<(&'static str, String, u32)>,
    /// Deferred `mod_screen_close` (input hooks only have a read-only host).
    pub pending_close: bool,
}

/// A clickable action recorded while drawing; input hooks hit-test these rectangles.
#[derive(Clone, Debug)]
pub enum Action {
    /// Clicking the dimmed backdrop of the module settings dialog.
    ModalBackdrop,
    Nav(Page),
    Filter(Filter),
    SearchFocus,
    SearchClear,
    ToggleModule(usize),
    OpenDetail(usize),
    DetailClose,
    DetailToggle,
    DetailScale(i32),
    OptToggle(usize, usize),
    OptCycle(usize, usize, i32),
    OptTextFocus(usize, usize),
    AccentPick(usize),
    SliderStart(SliderId),
    ToggleHudBg,
    ToggleHudShadow,
    WpNameFocus,
    WpNumFocus(Field),
    WpHere,
    WpAdd,
    WpToggle(usize),
    WpDelete(usize),
    UrlFocus,
    UrlOpen,
    QuickLink(usize),
    ProfileFocus,
    ProfileSave,
    ProfileImport,
    ProfileExport,
    ProfileLoad(String),
    ProfileCopy(String),
    ProfileDelete(String),
    KeyBind(&'static str),
    SaveNow,
    ReloadConfig,
    ResetConfig,
    OpenConfigFolder,
    OpenDataFolder,
    OpenScreenshotsFolder,
    EditorSnap,
    EditorReset,
    EditorDone,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            page: Page::Modules,
            search: String::new(),
            filter: Filter::All,
            scroll: 0.0,
            list_scroll: 0.0,
            focus: None,
            drag: None,
            detail: None,
            wp_name: String::new(),
            wp_x: String::new(),
            wp_y: String::new(),
            wp_z: String::new(),
            url: String::new(),
            profile_name: String::new(),
            hud_selected: None,
            hud_drag: None,
            hud_off: [0.0, 0.0],
            hud_snap: true,
            capturing: None,
            confirm_reset: false,
            toast: None,
            pending_bind: None,
            pending_close: false,
        }
    }
}

impl Ui {
    pub fn toast(&mut self, msg: impl Into<String>, now: u64) {
        self.toast = Some((msg.into(), now.saturating_add(2600)));
    }

    pub fn toast_text(&self, now: u64) -> Option<&str> {
        match &self.toast {
            Some((msg, until)) if now < *until => Some(msg.as_str()),
            _ => None,
        }
    }

    /// Clears transient interaction state (modal, focus, drags); keeps search text and scroll.
    pub fn reset_transient(&mut self) {
        self.focus = None;
        self.drag = None;
        self.detail = None;
        self.hud_drag = None;
        self.hud_selected = None;
        self.capturing = None;
        self.confirm_reset = false;
        self.pending_close = false;
    }
}

pub struct State {
    pub loaded: bool,
    pub dirty: bool,
    pub modules: Vec<ModuleState>,
    pub style: Style,
    pub waypoints: Vec<Waypoint>,
    /// Named snapshots of style + module configuration, stored as JSON objects.
    pub profiles: BTreeMap<String, Value>,
    pub ui: Ui,
    // ----- runtime-only state (never saved) -----
    /// Last drawn HUD widget rectangle per module (virtual canvas units); zero when not drawn.
    pub rects: Vec<[f32; 4]>,
    /// Smoothed horizontal speed in blocks per second.
    pub speed: f32,
    pub last_pos: Option<([f64; 3], u64)>,
    /// True while the client's fullbright setting has been switched on by this mod.
    pub fb_forced: bool,
    /// Value of the client's fullbright setting before the mod switched it on.
    pub fb_prev: bool,
    /// Clickable rectangles recorded during the last drawn frame of the Fola screen.
    pub hits: Vec<(Action, [f32; 4])>,
    /// Last drawn canvas mapping: `[scale, origin_x, origin_y, gui_w, gui_h]`.
    pub view: [f32; 5],
    /// Track rectangles of the two style sliders, `[opacity, radius]`.
    pub slider_rects: [Option<[f32; 4]>; 2],
    /// Whether the Fola screen was open on the previous tick.
    pub was_open: bool,
    /// Scroll limits of the module grid and the current list page: `[modules, list]`.
    pub max_scroll: [f32; 2],
}

impl Default for State {
    fn default() -> Self {
        Self {
            loaded: false,
            dirty: false,
            modules: MODULES.iter().map(ModuleState::defaults).collect(),
            style: Style::default(),
            waypoints: Vec::new(),
            profiles: BTreeMap::new(),
            ui: Ui::default(),
            rects: vec![[0.0; 4]; MODULES.len()],
            speed: 0.0,
            last_pos: None,
            fb_forced: false,
            fb_prev: false,
            hits: Vec::new(),
            view: [1.0, 0.0, 0.0, DESIGN_W, DESIGN_H],
            slider_rects: [None; 2],
            was_open: false,
            max_scroll: [0.0; 2],
        }
    }
}

impl State {
    pub fn index_of(id: &str) -> Option<usize> {
        MODULES.iter().position(|d| d.id == id)
    }

    pub fn is_on(&self, id: &str) -> bool {
        Self::index_of(id)
            .map(|i| self.modules[i].enabled)
            .unwrap_or(false)
    }

    pub fn enabled_count(&self) -> usize {
        self.modules.iter().filter(|m| m.enabled).count()
    }

    pub fn modules_json(&self) -> Value {
        let mut m = Map::new();
        for (i, def) in MODULES.iter().enumerate() {
            m.insert(def.id.into(), self.modules[i].to_json(def));
        }
        Value::Object(m)
    }

    pub fn apply_modules_json(&mut self, v: &Value) {
        let Some(obj) = v.as_object() else { return };
        for (i, def) in MODULES.iter().enumerate() {
            if let Some(mv) = obj.get(def.id) {
                self.modules[i].apply_json(mv, def);
            }
        }
    }

    /// A snapshot of everything a profile stores: style and modules (not waypoints or profiles).
    pub fn snapshot(&self) -> Value {
        let mut m = Map::new();
        m.insert("style".into(), self.style.to_json());
        m.insert("modules".into(), self.modules_json());
        Value::Object(m)
    }

    pub fn apply_snapshot(&mut self, v: &Value) {
        if let Some(s) = v.get("style") {
            self.style.apply_json(s);
        }
        if let Some(m) = v.get("modules") {
            self.apply_modules_json(m);
        }
    }

    /// Counts enabled modules inside a profile snapshot, for the Profiles list.
    pub fn snapshot_enabled_count(v: &Value) -> usize {
        v.get("modules")
            .and_then(Value::as_object)
            .map(|m| {
                m.values()
                    .filter(|mv| mv.get("enabled").and_then(Value::as_bool).unwrap_or(false))
                    .count()
            })
            .unwrap_or(0)
    }

    pub fn to_config(&self) -> Value {
        let mut m = Map::new();
        m.insert("version".into(), Value::from(CONFIG_VERSION));
        m.insert("style".into(), self.style.to_json());
        m.insert("modules".into(), self.modules_json());
        let wps = self.waypoints.iter().map(Waypoint::to_json).collect();
        m.insert("waypoints".into(), Value::Array(wps));
        let mut profiles = Map::new();
        for (name, snap) in &self.profiles {
            profiles.insert(name.clone(), snap.clone());
        }
        m.insert("profiles".into(), Value::Object(profiles));
        Value::Object(m)
    }

    pub fn apply_config(&mut self, v: &Value) {
        if let Some(s) = v.get("style") {
            self.style.apply_json(s);
        }
        if let Some(m) = v.get("modules") {
            self.apply_modules_json(m);
        }
        if let Some(arr) = v.get("waypoints").and_then(Value::as_array) {
            self.waypoints = arr.iter().filter_map(Waypoint::from_json).take(40).collect();
        }
        if let Some(obj) = v.get("profiles").and_then(Value::as_object) {
            self.profiles.clear();
            for (name, snap) in obj {
                if !snap.is_object() {
                    continue;
                }
                let clean: String = name.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(20).collect();
                if !clean.is_empty() {
                    self.profiles.insert(clean, snap.clone());
                }
            }
        }
    }
}

pub fn num_f(v: f32) -> Value {
    let v = if v.is_finite() { v } else { 0.0 };
    // Two decimals is plenty for layout and keeps the saved file readable.
    let rounded = (v as f64 * 100.0).round() / 100.0;
    mod_api::serde_json::Number::from_f64(rounded)
        .map(Value::Number)
        .unwrap_or(Value::from(0))
}

pub fn num_f64(v: f64) -> Value {
    let v = if v.is_finite() { v } else { 0.0 };
    let rounded = (v * 100.0).round() / 100.0;
    mod_api::serde_json::Number::from_f64(rounded)
        .map(Value::Number)
        .unwrap_or(Value::from(0))
}

/// Trims a namespaced id (`minecraft:stone_bricks` -> `Stone Bricks`).
pub fn pretty_id(id: &str) -> String {
    let path = id.rsplit(':').next().unwrap_or(id);
    let mut out = String::with_capacity(path.len());
    let mut upper = true;
    for c in path.chars() {
        if c == '_' || c == '/' || c == '.' || c == '-' {
            out.push(' ');
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// Formats a tick duration like `1:05`; negative durations (`-1` is infinite in Minecraft) show `**`.
pub fn format_ticks(ticks: i32) -> String {
    if ticks < 0 {
        return "**".to_owned();
    }
    let secs = (ticks as f64 / 20.0).ceil() as i64;
    format!("{}:{:02}", secs / 60, secs % 60)
}
