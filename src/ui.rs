//! The Fola Client menu: drawing, hit-testing and click/keyboard handlers.
//!
//! Every page is drawn on the virtual 640x360 canvas. Clickable rectangles are recorded in
//! `State::hits` while drawing so input hooks always agree with what is on screen.

use crate::hud;
use crate::model::*;
use crate::store;
use crate::theme::*;
use mod_api::{ClientFolder, ClientHost};

// ----- layout constants (virtual units) -----
const WIN: [f32; 4] = [16.0, 14.0, 608.0, 332.0];
const SB: [f32; 4] = [22.0, 20.0, 118.0, 320.0];
const CX: f32 = 150.0;
const CW: f32 = 462.0;
const TOP: f32 = 66.0;
const BOTTOM: f32 = 336.0;

const CARD_W: f32 = 226.0;
const CARD_H: f32 = 50.0;
const CARD_GAP_X: f32 = 10.0;
const CARD_GAP_Y: f32 = 8.0;
const GRID_Y: f32 = 126.0;
const GRID_H: f32 = BOTTOM - GRID_Y;

/// Quick links shown on the Browser page: (title, host, url, glyph).
pub const QUICK_LINKS: [(&str, &str, &str, &str); 6] = [
    ("Horizon", "github.com/horizon-rust", "https://github.com/horizon-rust/horizon", "HZ"),
    ("Modding Book", "Horizon docs on GitHub", "https://github.com/horizon-rust/horizon/tree/main/docs/modding", "BK"),
    ("YouTube", "youtube.com", "https://www.youtube.com", "YT"),
    ("GitHub", "github.com", "https://github.com", "GH"),
    ("Modrinth", "modrinth.com", "https://modrinth.com", "MR"),
    ("Planet Minecraft", "planetminecraft.com", "https://www.planetminecraft.com", "PM"),
];

/// Key bindings shown in Settings: (mapping id, label, description, default key).
pub const KEYBINDS: [(&str, &str, &str, &str); 3] = [
    ("toggle_menu", "Toggle menu", "Open or close this menu", "key.keyboard.right.shift"),
    ("edit_hud", "HUD editor", "Open the HUD layout editor", "key.keyboard.right.control"),
    ("copy_coords", "Copy coordinates", "Copy your position to the clipboard", "key.keyboard.z"),
];

fn primary_bg(accent: u32) -> u32 {
    argb(245, accent)
}

fn dark_text() -> u32 {
    argb(255, 0x14121D)
}

fn ghost_bg(hovered: bool) -> u32 {
    if hovered {
        argb(46, 0xFFFFFF)
    } else {
        argb(24, 0xFFFFFF)
    }
}

fn ghost_border() -> u32 {
    argb(34, 0xFFFFFF)
}

// =====================================================================================
// Hit-testing and input entry points
// =====================================================================================

/// Converts a cursor position in GUI pixels into virtual canvas units using the last drawn view.
pub fn view_mouse(st: &State, px: [f32; 2]) -> [f32; 2] {
    let [s, ox, oy, _, _] = st.view;
    let s = if s.is_finite() && s > 0.01 { s } else { 1.0 };
    [(px[0] - ox) / s, (px[1] - oy) / s]
}

fn contains(r: [f32; 4], m: [f32; 2]) -> bool {
    m[0] >= r[0] && m[1] >= r[1] && m[0] < r[0] + r[2] && m[1] < r[1] + r[3]
}

/// The topmost recorded clickable action under `m` (virtual units).
pub fn hit_test(st: &State, m: [f32; 2]) -> Option<Action> {
    st.hits
        .iter()
        .rev()
        .find(|(_, r)| contains(*r, m))
        .map(|(a, _)| a.clone())
}

/// The topmost HUD widget under `m` in the HUD editor.
pub fn editor_widget_at(st: &State, m: [f32; 2]) -> Option<usize> {
    for i in (0..MODULES.len()).rev() {
        if !MODULES[i].hud {
            continue;
        }
        let r = st.rects[i];
        if r[2] > 0.0 && contains(r, m) {
            return Some(i);
        }
    }
    None
}

/// Applies the style slider `id` from a virtual mouse x coordinate.
pub fn apply_slider(st: &mut State, id: SliderId, mx: f32) {
    let slot = match id {
        SliderId::Opacity => 0,
        SliderId::Radius => 1,
    };
    let Some(track) = st.slider_rects[slot] else {
        return;
    };
    let t = ((mx - track[0]) / track[2].max(1.0)).clamp(0.0, 1.0);
    match id {
        SliderId::Opacity => {
            let v = 0.55 + t * 0.45;
            let v = (v * 100.0).round() / 100.0;
            st.style.opacity = v.clamp(0.55, 1.0);
        }
        SliderId::Radius => {
            let v = 4.0 + t * 14.0;
            st.style.radius = v.round().clamp(4.0, 18.0);
        }
    }
    st.dirty = true;
}

/// Changes a module's widget scale by `steps` notches of 0.05.
pub fn nudge_scale(st: &mut State, idx: usize, steps: f32) {
    let s = st.modules[idx].scale;
    let n = (s + steps * 0.05).clamp(0.5, 2.0);
    st.modules[idx].scale = ((n * 20.0).round() / 20.0).clamp(0.5, 2.0);
    st.dirty = true;
}

