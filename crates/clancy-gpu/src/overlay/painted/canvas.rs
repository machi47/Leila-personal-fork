// Ported from the author's own panel (crates/darner-gpu/src/host/blend.rs, their Darner branch).
//! Our F3 panel as the user drew it: two translucent bars over the picture, Windows'
//! own fonts (Segoe UI, and a narrow Bahnschrift where asked for, smoothed), drawn into a premultiplied RGBA picture on the processor and
//! blended over the swap chain's buffer by a small pixel program (the panel of `hud.rs` used to
//! be copied over the picture, which cannot be translucent).

use std::cell::RefCell;

/// A premultiplied RGBA picture (bytes R, G, B, A).
pub(crate) struct Canvas {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

/// A text's face: Verdana, or one of Windows' own: Bahnschrift semibold and a little narrow
/// (names and headings), Segoe UI (labels), Bahnschrift at its usual width (figures) and semibold
/// (a large figure). One Windows has not got gives way to the next ([`Face::instead`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Face {
    #[default]
    Plain,
    Names,
    Ui,
    Figures,
    Large,
}

impl Face {
    /// The name Windows knows it by, and gives back.
    fn name(self) -> &'static str {
        match self {
            Face::Plain => "Verdana",
            Face::Names => "Bahnschrift SemiBold Condensed",
            Face::Ui => "Segoe UI",
            Face::Figures => "Bahnschrift",
            Face::Large => "Bahnschrift SemiBold",
        }
    }

    /// The face drawn where Windows has not got this one.
    fn instead(self) -> Face {
        match self {
            Face::Plain | Face::Names | Face::Ui => Face::Plain,
            Face::Figures | Face::Large => Face::Ui,
        }
    }

    /// Whether it is one of Bahnschrift's, which has no letters of some scripts (and which
    /// Windows does not fill in from another font, as it does for Segoe UI).
    fn bahnschrift(self) -> bool {
        matches!(self, Face::Names | Face::Figures | Face::Large)
    }
}

/// Horizontal placement of a text: from `x`, or ending at it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Align {
    Left,
    Right,
}

/// How a text is set by [`Canvas::write`]: its face, its size in pixels (the em), its weight, the
/// room added after each letter (a share of the size) and whether each figure takes one width (a
/// live figure keeps its size and place as it changes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Type {
    pub face: Face,
    pub size: f32,
    pub weight: i32,
    pub tracking: f32,
    pub tabular: bool,
}

impl Type {
    /// This type at `k` times its size.
    pub fn at(self, k: f32) -> Type {
        Type { size: self.size * k, ..self }
    }
}

/// A text drawn into coverage: its picture's size, how far the pen moved, how far its baseline is
/// below the picture's top, and one byte a pixel.
struct Drawn {
    w: u32,
    h: u32,
    advance: f32,
    ascent: f32,
    mask: Vec<u8>,
}

/// How much of the pixel whose middle is at `(px, py)` a rectangle `(x, y, w, h)` with corners
/// rounded by `r` covers (0 to 1): from the distance to its edge, so edges are smooth.
pub(crate) fn rounded_cover(px: f32, py: f32, (x, y, w, h): (f32, f32, f32, f32), r: f32) -> f32 {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let qx = (px - (x + w / 2.0)).abs() - (w / 2.0 - r);
    let qy = (py - (y + h / 2.0)).abs() - (h / 2.0 - r);
    // (Off the corners' squares, as most of a box is, the distance is straight to a side.)
    let d = if qx <= 0.0 || qy <= 0.0 { qx.max(qy) - r } else { qx.hypot(qy) - r };
    (0.5 - d).clamp(0.0, 1.0)
}

/// How wide `text` set as `t` is, in pixels (the pen's move).
pub(crate) fn measure(t: Type, text: &str) -> f32 {
    drawn(t, text).map_or(0.0, |d| d.advance)
}

