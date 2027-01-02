//! Drawing helpers for Fola Client: a virtual 640x360 design canvas mapped onto the real GUI
//! size, plus rounded rectangles, soft shadows, pills, switches and text fitting.

use crate::model::{DESIGN_H, DESIGN_W};
use mod_api::{DrawContext, GuiVertex};
use std::f32::consts::PI;

// ----- colour helpers (colors are 0xAARRGGBB everywhere in this crate) -----

/// Builds an ARGB colour from an `0xRRGGBB` triple and an alpha byte.
pub const fn argb(a: u32, rgb: u32) -> u32 {
    ((a & 0xFF) << 24) | (rgb & 0x00FF_FF_FF)
}

/// Linear blend of two `0xRRGGBB` colours.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |shift: u32| -> u32 {
        let ca = ((a >> shift) & 0xFF) as f32;
        let cb = ((b >> shift) & 0xFF) as f32;
        ((ca + (cb - ca) * t).round() as u32) & 0xFF
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

// ----- palette -----

pub const C_TEXT: u32 = 0xF3F1FA;
pub const C_SUBTEXT: u32 = 0xB9B5CC;
pub const C_MUTED: u32 = 0x8B879E;
pub const C_DIM: u32 = 0x615E76;

/// Window panel background (`0xRRGGBB`).
pub const PANEL_RGB: u32 = 0x131120;
pub const SIDEBAR_RGB: u32 = 0x1B1830;
pub const CARD_RGB: u32 = 0x1E1B33;
pub const CARD_HOVER_RGB: u32 = 0x272342;
pub const FIELD_RGB: u32 = 0x0F0D1A;

pub fn panel_bg(opacity: f32) -> u32 {
    let a = (226.0 * opacity.clamp(0.55, 1.0)).round() as u32;
    argb(a, PANEL_RGB)
}

pub fn sidebar_bg(opacity: f32) -> u32 {
    let a = (238.0 * opacity.clamp(0.55, 1.0)).round() as u32;
    argb(a, SIDEBAR_RGB)
}

pub fn card_bg(opacity: f32) -> u32 {
    let a = (235.0 * opacity.clamp(0.55, 1.0)).round() as u32;
    argb(a, CARD_RGB)
}

pub fn field_bg() -> u32 {
    argb(235, FIELD_RGB)
}

// ----- canvas -----

/// A drawing surface in virtual 640x360 coordinates.
pub struct Canvas<'a> {
    pub draw: &'a mut dyn DrawContext,
    /// Real GUI size in GUI pixels.
    pub w: f32,
    pub h: f32,
    /// Virtual-to-GUI scale factor.
    pub s: f32,
    /// GUI pixel offset of the virtual origin.
    pub ox: f32,
    pub oy: f32,
    /// Mouse position in virtual coordinates.
    pub mx: f32,
    pub my: f32,
}

impl<'a> Canvas<'a> {
    pub fn new(draw: &'a mut dyn DrawContext, mouse_px: [f32; 2]) -> Self {
        let [w, h] = draw.size();
        let s = (w / DESIGN_W).min(h / DESIGN_H).max(0.01);
        let ox = (w - DESIGN_W * s) * 0.5;
        let oy = (h - DESIGN_H * s) * 0.5;
        let mx = (mouse_px[0] - ox) / s;
        let my = (mouse_px[1] - oy) / s;
        Self {
            draw,
            w,
            h,
            s,
            ox,
            oy,
            mx,
            my,
        }
    }

    #[inline]
    pub fn p(&self, x: f32, y: f32) -> [f32; 2] {
        [self.ox + x * self.s, self.oy + y * self.s]
    }

    #[inline]
    pub fn r(&self, r: [f32; 4]) -> [f32; 4] {
        [
            self.ox + r[0] * self.s,
            self.oy + r[1] * self.s,
            r[2] * self.s,
            r[3] * self.s,
        ]
    }

    /// Whether the virtual mouse is inside `r`.
    pub fn hover(&self, r: [f32; 4]) -> bool {
        self.mx >= r[0] && self.my >= r[1] && self.mx < r[0] + r[2] && self.my < r[1] + r[3]
    }

    /// Covers the whole real GUI (ignoring the virtual canvas bounds) with `argb`.
    pub fn fill_screen(&mut self, argb: u32) {
        self.draw.fill([0.0, 0.0, self.w, self.h], argb);
    }

    pub fn fill(&mut self, r: [f32; 4], argb: u32) {
        if r[2] <= 0.0 || r[3] <= 0.0 || (argb >> 24) == 0 {
            return;
        }
        let p = self.r(r);
        self.draw.fill(p, argb);
    }

    pub fn fill_gradient(&mut self, r: [f32; 4], top: u32, bottom: u32) {
        if r[2] <= 0.0 || r[3] <= 0.0 {
            return;
        }
        let p = self.r(r);
        self.draw.fill_gradient(p, top, bottom);
    }