fn sanitize_profile_name(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .take(20)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn parse_coord(raw: &str, origin: Option<f64>) -> Result<Option<f64>, ()> {
    let t = raw.trim();
    if t.is_empty() {
        return Ok(None);
    }
    if let Some(rest) = t.strip_prefix('~') {
        let base = origin.ok_or(())?;
        let off = if rest.is_empty() {
            0.0
        } else {
            rest.parse::<f64>().map_err(|_| ())?
        };
        let v = base + off;
        if !v.is_finite() {
            return Err(());
        }
        return Ok(Some(v));
    }
    let v = t.parse::<f64>().map_err(|_| ())?;
    if !v.is_finite() {
        return Err(());
    }
    Ok(Some(v))
}

fn open_url(st: &mut State, host: &dyn ClientHost, now: u64) {
    let raw = st.ui.url.trim().to_owned();
    if raw.is_empty() {
        st.ui.toast("Type a link first.", now);
        return;
    }
    let lower = raw.to_ascii_lowercase();
    let url = if lower.starts_with("http://") || lower.starts_with("https://") {
        raw.clone()
    } else if raw.contains("://") {
        st.ui.toast("Only http and https links can be opened.", now);
        return;
    } else {
        format!("https://{}", raw)
    };
    let after = url
        .split("://")
        .nth(1)
        .map(|s| s.split('/').next().unwrap_or(""))
        .unwrap_or("");
    if after.is_empty() || (!after.contains('.') && after != "localhost" && !after.starts_with("localhost:")) {
        st.ui.toast("That does not look like a web address.", now);
        return;
    }
    st.ui.url = url.clone();
    if host.open_url(&url) {
        st.ui.toast("Opened in your browser.", now);
    } else {
        st.ui.toast("Could not open the link.", now);
    }
}

fn save_profile(st: &mut State, now: u64) {
    let name = sanitize_profile_name(&st.ui.profile_name);
    if name.is_empty() {
        st.ui.toast("Type a profile name first.", now);
        return;
    }
    if st.profiles.len() >= 24 && !st.profiles.contains_key(&name) {
        st.ui.toast("Profile limit reached (24). Delete one first.", now);
        return;
    }
    let existed = st.profiles.contains_key(&name);
    st.profiles.insert(name.clone(), st.snapshot());
    st.ui.profile_name.clear();
    st.dirty = true;
    if existed {
        st.ui.toast(format!("Updated profile '{}'.", name), now);
    } else {
        st.ui.toast(format!("Saved profile '{}'.", name), now);
    }
}

/// Applies a clipboard snapshot downloaded from the clipboard.
fn import_snapshot(st: &mut State, text: &str, now: u64) {
    match mod_api::serde_json::from_str::<mod_api::serde_json::Value>(text.trim()) {
        Ok(v) if v.is_object() && (v.get("modules").is_some() || v.get("style").is_some()) => {
            st.apply_snapshot(&v);
            st.dirty = true;
            st.ui.toast("Configuration imported from clipboard.", now);
        }
        _ => st.ui.toast("Clipboard has no Fola Client configuration.", now),
    }
}

fn add_waypoint(st: &mut State, host: &dyn ClientHost, now: u64) {
    if st.waypoints.len() >= 40 {
        st.ui.toast("Waypoint limit reached (40).", now);
        return;
    }
    let origin = host.camera_entity().and_then(|e| e.position(host));
    let px = origin.map(|p| p[0]);
    let py = origin.map(|p| p[1]);
    let pz = origin.map(|p| p[2]);
    let x = match parse_coord(&st.ui.wp_x, px) {
        Ok(v) => v,
        Err(()) => {
            st.ui.toast("Invalid X coordinate.", now);
            return;
        }
    };
    let y = match parse_coord(&st.ui.wp_y, py) {
        Ok(v) => v,
        Err(()) => {
            st.ui.toast("Invalid Y coordinate.", now);
            return;
        }
    };
    let z = match parse_coord(&st.ui.wp_z, pz) {
        Ok(v) => v,
        Err(()) => {
            st.ui.toast("Invalid Z coordinate.", now);
            return;
        }
    };
    let (x, y, z) = match (x, y, z) {
        (Some(x), Some(y), Some(z)) => (x, y, z),
        _ => match origin {
            Some(p) => (p[0], p[1], p[2]),
            None => {
                st.ui.toast("Enter X, Y, Z or join a world first.", now);
                return;
            }
        },
    };
    if x.abs() > 30_000_000.0 || y.abs() > 30_000_000.0 || z.abs() > 30_000_000.0 {
        st.ui.toast("Coordinates are out of range.", now);
        return;
    }
    let mut name = st.ui.wp_name.trim().chars().take(24).collect::<String>();
    if name.is_empty() {
        name = format!("Waypoint {}", st.waypoints.len() + 1);
    }
    let color = st.waypoints.len() % WAYPOINT_COLORS.len();
    st.waypoints.push(Waypoint {
        name,
        x,
        y,
        z,
        color,
        visible: true,
    });
    st.ui.wp_name.clear();
    st.ui.wp_x.clear();
    st.ui.wp_y.clear();
    st.ui.wp_z.clear();
    st.ui.focus = None;
    st.dirty = true;
    st.ui.toast("Waypoint added.", now);
}

/// Runs a click action. `mouse_v` is the virtual mouse position used for slider jumps.
pub fn activate(st: &mut State, host: &dyn ClientHost, action: Action, mouse_v: [f32; 2], now: u64) {
    let keep_focus = matches!(
        action,
        Action::SearchFocus
            | Action::SearchClear
            | Action::WpNameFocus
            | Action::WpNumFocus(_)
            | Action::OptTextFocus(_, _)
            | Action::UrlFocus
            | Action::ProfileFocus
            | Action::KeyBind(_)
    );
    if !keep_focus {
        st.ui.focus = None;
    }
    match action {
        Action::ModalBackdrop => {
            st.ui.detail = None;
            st.ui.focus = None;
        }
        Action::Nav(page) => {
            st.ui.reset_transient();
            st.ui.page = page;
            if page == Page::HudEditor {
                st.ui.hud_selected = Some(first_hud_index(st));
            }
        }
        Action::Filter(f) => {
            st.ui.filter = f;
            st.ui.scroll = 0.0;
        }
        Action::SearchFocus => st.ui.focus = Some(Field::Search),
        Action::SearchClear => {
            st.ui.search.clear();
            st.ui.focus = Some(Field::Search);
        }
        Action::ToggleModule(i) => {
            if let Some(m) = st.modules.get_mut(i) {
                m.enabled = !m.enabled;
                st.dirty = true;
            }
        }
        Action::OpenDetail(i) => {
            st.ui.detail = Some(i);
            st.ui.focus = None;
        }
        Action::DetailClose => {
            st.ui.detail = None;
            st.ui.focus = None;
        }
        Action::DetailToggle => {
            if let Some(i) = st.ui.detail {
                if let Some(m) = st.modules.get_mut(i) {
                    m.enabled = !m.enabled;
                    st.dirty = true;
                }
            }
        }
        Action::DetailScale(d) => {
            if let Some(i) = st.ui.detail {
                nudge_scale(st, i, d as f32);
            }
        }
        Action::OptToggle(mi, oi) => {
            if let (Some(def), Some(m)) = (MODULES.get(mi), st.modules.get_mut(mi)) {
                if let Some(o) = def.options.get(oi) {
                    let cur = m.opt(o.key);
                    m.opts.insert(o.key.to_owned(), if cur != 0 { 0 } else { 1 });
                    st.dirty = true;
                }
            }
        }
        Action::OptCycle(mi, oi, d) => {
            if let (Some(def), Some(m)) = (MODULES.get(mi), st.modules.get_mut(mi)) {
                if let Some(o) = def.options.get(oi) {
                    if let OptionKind::Choice(choices) = o.kind {
                        let n = choices.len() as i32;
                        if n > 0 {
                            let cur = m.opt(o.key);
                            let next = (cur + d).rem_euclid(n);
                            m.opts.insert(o.key.to_owned(), next);
                            st.dirty = true;
                        }
                    }
                }
            }
        }
        Action::OptTextFocus(mi, oi) => {
            st.ui.focus = Some(Field::OptText(mi, oi));
        }
        Action::AccentPick(i) => {
            if let Some((rgb, _)) = ACCENTS.get(i) {
                st.style.accent = *rgb;
                st.dirty = true;
            }
        }
        Action::SliderStart(id) => {
            st.ui.drag = Some(Drag::Slider(id));
            apply_slider(st, id, mouse_v[0]);
        }
        Action::ToggleHudBg => {
            st.style.hud_bg = !st.style.hud_bg;
            st.dirty = true;
        }
        Action::ToggleHudShadow => {
            st.style.hud_shadow = !st.style.hud_shadow;
            st.dirty = true;
        }
        Action::WpNameFocus => st.ui.focus = Some(Field::WpName),
        Action::WpNumFocus(f) => st.ui.focus = Some(f),
        Action::WpHere => {
            match host.camera_entity().and_then(|e| e.position(host)) {
                Some(p) => {
                    st.ui.wp_x = format!("{:.1}", p[0]);
                    st.ui.wp_y = format!("{:.1}", p[1]);
                    st.ui.wp_z = format!("{:.1}", p[2]);
                    st.ui.focus = None;
                    st.ui.toast("Position filled in. Press Add.", now);
                }
                None => st.ui.toast("Join a world to grab your position.", now),
            }
        }
        Action::WpAdd => add_waypoint(st, host, now),
        Action::WpToggle(i) => {
            if let Some(w) = st.waypoints.get_mut(i) {
                w.visible = !w.visible;
                st.dirty = true;
            }
        }
        Action::WpDelete(i) => {
            if i < st.waypoints.len() {
                st.waypoints.remove(i);
                st.ui.list_scroll = 0.0;
                st.dirty = true;
                st.ui.toast("Waypoint removed.", now);
            }
        }
        Action::UrlFocus => st.ui.focus = Some(Field::Url),
        Action::UrlOpen => {
            st.ui.focus = None;
            open_url(st, host, now);
        }
        Action::QuickLink(i) => {
            if let Some((_, _, url, _)) = QUICK_LINKS.get(i) {
                st.ui.url = (*url).to_owned();
                st.ui.focus = None;
                if host.open_url(url) {
                    st.ui.toast("Opened in your browser.", now);
                } else {
                    st.ui.toast("Could not open the link.", now);
                }
            }
        }
        Action::ProfileFocus => st.ui.focus = Some(Field::ProfileName),
        Action::ProfileSave => {
            st.ui.focus = None;
            save_profile(st, now);
        }
        Action::ProfileImport => match host.clipboard_text() {
            Some(text) => import_snapshot(st, &text, now),
            None => st.ui.toast("Clipboard is empty.", now),
        },
        Action::ProfileExport => {
            let json = st.snapshot().to_string();
            if host.set_clipboard_text(&json) {
                st.ui.toast("Current setup copied to clipboard.", now);
            } else {
                st.ui.toast("Could not write to the clipboard.", now);
            }
        }
        Action::ProfileLoad(name) => match st.profiles.get(&name).cloned() {
            Some(snap) => {
                st.apply_snapshot(&snap);
                st.dirty = true;
                st.ui.toast(format!("Loaded profile '{}'.", name), now);
            }
            None => st.ui.toast("That profile no longer exists.", now),
        },
        Action::ProfileCopy(name) => {
            if let Some(snap) = st.profiles.get(&name) {
                let json = snap.to_string();
                if host.set_clipboard_text(&json) {
                    st.ui.toast(format!("Profile '{}' copied to clipboard.", name), now);
                } else {
                    st.ui.toast("Could not write to the clipboard.", now);
                }
            }
        }
        Action::ProfileDelete(name) => {
            if st.profiles.remove(&name).is_some() {
                st.dirty = true;
                st.ui.toast(format!("Deleted profile '{}'.", name), now);
            }
        }
        Action::KeyBind(id) => {
            st.ui.capturing = Some(id);
            st.ui.focus = None;
        }
        Action::SaveNow => {
            if store::save(host, st) {
                st.dirty = false;
                st.ui.toast("Saved to config.json.", now);
            } else {
                st.dirty = true;
                st.ui.toast("Could not write config.json.", now);
            }
        }
        Action::ReloadConfig => {
            let loaded = store::load(host, st);
            st.ui.reset_transient();
            if loaded {
                st.ui.toast("Reloaded config.json.", now);
            } else {
                st.ui.toast("No saved config.json found.", now);
            }
        }
        Action::ResetConfig => {
            if st.ui.confirm_reset {
                let page = Page::Settings;
                // Keep the fullbright bookkeeping so the tick can restore the player's setting.
                let (fb_forced, fb_prev) = (st.fb_forced, st.fb_prev);
                *st = State::default();
                st.fb_forced = fb_forced;
                st.fb_prev = fb_prev;
                st.loaded = true;
                st.ui.page = page;
                st.ui.toast("Everything reset to defaults.", now);
                st.dirty = true;
            } else {
                st.ui.confirm_reset = true;
                st.ui.toast("Click Reset again within a few seconds to confirm.", now);
            }
        }
        Action::OpenConfigFolder => {
            let ok = host.open_folder(ClientFolder::Config);
            st.ui.toast(
                if ok { "Opened the Fola Client config folder." } else { "Could not open the folder." },
                now,
            );
        }
        Action::OpenDataFolder => {
            let ok = host.open_folder(ClientFolder::Data);
            st.ui.toast(
                if ok { "Opened the Fola Client data folder." } else { "Could not open the folder." },
                now,
            );
        }
        Action::OpenScreenshotsFolder => {
            let ok = host.open_folder(ClientFolder::Screenshots);
            st.ui.toast(
                if ok { "Opened the screenshots folder." } else { "Could not open the folder." },
                now,
            );
        }
        Action::EditorSnap => {
            st.ui.hud_snap = !st.ui.hud_snap;
            st.ui.toast(
                if st.ui.hud_snap { "Snap to grid and edges: ON" } else { "Snap to grid and edges: OFF" },
                now,
            );
        }
        Action::EditorReset => {
            for (i, def) in MODULES.iter().enumerate() {
                if def.hud {
                    st.modules[i].x = def.default_pos[0];
                    st.modules[i].y = def.default_pos[1];
                    st.modules[i].scale = 1.0;
                }
            }
            st.dirty = true;
            st.ui.toast("HUD layout reset to defaults.", now);
        }
        Action::EditorDone => {
            st.ui.reset_transient();
            st.ui.page = Page::Modules;
        }
    }
}

/// Index of the first enabled HUD widget (or the first HUD widget), used as the initial editor
/// selection.
pub fn first_hud_index(st: &State) -> usize {
    MODULES
        .iter()
        .enumerate()
        .find(|(i, d)| d.hud && st.modules[*i].enabled)
        .map(|(i, _)| i)
        .or_else(|| MODULES.iter().position(|d| d.hud))
        .unwrap_or(0)
}

/// Field currently focused, as a mutable reference into the state.
fn field_text<'a>(st: &'a mut State, f: Field) -> Option<&'a mut String> {
    match f {
        Field::Search => Some(&mut st.ui.search),
        Field::WpName => Some(&mut st.ui.wp_name),
        Field::WpX => Some(&mut st.ui.wp_x),
        Field::WpY => Some(&mut st.ui.wp_y),
        Field::WpZ => Some(&mut st.ui.wp_z),
        Field::Url => Some(&mut st.ui.url),
        Field::ProfileName => Some(&mut st.ui.profile_name),
        Field::OptText(mi, oi) => {
            let def = MODULES.get(mi)?;
            let o = def.options.get(oi)?;
            if !matches!(o.kind, OptionKind::Text) {
                return None;
            }
            st.modules.get_mut(mi)?.texts.get_mut(o.key)
        }
    }
}

