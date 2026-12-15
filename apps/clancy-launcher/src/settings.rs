//! `launcher.ini`: the launcher's choices, as `launcher.ps1` kept them (the same keys, defaults,
//! order and format, so that an update keeps every choice). A line `key = value`; unknown keys
//! are dropped, a key missing takes its default.

use std::path::Path;

/// `prompts_version` of a file written since the button icons' default became `auto` (1.7.4):
/// the icons follow the last device used. A file without it had `xbox` as the default, written
/// out whether chosen or not; it is read as `auto` once.
pub const PROMPTS_VERSION: &str = "2";

/// The processor priority switches (`priority`, `mmcss`) are on by default since 1.9; settings
/// saved before (with no `priority_version`, or an older one) are turned on once, and a choice
/// made after that stays.
pub const PRIORITY_VERSION: &str = "1";

/// Every key with its default, in the order they are written.
pub const DEFAULTS: &[(&str, &str)] = &[
    ("ui_language", ""),
    ("game_dir", ""),
    ("console", "series-x"),
    ("language", "auto"),
    ("skip_intro", "off"),
    ("window_mode", "borderless"),
    ("monitor", "primary"),
    ("resolution", "default"),
    ("screen_size", "on"),
    ("frame_rate", "60"),
    ("vsync", "off"),
    ("even_pacing", "off"),
    ("hdr", "off"),
    ("exposure", "0"),
    ("upscaler", "fsr native"),
    ("fsr_version", "newest"),
    ("dlss_version", "newest"),
    ("sharpening", "default"),
    ("frame_generation", "off"),
    ("fg_backend", "ngx"),
    ("texture_detail", "full"),
    ("stream_budget", "default"),
    ("texture_upgrades", "default"),
    ("input", "auto"),
    ("mouse_sens", "1.0"),
    ("invert_y", "off"),
    ("prompts", "auto"),
    ("prompts_version", PROMPTS_VERSION),
    ("ds_triggers", "off"),
    ("sdl_pads", "off"),
    ("native_keys", "off"),
    ("native_keys_version", ""),
    ("first_person", "off"),
    ("perf_panel", "off"),
    ("audio_lock", "auto"),
    ("weather_fix", "off"),
    ("cache_dir", ""),
    ("cache_old_seen", "0"),
    ("rt_omm", "on"),
    ("quality_ultra", "off"),
    ("metrics", "off"),
    ("pipelines_all", "off"),
    ("pipeline_wait", "off"),
    ("priority", "on"),
    ("mmcss", "on"),
    ("priority_version", PRIORITY_VERSION),
    ("mods", "on"),
    ("store_ultimate", "off"),
    ("store_vice_city", "off"),
    ("store_owned", ""),
    ("extra", ""),
    ("reco_version", ""),
    ("driver_dismissed", ""),
    ("shaders_seen", ""),
    ("rebar_seen", ""),
    ("save_backup", "on"),
    ("memory_check", "on"),
    ("close_on_play", "on"),
    ("last_tab", "game"),
    ("nv_heap", "ask"),
    ("nv_heap_crash", "0"),
    ("update_check", "on"),
    ("update_tests", "off"),
    ("saves_import", "ask"),
    ("crash_seen", "0"),
];

/// The keys a Reset puts back to their defaults: every choice of the pages (the game folder is
/// kept by the caller); the language of the launcher and the hidden keys are not touched.
pub const RESET_KEEPS: &[&str] =
    &["ui_language", "game_dir", "last_tab", "nv_heap", "nv_heap_crash", "update_check", "saves_import", "crash_seen", "prompts_version", "priority_version"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    values: Vec<(&'static str, String)>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { values: DEFAULTS.iter().map(|&(k, v)| (k, v.to_owned())).collect() }
    }
}

