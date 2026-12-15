//! GAME OPTIONS: the options of the menu over the game (F10) on a page of the launcher. Their
//! list comes from `clancy.exe settings-catalog` (tabs, sections, names and values in the
//! launcher's language), their values from the files F10 keeps (`settings.ini` and
//! `menu_style.ini` in the title's data folder, `controls.ini`), and a change is written to its
//! file at once, as F10 writes it: both show and change the same thing.
//!
//! What the launcher's own pages choose (the upscaler, the frame rate, the mouse...) is written
//! at each Play ([`crate::play::menu_choices`]) or given by variable, which would undo a change
//! made here: those options are left out of this page ([`managed`]).

use std::path::{Path, PathBuf};

use crate::paths::Layer;
use crate::settings::Settings;

/// The file an option is kept in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Store {
    /// `settings.ini`, under its section.
    Settings,
    /// `menu_style.ini`.
    Menu,
    /// `controls.ini`.
    Controls,
}

/// When a change takes effect in a running game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Now,
    /// At once, by the title's frame reset (a short pause).
    Reset,
    /// At the next start.
    Start,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opt {
    pub store: Store,
    pub key: String,
    pub when: When,
    /// The value a key missing from its file means.
    pub default: String,
    pub name: String,
    pub help: String,
    /// Each value as kept and as shown.
    pub values: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub id: String,
    pub title: String,
    pub opts: Vec<Opt>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: String,
    pub name: String,
    pub sections: Vec<Section>,
}

impl Tab {
    /// A tab of the options whose effect on a PC is not known.
    pub fn untested(&self) -> bool {
        self.sections.iter().any(|s| s.id == "look.section.untested")
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalog {
    pub tabs: Vec<Tab>,
}

/// The catalogue's format this launcher reads (`catalog <n>`, its first line).
const FORMAT: &str = "1";

/// `clancy.exe settings-catalog`'s text; `None` when it is not one (an older `clancy.exe`, or
/// another format). Lines of other kinds (the D3D12 runtime's) are passed over.
pub fn parse(text: &str) -> Option<Catalog> {
    let mut cat = Catalog::default();
    let mut format = None;
    for line in text.lines() {
        let f: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
        match f.as_slice() {
            ["catalog", n] => format = Some(*n),
            ["tab", id, name] => cat.tabs.push(Tab { id: (*id).into(), name: (*name).into(), sections: Vec::new() }),
            ["section", id, title] => {
                cat.tabs.last_mut()?.sections.push(Section { id: (*id).into(), title: (*title).into(), opts: Vec::new() });
            }
            ["option", file, _section, key, when, default, name, help] => {
                let store = match *file {
                    "settings" => Store::Settings,
                    "menu" => Store::Menu,
                    "controls" => Store::Controls,
                    _ => return None,
                };
                let when = match *when {
                    "now" => When::Now,
                    "reset" => When::Reset,
                    _ => When::Start,
                };
                cat.tabs.last_mut()?.sections.last_mut()?.opts.push(Opt {
                    store,
                    key: (*key).into(),
                    when,
                    default: (*default).into(),
                    name: (*name).into(),
                    help: (*help).into(),
                    values: Vec::new(),
                });
            }
            ["value", kept, shown] => {
                let opt = cat.tabs.last_mut()?.sections.last_mut()?.opts.last_mut()?;
                opt.values.push(((*kept).into(), (*shown).into()));
            }
            _ => {}
        }
    }
    (format == Some(FORMAT) && !cat.tabs.is_empty()).then_some(cat)
}

/// The language `clancy.exe` is asked for, for one of the launcher's.
fn clancy_language(code: &str) -> &str {
    if code == "pt" { "pt-BR" } else { code }
}

/// The catalogue as `layer`'s `clancy.exe` gives it in the launcher's language `code`.
pub fn load(layer: &Layer, code: &str) -> Option<Catalog> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new(&layer.exe)
        .args(["--lang", clancy_language(code), "settings-catalog"])
        .current_dir(&layer.home)
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse(&String::from_utf8_lossy(&out.stdout))
}

/// The options the launcher's own pages choose, written at each Play or given by variable (see
/// [`crate::play::menu_choices`] and [`crate::play::environment`]): not on this page.
/// The game's distance options shown on the Graphics page as sliders (and so not among the game
/// options): how far objects keep their detail, the grass, the textures.
pub const DISTANCES: [&str; 3] = ["object_detail_distance", "grass_lod", "texture_distance_all"];

/// The layer's crowd and traffic options, shown on the Graphics page beside the distances.
pub const POPULATION: [&str; 2] = ["crowd_density", "traffic_density"];

pub fn managed(s: &Settings) -> Vec<&'static str> {
    let mut keys = vec![
        // settings.ini, at each Play.
        "language",
        "resolution",
        "frame_rate",
        "upscaler",
        "upscaler_mode",
        "upscaler_sharpening",
        "frame_generation",
        "frame_generator",
        "exposure",
        "texture_detail",
        "texture_upgrades_a_frame",
        "first_person",
        "vsync",
        // menu_style.ini, at each Play.
        "display_mode",
        "output",
        "prompts",
        "controls",
        "ds_triggers",
        "perf_overlay",
        "fg_backend",
        // By variable or the command line.
        "sensitivity",
        "invert_y",
        "weather_fix",
        "stream_budget",
    ];
    if s.on("quality_ultra") {
        keys.extend_from_slice(crate::play::ULTRA_KEYS);
    }
    keys
}