/// `text` set as `t`, drawn by this thread's GDI (kept).
fn drawn(t: Type, text: &str) -> Option<std::rc::Rc<Drawn>> {
    GDI.with(|g| {
        let mut g = g.borrow_mut();
        let g = g.get_or_insert_with(Gdi::new);
        g.choose(t.face);
        if g.face.bahnschrift() && !g.covers(text) {
            g.choose(Face::Ui);
        }
        g.cached(t.size, t.weight, t.tracking * t.size, t.tabular, text)
    })
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Canvas {
        Canvas {
            w,
            h,
            px: vec![0; (w * h * 4) as usize],
        }
    }

    /// `color` at `alpha` over what is there, at one pixel.
    pub fn put(&mut self, x: i32, y: i32, [r, g, b]: [u8; 3], alpha: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || alpha <= 0.0 {
            return;
        }
        let a = alpha.min(1.0);
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        let keep = 1.0 - a;
        let p = &mut self.px[i..i + 4];
        // (Rounded by adding a half: `round` is a call where the processor has no instruction
        // for it.)
        p[0] = (f32::from(r) * a + f32::from(p[0]) * keep + 0.5) as u8;
        p[1] = (f32::from(g) * a + f32::from(p[1]) * keep + 0.5) as u8;
        p[2] = (f32::from(b) * a + f32::from(p[2]) * keep + 0.5) as u8;
        p[3] = (255.0 * a + f32::from(p[3]) * keep + 0.5) as u8;
    }

    /// `text` set as `t` with its baseline at `baseline`, placed from `x` as `align` says, in
    /// `color` at `alpha`; returns its width. No halo: for text on a panel's own ground.
    #[allow(clippy::too_many_arguments)]
    pub fn write(&mut self, x: f32, baseline: f32, t: Type, color: [u8; 3], alpha: f32, align: Align, text: &str) -> f32 {
        let Some(d) = drawn(t, text) else {
            return 0.0;
        };
        let x0 = match align {
            Align::Left => x,
            Align::Right => x - d.advance,
        }
        .round() as i32;
        let y0 = (baseline - d.ascent).round() as i32;
        for yy in 0..d.h {
            for xx in 0..d.w {
                let m = d.mask[(yy * d.w + xx) as usize];
                if m > 0 {
                    self.put(x0 + xx as i32, y0 + yy as i32, color, alpha * f32::from(m) / 255.0);
                }
            }
        }
        d.advance
    }

    /// A rectangle `(x, y, w, h)` with corners rounded by `r`, in `color` at `alpha`, its edges
    /// smoothed.
    pub fn round_rect(&mut self, rect: (f32, f32, f32, f32), r: f32, color: [u8; 3], alpha: f32) {
        let (x, y, w, h) = rect;
        for py in (y.floor() as i32)..((y + h).ceil() as i32) {
            for px in (x.floor() as i32)..((x + w).ceil() as i32) {
                let c = rounded_cover(px as f32 + 0.5, py as f32 + 0.5, rect, r);
                if c > 0.0 {
                    self.put(px, py, color, alpha * c);
                }
            }
        }
    }

    /// The edge of [`Canvas::round_rect`]'s rectangle, `width` pixels inside it.
    pub fn round_ring(&mut self, rect: (f32, f32, f32, f32), r: f32, width: f32, color: [u8; 3], alpha: f32) {
        let (x, y, w, h) = rect;
        let inner = (x + width, y + width, w - 2.0 * width, h - 2.0 * width);
        // Only the band along the edges: inside it nothing is drawn.
        let band = r.max(width) + 2.0;
        for py in (y.floor() as i32)..((y + h).ceil() as i32) {
            let cy = py as f32 + 0.5;
            let edge_row = cy < y + band || cy > y + h - band;
            for px in (x.floor() as i32)..((x + w).ceil() as i32) {
                let cx = px as f32 + 0.5;
                if !edge_row && cx > x + band && cx < x + w - band {
                    continue;
                }
                let c = rounded_cover(cx, cy, rect, r) - rounded_cover(cx, cy, inner, (r - width).max(0.0));
                if c > 0.0 {
                    self.put(px, py, color, alpha * c);
                }
            }
        }
    }

    /// A line through `points`, `width` pixels thick with round ends, each piece in its own
    /// colour (`colours[i]` from `points[i]` to the next) at `alpha`. Where pieces meet, a pixel
    /// takes the piece that covers it most, so the joins are not drawn twice.
    pub fn polyline(&mut self, points: &[(f32, f32)], colours: &[[u8; 3]], width: f32, alpha: f32) {
        if points.len() < 2 {
            return;
        }
        let reach = width / 2.0 + 1.0;
        let x0 = points.iter().map(|p| p.0).fold(f32::MAX, f32::min) - reach;
        let y0 = points.iter().map(|p| p.1).fold(f32::MAX, f32::min) - reach;
        let x1 = points.iter().map(|p| p.0).fold(f32::MIN, f32::max) + reach;
        let y1 = points.iter().map(|p| p.1).fold(f32::MIN, f32::max) + reach;
        let (ox, oy) = (x0.floor().max(0.0) as i32, y0.floor().max(0.0) as i32);
        let (bw, bh) = (
            ((x1.ceil() as i32).min(self.w as i32) - ox).max(0) as usize,
            ((y1.ceil() as i32).min(self.h as i32) - oy).max(0) as usize,
        );
        let mut best = vec![(0.0f32, [0u8; 3]); bw * bh];
        for (i, pair) in points.windows(2).enumerate() {
            let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
            let colour = colours.get(i).copied().unwrap_or([255, 255, 255]);
            let (sx0, sx1) = ((ax.min(bx) - reach).floor() as i32, (ax.max(bx) + reach).ceil() as i32);
            let (sy0, sy1) = ((ay.min(by) - reach).floor() as i32, (ay.max(by) + reach).ceil() as i32);
            let (dx, dy) = (bx - ax, by - ay);
            let long = (dx * dx + dy * dy).max(1e-6);
            for py in sy0.max(oy)..sy1.min(oy + bh as i32) {
                for px in sx0.max(ox)..sx1.min(ox + bw as i32) {
                    let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
                    let t = (((cx - ax) * dx + (cy - ay) * dy) / long).clamp(0.0, 1.0);
                    let d = (cx - ax - t * dx).hypot(cy - ay - t * dy);
                    let c = (width / 2.0 + 0.5 - d).clamp(0.0, 1.0);
                    let at = &mut best[(py - oy) as usize * bw + (px - ox) as usize];
                    if c > at.0 {
                        *at = (c, colour);
                    }
                }
            }
        }
        for (i, &(c, colour)) in best.iter().enumerate() {
            if c > 0.0 {
                self.put(ox + (i % bw) as i32, oy + (i / bw) as i32, colour, alpha * c);
            }
        }
    }
}

