//! In-game HUD widgets, waypoint markers and the drag-and-drop HUD editor.

use crate::model::*;
use crate::theme::*;
use mod_api::{ClientHost, CrosshairTarget, EquipmentSlot, Hand};

pub struct Line {
    pub text: String,
    /// `0xRRGGBB`.
    pub rgb: u32,
}

fn l(text: impl Into<String>) -> Line {
    Line {
        text: text.into(),
        rgb: C_TEXT,
    }
}

fn lc(text: impl Into<String>, rgb: u32) -> Line {
    Line {
        text: text.into(),
        rgb,
    }
}

fn fade(c: u32, k: f32) -> u32 {
    let a = (((c >> 24) & 0xFF) as f32 * k.clamp(0.0, 1.0)).round() as u32;
    (a << 24) | (c & 0x00FF_FFFF)
}

fn roman(n: u32) -> String {
    const TABLE: [&str; 11] = [
        "", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X",
    ];
    if (n as usize) < TABLE.len() {
        TABLE[n as usize].to_owned()
    } else {
        n.to_string()
    }
}

fn player_pos(host: &dyn ClientHost) -> Option<[f64; 3]> {
    host.camera_entity().and_then(|e| e.position(host))
}

fn held_max_damage(host: &dyn ClientHost, stack: &mod_api::ItemStack) -> Option<u32> {
    host.max_damage(stack.item()).filter(|m| *m > 0)
}

/// Remaining durability percentage (100 when undamaged) of a stack that has a maximum damage.
fn durability_percent(host: &dyn ClientHost, stack: &mod_api::ItemStack) -> Option<f32> {
    let max = held_max_damage(host, stack)?;
    let dmg = stack.damage().min(max) as f32;
    Some((1.0 - dmg / max as f32) * 100.0)
}

/// Cardinal direction from a Minecraft yaw angle (0 = south, 90 = west).
fn cardinal(yaw: f32) -> &'static str {
    let y = yaw.rem_euclid(360.0);
    let idx = (((y + 45.0) % 360.0) / 90.0).floor() as usize % 4;
    ["South", "West", "North", "East"][idx]
}

fn clock_text(ticks: i64, format_24h: bool) -> String {
    let t = ticks.rem_euclid(24000);
    let total = (t * 60 / 1000 + 6 * 60) % 1440;
    let h = (total / 60) as u32;
    let m = (total % 60) as u32;
    if format_24h {
        format!("{:02}:{:02}", h, m)
    } else {
        let h12 = ((h + 11) % 12) + 1;
        let ampm = if h < 12 { "AM" } else { "PM" };
        format!("{}:{:02} {}", h12, m, ampm)
    }
}

/// What a HUD module draws.
enum Body {
    Lines(Vec<Line>),
    Keystrokes,
    Inventory,
    Hidden,
}