fn field_max_len(f: Field) -> usize {
    match f {
        Field::Search => 32,
        Field::WpName => 24,
        Field::WpX | Field::WpY | Field::WpZ => 12,
        Field::Url => 200,
        Field::ProfileName => 20,
        Field::OptText(_, _) => 32,
    }
}

/// Whether typed character `c` may go into field `f`.
pub fn field_accepts(f: Field, c: char) -> bool {
    match f {
        Field::WpX | Field::WpY | Field::WpZ => {
            c.is_ascii_digit() || c == '-' || c == '.' || c == '~'
        }
        Field::Url => c.is_ascii_graphic(),
        _ => c.is_ascii_graphic() || c == ' ',
    }
}

/// Appends a typed character to the focused field. Returns whether it was accepted.
pub fn type_char(st: &mut State, c: char) -> bool {
    let Some(f) = st.ui.focus else {
        return false;
    };
    if !field_accepts(f, c) {
        return true;
    }
    let max = field_max_len(f);
    let Some(text) = field_text(st, f) else {
        return true;
    };
    if text.chars().count() < max {
        text.push(c);
        mark_dirty_for(st, f);
    }
    true
}

/// Only persisted option fields need a config save; search and form fields are transient.
fn mark_dirty_for(st: &mut State, f: Field) {
    if matches!(f, Field::OptText(_, _)) {
        st.dirty = true;
    }
}

/// Pastes sanitized clipboard text into the focused field.
pub fn paste_into_field(st: &mut State, text: &str) -> bool {
    let Some(f) = st.ui.focus else {
        return false;
    };
    let max = field_max_len(f);
    let filtered: String = text
        .chars()
        .filter(|c| field_accepts(f, *c) && !c.is_control())
        .take(max)
        .collect();
    let Some(field) = field_text(st, f) else {
        return true;
    };
    field.clear();
    field.push_str(&filtered);
    mark_dirty_for(st, f);
    true
}

/// Handles Backspace on the focused field.
pub fn backspace_field(st: &mut State) -> bool {
    let Some(f) = st.ui.focus else {
        return false;
    };
    if let Some(text) = field_text(st, f) {
        text.pop();
        mark_dirty_for(st, f);
    }
    true
}

/// Handles Enter on the focused field. Returns whether the key was consumed.
pub fn enter_field(st: &mut State, host: &dyn ClientHost, now: u64) -> bool {
    let Some(f) = st.ui.focus else {
        return false;
    };
    match f {
        Field::WpName if st.ui.wp_x.is_empty() && st.ui.wp_y.is_empty() && st.ui.wp_z.is_empty() => {
            // Typing a name first: Enter moves on to the coordinates instead of adding at once.
            st.ui.focus = Some(Field::WpX);
        }
        Field::WpX | Field::WpY | Field::WpZ | Field::WpName => {
            st.ui.focus = None;
            add_waypoint(st, host, now);
        }
        Field::Url => {
            st.ui.focus = None;
            open_url(st, host, now);
        }
        Field::ProfileName => {
            st.ui.focus = None;
            save_profile(st, now);
        }
        Field::Search | Field::OptText(_, _) => {
            st.ui.focus = None;
        }
    }
    true
}

// =====================================================================================
// Drawing
// =====================================================================================

fn push_hit(st: &mut State, action: Action, r: [f32; 4]) {
    st.hits.push((action, r));
}

fn draw_header(c: &mut Canvas<'_>, title: &str, subtitle: &str, right: Option<&str>, accent: u32) {
    c.text(title, CX, 22.0, argb(255, C_TEXT), true, 1.85);
    c.text_fit(subtitle, CX, 46.0, CW - 150.0, argb(255, C_MUTED), false, 0.82);
    if let Some(rt) = right {
        let w = c.text_w(rt, 0.85);
        c.text(rt, CX + CW - w, 34.0, accent, false, 0.85);
    }
}

fn scrollbar(c: &mut Canvas<'_>, track: [f32; 4], scroll: f32, max_scroll: f32, content_h: f32, accent: u32) {
    if max_scroll <= 0.0 {
        return;
    }
    c.round(track, track[2] * 0.5, argb(22, 0xFFFFFF));
    let view = track[3];
    let thumb_h = (view * (view / content_h.max(view)).clamp(0.12, 1.0)).max(18.0);
    let t = (scroll / max_scroll).clamp(0.0, 1.0);
    let y = track[1] + t * (view - thumb_h);
    c.round([track[0], y, track[2], thumb_h], track[2] * 0.5, argb(150, accent));
}