fn is_digit(unit: u16) -> bool {
    (u16::from(b'0')..=u16::from(b'9')).contains(&unit)
}

/// Whether a text is laid out digit by digit: Segoe UI's semibold digits differ in width (its
/// regular and bold ones do not). (Not with a surrogate pair, which must not be split.)
fn tabular(weight: i32, wide: &[u16]) -> bool {
    weight == 600
        && wide.iter().any(|&u| is_digit(u))
        && !wide.iter().any(|u| (0xD800..0xE000).contains(u))
}

thread_local! {
    static GDI: RefCell<Option<Gdi>> = const { RefCell::new(None) };
}

/// A memory device context with a 32-bit picture to draw text into, and the fonts made so far.
struct Gdi {
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    bits: *mut u8,
    bitmap: windows_sys::Win32::Graphics::Gdi::HBITMAP,
    bw: u32,
    bh: u32,
    fonts: Vec<((Face, u32, i32), windows_sys::Win32::Graphics::Gdi::HFONT)>,
    /// The face of the texts now, and which of the narrow ones Windows has (each asked once).
    face: Face,
    found: std::collections::HashMap<Face, bool>,
    /// Texts drawn before (labels repeat every picture; numbers often do), by face, size, weight,
    /// room after each letter (quarter pixels), whether figures are tabular, and text.
    cache: std::collections::HashMap<(Face, u32, i32, u32, bool, String), std::rc::Rc<Drawn>>,
}

impl Drop for Gdi {
    /// The painting thread ends with its panel: what it made is given back.
    fn drop(&mut self) {
        use windows_sys::Win32::Graphics::Gdi::{DeleteDC, DeleteObject};
        // SAFETY: our DC, deleted first so that nothing of ours is selected into a live one,
        // then the bitmap and the fonts we made; none is used after.
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
            for &(_, font) in &self.fonts {
                DeleteObject(font);
            }
        }
    }
}