    /// Rounded rectangle fill with triangular corners.
    pub fn round(&mut self, r: [f32; 4], radius: f32, color: u32) {
        let [x, y, w, h] = r;
        if w <= 0.0 || h <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let rad = radius.min(w * 0.5).min(h * 0.5).max(0.0);
        if rad < 0.5 {
            self.fill(r, color);
            return;
        }
        let s = self.s;
        let gx = self.ox + x * s;
        let gy = self.oy + y * s;
        let gw = w * s;
        let gh = h * s;
        let gr = rad * s;
        self.draw.fill([gx + gr, gy, gw - 2.0 * gr, gh], color);
        self.draw.fill([gx, gy + gr, gr, gh - 2.0 * gr], color);
        self.draw.fill([gx + gw - gr, gy + gr, gr, gh - 2.0 * gr], color);
        self.draw.triangles(&corner_fans(gx, gy, gw, gh, gr, color));
    }

    /// A filled circle of radius `rad` centred at `(cx, cy)`.
    pub fn circle(&mut self, cx: f32, cy: f32, rad: f32, color: u32) {
        self.round([cx - rad, cy - rad, rad * 2.0, rad * 2.0], rad, color);
    }

    /// A rounded ring: `color` on the outline of width `t`, nothing inside.
    pub fn ring(&mut self, r: [f32; 4], radius: f32, t: f32, color: u32) {
        if r[2] <= 0.0 || r[3] <= 0.0 || t <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let rad = radius.min(r[2] * 0.5).min(r[3] * 0.5).max(0.0);
        if rad < 0.5 {
            // Thin rectangular frame.
            self.fill([r[0], r[1], r[2], t], color);
            self.fill([r[0], r[1] + r[3] - t, r[2], t], color);
            self.fill([r[0], r[1] + t, t, r[3] - 2.0 * t], color);
            self.fill([r[0] + r[2] - t, r[1] + t, t, r[3] - 2.0 * t], color);
            return;
        }
        let s = self.s;
        let gx = self.ox + r[0] * s;
        let gy = self.oy + r[1] * s;
        let gw = r[2] * s;
        let gh = r[3] * s;
        let gr = rad * s;
        let gt = t * s;
        let gcolor = color;
        // Straight edges.
        self.draw.fill([gx + gr, gy, gw - 2.0 * gr, gt], gcolor);
        self.draw.fill([gx + gr, gy + gh - gt, gw - 2.0 * gr, gt], gcolor);
        self.draw.fill([gx, gy + gr, gt, gh - 2.0 * gr], gcolor);
        self.draw.fill([gx + gw - gt, gy + gr, gt, gh - 2.0 * gr], gcolor);
        // Corner arcs: quads between the outer and inner arc of each corner.
        let mut tris: Vec<[GuiVertex; 3]> = Vec::with_capacity(4 * 6 * 6 * 2);
        let corners = [
            (gx + gr, gy + gr, PI, PI * 1.5),
            (gx + gw - gr, gy + gr, PI * 1.5, PI * 2.0),
            (gx + gw - gr, gy + gh - gr, 0.0, PI * 0.5),
            (gx + gr, gy + gh - gr, PI * 0.5, PI),
        ];
        let segs = 6;
        for (cx, cy, a0, a1) in corners {
            let ro = gr;
            let ri = (gr - gt).max(0.0);
            for i in 0..segs {
                let t0 = a0 + (a1 - a0) * (i as f32 / segs as f32);
                let t1 = a0 + (a1 - a0) * ((i + 1) as f32 / segs as f32);
                let o0 = [cx + ro * t0.cos(), cy + ro * t0.sin()];
                let o1 = [cx + ro * t1.cos(), cy + ro * t1.sin()];
                let i0 = [cx + ri * t0.cos(), cy + ri * t0.sin()];
                let i1 = [cx + ri * t1.cos(), cy + ri * t1.sin()];
                let v = |p: [f32; 2]| GuiVertex {
                    pos: p,
                    argb: gcolor,
                };
                tris.push([v(o0), v(o1), v(i1)]);
                tris.push([v(o0), v(i1), v(i0)]);
            }
        }
        self.draw.triangles(&tris);
    }

    /// A soft drop shadow behind a rounded panel.
    pub fn shadow(&mut self, r: [f32; 4], radius: f32) {
        for (grow, dy, a) in [(7.0, 6.0, 9u32), (4.0, 5.0, 14), (2.0, 4.0, 20)] {
            let g = [r[0] - grow, r[1] - grow + dy, r[2] + grow * 2.0, r[3] + grow * 2.0];
            self.round(g, radius + grow, argb(a, 0x05040C));
        }
    }

    // ----- text -----