/// Shortens text from the front (so the caret end stays visible) while editing.
fn tail_fit(c: &Canvas<'_>, text: &str, max_w: f32, scale: f32) -> String {
    if c.text_w(text, scale) <= max_w {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut start = 0usize;
    while start < chars.len() {
        let s: String = chars[start..].iter().collect();
        if c.text_w(&s, scale) <= max_w {
            return s;
        }
        start += 1;
    }
    String::new()
}

/// A text input box. The caller records the hit rectangle.
fn draw_field(
    c: &mut Canvas<'_>,
    r: [f32; 4],
    text: &str,
    placeholder: &str,
    focused: bool,
    hovered: bool,
    accent: u32,
    scale: f32,
) {
    let radius = 6.0_f32.min(r[3] * 0.5);
    c.round(r, radius, field_bg());
    let border = if focused {
        argb(230, accent)
    } else if hovered {
        argb(70, 0xFFFFFF)
    } else {
        argb(30, 0xFFFFFF)
    };
    c.ring(r, radius, 1.0, border);
    let pad = 8.0 * (r[3] / 24.0).clamp(0.8, 1.1);
    let max_w = (r[2] - pad * 2.0).max(4.0);
    let ty = r[1] + (r[3] - 8.0 * scale) * 0.5;
    if text.is_empty() && !focused {
        let p = c.fit(placeholder, max_w, scale);
        c.text(&p, r[0] + pad, ty, argb(255, C_DIM), false, scale);
    } else if focused {
        let caret_w = c.text_w("|", scale);
        let shown = tail_fit(c, text, (max_w - caret_w).max(4.0), scale);
        let w = c.text_w(&shown, scale);
        c.text(&shown, r[0] + pad, ty, argb(255, C_TEXT), false, scale);
        c.text("|", r[0] + pad + w + 0.5, ty, argb(255, accent), false, scale);
    } else {
        let shown = c.fit(text, max_w, scale);
        c.text(&shown, r[0] + pad, ty, argb(255, C_TEXT), false, scale);
    }
}

fn draw_primary_button(c: &mut Canvas<'_>, r: [f32; 4], label: &str, hovered: bool, accent: u32, scale: f32) {
    let rgb = if hovered { mix(accent, 0xFFFFFF, 0.18) } else { accent };
    c.round(r, 6.0_f32.min(r[3] * 0.5), primary_bg(rgb));
    c.text_in(label, r, dark_text(), false, scale);
}

fn draw_ghost_button(c: &mut Canvas<'_>, r: [f32; 4], label: &str, hovered: bool, scale: f32) {
    c.round(r, 6.0_f32.min(r[3] * 0.5), ghost_bg(hovered));
    c.ring(r, 6.0_f32.min(r[3] * 0.5), 1.0, ghost_border());
    c.text_in(label, r, argb(255, C_TEXT), false, scale);
}

fn draw_danger_button(c: &mut Canvas<'_>, r: [f32; 4], label: &str, hovered: bool, accent_danger: bool, scale: f32) {
    let rgb = if accent_danger { 0xFB7185 } else { 0x6B2533 };
    let fill = if hovered {
        argb(90, rgb)
    } else if accent_danger {
        argb(64, rgb)
    } else {
        argb(40, rgb)
    };
    c.round(r, 6.0_f32.min(r[3] * 0.5), fill);
    c.ring(r, 6.0_f32.min(r[3] * 0.5), 1.0, argb(120, 0xFB7185));
    c.text_in(label, r, argb(255, 0xFFC9D0), false, scale);
}

fn draw_switch_row(c: &mut Canvas<'_>, st: &mut State, r: [f32; 4], on: bool, accent: u32, action: Action, hit_r: [f32; 4]) {
    let hov = c.hover(hit_r);
    let sw = [r[0], r[1], 28.0, 14.0];
    c.switch(sw, on, accent, st.style.opacity);
    if hov {
        c.ring([sw[0] - 2.0, sw[1] - 2.0, sw[2] + 4.0, sw[3] + 4.0], 9.0, 1.0, argb(60, 0xFFFFFF));
    }
    push_hit(st, action, hit_r);
}

// ----- the whole screen -----

/// Draws the complete Fola Client screen for the current page and records clickable areas.
pub fn draw(c: &mut Canvas<'_>, host: &dyn ClientHost, st: &mut State) {
    let now = host.millis();
    st.hits.clear();
    st.slider_rects = [None; 2];
    st.max_scroll = [0.0; 2];
    st.view = [c.s, c.ox, c.oy, c.w, c.h];

    let style = st.style;
    let accent = style.accent;

    if st.ui.page == Page::HudEditor {
        draw_hud_editor(c, host, st, now);
        finish_frame(c, st);
        return;
    }

    // Soft two-tone backdrop over the whole real window.
    c.fill_screen(argb(150, 0x07060F));
    c.fill_gradient([0.0, 0.0, DESIGN_W, DESIGN_H], argb(38, accent), argb(0, 0x07060F));

    // Window
    c.shadow(WIN, style.radius);
    c.round(WIN, style.radius, panel_bg(style.opacity));
    c.ring(WIN, style.radius, 1.0, argb(36, 0xFFFFFF));

    draw_sidebar(c, st, host, now);

    match st.ui.page {
        Page::Modules => draw_modules_page(c, host, st, now),
        Page::Wardrobe => draw_wardrobe_page(c, host, st, now),
        Page::Waypoints => draw_waypoints_page(c, host, st, now),
        Page::Browser => draw_browser_page(c, host, st, now),
        Page::Profiles => draw_profiles_page(c, host, st, now),
        Page::Settings => draw_settings_page(c, host, st, now),
        Page::HudEditor => {}
    }

    if let Some(idx) = st.ui.detail {
        if idx < MODULES.len() {
            draw_detail(c, host, st, now, idx);
        } else {
            st.ui.detail = None;
        }
    }

    draw_toast(c, st, now);
    finish_frame(c, st);
}

/// Cursor feedback for the frame that was just recorded in `st.hits`.
fn finish_frame(c: &mut Canvas<'_>, st: &State) {
    let over = st.hits.iter().any(|(_, r)| contains(*r, [c.mx, c.my]));
    let shape = if over {
        mod_api::CursorShape::PointingHand
    } else {
        mod_api::CursorShape::Arrow
    };
    c.draw.request_cursor(shape);
}

fn draw_toast(c: &mut Canvas<'_>, st: &State, now: u64) {
    let Some(msg) = st.ui.toast_text(now) else {
        return;
    };
    let tw = c.text_w(msg, 0.82);
    let w = (tw + 24.0).min(DESIGN_W - 20.0);
    let x = (DESIGN_W - w) * 0.5;
    let r = [x, 339.0, w, 17.0];
    c.round(r, 8.5, argb(242, 0x1B1830));
    c.ring(r, 8.5, 1.0, argb(160, st.style.accent));
    let shown = c.fit(msg, w - 20.0, 0.82);
    c.text_in(&shown, r, argb(255, C_TEXT), false, 0.82);
}

fn draw_sidebar(c: &mut Canvas<'_>, st: &mut State, host: &dyn ClientHost, _now: u64) {
    let style = st.style;
    let accent = style.accent;
    c.round(SB, 10.0, sidebar_bg(style.opacity));
    c.ring(SB, 10.0, 1.0, argb(26, 0xFFFFFF));

    // Brand
    let logo = [30.0, 28.0, 24.0, 24.0];
    c.round(logo, 7.0, argb(245, accent));
    c.text_in("F", logo, dark_text(), false, 1.25);
    c.text("Fola Client", 60.0, 29.0, argb(255, C_TEXT), true, 0.95);
    c.text("UTILITY SUITE", 60.0, 41.0, argb(255, C_MUTED), false, 0.62);

    let total = MODULES.len();
    let enabled = st.enabled_count();
    let mut y = 60.0;
    for (page, glyph, label) in Page::NAV {
        let r = [28.0, y, 106.0, 26.0];
        let selected = st.ui.page == page;
        let hov = c.hover(r);
        if selected {
            c.round(r, 8.0, argb(44, accent));
            c.ring(r, 8.0, 1.0, argb(120, accent));
        } else if hov {
            c.round(r, 8.0, argb(22, 0xFFFFFF));
        }
        let tile = [34.0, y + 5.0, 16.0, 16.0];
        c.round(tile, 5.0, argb(if selected { 70 } else { 26 }, accent));
        let glyph_color = if selected { accent } else { argb(255, C_SUBTEXT) };
        c.text_in(glyph, tile, glyph_color, false, 0.7);
        let text_color = if selected { argb(255, 0xFFFFFF) } else if hov { argb(255, C_TEXT) } else { argb(255, C_SUBTEXT) };
        c.text_mid(label, 56.0, y, 26.0, text_color, false, 0.9);
        if page == Page::Modules {
            let badge = format!("{}/{}", enabled, total);
            let bw = c.text_w(&badge, 0.7) + 9.0;
            let br = [134.0 - 6.0 - bw, y + 6.0, bw, 14.0];
            c.round(br, 7.0, argb(if selected { 80 } else { 28 }, accent));
            c.text_in(&badge, br, if selected { argb(255, accent) } else { argb(255, C_SUBTEXT) }, false, 0.7);
        }
        push_hit(st, Action::Nav(page), r);
        y += 28.0;
    }

    // Bottom key hint
    let key = [49.0, 300.0, 64.0, 18.0];
    c.round(key, 6.0, argb(26, 0xFFFFFF));
    c.ring(key, 6.0, 1.0, argb(60, 0xFFFFFF));
    c.text_in("Right Shift", key, argb(255, C_TEXT), false, 0.8);
    c.text_center("opens this menu", 81.0, 324.0, argb(255, C_MUTED), false, 0.72);
    let _ = host;
}

// ----- Modules page -----

fn filtered_modules(st: &State) -> Vec<usize> {
    let q = st.ui.search.trim().to_ascii_lowercase();
    MODULES
        .iter()
        .enumerate()
        .filter(|(i, def)| {
            st.ui.filter.matches(def, &st.modules[*i])
                && (q.is_empty()
                    || def.name.to_ascii_lowercase().contains(&q)
                    || def.desc.to_ascii_lowercase().contains(&q)
                    || def.id.to_ascii_lowercase().contains(&q)
                    || def.category.label().to_ascii_lowercase().contains(&q))
        })
        .map(|(i, _)| i)
        .collect()
}

fn draw_modules_page(c: &mut Canvas<'_>, _host: &dyn ClientHost, st: &mut State, _now: u64) {
    let style = st.style;
    let accent = style.accent;

    let count_text = format!("{} of {} enabled", st.enabled_count(), MODULES.len());
    draw_header(
        c,
        "Modules",
        "Toggle modules, or click a card to fine-tune its settings.",
        Some(&count_text),
        accent,
    );

    // Search bar
    let sr = [CX, TOP, CW, 26.0];
    let search_focused = st.ui.focus == Some(Field::Search);
    let hovered = c.hover(sr);
    draw_field(c, sr, &st.ui.search, "Search modules...", search_focused, hovered, accent, 0.9);
    push_hit(st, Action::SearchFocus, sr);
    if !st.ui.search.is_empty() {
        let cr = [CX + CW - 22.0, TOP + 5.0, 16.0, 16.0];
        let chov = c.hover(cr);
        c.round(cr, 5.0, if chov { argb(60, 0xFFFFFF) } else { argb(28, 0xFFFFFF) });
        c.text_in("x", cr, argb(255, C_SUBTEXT), false, 0.75);
        push_hit(st, Action::SearchClear, cr);
    }

    // Filter pills
    let filters = [
        Filter::All,
        Filter::Category(Category::Hud),
        Filter::Category(Category::Visual),
        Filter::Category(Category::Gameplay),
        Filter::Category(Category::ChatTab),
        Filter::Enabled,
    ];
    let mut fx = CX;
    let fy = 100.0;
    for f in filters {
        let label = f.label();
        let w = c.text_w(label, 0.82) + 20.0;
        let r = [fx, fy, w, 20.0];
        let selected = st.ui.filter == f;
        let hov = c.hover(r);
        if selected {
            c.pill(r, primary_bg(accent), None);
            c.text_in(label, r, dark_text(), false, 0.82);
        } else {
            c.pill(r, if hov { argb(44, 0xFFFFFF) } else { argb(22, 0xFFFFFF) }, Some(argb(26, 0xFFFFFF)));
            c.text_in(label, r, argb(255, C_SUBTEXT), false, 0.82);
        }
        push_hit(st, Action::Filter(f), r);
        fx += w + 6.0;
    }

    // Grid
    let list = filtered_modules(st);
    let rows = (list.len() + 1) / 2;
    let content_h = if rows == 0 {
        0.0
    } else {
        rows as f32 * CARD_H + (rows as f32 - 1.0) * CARD_GAP_Y
    };
    let max_scroll = (content_h - GRID_H).max(0.0);
    st.max_scroll[0] = max_scroll;
    st.ui.scroll = st.ui.scroll.clamp(0.0, max_scroll);
    let scroll = st.ui.scroll;

    let clip = c.r([CX, GRID_Y, CW, GRID_H]);
    let clipped = c.draw.push_clip(clip).is_ok();
    if list.is_empty() {
        c.text_center("No modules match your search.", CX + CW * 0.5, 190.0, argb(255, C_MUTED), false, 0.95);
    }
    for (n, &idx) in list.iter().enumerate() {
        let col = n % 2;
        let row = n / 2;
        let x = CX + col as f32 * (CARD_W + CARD_GAP_X);
        let y = GRID_Y + row as f32 * (CARD_H + CARD_GAP_Y) - scroll;
        if y + CARD_H < GRID_Y - 1.0 || y > BOTTOM + 1.0 {
            continue;
        }
        let def = &MODULES[idx];
        let enabled = st.modules[idx].enabled;
        let r = [x, y, CARD_W, CARD_H];
        let sw = [x + CARD_W - 12.0 - 28.0, y + 18.0, 28.0, 14.0];
        let sw_hit = [sw[0] - 6.0, y + 8.0, 40.0, 34.0];
        let hov = c.hover(r);
        let on_switch = c.hover(sw_hit);

        let fill_rgb = if hov && !on_switch { CARD_HOVER_RGB } else { CARD_RGB };
        let a = (232.0 * style.opacity.clamp(0.55, 1.0)) as u32;
        c.round(r, 10.0, argb(a, fill_rgb));
        if enabled {
            c.ring(r, 10.0, 1.0, argb(110, accent));
        } else {
            c.ring(r, 10.0, 1.0, argb(20, 0xFFFFFF));
        }

        let tint = def.category.tint();
        let tile = [x + 10.0, y + 10.0, 30.0, 30.0];
        c.round(tile, 8.0, argb(if enabled { 56 } else { 30 }, tint));
        c.text_in(def.glyph, tile, argb(255, tint), false, 0.85);

        c.text_fit(def.name, x + 48.0, y + 10.0, CARD_W - 48.0 - 46.0, argb(255, C_TEXT), true, 0.95);
        c.text_fit(def.desc, x + 48.0, y + 24.0, CARD_W - 48.0 - 22.0, argb(255, C_MUTED), false, 0.74);

        // Toggle switch
        c.switch(sw, enabled, accent, style.opacity);
        if on_switch {
            c.ring([sw[0] - 2.0, sw[1] - 2.0, sw[2] + 4.0, sw[3] + 4.0], 9.0, 1.0, argb(70, 0xFFFFFF));
        }

        push_hit(st, Action::OpenDetail(idx), r);
        push_hit(st, Action::ToggleModule(idx), sw_hit);
    }
    if clipped {
        let _ = c.draw.pop_clip();
    }

    // Scrollbar
    scrollbar(
        c,
        [CX + CW - 3.0, GRID_Y, 3.0, GRID_H],
        scroll,
        max_scroll,
        content_h.max(GRID_H),
        accent,
    );
}

fn wrap_text(c: &Canvas<'_>, text: &str, max_w: f32, scale: f32, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let candidate = if cur.is_empty() {
            word.to_owned()
        } else {
            format!("{} {}", cur, word)
        };
        if c.text_w(&candidate, scale) <= max_w || cur.is_empty() {
            cur = candidate;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_owned();
            if lines.len() >= max_lines {
                break;
            }
        }
    }
    if !cur.is_empty() && lines.len() < max_lines {
        lines.push(cur);
    }
    lines
}