impl Gdi {
    fn new() -> Gdi {
        use windows_sys::Win32::Graphics::Gdi::*;
        let (bw, bh) = (4096u32, 512u32);
        // SAFETY: a memory DC and a DIB section of our own, selected into it for the run.
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = bw as i32;
            bi.bmiHeader.biHeight = -(bh as i32);
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB;
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            SelectObject(dc, bmp);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, 0x00FF_FFFF);
            Gdi {
                dc,
                bits: bits.cast(),
                bitmap: bmp,
                bw,
                bh,
                fonts: Vec::new(),
                face: Face::Plain,
                found: std::collections::HashMap::new(),
                cache: std::collections::HashMap::new(),
            }
        }
    }

    /// The face for the texts from here on: `face` if Windows gives it (it gives another for a
    /// name it has not got, which is asked back), else the one it gives way to.
    fn choose(&mut self, face: Face) {
        use windows_sys::Win32::Graphics::Gdi::GetTextFaceW;
        let mut face = face;
        while face != Face::Plain {
            if !self.found.contains_key(&face) {
                self.face = face;
                self.font(20.0, 400);
                let mut name = [0u16; 64];
                // SAFETY: our DC, with the font just selected; the buffer and its length.
                let n = unsafe { GetTextFaceW(self.dc, name.len() as i32, name.as_mut_ptr()) };
                let got = String::from_utf16_lossy(&name[..(n.max(0) as usize).min(name.len())]);
                self.found
                    .insert(face, got.trim_end_matches('\0') == face.name());
            }
            if self.found.get(&face) == Some(&true) {
                break;
            }
            face = face.instead();
        }
        self.face = face;
    }

    /// Whether the face chosen has a letter for each of `text`'s.
    fn covers(&mut self, text: &str) -> bool {
        use windows_sys::Win32::Graphics::Gdi::{GGI_MARK_NONEXISTING_GLYPHS, GetGlyphIndicesW};
        if text.is_ascii() {
            return true;
        }
        self.font(20.0, 400);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut glyphs = vec![0u16; wide.len()];
        // SAFETY: our DC with a font of ours; the string, its length and room for as many glyphs.
        let n = unsafe {
            GetGlyphIndicesW(self.dc, wide.as_ptr(), wide.len() as i32, glyphs.as_mut_ptr(), GGI_MARK_NONEXISTING_GLYPHS)
        };
        n as usize == wide.len() && !glyphs.contains(&0xFFFF)
    }

    fn font(&mut self, size: f32, weight: i32) {
        use windows_sys::Win32::Graphics::Gdi::*;
        let key = (self.face, size.round() as u32, weight);
        let font = match self.fonts.iter().find(|f| f.0 == key) {
            Some(f) => f.1,
            None => {
                let face: Vec<u16> = self.face.name().encode_utf16().chain([0]).collect();
                // SAFETY: a plain font creation; kept for the run.
                let f = unsafe {
                    CreateFontW(
                        -(key.1 as i32),
                        0,
                        0,
                        0,
                        weight,
                        0,
                        0,
                        0,
                        u32::from(DEFAULT_CHARSET),
                        u32::from(OUT_TT_PRECIS),
                        u32::from(CLIP_DEFAULT_PRECIS),
                        u32::from(ANTIALIASED_QUALITY),
                        u32::from(VARIABLE_PITCH | FF_SWISS),
                        face.as_ptr(),
                    )
                };
                self.fonts.push((key, f));
                f
            }
        };
        // SAFETY: our DC and a font of ours.
        unsafe { SelectObject(self.dc, font) };
    }

    /// How many times as large a text of `size` is drawn before it is brought down: GDI fits
    /// small letters to the pixels, which opened holes in words ("Tem p"); drawn large and
    /// averaged down they keep their shapes. Less for a text too tall for the picture.
    fn times(&self, size: f32) -> u32 {
        (self.bh / (size.round().max(1.0) as u32 * 2)).clamp(1, 4)
    }

    /// Where each character of `wide` goes in the font selected when every digit takes the same
    /// room (a narrower one in its middle), and the whole width: a live figure
    /// keeps its size and place as it changes.
    fn places(&self, wide: &[u16]) -> (Vec<i32>, u32) {
        use windows_sys::Win32::Graphics::Gdi::GetTextExtentPoint32W;
        let width = |unit: u16| {
            let mut sz = windows_sys::Win32::Foundation::SIZE::default();
            // SAFETY: our DC; one character.
            unsafe { GetTextExtentPoint32W(self.dc, &unit, 1, &mut sz) };
            sz.cx.max(0)
        };
        let cell = (u16::from(b'0')..=u16::from(b'9'))
            .map(width)
            .max()
            .unwrap_or(0);
        let mut x = 0;
        let places = wide
            .iter()
            .map(|&unit| {
                let own = width(unit);
                let room = if is_digit(unit) { cell } else { own };
                let at = x + (room - own) / 2;
                x += room;
                at
            })
            .collect();
        (places, x.max(0) as u32)
    }

    /// [`Gdi::draw`], kept: a text drawn before is not drawn again.
    fn cached(
        &mut self,
        size: f32,
        weight: i32,
        extra: f32,
        tabular: bool,
        text: &str,
    ) -> Option<std::rc::Rc<Drawn>> {
        let key = (
            self.face,
            (size * 4.0).round() as u32,
            weight,
            (extra.max(0.0) * 4.0).round() as u32,
            tabular,
            text.to_owned(),
        );
        if let Some(found) = self.cache.get(&key) {
            return Some(found.clone());
        }
        if self.cache.len() > 2000 {
            self.cache.clear();
        }
        let made = std::rc::Rc::new(self.draw(size, weight, extra, tabular, text)?);
        self.cache.insert(key, made.clone());
        Some(made)
    }

    /// The text's coverage, one byte a pixel, `extra` pixels added after each letter, its figures
    /// one width each if `tabular` (Verdana's semibold ones always).
    fn draw(&mut self, size: f32, weight: i32, extra: f32, tabular_asked: bool, text: &str) -> Option<Drawn> {
        use windows_sys::Win32::Graphics::Gdi::*;
        if self.dc.is_null() || self.bits.is_null() || text.is_empty() {
            return None;
        }
        let times = self.times(size);
        self.font(size.round() * times as f32, weight);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut sz = windows_sys::Win32::Foundation::SIZE::default();
        let extra_large = (extra * times as f32).round() as i32;
        // SAFETY: our DC, its DIB's memory (bw x bh x 4 bytes), the string and its length.
        unsafe {
            SetTextCharacterExtra(self.dc, extra_large);
            let mut metrics: TEXTMETRICW = std::mem::zeroed();
            GetTextMetricsW(self.dc, &mut metrics);
            GetTextExtentPoint32W(self.dc, wide.as_ptr(), wide.len() as i32, &mut sz);
            let even = if tabular_asked {
                wide.iter().any(|&u| is_digit(u)) && !wide.iter().any(|u| (0xD800..0xE000).contains(u))
            } else {
                self.face == Face::Plain && tabular(weight, &wide)
            };
            let places = even.then(|| self.places(&wide));
            if let Some((_, total)) = &places {
                sz.cx = *total as i32;
            }
            // The picture's size once brought down (a little room right and under for what
            // reaches past the text's own), and the large one that gives it.
            let (w, h) = (
                ((sz.cx.max(1) as u32).div_ceil(times) + 4).min(self.bw / times),
                ((sz.cy.max(1) as u32).div_ceil(times) + 2).min(self.bh / times),
            );
            let (lw, lh) = (w * times, h * times);
            for row in 0..lh {
                std::ptr::write_bytes(
                    self.bits.add((row * self.bw * 4) as usize),
                    0,
                    (lw * 4) as usize,
                );
            }
            if let Some((places, _)) = &places {
                for (unit, &at) in wide.iter().zip(places) {
                    TextOutW(self.dc, at, 0, unit, 1);
                }
            } else {
                TextOutW(self.dc, 0, 0, wide.as_ptr(), wide.len() as i32);
            }
            GdiFlush();
            SetTextCharacterExtra(self.dc, 0);
            // (The room after the last letter is not the text's.)
            let advance = (sz.cx - extra_large).max(0) as f32 / times as f32;
            let ascent = metrics.tmAscent as f32 / times as f32;
            let mut sum = vec![0u32; (w * h) as usize];
            for row in 0..lh {
                for col in 0..lw {
                    let p = self.bits.add(((row * self.bw + col) * 4) as usize);
                    let cover = (*p).max(*p.add(1)).max(*p.add(2));
                    sum[((row / times) * w + col / times) as usize] += u32::from(cover);
                }
            }
            // (Thin strokes averaged down look faint: lifted a little.)
            let whole = (times * times * 255) as f32;
            let mask = sum
                .iter()
                .map(|&v| ((v as f32 / whole).powf(0.8) * 255.0).round() as u8)
                .collect();
            Some(Drawn { w, h, advance, ascent, mask })
        }
    }
}
