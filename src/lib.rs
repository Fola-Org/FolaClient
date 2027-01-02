//! Fola Client: a soft, glassmorphic utility client for Horizon.
//!
//! The mod is written against the stable Horizon mod API only (no mixins, no engine internals), so
//! the launcher can recompile it for other Horizon builds. It provides toggleable HUD widgets with
//! a drag-and-drop editor, waypoints, profiles, chat and tab-list tweaks, a small companion menu
//! and a link launcher.

mod hud;
mod model;
mod store;
mod theme;
mod ui;

use model::*;
use mod_api::*;
use std::sync::{Mutex, MutexGuard};
use theme::Canvas;

const KEY_TOGGLE: &str = "toggle_menu";
const KEY_EDIT_HUD: &str = "edit_hud";
const KEY_COPY: &str = "copy_coords";

/// The mod's state. Every hook takes `&self`, so mutable state lives behind a mutex.
#[derive(Default)]
struct FolaClient {
    state: Mutex<State>,
}

impl FolaClient {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// GLFW modifier bits a key carries by itself (pressing Right Shift also reports the shift bit).
fn own_modifier_bits(key: &str) -> u32 {
    if key.ends_with(".shift") {
        1
    } else if key.ends_with(".control") {
        2
    } else if key.ends_with(".alt") {
        4
    } else if key.ends_with(".window") {
        8
    } else {
        0
    }
}

fn binding_matches(host: &dyn ClientHost, id: &str, event: &InputKeyEvent<'_>) -> bool {
    let Some((key, mods)) = host.mod_key(MOD_ID, id) else {
        return false;
    };
    let own = own_modifier_bits(&key);
    key == event.key && ((event.modifiers & !own) & 0x0F) == (mods.bits & 0x0F)
}

fn read_binding(host: &dyn ClientHost, id: &str, default_key: &str) -> (String, u32) {
    host.mod_key(MOD_ID, id)
        .map(|(k, m)| (k, m.bits & 0x0F))
        .unwrap_or_else(|| (default_key.to_owned(), 0))
}

/// Mutable runtime work done once per client tick: config load/save, deferred screen closes and
/// key rebinds, Fullbright, the speed meter and the coordinate-copy key.
fn tick(this: &FolaClient, host: &mut dyn ClientHost) {
    let mut st = this.lock();
    let now = host.millis();

    if !st.loaded {
        store::load(host, &mut st);
        st.loaded = true;
    }

    // Deferred set_keybind (the screen input hooks only hold a read-only host).
    if let Some((id, key, mods)) = st.ui.pending_bind.take() {
        let ok = host.set_keybind(MOD_ID, id, &key, mods);
        let label = ui::pretty_binding(&key, mods);
        if ok {
            st.ui.toast(format!("{} is now bound to {}.", keybind_label(id), label), now);
        } else {
            st.ui.toast("That key could not be bound.", now);
        }
    }

    // Deferred close of the Fola screen.
    if st.ui.pending_close {
        st.ui.pending_close = false;
        host.mod_screen_close(MOD_ID);
        st.ui.reset_transient();
    }

    let open_now = host.mod_screen() == Some(MOD_ID);
    if st.was_open && !open_now {
        // The screen was closed by vanilla (Escape) or by us.
        st.ui.reset_transient();
    }
    st.was_open = open_now;

    // Expire the two-step reset confirmation together with its toast.
    if st.ui.confirm_reset && st.ui.toast_text(now).is_none() {
        st.ui.confirm_reset = false;
    }

    // Fullbright mirrors the module toggle, restoring the player's previous setting afterwards.
    let want_fb = st.is_on("fullbright");
    if want_fb && !st.fb_forced {
        let prev = host.fullbright();
        if host.set_fullbright(true) {
            st.fb_prev = prev;
            st.fb_forced = true;
        }
    } else if !want_fb && st.fb_forced {
        let prev = st.fb_prev;
        if host.set_fullbright(prev) {
            st.fb_forced = false;
        }
    }

    // Coordinate copy key.
    if st.is_on("copy_coords") && host.consume_click(MOD_ID, KEY_COPY) {
        if let Some(p) = host.camera_entity().and_then(|e| e.position(host)) {
            let text = format!("{:.1} {:.1} {:.1}", p[0], p[1], p[2]);
            if host.set_clipboard_text(&text) {
                st.ui.toast(format!("Copied coordinates: {}", text), now);
            }
        }
    }

    // Horizontal speed meter.
    let pos = if host.playing() {
        host.camera_entity().and_then(|e| e.position(host))
    } else {
        None
    };
    match pos {
        Some(p) => {
            if let Some((last, then)) = st.last_pos {
                let dt = now.saturating_sub(then) as f64 / 1000.0;
                if dt > 0.02 && dt < 1.5 {
                    let dx = p[0] - last[0];
                    let dz = p[2] - last[2];
                    let inst = ((dx * dx + dz * dz).sqrt() / dt) as f32;
                    if inst.is_finite() && inst < 80.0 {
                        st.speed = st.speed * 0.5 + inst * 0.5;
                    } else if inst >= 80.0 {
                        // Teleport or respawn: do not spike the meter.
                        st.speed = 0.0;
                    }
                }
                st.last_pos = Some((p, now));
            } else {
                st.last_pos = Some((p, now));
            }
        }
        None => {
            st.last_pos = None;
            st.speed = 0.0;
        }
    }

    if st.dirty && store::save(host, &st) {
        st.dirty = false;
    }
}

fn keybind_label(id: &str) -> &'static str {
    match id {
        KEY_TOGGLE => "Toggle menu",
        KEY_EDIT_HUD => "HUD editor",
        KEY_COPY => "Copy coordinates",
        _ => "Key",
    }
}