fn draw_detail(c: &mut Canvas<'_>, host: &dyn ClientHost, st: &mut State, now: u64, idx: usize) {
    let _ = host;
    let now = now;
    let style = st.style;
    let accent = style.accent;
    let def = &MODULES[idx];
    let w = 372.0;
    let desc_w = w - 32.0;
    let desc_lines = wrap_text(c, def.desc, desc_w, 0.82, 3);
    let n = def.options.len();
    let h = 56.0 + desc_lines.len() as f32 * 11.0 + 10.0 + 27.0 + if def.hud { 27.0 } else { 0.0 } + n as f32 * 27.0 + 40.0;
    let x = (DESIGN_W - w) * 0.5;
    let y = ((DESIGN_H - h) * 0.5).clamp(8.0, 30.0);

    // Backdrop swallows clicks outside the dialog.
    c.fill_screen(argb(150, 0x05040C));
    push_hit(st, Action::ModalBackdrop, [0.0, 0.0, DESIGN_W, DESIGN_H]);

    let panel = [x, y, w, h];
    c.shadow(panel, 12.0);
    c.round(panel, 12.0, argb(250, 0x15122A));
    c.ring(panel, 12.0, 1.0, argb(44, 0xFFFFFF));

    // Header
    let tint = def.category.tint();
    let tile = [x + 16.0, y + 14.0, 30.0, 30.0];
    c.round(tile, 8.0, argb(56, tint));
    c.text_in(def.glyph, tile, argb(255, tint), false, 0.85);
    c.text_fit(def.name, x + 54.0, y + 14.0, w - 54.0 - 46.0, argb(255, C_TEXT), true, 1.25);
    c.text(&format!("{} module", def.category.label()), x + 54.0, y + 30.0, argb(255, C_MUTED), false, 0.75);

    let close = [x + w - 32.0, y + 14.0, 18.0, 18.0];
    let chov = c.hover(close);
    c.round(close, 6.0, if chov { argb(60, 0xFFFFFF) } else { argb(26, 0xFFFFFF) });
    c.text_in("x", close, argb(255, C_TEXT), false, 0.85);
    push_hit(st, Action::DetailClose, close);

    // Description
    let mut cy = y + 54.0;
    for line in &desc_lines {
        c.text(line, x + 16.0, cy, argb(255, C_SUBTEXT), false, 0.82);
        cy += 11.0;
    }
    cy += 10.0;

    // Enabled row
    let enabled = st.modules[idx].enabled;
    c.text_mid("Enabled", x + 16.0, cy, 22.0, argb(255, C_TEXT), false, 0.9);
    let sw = [x + w - 16.0 - 28.0, cy + 4.0, 28.0, 14.0];
    c.switch(sw, enabled, accent, style.opacity);
    let sw_hit = [x + w - 16.0 - 36.0, cy, 44.0, 22.0];
    if c.hover(sw_hit) {
        c.ring([sw[0] - 2.0, sw[1] - 2.0, sw[2] + 4.0, sw[3] + 4.0], 9.0, 1.0, argb(70, 0xFFFFFF));
    }
    push_hit(st, Action::DetailToggle, sw_hit);
    cy += 27.0;

    // Widget scale row
    if def.hud {
        c.text_mid("Widget scale", x + 16.0, cy, 22.0, argb(255, C_TEXT), false, 0.9);
        let scale = st.modules[idx].scale;
        let minus = [x + w - 16.0 - 104.0, cy + 1.0, 20.0, 20.0];
        let plus = [x + w - 16.0 - 20.0, cy + 1.0, 20.0, 20.0];
        let val_r = [minus[0] + 23.0, cy, plus[0] - minus[0] - 26.0, 22.0];
        let mh = c.hover(minus);
        draw_ghost_button(c, minus, "-", mh, 0.95);
        push_hit(st, Action::DetailScale(-1), minus);
        c.text_in(&format!("{:.2}x", scale), val_r, argb(255, accent), false, 0.85);
        let ph = c.hover(plus);
        draw_ghost_button(c, plus, "+", ph, 0.95);
        push_hit(st, Action::DetailScale(1), plus);
        cy += 27.0;
    }

    // Options
    let focused_opt = |st: &State, oi: usize| st.ui.focus == Some(Field::OptText(idx, oi));
    for (oi, o) in def.options.iter().enumerate() {
        c.text_fit(o.label, x + 16.0, cy + 6.0, 140.0, argb(255, C_TEXT), false, 0.86);
        match o.kind {
            OptionKind::Toggle => {
                let on = st.modules[idx].flag(o.key);
                let sw = [x + w - 16.0 - 28.0, cy + 4.0, 28.0, 14.0];
                c.switch(sw, on, accent, style.opacity);
                let hr = [x + w - 16.0 - 36.0, cy, 44.0, 22.0];
                if c.hover(hr) {
                    c.ring([sw[0] - 2.0, sw[1] - 2.0, sw[2] + 4.0, sw[3] + 4.0], 9.0, 1.0, argb(70, 0xFFFFFF));
                }
                push_hit(st, Action::OptToggle(idx, oi), hr);
            }
            OptionKind::Choice(choices) => {
                let cur = st.modules[idx].opt(o.key).clamp(0, choices.len().saturating_sub(1) as i32) as usize;
                let left = [x + w - 16.0 - 120.0, cy + 1.0, 20.0, 20.0];
                let right = [x + w - 16.0 - 20.0, cy + 1.0, 20.0, 20.0];
                let val_r = [left[0] + 23.0, cy, right[0] - left[0] - 26.0, 22.0];
                let lh = c.hover(left);
                draw_ghost_button(c, left, "<", lh, 0.9);
                push_hit(st, Action::OptCycle(idx, oi, -1), left);
                let label = choices.get(cur).copied().unwrap_or("");
                c.round(val_r, 6.0, argb(26, 0xFFFFFF));
                c.text_in(label, val_r, argb(255, accent), false, 0.85);
                let rh = c.hover(right);
                draw_ghost_button(c, right, ">", rh, 0.9);
                push_hit(st, Action::OptCycle(idx, oi, 1), right);
            }
            OptionKind::Text => {
                let fr = [x + w - 16.0 - 170.0, cy + 1.0, 170.0, 20.0];
                let focus = focused_opt(st, oi);
                let hovered = c.hover(fr);
                // Copy the value out to avoid borrowing the state while drawing.
                let value = st.modules[idx].text(o.key).to_owned();
                draw_field(c, fr, &value, o.default_text, focus, hovered, accent, 0.85);
                push_hit(st, Action::OptTextFocus(idx, oi), fr);
            }
        }
        cy += 27.0;
    }

    // Footer
    let _ = now;
    c.text("Changes save automatically.", x + 16.0, y + h - 22.0, argb(255, C_MUTED), false, 0.74);
    let done = [x + w - 16.0 - 64.0, y + h - 30.0, 64.0, 22.0];
    let dh = c.hover(done);
    draw_primary_button(c, done, "Done", dh, accent, 0.88);
    push_hit(st, Action::DetailClose, done);
}

// ----- Wardrobe page -----

fn draw_slider_row(
    c: &mut Canvas<'_>,
    st: &mut State,
    y: f32,
    label: &str,
    id: SliderId,
    slot: usize,
    value_text: &str,
    fill: f32,
    accent: u32,
) {
    c.text_mid(label, CX + 14.0, y, 22.0, argb(255, C_SUBTEXT), false, 0.85);
    let track = [CX + 150.0, y + 9.0, 236.0, 4.0];
    st.slider_rects[slot] = Some(track);
    let hr = [track[0] - 8.0, y, track[2] + 16.0, 22.0];
    let hov = c.hover(hr);
    c.round(track, 2.0, argb(34, 0xFFFFFF));
    c.round([track[0], track[1], track[2] * fill.clamp(0.0, 1.0), track[3]], 2.0, argb(255, accent));
    let kx = track[0] + track[2] * fill.clamp(0.0, 1.0);
    let kr = if hov || st.ui.drag == Some(Drag::Slider(id)) { 6.5 } else { 5.5 };
    c.circle(kx, track[1] + 2.0, kr + 2.0, argb(60, accent));
    c.circle(kx, track[1] + 2.0, kr, argb(255, 0xFFFFFF));
    let vw = c.text_w(value_text, 0.82);
    c.text(value_text, CX + CW - 14.0 - vw, y + 7.0, argb(255, C_TEXT), false, 0.82);
    push_hit(st, Action::SliderStart(id), hr);
}