/// Gathers the content of a widget. `sample` fills in placeholder data when the live value is
/// unavailable (used by the HUD editor so every widget can be positioned anywhere).
fn body(
    _idx: usize,
    def: &ModuleDef,
    m: &ModuleState,
    host: &dyn ClientHost,
    speed: f32,
    sample: bool,
) -> Body {
    let id = def.id;
    match id {
        "keystrokes" => return Body::Keystrokes,
        "inventory" => return Body::Inventory,
        _ => {}
    }

    let mut lines: Vec<Line> = Vec::new();

    match id {
        "watermark" => {
            let text = if m.flag("show_version") {
                format!("Fola Client {}", MOD_VERSION)
            } else {
                "Fola Client".to_owned()
            };
            lines.push(lc(text, 0xFFFFFF));
        }
        "fps" => {
            let stats = host.client_session().client_frame_stats();
            let (text, extra) = match stats {
                Some(s) if s.fps.is_finite() => {
                    let base = if m.flag("show_label") {
                        format!("FPS {:.0}", s.fps)
                    } else {
                        format!("{:.0}", s.fps)
                    };
                    let extra = if m.flag("show_frametime") {
                        let ms = s
                            .frame_time_ns
                            .map(|ns| ns as f64 / 1_000_000.0)
                            .unwrap_or_else(|| {
                                if s.fps > 0.0 {
                                    1000.0 / s.fps as f64
                                } else {
                                    0.0
                                }
                            });
                        Some(format!(" ({:.1} ms)", ms))
                    } else {
                        None
                    };
                    (Some(base), extra)
                }
                _ if sample => (
                    Some(if m.flag("show_label") {
                        "FPS 240".to_owned()
                    } else {
                        "240".to_owned()
                    }),
                    if m.flag("show_frametime") {
                        Some(" (4.2 ms)".to_owned())
                    } else {
                        None
                    },
                ),
                _ => (None, None),
            };
            if let Some(mut base) = text {
                if let Some(extra) = extra {
                    base.push_str(&extra);
                }
                lines.push(l(base));
            }
        }
        "coords" => {
            let pos = player_pos(host);
            let d = m.opt("decimals").clamp(0, 3) as usize;
            let (x, y, z) = match pos {
                Some(p) => (p[0], p[1], p[2]),
                None if sample => (128.4, 71.0, -342.6),
                None => (0.0, 0.0, 0.0),
            };
            if pos.is_some() || sample {
                let coords = format!("{:.*}, {:.*}, {:.*}", d, x, d, y, d, z);
                if m.flag("show_label") {
                    lines.push(l(format!("XYZ {}", coords)));
                } else {
                    lines.push(l(coords));
                }
                if m.flag("show_nether") {
                    let dim = host.dimension();
                    if dim.contains("the_nether") {
                        lines.push(lc(
                            format!(
                                "Overworld: {:.*}, {:.*}",
                                d,
                                x * 8.0,
                                d,
                                z * 8.0
                            ),
                            0xC9C4DD,
                        ));
                    } else if !dim.contains("the_end") {
                        lines.push(lc(
                            format!("Nether: {:.*}, {:.*}", d, x / 8.0, d, z / 8.0),
                            0xC9C4DD,
                        ));
                    } else if sample {
                        lines.push(lc("Nether: 16.1, -42.8", 0xC9C4DD));
                    }
                }
            }
        }
        "direction" => {
            let rot = host.local_rotation().or_else(|| {
                host.camera_entity()
                    .and_then(|e| e.rotation(host))
            });
            let (yaw, pitch) = match rot {
                Some(r) => (r[0], r[1]),
                None if sample => (-135.0, 12.5),
                None => (0.0, 0.0),
            };
            if rot.is_some() || sample {
                let mut text = format!("Facing {}", cardinal(yaw));
                if m.flag("show_yaw") {
                    let y = ((yaw + 180.0).rem_euclid(360.0)) - 180.0;
                    text.push_str(&format!("  yaw {:.1}", y));
                }
                if m.flag("show_pitch") {
                    text.push_str(&format!("  pitch {:.1}", pitch));
                }
                lines.push(l(text));
            }
        }
        "speed" => {
            let v = if speed.is_finite() { speed.max(0.0) } else { 0.0 };
            let text = if m.opt("units") == 1 {
                format!("Speed {:.1} km/h", v * 3.6)
            } else {
                format!("Speed {:.1} b/s", v)
            };
            lines.push(l(text));
        }
        "biome" => {
            let biome = player_pos(host).and_then(|p| {
                let e = host.camera_entity()?;
                let level = e.level(host)?;
                level.client_biome(
                    host,
                    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32],
                )
            });
            match biome {
                Some(b) => {
                    let mut text = format!("Biome {}", pretty_id(&b));
                    if m.flag("show_dimension") {
                        text.push_str(&format!("  {}", pretty_id(host.dimension())));
                    }
                    lines.push(l(text));
                }
                None if sample => {
                    let mut text = "Biome Plains".to_owned();
                    if m.flag("show_dimension") {
                        text.push_str("  Overworld");
                    }
                    lines.push(l(text));
                }
                None => {}
            }
        }
        "time" => {
            let clock = host.clock();
            let (game_time, day_time) = match clock {
                Some(c) => (c.game_time, c.day_time),
                None if sample => (120000, 6000),
                None => (0, 0),
            };
            if clock.is_some() || sample {
                let mut text = format!("Time {}", clock_text(day_time, m.flag("format_24h")));
                if m.flag("show_day") {
                    let day = game_time.div_euclid(24000) + 1;
                    text.push_str(&format!("  Day {}", day));
                }
                lines.push(l(text));
            }
        }
        "ping" => {
            let ping = host.client_session().client_latency();
            match ping {
                Some(ms) => {
                    let text = if m.flag("show_label") {
                        format!("Ping {} ms", ms)
                    } else {
                        format!("{} ms", ms)
                    };
                    lines.push(l(text));
                }
                None if sample => {
                    let text = if m.flag("show_label") {
                        "Ping 42 ms"
                    } else {
                        "42 ms"
                    };
                    lines.push(l(text));
                }
                None => {}
            }
        }
        "tps" => {
            let tr = host.tick_rate();
            match tr {
                Some(t) => {
                    let mut text = format!("TPS {:.1}", t.tick_rate);
                    if m.flag("show_frozen") && t.frozen {
                        text.push_str("  (frozen)");
                    }
                    lines.push(l(text));
                }
                None if sample => {
                    let mut text = "TPS 20.0".to_owned();
                    if m.flag("show_frozen") {
                        text.push_str("  (frozen)");
                    }
                    lines.push(l(text));
                }
                None => {}
            }
        }
        "health" => {
            let living = host.camera_entity().and_then(|e| host.living(e));
            let player = host.local_player();
            let live = living
                .as_ref()
                .and_then(|lv| lv.health(host))
                .map(|h| (h, living.as_ref().and_then(|lv| lv.max_health(host)).unwrap_or(20.0)));
            match live {
                Some((hp, max)) => {
                    let mut text = format!("HP {:.1}/{:.1}", hp.max(0.0), max.max(0.0));
                    if m.flag("show_absorption") {
                        if let Some(abs) = living.as_ref().and_then(|lv| lv.absorption(host)) {
                            if abs > 0.0 {
                                text.push_str(&format!(" +{:.1}", abs));
                            }
                        }
                    }
                    if m.flag("show_food") {
                        if let Some(food) = player.as_ref().and_then(|p| p.food(host)) {
                            text.push_str(&format!("  Food {}", food.level));
                        }
                    }
                    if m.flag("show_xp") {
                        if let Some(xp) = player.as_ref().and_then(|p| p.experience(host)) {
                            text.push_str(&format!("  XP {}", xp.level));
                        }
                    }
                    lines.push(l(text));
                }
                None if sample => {
                    let mut text = "HP 18.0/20.0".to_owned();
                    if m.flag("show_absorption") {
                        text.push_str(" +4.0");
                    }
                    if m.flag("show_food") {
                        text.push_str("  Food 17");
                    }
                    if m.flag("show_xp") {
                        text.push_str("  XP 12");
                    }
                    lines.push(l(text));
                }
                None => {}
            }
        }
        "effects" => {
            let effects = host
                .camera_entity()
                .and_then(|e| host.living(e))
                .and_then(|lv| lv.effects(host))
                .unwrap_or_default();
            let hide_ambient = m.flag("hide_ambient");
            let show_duration = m.flag("show_duration");
            let mut any = false;
            for e in effects.iter().filter(|e| !(hide_ambient && e.ambient)) {
                any = true;
                let name = pretty_id(&e.id.id(host));
                let mut text = name;
                if e.amplifier > 0 {
                    text.push_str(&format!(" {}", roman((e.amplifier + 1) as u32)));
                }
                if show_duration {
                    text.push_str(&format!("  {}", format_ticks(e.duration)));
                }
                lines.push(lc(text, 0xF0D8FF));
            }
            if !any && sample {
                lines.push(lc("Speed II  1:05", 0xF0D8FF));
                lines.push(lc("Night Vision  **", 0xF0D8FF));
            }
        }
        "armor" => {
            let living = host.camera_entity().and_then(|e| host.living(e));
            let slots = [
                (EquipmentSlot::Head, "Head"),
                (EquipmentSlot::Chest, "Chest"),
                (EquipmentSlot::Legs, "Legs"),
                (EquipmentSlot::Feet, "Feet"),
            ];
            let show_names = m.flag("show_names");
            let show_percent = m.flag("show_percent");
            let mut any = false;
            if let Some(lv) = living.as_ref() {
                for (slot, label) in slots {
                    if let Some(stack) = lv.equipment(host, slot) {
                        any = true;
                        let base = if show_names {
                            host.hover_name(&stack)
                        } else {
                            label.to_owned()
                        };
                        let mut text = base;
                        if show_percent {
                            if let Some(pct) = durability_percent(host, &stack) {
                                text.push_str(&format!("  {:.0}%", pct));
                            }
                        }
                        lines.push(l(text));
                    }
                }
            }
            if !any && sample {
                for (label, pct) in [("Head", 100), ("Chest", 92), ("Legs", 81), ("Feet", 76)] {
                    let mut text = label.to_owned();
                    if show_percent {
                        text.push_str(&format!("  {}%", pct));
                    }
                    lines.push(l(text));
                }
            }
        }
        "target" => {
            let show_coords = m.flag("show_coords");
            let raw_id = m.flag("raw_id");
            let show_hp = m.flag("show_entity_health");
            match host.crosshair_target() {
                Some(CrosshairTarget::Block { pos, state, .. }) => {
                    let raw = state.block().id(host);
                    let name = if raw_id { raw } else { pretty_id(&raw) };
                    let mut text = format!("Looking at {}", name);
                    if show_coords {
                        text.push_str(&format!(" ({}, {}, {})", pos.x, pos.y, pos.z));
                    }
                    lines.push(l(text));
                }
                Some(CrosshairTarget::Entity { entity, .. }) => {
                    let name = entity.name(host).unwrap_or_else(|| "Entity".to_owned());
                    let mut text = format!("Looking at {}", name);
                    if show_hp {
                        if let Some(lv) = host.living(entity) {
                            if let Some(hp) = lv.health(host) {
                                let max = lv.max_health(host).unwrap_or(20.0);
                                text.push_str(&format!("  {:.1}/{:.1}", hp.max(0.0), max.max(0.0)));
                            }
                        }
                    }
                    lines.push(l(text));
                }
                None if sample => {
                    let mut text = "Looking at Stone".to_owned();
                    if show_coords {
                        text.push_str(" (12, 64, -3)");
                    }
                    if raw_id {
                        text = format!("Looking at minecraft:stone{}", if show_coords { " (12, 64, -3)" } else { "" });
                    }
                    lines.push(l(text));
                }
                None => {}
                _ => {}
            }
        }
        "durability" => {
            let stack = host.local_held_stack(Hand::Main);
            match stack {
                Some(stack) => {
                    let mut text = if m.flag("show_name") {
                        host.hover_name(&stack)
                    } else {
                        "Held item".to_owned()
                    };
                    if m.flag("show_count") && stack.count() > 1 {
                        text.push_str(&format!("  x{}", stack.count()));
                    }
                    if m.flag("show_percent") {
                        if let Some(pct) = durability_percent(host, &stack) {
                            text.push_str(&format!("  {:.0}%", pct));
                        }
                    }
                    lines.push(l(text));
                }
                None if sample => {
                    let mut text = if m.flag("show_name") {
                        "Diamond Pickaxe".to_owned()
                    } else {
                        "Held item".to_owned()
                    };
                    if m.flag("show_count") {
                        text.push_str("  x1");
                    }
                    if m.flag("show_percent") {
                        text.push_str("  87%");
                    }
                    lines.push(l(text));
                }
                None => {}
            }
        }
        "tab_info" => {
            let tab = host.client_session().client_tab_list();
            let mut any = false;
            match tab {
                Some(t) => {
                    if m.flag("show_header") {
                        if let Some(h) = &t.header {
                            for line in h.plain().lines().map(str::trim).filter(|s| !s.is_empty()).take(2) {
                                lines.push(l(line.chars().take(56).collect::<String>()));
                                any = true;
                            }
                        }
                    }
                    if m.flag("show_footer") {
                        if let Some(f) = &t.footer {
                            for line in f.plain().lines().map(str::trim).filter(|s| !s.is_empty()).take(2) {
                                lines.push(lc(line.chars().take(56).collect::<String>(), 0xC9C4DD));
                                any = true;
                            }
                        }
                    }
                    if m.flag("show_count") {
                        lines.push(lc(format!("Players: {}", t.entries.len()), 0xC9C4DD));
                        any = true;
                    }
                }
                None if sample => {
                    if m.flag("show_header") {
                        lines.push(l("Welcome to the server"));
                    }
                    if m.flag("show_footer") {
                        lines.push(lc("discord.gg / example", 0xC9C4DD));
                    }
                    if m.flag("show_count") {
                        lines.push(lc("Players: 42", 0xC9C4DD));
                    }
                    any = true;
                }
                None => {}
            }
            if !any && !lines.is_empty() {
                lines.clear();
            }
            if lines.is_empty() && sample {
                lines.push(l("Tab list info"));
            }
        }
        _ => {}
    }

    if lines.is_empty() {
        Body::Hidden
    } else {
        Body::Lines(lines)
    }
}