/// The files the options are kept in, for the title of the game folder (`None` where its id is
/// not known: the game folder not set yet).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Files {
    pub settings: PathBuf,
    pub menu: PathBuf,
    pub controls: PathBuf,
}

impl Files {
    pub fn of(layer: &Layer, game_dir: &str) -> Option<Files> {
        let data = layer.home.join("data").join(crate::paths::title_id(game_dir)?);
        Some(Files { settings: data.join("settings.ini"), menu: data.join("menu_style.ini"), controls: controls_path(layer) })
    }

    fn path(&self, store: Store) -> &Path {
        match store {
            Store::Settings => &self.settings,
            Store::Menu => &self.menu,
            Store::Controls => &self.controls,
        }
    }
}

/// The `controls.ini` the game reads, as `clancy.exe` looks for it (`settings::extra`): the
/// first there of the folder above `clancy.exe`'s, that folder's `data\7952987A`, `clancy.exe`'s
/// own and the working folder (the launcher's), else one beside `clancy.exe`.
pub fn controls_path(layer: &Layer) -> PathBuf {
    let beside = layer.exe.parent().map_or_else(|| layer.home.clone(), Path::to_path_buf);
    let mut places = Vec::new();
    if let Some(root) = beside.parent() {
        places.push(root.join("controls.ini"));
        places.push(root.join("data").join("7952987A").join("controls.ini"));
    }
    places.push(beside.join("controls.ini"));
    places.push(layer.home.join("controls.ini"));
    places.into_iter().find(|p| p.is_file()).unwrap_or_else(|| beside.join("controls.ini"))
}

/// A file's text: UTF-16 by its byte order mark, else UTF-8 (a byte that is not, replaced).
fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes).trim_start_matches('\u{FEFF}').to_owned()
}

/// A file's text as [`decode`] reads it; empty where there is none.
pub fn read_text(path: &Path) -> String {
    std::fs::read(path).map(|b| decode(&b)).unwrap_or_default()
}

