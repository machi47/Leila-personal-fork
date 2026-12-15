//! The options of the menu over the game (F10) as a list, for the launcher
//! (`clancy settings-catalog`): its tabs, sections and rows in the menu's
//! order, each row with the file that keeps it, its key, when a change takes
//! effect, its name and line of help in the chosen language, and its values
//! as kept and as shown. The launcher builds its pages of the title's
//! options from it, so that both show the same options and write the same
//! files.
//!
//! One line a record, its fields apart by tabs (shown as `→`; a tab or a line
//! break in a text is made a space):
//!
//! ```text
//! catalog → 1
//! tab → <id> → <name>
//! section → <id> → <title>
//! option → <file> → <section of the file> → <key> → <when> → <default> → <name> → <help>
//! value → <as kept> → <as shown>
//! ```
//!
//! `<file>` is `settings` (`settings.ini`, under `[<section of the file>]`),
//! `menu` (`menu_style.ini`) or `controls` (`controls.ini`); `<section of the
//! file>` is `-` for the last two. `<when>` is `now`, `reset` (at once, by the
//! title's frame reset) or `start`. `<default>` is the value as kept that a
//! key missing from its file means. The menu's own actions (its style, the
//! export, a restart...) and what the launcher cannot write (NVIDIA's shader
//! heap, the panel shown now) are not listed.

use clancy_game::settings::{Page, SETTINGS, Setting, When};

use super::extra::{self, STARTS, Store};
use super::look::{LAYOUT, UNTESTED_TABS, untested_tab};

/// The version of the format, the first line's.
pub const VERSION: u32 = 1;

/// Start options the list leaves out: an action, and what is not kept.
const NOT_LISTED: &[&str] = &["graphics_preset", "panel_shown"];

fn clean(text: &str) -> String {
    text.replace(['\t', '\r', '\n'], " ")
}

fn t(key: &str) -> &str {
    clancy_core::i18n::text(key)
}

fn when(w: When) -> &'static str {
    match w {
        When::Now => "now",
        When::Reset => "reset",
        When::Start(_) => "start",
    }
}

/// A title's (or the layer's) option: its row and values, `default` first.
fn setting(out: &mut Vec<String>, def: &Setting) {
    out.push(format!(
        "option\tsettings\t{}\t{}\t{}\tdefault\t{}\t{}",
        super::file::section(def.page),
        def.key,
        when(def.when),
        clean(super::menu::setting_label(def)),
        clean(super::menu::setting_about(def)),
    ));
    let default = match def.target.layer_default() {
        Some(ours) => {
            let ours = match def.target {
                clancy_game::settings::Target::Upscaler | clancy_game::settings::Target::FrameGenerator => {
                    t("menu.default.dlss_or_fsr").to_owned()
                }
                target => super::display_choice(target, ours),
            };
            format!("{} ({ours})", t("menu.value.default"))
        }
        None => t("menu.value.title").to_owned(),
    };
    out.push(format!("value\tdefault\t{}", clean(&default)));
    for c in def.choices {
        out.push(format!("value\t{}\t{}", c.text, clean(&super::display_choice(def.target, c.text))));
    }
}

/// One of the layer's start options ([`STARTS`]): its row and values.
fn start(out: &mut Vec<String>, i: usize) {
    let o = &STARTS[i];
    let file = match o.store {
        Store::Menu => "menu",
        Store::Sensitivity | Store::InvertY | Store::WheelInvert | Store::VehicleAutoCenter => "controls",
    };
    out.push(format!(
        "option\t{file}\t-\t{}\tstart\t{}\t{}\t{}",
        o.key,
        o.values[extra::default_of(o)].0,
        clean(t(&format!("look.start.{}.label", o.key))),
        clean(t(&format!("look.start.{}.about", o.key))),
    ));
    for &(kept, shown) in o.values {
        out.push(format!("value\t{kept}\t{}", clean(extra::name(shown))));
    }
}

