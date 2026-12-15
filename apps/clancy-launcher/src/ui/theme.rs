//! The launcher's look: its colours, fonts and style, and the window's icon.

use std::sync::Arc;

use eframe::egui::{self, CornerRadius, FontFamily, FontId, Stroke, vec2};

pub(super) mod ui_colors {
    //! The brand kit's palette: charcoal and panel greys, paper for text, muted grey for what
    //! is secondary, signal red for what acts (deep red pressed).
    use eframe::egui::Color32;
    pub const BASE: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0C);
    pub const PAGE: Color32 = Color32::from_rgb(0x15, 0x14, 0x16);
    pub const CARD: Color32 = Color32::from_rgb(0x17, 0x17, 0x19);
    pub const CARD_LINE: Color32 = Color32::from_rgb(0x26, 0x26, 0x2A);
    pub const FIELD: Color32 = Color32::from_rgb(0x20, 0x1F, 0x22);
    pub const FIELD_HOVER: Color32 = Color32::from_rgb(0x2A, 0x29, 0x2D);
    pub const FIELD_DOWN: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x1F);
    pub const FIELD_LINE: Color32 = Color32::from_rgb(0x3A, 0x3A, 0x3F);
    pub const FIELD_OFF: Color32 = Color32::from_rgb(0x1D, 0x1D, 0x20);
    pub const TEXT: Color32 = Color32::from_rgb(0xE8, 0xE1, 0xD6);
    pub const SUB: Color32 = Color32::from_rgb(0xA3, 0x9E, 0x97);
    pub const DIM: Color32 = Color32::from_rgb(0x77, 0x74, 0x77);
    pub const WHITE: Color32 = Color32::from_rgb(0xFF, 0xFA, 0xF2);
    pub const LINE: Color32 = Color32::from_rgb(0x24, 0x23, 0x26);
    pub const ACCENT: Color32 = Color32::from_rgb(0xE1, 0x26, 0x2F);
    pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xEE, 0x3F, 0x48);
    pub const ACCENT_DOWN: Color32 = Color32::from_rgb(0x9F, 0x17, 0x20);
    pub const OFF: Color32 = Color32::from_rgb(0x3A, 0x38, 0x3A);
    pub const FOCUS: Color32 = Color32::from_rgb(0xF0, 0x5A, 0x62);
    pub const GOOD: Color32 = Color32::from_rgb(102, 187, 106);
    pub const WARN: Color32 = Color32::from_rgb(230, 184, 0);
    pub const BAD: Color32 = Color32::from_rgb(0xE1, 0x26, 0x2F);
    pub const NAV_HOVER: Color32 = Color32::from_rgb(0x16, 0x16, 0x18);
    pub const NAV_SEL: Color32 = Color32::from_rgb(0x1E, 0x1D, 0x20);
    pub const NAV_TEXT: Color32 = Color32::from_rgb(0xBD, 0xB6, 0xAC);
    pub const BANNER_TEXT: Color32 = Color32::from_rgb(0xD8, 0xD1, 0xC6);
}
pub(super) use ui_colors as c;

/// Point sizes of `launcher.ps1` as pixels at 96 DPI (egui scales by the screen's own).
pub(super) fn pt(points: f32) -> f32 {
    points * 96.0 / 72.0
}
pub(super) fn body() -> FontId {
    FontId::new(pt(10.5), FontFamily::Proportional)
}
pub(super) fn title_font() -> FontId {
    FontId::new(pt(11.0), FontFamily::Name("semibold".into()))
}
pub(super) fn desc() -> FontId {
    FontId::new(pt(9.75), FontFamily::Proportional)
}
pub(super) fn small() -> FontId {
    FontId::new(pt(9.0), FontFamily::Name("medium".into()))
}
pub(super) fn strong() -> FontId {
    FontId::new(pt(10.0), FontFamily::Name("semibold".into()))
}
pub(super) fn cond(points: f32) -> FontId {
    FontId::new(pt(points), FontFamily::Name("cond".into()))
}
pub(super) fn head_font(points: f32) -> FontId {
    FontId::new(pt(points), FontFamily::Name("head".into()))
}
pub(super) fn icon(points: f32) -> FontId {
    FontId::new(pt(points), FontFamily::Name("icons".into()))
}