/// Draws a block of text lines as one HUD widget and returns its virtual rectangle.
fn draw_text_widget(
    c: &mut Canvas<'_>,
    x: f32,
    y: f32,
    scale: f32,
    lines: &[Line],
    style: Style,
    k: f32,
) -> [f32; 4] {
    let pad_x = 5.0 * scale;
    let pad_y = 3.5 * scale;
    let lh = 10.0 * scale;
    let mut max_w = 0.0f32;
    for line in lines {
        max_w = max_w.max(c.text_w(&line.text, scale));
    }
    let w = max_w + pad_x * 2.0;
    let h = lh * lines.len() as f32 + pad_y * 2.0;
    let r = [x, y, w, h];
    if style.hud_bg {
        c.round(r, 4.5 * scale, fade(argb(150, 0x0D0B17), k));
        c.ring(r, 4.5 * scale, 1.0, fade(argb(28, 0xFFFFFF), k));
    }
    for (i, line) in lines.iter().enumerate() {
        c.text(
            &line.text,
            x + pad_x,
            y + pad_y + i as f32 * lh,
            fade(argb(255, line.rgb), k),
            style.hud_shadow,
            scale,
        );
    }
    r
}

fn draw_key(
    c: &mut Canvas<'_>,
    r: [f32; 4],
    label: &str,
    down: bool,
    accent: u32,
    scale: f32,
    k: f32,
) {
    let radius = 4.0 * scale;
    if down {
        c.round(r, radius, fade(argb(240, accent), k));
        c.ring(r, radius, 1.0, fade(argb(255, 0xFFFFFF), k));
        c.text_in(label, r, fade(argb(255, 0x14121D), k), false, 0.9 * scale);
    } else {
        c.round(r, radius, fade(argb(150, 0x0D0B17), k));
        c.ring(r, radius, 1.0, fade(argb(36, 0xFFFFFF), k));
        c.text_in(label, r, fade(argb(255, C_TEXT), k), true, 0.9 * scale);
    }
}