/// `values` set in the ini at `path` ([`with_value`]), its other lines kept; read as F10 reads it
/// (UTF-16 too). A file that is there but cannot be read is left as it is.
pub fn set_values(path: &Path, values: &[(&str, String)]) -> std::io::Result<()> {
    if values.is_empty() {
        return Ok(());
    }
    let old = match std::fs::read(path) {
        Ok(b) => Some(decode(&b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mut text = old.clone().unwrap_or_default();
    for (k, v) in values {
        text = with_value(&text, k, v);
    }
    // Unchanged: not written (a file made read-only by hand stays as it is).
    if old.as_deref() == Some(text.as_str()) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)
}

/// `key`'s value in an ini text: its last `key = value` line, the value without its comment
/// (from `;` or `#`) and quotes, the case of the key ignored; `None` when no line has it.
pub fn value_in(text: &str, key: &str) -> Option<String> {
    text.lines().rev().find_map(|l| {
        let t = l.trim().trim_start_matches('\u{FEFF}');
        if t.starts_with([';', '#', '[']) {
            return None;
        }
        let (k, v) = t.split_once('=')?;
        if !k.trim().eq_ignore_ascii_case(key) {
            return None;
        }
        let v = v.trim();
        let v = match v.strip_prefix('"').and_then(|r| r.split_once('"')) {
            Some((inside, _)) => inside,
            None => v.split([';', '#']).next().unwrap_or("").trim(),
        };
        Some(v.to_owned())
    })
}

/// The values the files have now, one for each option of `cat` (its default where its file has
/// none, or one not among its values).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Values {
    values: Vec<(Store, String, String)>,
}

impl Values {
    pub fn read(cat: &Catalog, files: &Files) -> Values {
        let texts: Vec<(Store, String)> = [Store::Settings, Store::Menu, Store::Controls]
            .into_iter()
            .map(|st| (st, std::fs::read(files.path(st)).map(|b| decode(&b)).unwrap_or_default()))
            .collect();
        let mut values = Vec::new();
        for opt in cat.tabs.iter().flat_map(|t| &t.sections).flat_map(|s| &s.opts) {
            let text = &texts.iter().find(|(st, _)| *st == opt.store).expect("every store").1;
            let kept = value_in(text, &opt.key)
                .and_then(|v| opt.values.iter().find(|(k, _)| k.eq_ignore_ascii_case(&v)).map(|(k, _)| k.clone()))
                .unwrap_or_else(|| opt.default.clone());
            values.push((opt.store, opt.key.clone(), kept));
        }
        Values { values }
    }

    pub fn get<'a>(&'a self, opt: &'a Opt) -> &'a str {
        self.values.iter().find(|(st, k, _)| *st == opt.store && *k == opt.key).map_or(opt.default.as_str(), |(_, _, v)| v)
    }

    fn set(&mut self, opt: &Opt, value: &str) {
        if let Some(slot) = self.values.iter_mut().find(|(st, k, _)| *st == opt.store && *k == opt.key) {
            slot.2 = value.to_owned();
        }
    }
}

/// `opt` set to `value` in its file, the file's other lines kept, and in `values`.
pub fn write(files: &Files, values: &mut Values, opt: &Opt, value: &str) -> std::io::Result<()> {
    let path = files.path(opt.store);
    // A file that is there but cannot be read is left as it is: written from nothing, it would
    // lose every other line.
    let text = match std::fs::read(path) {
        Ok(b) => decode(&b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    // The game's data folder is made at its first start: an option set before that makes it.
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, with_value(&text, &opt.key, value))?;
    values.set(opt, value);
    Ok(())
}

/// `text` with `key = value` (its last line of the key replaced, or one added at the end).
fn with_value(text: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let line = format!("{key} = {value}");
    let at = lines.iter().rposition(|l| {
        let t = l.trim_start().trim_start_matches('\u{FEFF}');
        !t.starts_with([';', '#', '[']) && t.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
    });
    match at {
        Some(i) => lines[i] = line,
        None => lines.push(line),
    }
    let mut out = lines.join("\r\n");
    out.push_str("\r\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "D3D12 runtime: asking Windows for SDK version 616\n\
        catalog\t1\n\
        tab\tlook.tab.display\tDisplay\n\
        section\tlook.section.image\tImage\n\
        option\tsettings\tpicture\tgamma\tnow\tdefault\tGamma\tBrightness of the picture.\n\
        value\tdefault\tTitle\n\
        value\t0.8\t0.8\n\
        value\t1.2\t1.2\n\
        section\tlook.section.mouse\tMouse\n\
        option\tcontrols\t-\twheel_invert\tstart\t0\tInvert wheel\tScroll the other way.\n\
        value\t0\tOff\n\
        value\t1\tOn\n\
        tab\tlook.tab.water\tWater\n\
        section\tlook.section.untested\tUntested\n\
        option\tsettings\tuntested\twater_quality\treset\tdefault\tWater\tIts quality.\n\
        value\tdefault\tTitle\n\
        value\tultra\tUltra\n";

    #[test]
    fn the_catalogue_is_read_and_other_lines_passed_over() {
        let cat = parse(SAMPLE).expect("read");
        assert_eq!(cat.tabs.len(), 2);
        assert_eq!(cat.tabs[0].sections.len(), 2);
        let gamma = &cat.tabs[0].sections[0].opts[0];
        assert_eq!((gamma.store, gamma.key.as_str(), gamma.when, gamma.default.as_str()), (Store::Settings, "gamma", When::Now, "default"));
        assert_eq!(gamma.values.len(), 3);
        assert_eq!(cat.tabs[0].sections[1].opts[0].store, Store::Controls);
        assert!(!cat.tabs[0].untested() && cat.tabs[1].untested());
        // Another format, or nothing: none.
        assert_eq!(parse(&SAMPLE.replace("catalog\t1", "catalog\t2")), None);
        assert_eq!(parse("error: unrecognized subcommand"), None);
    }

    #[test]
    fn a_value_is_read_from_its_last_line_without_its_comment() {
        let text = "\u{FEFF}[picture]\r\n; gamma = 0.5\r\ngamma = 0.8\r\nGAMMA = 1.2 ; brighter\r\ncache = \"D:\\a;b\" ; x\r\n";
        assert_eq!(value_in(text, "gamma").as_deref(), Some("1.2"));
        assert_eq!(value_in(text, "cache").as_deref(), Some("D:\\a;b"));
        assert_eq!(value_in(text, "vignette"), None);
    }

    #[test]
    fn a_value_written_replaces_its_line_and_keeps_the_others() {
        let text = "; comment\r\n[picture]\r\ngamma = 0.8 ; mine\r\n";
        assert_eq!(with_value(text, "gamma", "1.2"), "; comment\r\n[picture]\r\ngamma = 1.2\r\n");
        assert_eq!(with_value(text, "vignette", "off"), "; comment\r\n[picture]\r\ngamma = 0.8 ; mine\r\nvignette = off\r\n");
        assert_eq!(with_value("", "wheel_invert", "1"), "wheel_invert = 1\r\n");
    }

    #[test]
    fn a_utf16_file_is_read() {
        let mut bytes = vec![0xFF, 0xFE];
        for u in "wheel_invert = 1\r\n".encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(value_in(&decode(&bytes), "wheel_invert").as_deref(), Some("1"));
    }

    #[test]
    fn values_come_from_the_files_and_go_back_to_them() {
        let dir = std::env::temp_dir().join(format!("clancy-options-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let files = Files { settings: dir.join("settings.ini"), menu: dir.join("menu_style.ini"), controls: dir.join("controls.ini") };
        std::fs::write(&files.settings, "[picture]\r\ngamma = 1.2\r\n[untested]\r\nwater_quality = bogus\r\n").unwrap();
        let cat = parse(SAMPLE).unwrap();
        let mut values = Values::read(&cat, &files);
        let gamma = &cat.tabs[0].sections[0].opts[0];
        let wheel = &cat.tabs[0].sections[1].opts[0];
        let water = &cat.tabs[1].sections[0].opts[0];
        assert_eq!(values.get(gamma), "1.2");
        // Not in its file: the default; not one of its values: the default too.
        assert_eq!(values.get(wheel), "0");
        assert_eq!(values.get(water), "default");
        write(&files, &mut values, wheel, "1").unwrap();
        write(&files, &mut values, gamma, "default").unwrap();
        let again = Values::read(&cat, &files);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(again, values);
        assert_eq!((again.get(wheel), again.get(gamma)), ("1", "default"));
    }

    #[test]
    fn what_the_launcher_writes_at_each_play_is_not_on_the_page() {
        let mut s = Settings::default();
        s.set("upscaler", "dlss quality");
        s.set("frame_generation", "dlss 2x");
        s.set("window_mode", "windowed");
        s.set("quality_ultra", "on");
        let (file, menu) = crate::play::menu_choices(&s, None);
        let keys = managed(&s);
        for (k, _) in file.iter().chain(menu.iter()) {
            assert!(keys.contains(k), "{k} is written at each Play");
        }
        for k in crate::play::ULTRA_KEYS {
            assert!(keys.contains(k));
        }
        s.set("quality_ultra", "off");
        assert!(!managed(&s).contains(&"water_quality"));
    }
}