fn draw_wardrobe_page(c: &mut Canvas<'_>, _host: &dyn ClientHost, st: &mut State, _now: u64) {
    let style = st.style;
    let accent = style.accent;
    draw_header(c, "Wardrobe", "Accent color, panel opacity, corner radius and HUD styling.", None, accent);

    // Accent card
    let card1 = [CX, TOP, CW, 62.0];
    c.round(card1, 10.0, card_bg(style.opacity));
    c.ring(card1, 10.0, 1.0, argb(20, 0xFFFFFF));
    c.text("Accent color", CX + 14.0, TOP + 10.0, argb(255, C_SUBTEXT), false, 0.88);
    let acc_name = ACCENTS
        .iter()
        .find(|(rgb, _)| *rgb == accent)
        .map(|(_, n)| *n)
        .unwrap_or("Custom");
    let info = format!("{}  #{:06X}", acc_name, accent);
    let iw = c.text_w(&info, 0.78);
    c.text(&info, CX + CW - 14.0 - iw, TOP + 11.0, argb(255, C_MUTED), false, 0.78);
    for (i, (rgb, _)) in ACCENTS.iter().enumerate() {
        let cx = CX + 28.0 + i as f32 * 38.0;
        let cy = TOP + 43.0;
        let hr = [cx - 15.0, cy - 15.0, 30.0, 30.0];
        let selected = *rgb == accent;
        let hov = c.hover(hr);
        if selected {
            c.ring([cx - 14.0, cy - 14.0, 28.0, 28.0], 14.0, 2.0, argb(255, 0xFFFFFF));
        } else if hov {
            c.ring([cx - 13.0, cy - 13.0, 26.0, 26.0], 13.0, 1.0, argb(120, 0xFFFFFF));
        }
        c.circle(cx, cy, 10.0, argb(255, *rgb));
        push_hit(st, Action::AccentPick(i), hr);
    }

    // Panels card
    let card2 = [CX, 136.0, CW, 116.0];
    c.round(card2, 10.0, card_bg(style.opacity));
    c.ring(card2, 10.0, 1.0, argb(20, 0xFFFFFF));
    c.text("Panels", CX + 14.0, 144.0, argb(255, C_SUBTEXT), false, 0.88);

    let y0 = 162.0;
    let op_t = ((style.opacity - 0.55) / 0.45).clamp(0.0, 1.0);
    draw_slider_row(
        c,
        st,
        y0,
        "Panel opacity",
        SliderId::Opacity,
        0,
        &format!("{:.0}%", style.opacity * 100.0),
        op_t,
        accent,
    );
    let rad_t = ((style.radius - 4.0) / 14.0).clamp(0.0, 1.0);
    draw_slider_row(
        c,
        st,
        y0 + 22.0,
        "Corner radius",
        SliderId::Radius,
        1,
        &format!("{:.0} px", style.radius),
        rad_t,
        accent,
    );

    // HUD background row
    let r2 = y0 + 44.0;
    c.text_mid("HUD background", CX + 14.0, r2, 22.0, argb(255, C_SUBTEXT), false, 0.85);
    let sw1 = [CX + CW - 14.0 - 28.0, r2 + 4.0, 28.0, 14.0];
    let hit1 = [CX + CW - 14.0 - 36.0, r2, 44.0, 22.0];
    draw_switch_row(c, st, sw1, style.hud_bg, accent, Action::ToggleHudBg, hit1);

    // HUD shadow row
    let r3 = y0 + 66.0;
    c.text_mid("HUD text shadow", CX + 14.0, r3, 22.0, argb(255, C_SUBTEXT), false, 0.85);
    let sw2 = [CX + CW - 14.0 - 28.0, r3 + 4.0, 28.0, 14.0];
    let hit2 = [CX + CW - 14.0 - 36.0, r3, 44.0, 22.0];
    draw_switch_row(c, st, sw2, style.hud_shadow, accent, Action::ToggleHudShadow, hit2);

    // Preview card
    let card3 = [CX, 260.0, CW, 74.0];
    c.round(card3, 10.0, card_bg(style.opacity));
    c.ring(card3, 10.0, 1.0, argb(20, 0xFFFFFF));
    c.text("Live preview", CX + 14.0, 268.0, argb(255, C_SUBTEXT), false, 0.82);

    // Fake HUD chips styled with the current options.
    let chips: [(&str, u32); 3] = [
        ("Fola Client", accent),
        ("FPS 240", 0xF3F1FA),
        ("XYZ 128.4, 71.0, -342.6", 0xF3F1FA),
    ];
    let mut px = CX + 14.0;
    let py = 288.0;
    let chip_scale = 0.85;
    for (text, rgb) in chips {
        let tw = c.text_w(text, chip_scale);
        let cr = [px, py, tw + 14.0, 20.0];
        let radius = (style.radius * 0.55).clamp(3.0, 10.0);
        if style.hud_bg {
            let a = (150.0 * style.opacity.clamp(0.55, 1.0)) as u32;
            c.round(cr, radius, argb(a, 0x0D0B17));
            c.ring(cr, radius, 1.0, argb(30, 0xFFFFFF));
        } else if style.hud_shadow {
            c.round([cr[0], cr[1] + 1.0, cr[2], cr[3]], radius, argb(40, 0x000000));
        }
        c.text_in(text, cr, argb(255, rgb), style.hud_shadow, chip_scale);
        px += cr[2] + 8.0;
    }
    // Mini toggle to show the accent on a control.
    let mini = [CX + CW - 14.0 - 28.0, 293.0, 28.0, 14.0];
    c.switch(mini, true, accent, style.opacity);

    // Handy link to the HUD editor.
    let hint = "Tip: open the HUD editor with Right Ctrl or from Settings.";
    c.text(hint, CX + 14.0, 315.0, argb(255, C_MUTED), false, 0.74);
}

// ----- Waypoints page -----

fn draw_waypoints_page(c: &mut Canvas<'_>, host: &dyn ClientHost, st: &mut State, _now: u64) {
    let style = st.style;
    let accent = style.accent;
    let count = format!("{}/40", st.waypoints.len());
    draw_header(
        c,
        "Waypoints",
        "Stand where you want to go, press Here, then Add. Waypoints show in the world.",
        Some(&count),
        accent,
    );

    // Input row
    let fy = TOP;
    let name_r = [CX, fy, 150.0, 24.0];
    let x_r = [CX + 155.0, fy, 58.0, 24.0];
    let y_r = [CX + 218.0, fy, 58.0, 24.0];
    let z_r = [CX + 281.0, fy, 58.0, 24.0];
    let here_r = [CX + 344.0, fy, 52.0, 24.0];
    let add_r = [CX + 401.0, fy, CW - 401.0, 24.0];

    let f_name = st.ui.focus == Some(Field::WpName);
    let f_x = st.ui.focus == Some(Field::WpX);
    let f_y = st.ui.focus == Some(Field::WpY);
    let f_z = st.ui.focus == Some(Field::WpZ);
    let v_name = st.ui.wp_name.clone();
    let v_x = st.ui.wp_x.clone();
    let v_y = st.ui.wp_y.clone();
    let v_z = st.ui.wp_z.clone();
    let h_name = c.hover(name_r);
    let h_x = c.hover(x_r);
    let h_y = c.hover(y_r);
    let h_z = c.hover(z_r);
    draw_field(c, name_r, &v_name, "Waypoint name", f_name, h_name, accent, 0.85);
    draw_field(c, x_r, &v_x, "X", f_x, h_x, accent, 0.85);
    draw_field(c, y_r, &v_y, "Y", f_y, h_y, accent, 0.85);
    draw_field(c, z_r, &v_z, "Z", f_z, h_z, accent, 0.85);
    push_hit(st, Action::WpNameFocus, name_r);
    push_hit(st, Action::WpNumFocus(Field::WpX), x_r);
    push_hit(st, Action::WpNumFocus(Field::WpY), y_r);
    push_hit(st, Action::WpNumFocus(Field::WpZ), z_r);

    let hh = c.hover(here_r);
    draw_ghost_button(c, here_r, "Here", hh, 0.82);
    push_hit(st, Action::WpHere, here_r);
    let ah = c.hover(add_r);
    draw_primary_button(c, add_r, "Add", ah, accent, 0.85);
    push_hit(st, Action::WpAdd, add_r);

    // List
    let list_y = 98.0;
    let list_h = BOTTOM - list_y;
    let row_h = 32.0;
    let gap = 4.0;
    let n = st.waypoints.len();
    let content_h = if n == 0 { 0.0 } else { n as f32 * (row_h + gap) - gap };
    let max_scroll = (content_h - list_h).max(0.0);
    st.max_scroll[1] = max_scroll;
    st.ui.list_scroll = st.ui.list_scroll.clamp(0.0, max_scroll);
    let scroll = st.ui.list_scroll;

    if n == 0 {
        c.text_center("No waypoints yet.", CX + CW * 0.5, 180.0, argb(255, C_TEXT), false, 0.95);
        c.text_center(
            "Press Here to grab your position, give it a name, then press Add.",
            CX + CW * 0.5,
            196.0,
            argb(255, C_MUTED),
            false,
            0.8,
        );
        return;
    }

    let ppos = host.camera_entity().and_then(|e| e.position(host));
    let clip = c.r([CX, list_y, CW, list_h]);
    let clipped = c.draw.push_clip(clip).is_ok();
    for i in 0..n {
        let y = list_y + i as f32 * (row_h + gap) - scroll;
        if y + row_h < list_y - 1.0 || y > BOTTOM + 1.0 {
            continue;
        }
        let wp = st.waypoints[i].clone();
        let r = [CX, y, CW, row_h];
        let hov = c.hover(r);
        let a = (232.0 * style.opacity.clamp(0.55, 1.0)) as u32;
        c.round(r, 8.0, argb(a, if hov { CARD_HOVER_RGB } else { CARD_RGB }));
        c.ring(r, 8.0, 1.0, argb(if wp.visible { 46 } else { 16 }, 0xFFFFFF));

        let color = WAYPOINT_COLORS[wp.color % WAYPOINT_COLORS.len()];
        let dot_a = if wp.visible { 255 } else { 90 };
        c.circle(CX + 14.0, y + 16.0, 6.0, argb(60, color));
        c.circle(CX + 14.0, y + 16.0, 4.0, argb(dot_a, color));

        let text_a = if wp.visible { 255 } else { 130 };
        let name = if wp.name.trim().is_empty() { "Waypoint" } else { wp.name.trim() };
        c.text_fit(name, CX + 28.0, y + 6.0, CW - 28.0 - 118.0, argb(text_a, C_TEXT), false, 0.9);
        let coords = format!("{:.1}, {:.1}, {:.1}", wp.x, wp.y, wp.z);
        c.text_fit(&coords, CX + 28.0, y + 19.0, CW - 28.0 - 118.0, argb(text_a, C_MUTED), false, 0.74);

        // Distance
        if let Some(p) = ppos {
            let dx = wp.x - p[0];
            let dy = wp.y - p[1];
            let dz = wp.z - p[2];
            let dist = format!("{:.0}m", (dx * dx + dy * dy + dz * dz).sqrt());
            let dw = c.text_w(&dist, 0.8);
            c.text(&dist, CX + CW - 110.0 - dw, y + 9.0, argb(255, C_SUBTEXT), false, 0.8);
        }

        // Buttons
        let show_r = [CX + CW - 102.0, y + 7.0, 44.0, 18.0];
        let del_r = [CX + CW - 52.0, y + 7.0, 40.0, 18.0];
        let sh = c.hover(show_r);
        if wp.visible {
            c.round(show_r, 6.0, argb(if sh { 76 } else { 52 }, accent));
            c.ring(show_r, 6.0, 1.0, argb(140, accent));
            c.text_in("Shown", show_r, argb(255, accent), false, 0.76);
        } else {
            c.round(show_r, 6.0, ghost_bg(sh));
            c.ring(show_r, 6.0, 1.0, ghost_border());
            c.text_in("Hidden", show_r, argb(255, C_MUTED), false, 0.76);
        }
        push_hit(st, Action::WpToggle(i), show_r);
        let dh = c.hover(del_r);
        draw_danger_button(c, del_r, "Del", dh, false, 0.8);
        push_hit(st, Action::WpDelete(i), del_r);
    }
    if clipped {
        let _ = c.draw.pop_clip();
    }
    scrollbar(
        c,
        [CX + CW - 3.0, list_y, 3.0, list_h],
        scroll,
        max_scroll,
        content_h.max(list_h),
        accent,
    );
}