fn draw_keystrokes(
    c: &mut Canvas<'_>,
    host: &dyn ClientHost,
    m: &ModuleState,
    x: f32,
    y: f32,
    scale: f32,
    accent: u32,
    style: Style,
    live: bool,
    k: f32,
) -> [f32; 4] {
    let key = 28.0 * scale;
    let gap = 2.0 * scale;
    let bar_h = 16.0 * scale;
    let show_space = m.flag("show_space");
    let show_shift = m.flag("show_shift");
    let mut rows = 2.0;
    if show_space {
        rows += 1.0;
    }
    if show_shift {
        rows += 1.0;
    }
    let width = key * 3.0 + gap * 2.0;
    let total_h = key * 2.0 + gap + (bar_h + gap) * (rows - 2.0);
    // Background plate
    let outer = [x, y, width, total_h];
    if style.hud_bg {
        c.round([x - 3.0, y - 3.0, width + 6.0, total_h + 6.0], 6.0 * scale, fade(argb(110, 0x0D0B17), k));
        c.ring([x - 3.0, y - 3.0, width + 6.0, total_h + 6.0], 6.0 * scale, 1.0, fade(argb(24, 0xFFFFFF), k));
    }
    // Row 0: W centred.
    draw_key(c, [x + key + gap, y, key, key], "W", live && host.is_key_down("key.forward"), accent, scale, k);
    // Row 1: A S D.
    let y1 = y + key + gap;
    draw_key(c, [x, y1, key, key], "A", live && host.is_key_down("key.left"), accent, scale, k);
    draw_key(c, [x + key + gap, y1, key, key], "S", live && host.is_key_down("key.back"), accent, scale, k);
    draw_key(c, [x + (key + gap) * 2.0, y1, key, key], "D", live && host.is_key_down("key.right"), accent, scale, k);
    let mut y2 = y1 + key + gap;
    if show_space {
        draw_key(
            c,
            [x, y2, width, bar_h],
            "Space",
            live && host.is_key_down("key.jump"),
            accent,
            0.8 * scale,
            k,
        );
        y2 += bar_h + gap;
    }
    if show_shift {
        draw_key(
            c,
            [x, y2, width, bar_h],
            "Shift",
            live && host.is_key_down("key.sneak"),
            accent,
            0.8 * scale,
            k,
        );
    }
    outer
}