    /// Width of `text` in virtual units at the given virtual text scale.
    pub fn text_w(&self, text: &str, scale: f32) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        self.draw.text_width(text) / self.s * scale
    }

    /// Draws text with its top-left corner at `(x, y)` in virtual units.
    pub fn text(&mut self, text: &str, x: f32, y: f32, color: u32, shadow: bool, scale: f32) {
        if text.is_empty() || (color >> 24) == 0 {
            return;
        }
        let p = self.p(x, y);
        let gs = (self.s * scale).max(0.05);
        self.draw.text_scaled(text, p, color, shadow, gs);
    }

    /// Draws `text` horizontally centred inside `[x, x + w]`, vertically centred in `[y, y + h]`.
    pub fn text_center(
        &mut self,
        text: &str,
        cx: f32,
        y: f32,
        color: u32,
        shadow: bool,
        scale: f32,
    ) {
        let w = self.text_w(text, scale);
        self.text(text, cx - w * 0.5, y, color, shadow, scale);
    }

    /// Draws text vertically centred in the row `[y, y + h]`.
    pub fn text_mid(&mut self, text: &str, x: f32, y: f32, h: f32, color: u32, shadow: bool, scale: f32) {
        self.text(text, x, y + (h - 8.0 * scale) * 0.5, color, shadow, scale);
    }

    /// Draws text centred both ways inside `r`.
    pub fn text_in(&mut self, text: &str, r: [f32; 4], color: u32, shadow: bool, scale: f32) {
        let w = self.text_w(text, scale);
        let x = r[0] + (r[2] - w) * 0.5;
        let y = r[1] + (r[3] - 8.0 * scale) * 0.5;
        self.text(text, x, y, color, shadow, scale);
    }

    /// Shortens `text` with a trailing `..` so it fits in `max_w` virtual units.
    pub fn fit(&self, text: &str, max_w: f32, scale: f32) -> String {
        if self.text_w(text, scale) <= max_w {
            return text.to_owned();
        }
        let ell = "..";
        let ew = self.text_w(ell, scale);
        if ew >= max_w {
            return String::new();
        }
        let chars: Vec<char> = text.chars().collect();
        let mut lo = 0usize;
        let mut hi = chars.len();
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            let prefix: String = chars[..mid].iter().collect();
            if self.text_w(&prefix, scale) + ew <= max_w {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let mut out: String = chars[..lo].iter().collect();
        out.push_str(ell);
        out
    }

    /// Draws `text` shortened to fit `max_w`, returning what was drawn.
    pub fn text_fit(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        max_w: f32,
        color: u32,
        shadow: bool,
        scale: f32,
    ) -> String {
        let fitted = self.fit(text, max_w, scale);
        self.text(&fitted, x, y, color, shadow, scale);
        fitted
    }

    // ----- controls -----

    /// A pill (fully rounded) with optional border.
    pub fn pill(&mut self, r: [f32; 4], fill: u32, border: Option<u32>) {
        let radius = r[3] * 0.5;
        self.round(r, radius, fill);
        if let Some(b) = border {
            self.ring(r, radius, 1.0, b);
        }
    }

    /// A compact toggle switch inside `r` (the caller sizes it, typically 28x14).
    pub fn switch(&mut self, r: [f32; 4], on: bool, accent: u32, opacity: f32) {
        let h = r[3];
        let rad = h * 0.5;
        let track = if on {
            argb(235, accent)
        } else {
            argb(120, 0x3A3650)
        };
        self.round(r, rad, track);
        if !on {
            self.ring(r, rad, 1.0, argb(70, 0xFFFFFF));
        }
        let knob = h - 4.0;
        let kx = if on { r[0] + r[2] - knob - 2.0 } else { r[0] + 2.0 };
        let ky = r[1] + 2.0;
        let _ = opacity;
        self.round([kx, ky, knob, knob], knob * 0.5, argb(255, 0xFFFFFF));
    }
}

/// Triangles covering the four rounded corners of a GUI-pixel rectangle.
fn corner_fans(gx: f32, gy: f32, gw: f32, gh: f32, gr: f32, color: u32) -> Vec<[GuiVertex; 3]> {
    let corners = [
        (gx + gr, gy + gr, PI, PI * 1.5),
        (gx + gw - gr, gy + gr, PI * 1.5, PI * 2.0),
        (gx + gw - gr, gy + gh - gr, 0.0, PI * 0.5),
        (gx + gr, gy + gh - gr, PI * 0.5, PI),
    ];
    let segs = 6;
    let mut tris = Vec::with_capacity(4 * segs);
    let v = |p: [f32; 2]| GuiVertex { pos: p, argb: color };
    for (cx, cy, a0, a1) in corners {
        for i in 0..segs {
            let t0 = a0 + (a1 - a0) * (i as f32 / segs as f32);
            let t1 = a0 + (a1 - a0) * ((i + 1) as f32 / segs as f32);
            let p0 = [cx + gr * t0.cos(), cy + gr * t0.sin()];
            let p1 = [cx + gr * t1.cos(), cy + gr * t1.sin()];
            tris.push([v([cx, cy]), v(p0), v(p1)]);
        }
    }
    tris
}