// ----- Browser page -----

fn draw_browser_page(c: &mut Canvas<'_>, _host: &dyn ClientHost, st: &mut State, _now: u64) {
    let style = st.style;
    let accent = style.accent;
    draw_header(
        c,
        "Browser",
        "Open links in your default browser. The game keeps running behind it.",
        None,
        accent,
    );

    let fy = TOP;
    let field_r = [CX, fy, 374.0, 26.0];
    let open_r = [CX + 380.0, fy, CW - 380.0, 26.0];
    let focused = st.ui.focus == Some(Field::Url);
    let hovered = c.hover(field_r);
    let url = st.ui.url.clone();
    draw_field(c, field_r, &url, "https://example.com", focused, hovered, accent, 0.9);
    push_hit(st, Action::UrlFocus, field_r);
    let oh = c.hover(open_r);
    draw_primary_button(c, open_r, "Open", oh, accent, 0.9);
    push_hit(st, Action::UrlOpen, open_r);

    // Quick links
    let gy = 102.0;
    let cw = 226.0;
    let ch = 54.0;
    let gx = 10.0;
    let gg = 8.0;
    for (i, (title, host_text, _url, glyph)) in QUICK_LINKS.iter().enumerate() {
        let col = i % 2;
        let row = i / 2;
        let r = [CX + col as f32 * (cw + gx), gy + row as f32 * (ch + gg), cw, ch];
        let hov = c.hover(r);
        let a = (232.0 * style.opacity.clamp(0.55, 1.0)) as u32;
        c.round(r, 10.0, argb(a, if hov { CARD_HOVER_RGB } else { CARD_RGB }));
        c.ring(r, 10.0, 1.0, argb(if hov { 90 } else { 22 }, if hov { accent } else { 0xFFFFFF }));
        let tile = [r[0] + 10.0, r[1] + 12.0, 30.0, 30.0];
        c.round(tile, 8.0, argb(if hov { 60 } else { 36 }, accent));
        c.text_in(glyph, tile, argb(255, accent), false, 0.8);
        c.text_fit(title, r[0] + 48.0, r[1] + 11.0, cw - 48.0 - 12.0, argb(255, C_TEXT), true, 0.95);
        c.text_fit(host_text, r[0] + 48.0, r[1] + 27.0, cw - 48.0 - 12.0, argb(255, C_MUTED), false, 0.74);
        push_hit(st, Action::QuickLink(i), r);
    }

    let tip = "Tip: paste a link and press Enter. Links open outside the game.";
    c.text(tip, CX, 294.0, argb(255, C_MUTED), false, 0.78);
}

// ----- Profiles page -----

fn draw_profiles_page(c: &mut Canvas<'_>, _host: &dyn ClientHost, st: &mut State, _now: u64) {
    let style = st.style;
    let accent = style.accent;
    draw_header(
        c,
        "Profiles",
        "Save your module setup and style as a named profile, then switch any time.",
        None,
        accent,
    );

    let fy = TOP;
    let field_r = [CX, fy, 244.0, 24.0];
    let save_r = [CX + 250.0, fy, 96.0, 24.0];
    let import_r = [CX + 352.0, fy, 52.0, 24.0];
    let export_r = [CX + 410.0, fy, 52.0, 24.0];
    let focused = st.ui.focus == Some(Field::ProfileName);
    let hovered = c.hover(field_r);
    let pname = st.ui.profile_name.clone();
    draw_field(c, field_r, &pname, "Profile name", focused, hovered, accent, 0.85);
    push_hit(st, Action::ProfileFocus, field_r);
    let sh = c.hover(save_r);
    draw_primary_button(c, save_r, "Save", sh, accent, 0.82);
    push_hit(st, Action::ProfileSave, save_r);
    let ih = c.hover(import_r);
    draw_ghost_button(c, import_r, "Import", ih, 0.76);
    push_hit(st, Action::ProfileImport, import_r);
    let eh = c.hover(export_r);
    draw_ghost_button(c, export_r, "Export", eh, 0.76);
    push_hit(st, Action::ProfileExport, export_r);

    let tip = "Import / Export use the clipboard. Snapshots hold style, modules, positions and options.";
    c.text_fit(tip, CX, 96.0, CW, argb(255, C_MUTED), false, 0.74);

    let list_y = 110.0;
    let list_h = BOTTOM - list_y;
    let row_h = 34.0;
    let gap = 4.0;
    let names: Vec<String> = st.profiles.keys().cloned().collect();
    let n = names.len();
    if n == 0 {
        c.text_center("No profiles yet.", CX + CW * 0.5, 186.0, argb(255, C_TEXT), false, 0.95);
        c.text_center(
            "Type a name above and press Save to snapshot your current setup.",
            CX + CW * 0.5,
            202.0,
            argb(255, C_MUTED),
            false,
            0.8,
        );
        return;
    }
    let content_h = n as f32 * (row_h + gap) - gap;
    let max_scroll = (content_h - list_h).max(0.0);
    st.max_scroll[1] = max_scroll;
    st.ui.list_scroll = st.ui.list_scroll.clamp(0.0, max_scroll);
    let scroll = st.ui.list_scroll;

    let clip = c.r([CX, list_y, CW, list_h]);
    let clipped = c.draw.push_clip(clip).is_ok();
    for (i, name) in names.iter().enumerate() {
        let y = list_y + i as f32 * (row_h + gap) - scroll;
        if y + row_h < list_y - 1.0 || y > BOTTOM + 1.0 {
            continue;
        }
        let r = [CX, y, CW, row_h];
        let hov = c.hover(r);
        let a = (232.0 * style.opacity.clamp(0.55, 1.0)) as u32;
        c.round(r, 8.0, argb(a, if hov { CARD_HOVER_RGB } else { CARD_RGB }));
        c.ring(r, 8.0, 1.0, argb(24, 0xFFFFFF));
        let enabled_count = st.profiles.get(name).map(State::snapshot_enabled_count).unwrap_or(0);
        c.text_fit(name, CX + 14.0, y + 6.0, CW - 14.0 - 166.0, argb(255, C_TEXT), false, 0.92);
        let sub = format!("{} modules enabled", enabled_count);
        c.text_fit(&sub, CX + 14.0, y + 19.0, CW - 14.0 - 166.0, argb(255, C_MUTED), false, 0.72);

        let load_r = [CX + CW - 152.0, y + 8.0, 44.0, 18.0];
        let copy_r = [CX + CW - 102.0, y + 8.0, 44.0, 18.0];
        let del_r = [CX + CW - 52.0, y + 8.0, 40.0, 18.0];
        let lh = c.hover(load_r);
        draw_primary_button(c, load_r, "Load", lh, accent, 0.78);
        push_hit(st, Action::ProfileLoad(name.clone()), load_r);
        let ch = c.hover(copy_r);
        draw_ghost_button(c, copy_r, "Copy", ch, 0.78);
        push_hit(st, Action::ProfileCopy(name.clone()), copy_r);
        let dh = c.hover(del_r);
        draw_danger_button(c, del_r, "Del", dh, false, 0.78);
        push_hit(st, Action::ProfileDelete(name.clone()), del_r);
    }
    if clipped {
        let _ = c.draw.pop_clip();
    }
    scrollbar(
        c,
        [CX + CW - 3.0, list_y, 3.0, list_h],
        scroll,
        max_scroll,
        content_h.max(list_h),
        accent,
    );
}

// ----- Settings page -----