fn draw_inventory(
    c: &mut Canvas<'_>,
    host: &dyn ClientHost,
    m: &ModuleState,
    x: f32,
    y: f32,
    scale: f32,
    accent: u32,
    style: Style,
    live: bool,
    k: f32,
) -> [f32; 4] {
    let cell = 18.0 * scale;
    let gap = 4.0 * scale;
    let grid_w = cell * 9.0;
    let grid_h = cell * 4.0 + gap;
    let outer = [x, y, grid_w, grid_h];
    if style.hud_bg {
        c.round(
            [x - 3.0, y - 3.0, grid_w + 6.0, grid_h + 6.0],
            5.0 * scale,
            fade(argb(140, 0x0D0B17), k),
        );
        c.ring(
            [x - 3.0, y - 3.0, grid_w + 6.0, grid_h + 6.0],
            5.0 * scale,
            1.0,
            fade(argb(26, 0xFFFFFF), k),
        );
    }
    let inv = host.local_inventory();
    let selected = if m.flag("highlight_selected") {
        host.local_selected_slot().map(|s| s as usize)
    } else {
        None
    };
    let show_counts = m.flag("show_counts");
    let rows: [(usize, f32); 4] = [
        (9, y),
        (18, y + cell),
        (27, y + cell * 2.0),
        (0, y + cell * 3.0 + gap),
    ];
    for (base, ry) in rows {
        for col in 0..9usize {
            let cx = x + col as f32 * cell;
            c.round([cx + 1.0, ry + 1.0, cell - 2.0, cell - 2.0], 2.5 * scale, fade(argb(34, 0xFFFFFF), k));
            let in_hotbar = base == 0;
            if in_hotbar && selected == Some(col) {
                c.ring([cx + 0.5, ry + 0.5, cell - 1.0, cell - 1.0], 3.0 * scale, 1.5 * scale, fade(argb(255, accent), k));
            }
        }
    }
    if live {
        if let Some(inv) = inv {
            for (base, ry) in rows {
                for col in 0..9usize {
                    let idx = base + col;
                    let Some(Some(stack)) = inv.get(idx) else {
                        continue;
                    };
                    if stack.count() == 0 {
                        continue;
                    }
                    let ix = x + col as f32 * cell + scale;
                    let iy = ry + scale;
                    let p = c.p(ix, iy);
                    let size = 16.0 * scale * c.s;
                    if c.draw.item_stack(stack, p, size) && show_counts && stack.count() > 1 {
                        let label = stack.count().to_string();
                        let tw = c.text_w(&label, 0.8 * scale);
                        c.text(
                            &label,
                            ix + 16.0 * scale - tw,
                            iy + 9.0 * scale,
                            fade(argb(255, 0xFFFFFF), k),
                            true,
                            0.8 * scale,
                        );
                    }
                }
            }
        }
    }
    outer
}