#[mod_api::horizon_mod]
impl Hooks for FolaClient {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        r.register_key_mapping(
            KeyRegistration::new(KEY_TOGGLE, "key.keyboard.right.shift")
                .label("key.folaclient.toggle")
                .category("key.categories.folaclient"),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_EDIT_HUD, "key.keyboard.right.control")
                .label("key.folaclient.edit_hud")
                .category("key.categories.folaclient"),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_COPY, "key.keyboard.z")
                .label("key.folaclient.copy_coords")
                .category("key.categories.folaclient"),
        );
    }

    /// Global keys pressed while no screen is open: open the menu or the HUD editor.
    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action != KeyAction::Press {
            return;
        }
        if host.current_screen().is_some() || !host.playing() {
            return;
        }
        let edit = binding_matches(host, KEY_EDIT_HUD, event);
        let toggle = binding_matches(host, KEY_TOGGLE, event);
        if !edit && !toggle {
            return;
        }
        {
            let mut st = self.lock();
            st.ui.reset_transient();
            st.ui.page = if edit { Page::HudEditor } else { Page::Modules };
        }
        host.mod_screen_open(MOD_ID);
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        tick(self, host);
    }

    /// In-game HUD widgets and waypoint markers.
    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut GuiRenderPostEvent<'_>) {
        if event.gui_hidden || !host.playing() {
            return;
        }
        if host.mod_screen() == Some(MOD_ID) {
            return;
        }
        let mut st = self.lock();
        if !st.loaded {
            return;
        }
        let mouse = host.cursor();
        let mut c = Canvas::new(&mut *event.batch, mouse);
        hud::draw_hud(&mut c, host, &mut st);
    }

    /// The Fola Client menu.
    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() != Some(MOD_ID) {
            return;
        }
        let blur = {
            let st = self.lock();
            st.is_on("menu_blur")
        };
        if blur {
            event.draw.blur_behind();
        }
        let mouse = host.cursor();
        let mut st = self.lock();
        let mut c = Canvas::new(&mut *event.draw, mouse);
        ui::draw(&mut c, host, &mut st);
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        let mouse_px = host.cursor();
        let now = host.millis();
        let button = event.button;
        let mut st = self.lock();
        let mv = ui::view_mouse(&st, mouse_px);

        // Rebind capture accepts mouse buttons too.
        if let Some(id) = st.ui.capturing {
            let key = match button {
                0 => "key.mouse.left",
                1 => "key.mouse.right",
                2 => "key.mouse.middle",
                _ => return Flow::Cancel,
            };
            let mods = event.modifiers & 0x0F;
            st.ui.pending_bind = Some((id, key.to_owned(), mods));
            st.ui.capturing = None;
            return Flow::Cancel;
        }

        if button == 1 {
            // Right click: leave the focused field, or deselect in the editor.
            st.ui.focus = None;
            if st.ui.page == Page::HudEditor {
                st.ui.hud_selected = None;
                st.ui.hud_drag = None;
            }
            return Flow::Cancel;
        }
        if button != 0 {
            return Flow::Cancel;
        }

        if let Some(action) = ui::hit_test(&st, mv) {
            ui::activate(&mut st, host, action, mv, now);
            return Flow::Cancel;
        }

        if st.ui.page == Page::HudEditor {
            if let Some(i) = ui::editor_widget_at(&st, mv) {
                st.ui.hud_selected = Some(i);
                let m = &st.modules[i];
                st.ui.hud_off = [mv[0] - m.x, mv[1] - m.y];
                st.ui.hud_drag = Some(i);
            } else {
                st.ui.hud_selected = None;
            }
        }
        Flow::Cancel
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        let _ = event;
        let mut st = self.lock();
        let was_dragging = st.ui.drag.take().is_some();
        if st.ui.hud_drag.take().is_some() || was_dragging {
            st.dirty = true;
        }
        Flow::Cancel
    }

    /// Slider drags and HUD widget drags.
    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        _event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        let mouse_px = host.cursor();
        let mut st = self.lock();
        let mv = ui::view_mouse(&st, mouse_px);

        if let Some(Drag::Slider(id)) = st.ui.drag {
            ui::apply_slider(&mut st, id, mv[0]);
        }

        if let Some(i) = st.ui.hud_drag {
            if i >= MODULES.len() || !MODULES[i].hud {
                st.ui.hud_drag = None;
                return Flow::Cancel;
            }
            let off = st.ui.hud_off;
            let rect = st.rects[i];
            let w = rect[2].max(12.0);
            let h = rect[3].max(12.0);
            let mut nx = mv[0] - off[0];
            let mut ny = mv[1] - off[1];
            if st.ui.hud_snap {
                nx = (nx / 5.0).round() * 5.0;
                ny = (ny / 5.0).round() * 5.0;
                let edge = 6.0;
                if nx <= edge {
                    nx = 0.0;
                } else if nx + w >= DESIGN_W - edge {
                    nx = DESIGN_W - w;
                }
                if ny <= edge {
                    ny = 0.0;
                } else if ny + h >= DESIGN_H - edge {
                    ny = DESIGN_H - h;
                }
            }
            nx = nx.clamp(0.0, (DESIGN_W - w).max(0.0));
            ny = ny.clamp(0.0, (DESIGN_H - h).max(0.0));
            st.modules[i].x = nx;
            st.modules[i].y = ny;
            st.dirty = true;
        }
        Flow::Cancel
    }

    /// Mouse wheel: scroll lists, or resize the selected HUD widget.
    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        let mouse_px = host.cursor();
        let dy = event.scroll[1];
        let mut st = self.lock();
        let mv = ui::view_mouse(&st, mouse_px);
        if st.ui.detail.is_some() {
            return Flow::Cancel;
        }
        match st.ui.page {
            Page::Modules => {
                st.ui.scroll = (st.ui.scroll - dy as f32 * 28.0).clamp(0.0, st.max_scroll[0]);
            }
            Page::Waypoints | Page::Profiles => {
                st.ui.list_scroll =
                    (st.ui.list_scroll - dy as f32 * 28.0).clamp(0.0, st.max_scroll[1]);
            }
            Page::HudEditor => {
                let target = st.ui.hud_selected.or_else(|| ui::editor_widget_at(&st, mv));
                if let Some(i) = target {
                    st.ui.hud_selected = Some(i);
                    if dy != 0.0 {
                        ui::nudge_scale(&mut st, i, dy.signum() as f32);
                    }
                }
            }
            _ => {}
        }
        Flow::Cancel
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        let key = event.key;
        let mods = event.modifiers;
        let now = host.millis();
        let mut st = self.lock();

        // 1. Capturing a new key binding.
        if let Some(id) = st.ui.capturing {
            if key == "key.keyboard.escape" {
                st.ui.capturing = None;
                st.ui.toast("Key binding unchanged.", now);
                return Flow::Cancel;
            }
            let (k, m) = ui::binding_from_key(key, mods);
            st.ui.pending_bind = Some((id, k, m));
            st.ui.capturing = None;
            return Flow::Cancel;
        }

        // 2. The menu's own toggle key closes the menu again.
        if st.ui.focus.is_none() && st.ui.detail.is_none() {
            let (toggle_key, toggle_mods) = read_binding(host, KEY_TOGGLE, "key.keyboard.right.shift");
            if key == toggle_key {
                let own = own_modifier_bits(key);
                if ((mods & !own) & 0x0F) == toggle_mods {
                    st.ui.pending_close = true;
                    return Flow::Cancel;
                }
            }
        }

        // 3. Escape inside the module dialog closes just the dialog.
        if key == "key.keyboard.escape" {
            if st.ui.detail.is_some() {
                st.ui.detail = None;
                st.ui.focus = None;
                return Flow::Cancel;
            }
            if st.ui.focus.is_some() {
                st.ui.focus = None;
                return Flow::Cancel;
            }
            if st.ui.page == Page::HudEditor && st.ui.hud_selected.is_some() {
                st.ui.hud_selected = None;
                st.ui.hud_drag = None;
                return Flow::Cancel;
            }
            // Nothing transient left: let vanilla's Escape close the screen. The tick notices
            // and resets transient UI state.
            return Flow::Continue;
        }

        if key == "key.keyboard.backspace" {
            if ui::backspace_field(&mut st) {
                return Flow::Cancel;
            }
        }

        if key == "key.keyboard.v" && (mods & 2) != 0 && st.ui.focus.is_some() {
            if let Some(text) = host.clipboard_text() {
                ui::paste_into_field(&mut st, &text);
            }
            return Flow::Cancel;
        }

        if key == "key.keyboard.enter" || key == "key.keyboard.keypad.enter" {
            if ui::enter_field(&mut st, host, now) {
                return Flow::Cancel;
            }
        }

        // 4. HUD editor keyboard nudging: arrows move the selected widget, minus/equals resize it.
        if st.ui.page == Page::HudEditor && st.ui.focus.is_none() {
            if let Some(i) = st.ui.hud_selected {
                let step = if mods & 1 != 0 { 5.0 } else { 1.0 };
                let rect = st.rects[i];
                let w = rect[2].max(12.0);
                let h = rect[3].max(12.0);
                let mut handled = true;
                match key {
                    "key.keyboard.left" => st.modules[i].x -= step,
                    "key.keyboard.right" => st.modules[i].x += step,
                    "key.keyboard.up" => st.modules[i].y -= step,
                    "key.keyboard.down" => st.modules[i].y += step,
                    "key.keyboard.minus" | "key.keyboard.left.bracket" => {
                        ui::nudge_scale(&mut st, i, -1.0);
                    }
                    "key.keyboard.equal" | "key.keyboard.right.bracket" => {
                        ui::nudge_scale(&mut st, i, 1.0);
                    }
                    _ => handled = false,
                }
                if handled {
                    st.modules[i].x = st.modules[i].x.clamp(0.0, (DESIGN_W - w).max(0.0));
                    st.modules[i].y = st.modules[i].y.clamp(0.0, (DESIGN_H - h).max(0.0));
                    st.dirty = true;
                    return Flow::Cancel;
                }
            }
        }

        // Keep Tab from doing anything odd while editing a field.
        if key == "key.keyboard.tab" && st.ui.focus.is_some() {
            return Flow::Cancel;
        }

        Flow::Continue
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        let c = event.c;
        let mods = event.modifiers;
        let mut st = self.lock();
        if st.ui.focus.is_some() && (mods & 2) == 0 && (mods & 4) == 0 {
            ui::type_char(&mut st, c);
        }
        Flow::Cancel
    }

    /// Outgoing chat: prepend the configured prefix (never to commands).
    fn client_chat(&self, host: &mut dyn ClientHost, event: &mut ClientChatEvent<'_>) -> Flow {
        let mut st = self.lock();
        if !st.loaded {
            store::load(host, &mut st);
            st.loaded = true;
        }
        if !st.is_on("chat_prefix") {
            return Flow::Continue;
        }
        let base = event.message.clone();
        if base.trim().is_empty() || base.starts_with('/') {
            return Flow::Continue;
        }
        let Some(idx) = State::index_of("chat_prefix") else {
            return Flow::Continue;
        };
        let prefix = st.modules[idx].text("prefix").to_owned();
        if prefix.is_empty() {
            return Flow::Continue;
        }
        *event.message = format!("{}{}", prefix, base);
        let _ = event.player_uuid;
        let _ = event.player_id;
        let _ = event.original_message;
        Flow::Continue
    }

    /// Asked at startup for the chat history size; reads the saved file because the in-memory
    /// state may not be loaded yet.
    fn chat_history_capacity(&self, host: &dyn ClientHost, event: &mut ChatHistoryCapacityEvent) -> Option<u32> {
        let st = self.lock();
        let (on, choice) = if st.loaded {
            let idx = State::index_of("longer_chat")?;
            (st.modules[idx].enabled, st.modules[idx].opt("capacity"))
        } else {
            (
                store::peek_enabled(host, "longer_chat"),
                store::peek_opt(host, "longer_chat", "capacity", 1),
            )
        };
        if !on {
            return None;
        }
        let idx = choice.clamp(0, LONGER_CHAT_CAPACITIES.len() as i32 - 1) as usize;
        let cap = LONGER_CHAT_CAPACITIES[idx];
        Some(cap.max(event.vanilla))
    }

    /// Widen the tab list's latency column when Wide Tab Ping is enabled.
    fn tab_list_latency_width(&self, _host: &dyn ClientHost, event: &mut TabListLatencyWidthEvent) {
        let st = self.lock();
        let Some(idx) = State::index_of("wide_ping") else {
            return;
        };
        if !st.modules[idx].enabled {
            return;
        }
        let choice = st.modules[idx].opt("width").clamp(0, WIDE_PING_WIDTHS.len() as i32 - 1) as usize;
        let w = WIDE_PING_WIDTHS[choice];
        if w > event.width {
            event.width = w;
        }
    }
}