/// The system fonts the launcher draws with (Segoe UI, Bahnschrift, Segoe's icons), egui's own
/// where one is missing; with `cjk`, Windows' Chinese fonts (Microsoft YaHei, JhengHei) behind
/// them, for the Chinese texts (Segoe UI has no Han characters). Loaded only then: 20 MB and more.
pub fn fonts(ctx: &egui::Context, cjk: bool) {
    let mut defs = egui::FontDefinitions::default();
    let dir = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    // Barlow (SIL Open Font License, assets/fonts/OFL.txt), in the launcher itself; Segoe UI
    // behind it for what Barlow has no letters for (Cyrillic, some symbols).
    for (name, bytes) in [
        ("barlow", &include_bytes!("../../assets/fonts/Barlow-Regular.ttf")[..]),
        ("barlow-medium", &include_bytes!("../../assets/fonts/Barlow-Medium.ttf")[..]),
        ("barlow-semibold", &include_bytes!("../../assets/fonts/Barlow-SemiBold.ttf")[..]),
        ("barlow-bold", &include_bytes!("../../assets/fonts/Barlow-Bold.ttf")[..]),
    ] {
        defs.font_data.insert(name.to_owned(), Arc::new(egui::FontData::from_static(bytes)));
    }
    let mut load = |name: &str, files: &[&str]| -> bool {
        for f in files {
            if let Ok(bytes) = std::fs::read(dir.join(f)) {
                defs.font_data.insert(name.to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
                return true;
            }
        }
        false
    };
    let ui = load("segoe", &["segoeui.ttf"]);
    let semi = load("segoe-semibold", &["seguisb.ttf"]);
    let icons = load("icons", &["SegoeIcons.ttf", "segmdl2.ttf"]);
    let mut fallback: Vec<String> = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if ui {
        fallback.insert(0, "segoe".to_owned());
    }
    if cjk {
        for (name, files) in [("jhenghei", ["msjh.ttc", "msjh.ttf"]), ("yahei", ["msyh.ttc", "msyh.ttf"])] {
            if load(name, &files) {
                fallback.insert(0, name.to_owned());
            }
        }
    }
    let with = |first: &[&str]| -> Vec<String> { first.iter().map(|s| (*s).to_owned()).chain(fallback.iter().cloned()).collect() };
    let _ = semi;
    defs.families.insert(FontFamily::Proportional, with(&["barlow"]));
    defs.families.insert(FontFamily::Name("semibold".into()), with(&["barlow-semibold"]));
    defs.families.insert(FontFamily::Name("medium".into()), with(&["barlow-medium"]));
    defs.families.insert(FontFamily::Name("cond".into()), with(&["barlow-bold"]));
    defs.families.insert(FontFamily::Name("head".into()), with(&["barlow-semibold"]));
    defs.families.insert(FontFamily::Name("icons".into()), if icons { with(&["icons"]) } else { fallback.clone() });
    ctx.set_fonts(defs);
}

/// The dark style: the window's colours on egui's widgets (text fields, lists, scroll bars).
pub fn style(ctx: &egui::Context) {
    ctx.global_style_mut(|s| {
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = c::PAGE;
        v.window_fill = c::CARD;
        v.extreme_bg_color = c::FIELD;
        v.override_text_color = Some(c::TEXT);
        v.selection.bg_fill = c::ACCENT;
        v.selection.stroke = Stroke::new(1.0, c::WHITE);
        v.widgets.inactive.weak_bg_fill = c::FIELD;
        v.widgets.inactive.bg_fill = c::FIELD;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.inactive.corner_radius = CornerRadius::same(8);
        v.widgets.hovered.weak_bg_fill = c::FIELD_HOVER;
        v.widgets.hovered.bg_fill = c::FIELD_HOVER;
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.hovered.corner_radius = CornerRadius::same(8);
        v.widgets.active.weak_bg_fill = c::FIELD_DOWN;
        v.widgets.active.bg_fill = c::FIELD_DOWN;
        v.widgets.active.bg_stroke = Stroke::new(1.0, c::FOCUS);
        v.widgets.active.corner_radius = CornerRadius::same(8);
        v.widgets.open.weak_bg_fill = c::FIELD;
        v.widgets.open.bg_stroke = Stroke::new(1.0, c::FOCUS);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, c::CARD_LINE);
        s.spacing.item_spacing = vec2(8.0, 4.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size = vec2(40.0, 32.0);
        s.text_styles.insert(egui::TextStyle::Body, body());
        s.text_styles.insert(egui::TextStyle::Button, body());
        s.text_styles.insert(egui::TextStyle::Small, small());
    });
}

/// The window's title bar dark, its caption the header's colour (Windows 10 20H1 and later).
pub(super) fn dark_title_bar() {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumThreadWindows, IsWindowVisible};
    unsafe extern "system" fn each(hwnd: HWND, _: LPARAM) -> windows_sys::core::BOOL {
        // SAFETY: a window of this thread; attributes of four bytes.
        unsafe {
            if IsWindowVisible(hwnd) != 0 {
                let on: u32 = 1;
                if DwmSetWindowAttribute(hwnd, 20, (&raw const on).cast(), 4) != 0 {
                    DwmSetWindowAttribute(hwnd, 19, (&raw const on).cast(), 4);
                }
                let caption: u32 = 0x000C_0B0B;
                DwmSetWindowAttribute(hwnd, 35, (&raw const caption).cast(), 4);
            }
        }
        1
    }
    // SAFETY: the windows of this thread, each given to `each`.
    unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(each), 0) };
}

/// The window's icon: the brand kit's app icon, the mark on a charcoal rounded square.
pub fn window_icon() -> egui::IconData {
    const N: usize = 64;
    egui::IconData { rgba: super::brand::icon_rgba(N), width: N as u32, height: N as u32 }
}