/// Draws one widget and returns its virtual rectangle (zero-sized when nothing was drawn).
#[allow(clippy::too_many_arguments)]
fn draw_widget(
    c: &mut Canvas<'_>,
    host: &dyn ClientHost,
    style: Style,
    accent: u32,
    idx: usize,
    def: &ModuleDef,
    m: &ModuleState,
    speed: f32,
    sample: bool,
    live: bool,
    k: f32,
) -> [f32; 4] {
    let (x, y, scale) = (m.x, m.y, m.scale.clamp(0.5, 2.0));
    match body(idx, def, m, host, speed, sample) {
        Body::Hidden => [0.0; 4],
        Body::Lines(lines) => draw_text_widget(c, x, y, scale, &lines, style, k),
        Body::Keystrokes => {
            draw_keystrokes(c, host, m, x, y, scale, accent, style, live, k)
        }
        Body::Inventory => draw_inventory(c, host, m, x, y, scale, accent, style, live, k),
    }
}

/// Called every frame from `gui_render_post`: draws enabled HUD modules and waypoints.
pub fn draw_hud(c: &mut Canvas<'_>, host: &dyn ClientHost, st: &mut State) {
    for r in st.rects.iter_mut() {
        *r = [0.0; 4];
    }
    if !host.playing() {
        return;
    }
    let style = st.style;
    let accent = style.accent;
    let speed = st.speed;
    for i in 0..MODULES.len() {
        let def = &MODULES[i];
        if !def.hud || !st.modules[i].enabled {
            continue;
        }
        let rect = draw_widget(
            c,
            host,
            style,
            accent,
            i,
            def,
            &st.modules[i],
            speed,
            false,
            true,
            1.0,
        );
        st.rects[i] = rect;
    }
    draw_waypoints(c, host, st, true, 1.0);
}