fn draw_settings_page(c: &mut Canvas<'_>, host: &dyn ClientHost, st: &mut State, _now: u64) {
    let style = st.style;
    let accent = style.accent;
    draw_header(c, "Settings", "Keybinds, configuration files and client information.", None, accent);

    // Keybinds card
    let card1 = [CX, TOP, CW, 104.0];
    c.round(card1, 10.0, card_bg(style.opacity));
    c.ring(card1, 10.0, 1.0, argb(20, 0xFFFFFF));
    c.text("Keybinds", CX + 14.0, TOP + 8.0, argb(255, C_SUBTEXT), false, 0.85);
    let mut y = TOP + 24.0;
    for (id, label, desc, default_key) in KEYBINDS {
        c.text_mid(label, CX + 14.0, y, 20.0, argb(255, C_TEXT), false, 0.86);
        let lw = c.text_w(label, 0.86);
        c.text_fit(desc, CX + 14.0 + lw + 10.0, y + 6.0, 150.0, argb(255, C_MUTED), false, 0.72);
        let br = [CX + CW - 14.0 - 160.0, y, 160.0, 20.0];
        let capturing = st.ui.capturing == Some(id);
        let hov = c.hover(br);
        c.round(br, 6.0, field_bg());
        c.ring(
            br,
            6.0,
            if capturing { 1.5 } else { 1.0 },
            if capturing {
                argb(235, accent)
            } else if hov {
                argb(80, 0xFFFFFF)
            } else {
                argb(30, 0xFFFFFF)
            },
        );
        if capturing {
            c.text_in("Press a key...", br, argb(255, accent), false, 0.8);
        } else {
            let (key, mods) = host
                .mod_key(MOD_ID, id)
                .map(|(k, m)| (k, m.bits))
                .unwrap_or_else(|| (default_key.to_owned(), 0));
            let text = c.fit(&pretty_binding(&key, mods), br[2] - 16.0, 0.8);
            c.text_in(&text, br, argb(255, C_TEXT), false, 0.8);
        }
        push_hit(st, Action::KeyBind(id), br);
        y += 22.0;
    }

    // Configuration card
    let card2 = [CX, 178.0, CW, 102.0];
    c.round(card2, 10.0, card_bg(style.opacity));
    c.ring(card2, 10.0, 1.0, argb(20, 0xFFFFFF));
    c.text("Configuration", CX + 14.0, 186.0, argb(255, C_SUBTEXT), false, 0.85);
    let by = 203.0;
    let bh = 21.0;
    let save_r = [CX + 14.0, by, 76.0, bh];
    let reload_r = [CX + 96.0, by, 84.0, bh];
    let reset_r = [CX + 186.0, by, 112.0, bh];
    let folder_r = [CX + 304.0, by, 144.0, bh];
    let h1 = c.hover(save_r);
    draw_ghost_button(c, save_r, "Save now", h1, 0.8);
    push_hit(st, Action::SaveNow, save_r);
    let h2 = c.hover(reload_r);
    draw_ghost_button(c, reload_r, "Reload", h2, 0.8);
    push_hit(st, Action::ReloadConfig, reload_r);
    let h3 = c.hover(reset_r);
    draw_danger_button(
        c,
        reset_r,
        if st.ui.confirm_reset { "Confirm reset?" } else { "Reset defaults" },
        h3,
        st.ui.confirm_reset,
        0.8,
    );
    push_hit(st, Action::ResetConfig, reset_r);
    let h4 = c.hover(folder_r);
    draw_ghost_button(c, folder_r, "Open config folder", h4, 0.8);
    push_hit(st, Action::OpenConfigFolder, folder_r);

    let by2 = by + bh + 5.0;
    let data_r = [CX + 14.0, by2, 134.0, bh];
    let shots_r = [CX + 154.0, by2, 150.0, bh];
    let h5 = c.hover(data_r);
    draw_ghost_button(c, data_r, "Open data folder", h5, 0.8);
    push_hit(st, Action::OpenDataFolder, data_r);
    let h6 = c.hover(shots_r);
    draw_ghost_button(c, shots_r, "Open screenshots folder", h6, 0.8);
    push_hit(st, Action::OpenScreenshotsFolder, shots_r);

    // About card
    let card3 = [CX, 288.0, CW, 48.0];
    c.round(card3, 10.0, card_bg(style.opacity));
    c.ring(card3, 10.0, 1.0, argb(20, 0xFFFFFF));
    c.text("About Fola Client", CX + 14.0, 294.0, argb(255, C_SUBTEXT), false, 0.82);
    let line1 = format!(
        "Fola Client {}  |  Horizon {}  |  Minecraft {}",
        MOD_VERSION,
        host.horizon_version(),
        host.game_version()
    );
    c.text_fit(&line1, CX + 14.0, 307.0, CW - 28.0, argb(255, C_TEXT), false, 0.76);
    c.text_fit(
        "Stable Horizon mod API only: no mixins, no version-locked internals.",
        CX + 14.0,
        319.0,
        CW - 28.0,
        argb(255, C_MUTED),
        false,
        0.74,
    );
}

// ----- HUD editor page -----

fn draw_hud_editor(c: &mut Canvas<'_>, host: &dyn ClientHost, st: &mut State, _now: u64) {
    let style = st.style;
    let accent = style.accent;

    c.fill_screen(argb(178, 0x06050C));

    // Grid lines
    let mut gx = 40.0;
    while gx < DESIGN_W {
        c.fill([gx, 0.0, 1.0, DESIGN_H], argb(13, 0xFFFFFF));
        gx += 40.0;
    }
    let mut gy = 40.0;
    while gy < DESIGN_H {
        c.fill([0.0, gy, DESIGN_W, 1.0], argb(13, 0xFFFFFF));
        gy += 40.0;
    }
    c.ring([1.0, 1.0, DESIGN_W - 2.0, DESIGN_H - 2.0], 0.0, 1.0, argb(54, accent));

    // Widgets (records rectangles)
    hud::draw_editor_widgets(c, host, st);

    // Toolbar
    let bar = [10.0, 6.0, 620.0, 30.0];
    c.shadow(bar, 9.0);
    c.round(bar, 9.0, panel_bg(style.opacity));
    c.ring(bar, 9.0, 1.0, argb(40, 0xFFFFFF));
    c.text_mid("HUD Editor", 22.0, 6.0, 30.0, argb(255, C_TEXT), true, 1.05);
    let sub = if st.ui.hud_selected.is_some() {
        "Drag a widget to move it. Scroll to resize the selected one."
    } else {
        "Click a widget to select it, then drag to move or scroll to resize."
    };
    c.text_fit(sub, 88.0, 17.0, 300.0, argb(255, C_MUTED), false, 0.74);

    let done_r = [572.0, 11.0, 48.0, 20.0];
    let reset_r = [486.0, 11.0, 78.0, 20.0];
    let snap_r = [394.0, 11.0, 84.0, 20.0];
    let snap_label = if st.ui.hud_snap { "Snap: ON" } else { "Snap: OFF" };
    let sh = c.hover(snap_r);
    if st.ui.hud_snap {
        c.round(snap_r, 6.0, argb(if sh { 76 } else { 52 }, accent));
        c.ring(snap_r, 6.0, 1.0, argb(150, accent));
        c.text_in(snap_label, snap_r, argb(255, accent), false, 0.8);
    } else {
        draw_ghost_button(c, snap_r, snap_label, sh, 0.8);
    }
    push_hit(st, Action::EditorSnap, snap_r);
    let rh = c.hover(reset_r);
    draw_ghost_button(c, reset_r, "Reset layout", rh, 0.8);
    push_hit(st, Action::EditorReset, reset_r);
    let dh = c.hover(done_r);
    draw_primary_button(c, done_r, "Done", dh, accent, 0.82);
    push_hit(st, Action::EditorDone, done_r);

    // Corner hint
    let hint = "Right Ctrl opens this editor  |  Changes save automatically";
    c.text(hint, 12.0, 348.0, argb(190, C_MUTED), false, 0.72);
}

// ----- key binding text -----

fn title_word(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn pretty_key(key: &str) -> String {
    if let Some(rest) = key.strip_prefix("key.keyboard.") {
        let mapped: Option<&str> = match rest {
            "left.shift" => Some("LShift"),
            "right.shift" => Some("RShift"),
            "left.control" => Some("LCtrl"),
            "right.control" => Some("RCtrl"),
            "left.alt" => Some("LAlt"),
            "right.alt" => Some("RAlt"),
            "left.window" => Some("LSuper"),
            "right.window" => Some("RSuper"),
            "space" => Some("Space"),
            "enter" | "keypad.enter" => Some("Enter"),
            "backspace" => Some("Backspace"),
            "tab" => Some("Tab"),
            "escape" => Some("Esc"),
            "delete" => Some("Delete"),
            "insert" => Some("Insert"),
            "home" => Some("Home"),
            "end" => Some("End"),
            "page.up" => Some("Page Up"),
            "page.down" => Some("Page Down"),
            "up" => Some("Up"),
            "down" => Some("Down"),
            "left" => Some("Left"),
            "right" => Some("Right"),
            "caps.lock" => Some("Caps Lock"),
            "comma" => Some(","),
            "period" => Some("."),
            "slash" => Some("/"),
            "semicolon" => Some(";"),
            "apostrophe" => Some("'"),
            "left.bracket" => Some("["),
            "right.bracket" => Some("]"),
            "backslash" => Some("\\"),
            "minus" => Some("-"),
            "equal" => Some("="),
            "grave" => Some("`"),
            "menu" => Some("Menu"),
            _ => None,
        };
        match mapped {
            Some(m) => m.to_owned(),
            None => {
                if rest.len() == 1 {
                    rest.to_uppercase()
                } else {
                    let mut out = String::new();
                    for part in rest.split('.') {
                        if !out.is_empty() {
                            out.push(' ');
                        }
                        out.push_str(&title_word(part));
                    }
                    out
                }
            }
        }
    } else if let Some(btn) = key.strip_prefix("key.mouse.") {
        format!("Mouse {}", title_word(btn))
    } else {
        key.to_owned()
    }
}

pub fn pretty_binding(key: &str, modifiers: u32) -> String {
    let mut out = String::new();
    // GLFW bits: shift 1, control 2, alt 4, super 8.
    if modifiers & 2 != 0 {
        out.push_str("Ctrl + ");
    }
    if modifiers & 4 != 0 {
        out.push_str("Alt + ");
    }
    if modifiers & 1 != 0 {
        out.push_str("Shift + ");
    }
    if modifiers & 8 != 0 {
        out.push_str("Super + ");
    }
    out.push_str(&pretty_key(key));
    out
}

/// Normalizes a captured key event into a binding (modifier keys drop their own modifier bits).
pub fn binding_from_key(key: &str, modifiers: u32) -> (String, u32) {
    let is_modifier = matches!(
        key,
        "key.keyboard.left.shift"
            | "key.keyboard.right.shift"
            | "key.keyboard.left.control"
            | "key.keyboard.right.control"
            | "key.keyboard.left.alt"
            | "key.keyboard.right.alt"
            | "key.keyboard.left.window"
            | "key.keyboard.right.window"
    );
    let mods = if is_modifier { 0 } else { modifiers & 0x0F };
    (key.to_owned(), mods)
}