impl Settings {
    pub fn get(&self, key: &str) -> &str {
        self.values.iter().find(|(k, _)| *k == key).map_or("", |(_, v)| v.as_str())
    }

    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        if let Some(slot) = self.values.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value.into();
        }
    }

    pub fn on(&self, key: &str) -> bool {
        self.get(key) == "on"
    }

    /// The defaults with every line of `text` that names a known key (`key = value`).
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        let mut prompts_version = None;
        let mut priority_version = None;
        for line in text.lines() {
            let line = line.trim_start_matches('\u{feff}');
            let Some((key, value)) = line.split_once('=') else { continue };
            let key = key.trim();
            if key.is_empty() || !key.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') {
                continue;
            }
            if key == "prompts_version" {
                prompts_version = Some(value.trim());
            }
            if key == "priority_version" {
                priority_version = Some(value.trim());
            }
            s.set(key, value.trim());
        }
        // Written before 1.7.4 (see [`PROMPTS_VERSION`]): `xbox`, the old default, becomes `auto`.
        if prompts_version != Some(PROMPTS_VERSION) {
            if s.get("prompts") == "xbox" {
                s.set("prompts", "auto");
            }
            s.set("prompts_version", PROMPTS_VERSION);
        }
        // Saved before 1.9: the priority switches, off then by default, are turned on once.
        if priority_version != Some(PRIORITY_VERSION) {
            s.set("priority", "on");
            s.set("mmcss", "on");
            s.set("priority_version", PRIORITY_VERSION);
        }
        s
    }

    pub fn load(path: &Path) -> Settings {
        std::fs::read_to_string(path).map(|t| Settings::parse(&t)).unwrap_or_default()
    }

    pub fn text(&self) -> String {
        let mut out = String::from("; Clancy launcher settings (written by the Clancy launcher)\r\n");
        for (k, v) in &self.values {
            out.push_str(k);
            out.push_str(" = ");
            out.push_str(v);
            out.push_str("\r\n");
        }
        out
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        std::fs::write(path, self.text())
    }

    /// The choices back to their defaults, but the game folder (`game_dir`) and what
    /// [`RESET_KEEPS`] names.
    pub fn reset(&mut self, game_dir: &str) {
        for (k, v) in DEFAULTS {
            if !RESET_KEEPS.contains(k) {
                self.set(k, *v);
            }
        }
        self.set("game_dir", game_dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_keys_are_read_unknown_ones_dropped_and_missing_ones_defaulted() {
        let s = Settings::parse("; comment\r\ngame_dir = D:\\Games\\x \r\nupscaler=dlss quality\nbogus = 1\nKEY = 2\n");
        assert_eq!(s.get("game_dir"), "D:\\Games\\x");
        assert_eq!(s.get("upscaler"), "dlss quality");
        assert_eq!(s.get("console"), "series-x");
        assert_eq!(s.get("bogus"), "");
        let back = Settings::parse(&s.text());
        assert_eq!(back, s);
    }

    #[test]
    fn a_file_from_before_auto_icons_reads_xbox_as_auto_once() {
        // Before 1.7.4: `xbox` was the default and always written.
        let old = Settings::parse("prompts = xbox\r\n");
        assert_eq!(old.get("prompts"), "auto");
        assert_eq!(old.get("prompts_version"), PROMPTS_VERSION);
        // Another choice of then is kept.
        assert_eq!(Settings::parse("prompts = playstation\r\n").get("prompts"), "playstation");
        // Xbox chosen since: kept.
        let mut s = Settings::default();
        assert_eq!(s.get("prompts"), "auto");
        s.set("prompts", "xbox");
        assert_eq!(Settings::parse(&s.text()).get("prompts"), "xbox");
    }

    #[test]
    fn the_priority_switches_are_turned_on_once_for_a_file_from_before() {
        // Before 1.9 both were off by default and always written.
        let old = Settings::parse("priority = off\r\nmmcss = off\r\n");
        assert!(old.on("priority") && old.on("mmcss"));
        assert_eq!(old.get("priority_version"), PRIORITY_VERSION);
        // Turned off since: kept.
        let mut s = Settings::default();
        assert!(s.on("priority") && s.on("mmcss"));
        s.set("priority", "off");
        assert!(!Settings::parse(&s.text()).on("priority"));
    }

    #[test]
    fn reset_keeps_the_folder_and_the_hidden_keys() {
        let mut s = Settings::default();
        s.set("upscaler", "game taa");
        s.set("crash_seen", "42");
        s.set("ui_language", "pt");
        s.reset("C:\\g");
        assert_eq!(s.get("upscaler"), "fsr native");
        assert_eq!(s.get("crash_seen"), "42");
        assert_eq!(s.get("ui_language"), "pt");
        assert_eq!(s.get("game_dir"), "C:\\g");
    }
}