/// Draws the HUD editor: grid, every HUD widget (enabled or not) and the toolbar is drawn by
/// `ui::draw_hud_editor`. Returns nothing; widget rectangles are stored in `st.rects`.
pub fn draw_editor_widgets(c: &mut Canvas<'_>, host: &dyn ClientHost, st: &mut State) {
    let style = st.style;
    let accent = style.accent;
    let speed = st.speed;
    let live = host.playing();
    for r in st.rects.iter_mut() {
        *r = [0.0; 4];
    }
    for i in 0..MODULES.len() {
        let def = &MODULES[i];
        if !def.hud {
            continue;
        }
        let enabled = st.modules[i].enabled;
        let k = if enabled { 1.0 } else { 0.45 };
        let rect = draw_widget(
            c,
            host,
            style,
            accent,
            i,
            def,
            &st.modules[i],
            speed,
            true,
            live,
            k,
        );
        if rect[2] > 0.0 {
            // Subtle dotted outline so disabled widgets are still easy to grab.
            let outline = if enabled {
                argb(46, 0xFFFFFF)
            } else {
                argb(60, 0x9A97AD)
            };
            c.ring([rect[0] - 2.0, rect[1] - 2.0, rect[2] + 4.0, rect[3] + 4.0], 5.0, 1.0, outline);
        }
        st.rects[i] = rect;
    }
    // Selected widget highlight
    if let Some(sel) = st.ui.hud_selected {
        if sel < st.rects.len() {
            let r = st.rects[sel];
            if r[2] > 0.0 {
                let o = [r[0] - 4.0, r[1] - 4.0, r[2] + 8.0, r[3] + 8.0];
                c.ring(o, 6.0, 1.5, argb(255, accent));
                let tag = MODULES[sel].name;
                let tw = c.text_w(tag, 0.85) + 10.0;
                let ty = if o[1] > 22.0 { o[1] - 14.0 } else { o[1] + o[3] + 4.0 };
                c.round([o[0], ty, tw, 12.0], 4.0, argb(240, accent));
                c.text_mid(tag, o[0] + 5.0, ty, 12.0, argb(255, 0x14121D), false, 0.85);
            }
        }
    }
    draw_waypoints(c, host, st, live, 1.0);
}