/// The list, in the language chosen (`clancy_core::i18n`).
pub fn text() -> String {
    let mut out = vec![format!("catalog\t{VERSION}")];
    let find = |key: &str| SETTINGS.iter().position(|s| s.key == key && s.page == Page::Picture);
    // Every option some tab names (the menu's "Other" has the rest, as `look::tabs` places them).
    let mut placed = vec![false; SETTINGS.len()];
    for key in LAYOUT.iter().flat_map(|(_, sections)| sections.iter()).flat_map(|(_, keys)| keys.iter()) {
        if let Some(o) = find(key) {
            placed[o] = true;
        }
    }
    for (tab_index, (tab, sections)) in LAYOUT.iter().enumerate() {
        let mut rows = Vec::new();
        for (title, keys) in *sections {
            let mut section = Vec::new();
            for key in *keys {
                if let Some(start_key) = key.strip_prefix('+') {
                    if let Some(i) = extra::start(start_key).filter(|_| !NOT_LISTED.contains(&start_key)) {
                        start(&mut section, i);
                    }
                } else if !key.starts_with('*')
                    && let Some(o) = find(key)
                {
                    setting(&mut section, &SETTINGS[o]);
                }
            }
            if !section.is_empty() {
                rows.push(format!("section\t{title}\t{}", clean(t(title))));
                rows.extend(section);
            }
        }
        // The first tab ends with the tested options the layout does not name.
        if tab_index == 0 {
            let mut other = Vec::new();
            for (o, def) in SETTINGS.iter().enumerate() {
                if def.page == Page::Picture && !placed[o] && find(def.key) == Some(o) {
                    placed[o] = true;
                    setting(&mut other, def);
                }
            }
            if !other.is_empty() {
                rows.push(format!("section\tlook.section.other\t{}", clean(t("look.section.other"))));
                rows.extend(other);
            }
        }
        if !rows.is_empty() {
            out.push(format!("tab\t{tab}\t{}", clean(t(tab))));
            out.extend(rows);
        }
    }
    for (n, tab) in UNTESTED_TABS.iter().enumerate() {
        let mut rows = Vec::new();
        for def in SETTINGS.iter().filter(|s| s.page == Page::Untested && untested_tab(s.key) == n) {
            setting(&mut rows, def);
        }
        if !rows.is_empty() {
            out.push(format!("tab\t{tab}\t{}", clean(t(tab))));
            out.push(format!("section\tlook.section.untested\t{}", clean(t("look.section.untested"))));
            out.extend(rows);
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_option_is_listed_once_with_its_values() {
        let text = text();
        let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split('\t').collect()).collect();
        assert_eq!(lines[0], ["catalog", "1"]);
        let options: Vec<&Vec<&str>> = lines.iter().filter(|l| l[0] == "option").collect();
        for l in &options {
            assert_eq!(l.len(), 8, "{l:?}");
            assert!(["settings", "menu", "controls"].contains(&l[1]), "{l:?}");
            assert!(["now", "reset", "start"].contains(&l[4]), "{l:?}");
        }
        // Every option of the settings file, once.
        for def in SETTINGS {
            let n = options.iter().filter(|l| l[1] == "settings" && l[3] == def.key).count();
            assert_eq!(n, 1, "{}", def.key);
        }
        // Every start option but those left out, once.
        for o in STARTS {
            let n = options.iter().filter(|l| l[1] != "settings" && l[3] == o.key).count();
            assert_eq!(n, usize::from(!NOT_LISTED.contains(&o.key)), "{}", o.key);
        }
        // Each option has its values after it, and its default among them.
        for (at, l) in lines.iter().enumerate().filter(|(_, l)| l[0] == "option") {
            let values: Vec<&str> = lines[at + 1..].iter().take_while(|v| v[0] == "value").map(|v| v[1]).collect();
            assert!(values.len() >= 2, "{l:?}");
            assert!(values.contains(&l[5]), "{l:?} default not a value");
        }
        // Every option is under a tab and a section.
        let first = lines.iter().position(|l| l[0] == "option").expect("options");
        assert!(lines[..first].iter().any(|l| l[0] == "tab") && lines[..first].iter().any(|l| l[0] == "section"));
    }
}