/// Draws waypoint markers projected into the world view. Only active in-game.
pub fn draw_waypoints(c: &mut Canvas<'_>, host: &dyn ClientHost, st: &State, live: bool, k: f32) {
    if !live || !host.playing() || st.waypoints.is_empty() {
        return;
    }
    let Some(ppos) = player_pos(host) else {
        return;
    };
    let w = c.w;
    let h = c.h;
    for wp in &st.waypoints {
        if !wp.visible {
            continue;
        }
        let Some(ndc) = host.project([wp.x, wp.y + 1.5, wp.z]) else {
            continue;
        };
        if !(ndc[0].is_finite() && ndc[1].is_finite() && ndc[2].is_finite()) {
            continue;
        }
        if ndc[2] < 0.0 || ndc[2] > 1.0 {
            continue;
        }
        let px = (ndc[0] + 1.0) * 0.5 * w;
        let py = (1.0 - ndc[1]) * 0.5 * h;
        // GUI pixels -> virtual canvas units, clamped to the canvas edges.
        let mut vx = (px - c.ox) / c.s;
        let mut vy = (py - c.oy) / c.s;
        let m = 16.0;
        vx = vx.clamp(m, DESIGN_W - m);
        vy = vy.clamp(m, DESIGN_H - m);
        let color = WAYPOINT_COLORS[wp.color % WAYPOINT_COLORS.len()];
        // Diamond marker with dark outline.
        let diamond = |cx: f32, cy: f32, r: f32| -> [[f32; 2]; 4] {
            [[cx, cy - r], [cx + r, cy], [cx, cy + r], [cx - r, cy]]
        };
        let draw_diamond = |c: &mut Canvas<'_>, pts: [[f32; 2]; 4], col: u32| {
            let a = c.p(pts[0][0], pts[0][1]);
            let b = c.p(pts[1][0], pts[1][1]);
            let cc = c.p(pts[2][0], pts[2][1]);
            let d = c.p(pts[3][0], pts[3][1]);
            let v = |p: [f32; 2]| mod_api::GuiVertex { pos: p, argb: col };
            c.draw.triangles(&[[v(a), v(b), v(cc)], [v(a), v(cc), v(d)]]);
        };
        draw_diamond(c, diamond(vx, vy, 6.5), fade(argb(190, 0x0B0A12), k));
        draw_diamond(c, diamond(vx, vy, 4.5), fade(argb(255, color), k));
        // Label below the marker.
        let dx = wp.x - ppos[0];
        let dy = wp.y - ppos[1];
        let dz = wp.z - ppos[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        let label = if wp.name.trim().is_empty() {
            format!("{:.0}m", dist)
        } else {
            format!("{}  {:.0}m", wp.name.trim(), dist)
        };
        let tw = c.text_w(&label, 0.9);
        let mut tx = vx - tw * 0.5 - 4.0;
        tx = tx.clamp(2.0, (DESIGN_W - tw - 10.0).max(2.0));
        let ty = (vy + 8.0).min(DESIGN_H - 14.0);
        c.round([tx, ty, tw + 8.0, 12.0], 4.0, fade(argb(150, 0x0D0B17), k));
        c.text(&label, tx + 4.0, ty + 2.0, fade(argb(255, C_TEXT), k), true, 0.9);
    }
}
