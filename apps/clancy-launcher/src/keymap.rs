//! The key editor of the Controls page: which key does what with the native keyboard and mouse
//! controls (`nativekeys`), read from and changed in their `truekeys.ini` in the game's folder.
//!
//! A change swaps two keys everywhere in the file: the key picked takes over all that the
//! function's key did (in every state, on foot, in vehicles, in menus), and the key it replaces
//! gets what the picked key did, so no key is left doing two things or nothing. Each function's
//! key is found in the file itself (the line with its action), so a reinstall, a newer version or
//! a change made by hand is always what the page shows.

/// A function the editor shows: its id (its text is `kb_<id>`), its key in the default file, and
/// how its key is found: the first binding with this action (or `key:` reference), or, as
/// `option:<name>`, an `[options]` key.
pub struct Function {
    pub id: &'static str,
    pub key: &'static str,
    pub find: &'static str,
}

/// The functions shown, in the page's order.
pub const FUNCTIONS: [Function; 26] = [
    Function { id: "forward", key: "W", find: "@LS_UP" },
    Function { id: "back", key: "S", find: "@LS_DOWN" },
    Function { id: "left", key: "A", find: "@LS_LEFT" },
    Function { id: "right", key: "D", find: "@LS_RIGHT" },
    Function { id: "jump", key: "Space", find: "JUMP" },
    Function { id: "crouch", key: "LCtrl", find: "DUCK" },
    Function { id: "sprint", key: "LShift", find: "SPRINT" },
    Function { id: "enter", key: "F", find: "ENTER" },
    Function { id: "interact", key: "E", find: "CONTEXT" },
    Function { id: "cover", key: "Q", find: "COVER" },
    Function { id: "reload", key: "R", find: "RELOAD" },
    Function { id: "wheel", key: "Tab", find: "OPEN_WHEEL_MENU" },
    Function { id: "throw", key: "G", find: "QUICK_THROW" },
    Function { id: "lights", key: "H", find: "VEH_HEADLIGHT_NEXT" },
    Function { id: "look_back", key: "C", find: "LOOK_BEHIND" },
    Function { id: "camera", key: "V", find: "key:F20" },
    Function { id: "ping", key: "B", find: "PING" },
    Function { id: "duck", key: "X", find: "VEH_DUCK" },
    Function { id: "map", key: "M", find: "MAP" },
    Function { id: "phone", key: "N", find: "PHONE" },
    Function { id: "radar", key: "Z", find: "SELECT_RADAR_MODE" },
    Function { id: "focus", key: "CapsLock", find: "key:F14" },
    Function { id: "pressure", key: "LAlt", find: "option:pressure_key" },
    Function { id: "pause", key: "P", find: "key:Esc" },
    Function { id: "attack", key: "Mouse1", find: "ATTACK" },
    Function { id: "aim", key: "Mouse2", find: "option:aim_key" },
];

/// The keys the file can name (those it has key caps for), each with its Windows virtual-key
/// code. F8, F10 and F11 are left out: the layer's menu and the controls' own tools use them;
/// F13 to F20 are the controls' inner keys. The wheel cannot be read as a key press.
pub const KEYS: &[(&str, u16)] = &[
    ("A", 0x41), ("B", 0x42), ("C", 0x43), ("D", 0x44), ("E", 0x45), ("F", 0x46), ("G", 0x47),
    ("H", 0x48), ("I", 0x49), ("J", 0x4A), ("K", 0x4B), ("L", 0x4C), ("M", 0x4D), ("N", 0x4E),
    ("O", 0x4F), ("P", 0x50), ("Q", 0x51), ("R", 0x52), ("S", 0x53), ("T", 0x54), ("U", 0x55),
    ("V", 0x56), ("W", 0x57), ("X", 0x58), ("Y", 0x59), ("Z", 0x5A),
    ("0", 0x30), ("1", 0x31), ("2", 0x32), ("3", 0x33), ("4", 0x34), ("5", 0x35), ("6", 0x36),
    ("7", 0x37), ("8", 0x38), ("9", 0x39),
    ("F1", 0x70), ("F2", 0x71), ("F3", 0x72), ("F4", 0x73), ("F5", 0x74), ("F6", 0x75),
    ("F7", 0x76), ("F9", 0x78), ("F12", 0x7B),
    ("Space", 0x20), ("Tab", 0x09), ("CapsLock", 0x14), ("Enter", 0x0D), ("Backspace", 0x08),
    ("Esc", 0x1B), ("Delete", 0x2E), ("Insert", 0x2D), ("Home", 0x24), ("End", 0x23),
    ("PageUp", 0x21), ("PageDown", 0x22), ("Pause", 0x13),
    ("Up", 0x26), ("Down", 0x28), ("Left", 0x25), ("Right", 0x27),
    ("LShift", 0xA0), ("RShift", 0xA1), ("LCtrl", 0xA2), ("RCtrl", 0xA3), ("LAlt", 0xA4), ("RAlt", 0xA5),
    ("Num0", 0x60), ("Num1", 0x61), ("Num2", 0x62), ("Num3", 0x63), ("Num4", 0x64), ("Num5", 0x65),
    ("Num6", 0x66), ("Num7", 0x67), ("Num8", 0x68), ("Num9", 0x69), ("NumMul", 0x6A), ("NumAdd", 0x6B),
    ("NumSub", 0x6D), ("NumDecimal", 0x6E), ("NumDiv", 0x6F),
    ("Semicolon", 0xBA), ("Equals", 0xBB), ("Comma", 0xBC), ("Minus", 0xBD), ("Period", 0xBE),
    ("Slash", 0xBF), ("Grave", 0xC0), ("LBracket", 0xDB), ("Backslash", 0xDC), ("RBracket", 0xDD),
    ("Quote", 0xDE),
    ("Mouse1", 0x01), ("Mouse2", 0x02), ("Mouse3", 0x04), ("Mouse4", 0x05), ("Mouse5", 0x06),
];

/// How a key name is shown on a key cap.
pub fn cap(name: &str) -> String {
    match name {
        "LShift" => "Shift".into(),
        "RShift" => "Shift R".into(),
        "LCtrl" => "Ctrl".into(),
        "RCtrl" => "Ctrl R".into(),
        "LAlt" => "Alt".into(),
        "RAlt" => "Alt R".into(),
        "Mouse1" => "Mouse L".into(),
        "Mouse2" => "Mouse R".into(),
        "Mouse3" => "Mouse M".into(),
        "Space" => "Space".into(),
        "Semicolon" => ";".into(),
        "Equals" => "=".into(),
        "Comma" => ",".into(),
        "Minus" => "-".into(),
        "Period" => ".".into(),
        "Slash" => "/".into(),
        "Grave" => "`".into(),
        "LBracket" => "[".into(),
        "Backslash" => "\\".into(),
        "RBracket" => "]".into(),
        "Quote" => "'".into(),
        n if n.starts_with("Num") && n.len() == 4 => format!("Num {}", &n[3..]),
        n => n.into(),
    }
}

/// The sections whose lines are `Key = actions`.
fn keyed(section: &str) -> bool {
    !matches!(section, "options" | "mouse" | "groups" | "")
}

/// `text` (a `truekeys.ini`) with keys `a` and `b` swapped wherever they are named: the left of
/// each binding, `key:` references, and the aim and pressure keys of `[options]`. Comments and
/// the rest stay as they are.
pub fn swap_in(text: &str, a: &str, b: &str) -> String {
    let other = |k: &str| -> Option<&str> {
        if k == a {
            Some(b)
        } else if k == b {
            Some(a)
        } else {
            None
        }
    };
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut section = String::new();
    let mut out: Vec<String> = Vec::new();
    for line in text.split(nl) {
        let t = line.trim_start();
        if t.starts_with('[') {
            // `[aim : -]`: the name before any parent.
            section = t.trim_start_matches('[').split([':', ']']).next().unwrap_or("").trim().to_owned();
            out.push(line.to_owned());
            continue;
        }
        if t.starts_with('#') || t.is_empty() {
            out.push(line.to_owned());
            continue;
        }
        let Some((left, right)) = line.split_once('=') else {
            out.push(line.to_owned());
            continue;
        };
        let (body, comment) = match right.find('#') {
            Some(i) => (&right[..i], &right[i..]),
            None => (right, ""),
        };
        let name = left.trim();
        if section == "options" {
            if matches!(name, "aim_key" | "pressure_key")
                && let Some(to) = other(body.trim())
            {
                out.push(format!("{left}= {to}{}", if comment.is_empty() { String::new() } else { format!("   {comment}") }));
            } else {
                out.push(line.to_owned());
            }
            continue;
        }
        if !keyed(&section) {
            out.push(line.to_owned());
            continue;
        }
        let new_left = match other(name) {
            Some(to) => left.replacen(name, to, 1),
            None => left.to_owned(),
        };
        // `key:K`, `tap:key:K`, `tap(a-b):key:K`: the token's last `key:` part.
        let new_body: String = body
            .split(' ')
            .map(|tok| match tok.rfind("key:") {
                Some(i) => match other(&tok[i + 4..]) {
                    Some(to) => format!("{}{to}", &tok[..i + 4]),
                    None => tok.to_owned(),
                },
                None => tok.to_owned(),
            })
            .collect::<Vec<_>>()
            .join(" ");
        out.push(format!("{new_left}={new_body}{comment}"));
    }
    out.join(nl)
}

/// The key that does `f` in `text` now (`None`: the file has no line for it).
pub fn current<'a>(text: &'a str, f: &Function) -> Option<&'a str> {
    let mut section = "";
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            section = t.trim_start_matches('[').split([':', ']']).next().unwrap_or("").trim();
            continue;
        }
        if t.starts_with('#') {
            continue;
        }
        let Some((left, right)) = t.split_once('=') else { continue };
        let body = right.split('#').next().unwrap_or("");
        if let Some(option) = f.find.strip_prefix("option:") {
            if section == "options" && left.trim() == option {
                return Some(body.trim()).filter(|v| !v.is_empty());
            }
        } else if keyed(section) && body.split_whitespace().any(|tok| tok == f.find) {
            return Some(left.trim());
        }
    }
    None
}

/// `text` with every function of [`FUNCTIONS`] back on its default key (a swap at a time).
pub fn defaults(text: &str) -> String {
    let mut text = text.to_owned();
    for _ in 0..FUNCTIONS.len() {
        let mut moved = false;
        for f in &FUNCTIONS {
            if let Some(now) = current(&text, f).map(str::to_owned)
                && now != f.key
            {
                text = swap_in(&text, &now, f.key);
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    text
}

/// `text` with `key` of `[options]` set to `value` (the line added at the section's end if missing).
pub fn set_option(text: &str, key: &str, value: &str) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split(nl).map(str::to_owned).collect();
    let mut in_options = false;
    let mut last = None;
    for (n, line) in lines.iter_mut().enumerate() {
        let t = line.trim_start();
        if t.starts_with('[') {
            if in_options {
                break;
            }
            in_options = t.starts_with("[options]");
            last = in_options.then_some(n);
            continue;
        }
        if !in_options {
            continue;
        }
        if !t.is_empty() {
            last = Some(n);
        }
        if !t.starts_with('#')
            && let Some((left, _)) = t.split_once('=')
            && left.trim() == key
        {
            *line = format!("{key} = {value}");
            return lines.join(nl);
        }
    }
    match last {
        Some(n) => lines.insert(n + 1, format!("{key} = {value}")),
        None => lines.push(format!("[options]{nl}{key} = {value}")),
    }
    lines.join(nl)
}

/// The key held down now, of [`KEYS`] (`down` reads one virtual-key code).
pub fn pressed(down: &dyn Fn(u16) -> bool) -> Option<&'static str> {
    KEYS.iter().find(|(_, vk)| down(*vk)).map(|(name, _)| *name)
}

/// Whether any of [`KEYS`] is down.
pub fn any_down(down: &dyn Fn(u16) -> bool) -> bool {
    KEYS.iter().any(|(_, vk)| down(*vk))
}

/// Whether the key with virtual-key code `vk` is down now.
pub fn os_down(vk: u16) -> bool {
    // SAFETY: GetAsyncKeyState takes any virtual-key code and only reads.
    unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(i32::from(vk)) as u16 & 0x8000 != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "[options]\naim_key = Mouse2\npressure_key = LAlt\nhost_pad = ignore\n\n[native]\nSpace = JUMP\nLCtrl = DUCK DIVE   # DIVE: swimming\nC = LOOK_BEHIND\n\n[groups]\n@A = JUMP\n\n[common]\nP = key:Esc   # pause\nTab = key:F13\n\n[foot]\nX = tap:key:Tab   # holster\nMouse3 = key:C\n\n[aim : -]\nC = key:F16\n";

    #[test]
    fn a_swap_moves_bindings_references_and_option_keys() {
        let t = swap_in(FILE, "LCtrl", "C");
        assert!(t.contains("\nC = DUCK DIVE   # DIVE: swimming\n"));
        assert!(t.contains("\nLCtrl = LOOK_BEHIND\n"));
        assert!(t.contains("\nMouse3 = key:LCtrl\n"));
        assert!(t.contains("\nLCtrl = key:F16\n"));
        // Swapped back, the file is as it was.
        assert_eq!(swap_in(&t, "LCtrl", "C"), FILE);
        let t = swap_in(FILE, "Tab", "Q");
        assert!(t.contains("\nX = tap:key:Q   # holster\n"));
        assert!(t.contains("\nQ = key:F13\n"));
        let t = swap_in(FILE, "LAlt", "K");
        assert!(t.contains("pressure_key = K\n"));
        // Group names and other options are not keys.
        assert!(swap_in(FILE, "A", "B").contains("@A = JUMP"));
    }

    #[test]
    fn options_are_set_in_place_or_added_to_their_section() {
        let t = set_option(FILE, "host_pad", "keep");
        assert!(t.contains("host_pad = keep\n") && !t.contains("ignore"));
        let t = set_option(FILE, "tap_ms", "90");
        assert!(t.contains("host_pad = ignore\ntap_ms = 90\n\n[native]"));
    }

    #[test]
    fn each_function_is_found_on_its_key_and_follows_a_swap() {
        let crouch = FUNCTIONS.iter().find(|f| f.id == "crouch").unwrap();
        let pause = FUNCTIONS.iter().find(|f| f.id == "pause").unwrap();
        let pressure = FUNCTIONS.iter().find(|f| f.id == "pressure").unwrap();
        assert_eq!(current(FILE, crouch), Some("LCtrl"));
        assert_eq!(current(FILE, pause), Some("P"));
        assert_eq!(current(FILE, pressure), Some("LAlt"));
        let t = swap_in(FILE, "LCtrl", "K");
        assert_eq!(current(&t, crouch), Some("K"));
        let t = swap_in(&t, "P", "LCtrl");
        let t = swap_in(&t, "LAlt", "O");
        assert_eq!(current(&t, pause), Some("LCtrl"));
        assert_eq!(current(&t, pressure), Some("O"));
        assert_eq!(defaults(&t), FILE);
    }

    /// With `CLANCY_KEYMAP_FILE` (a changed `truekeys.ini`) and `CLANCY_KEYMAP_DEFAULT` (the file
    /// as installed): Default keys gives the installed file back.
    #[test]
    fn default_keys_give_back_a_real_file() {
        let (Ok(changed), Ok(default)) = (std::env::var("CLANCY_KEYMAP_FILE"), std::env::var("CLANCY_KEYMAP_DEFAULT")) else { return };
        let changed = std::fs::read_to_string(changed).unwrap().replace("\r\n", "\n");
        let default = std::fs::read_to_string(default).unwrap().replace("\r\n", "\n");
        assert_ne!(changed, default);
        assert_eq!(defaults(&changed), default);
    }

    #[test]
    fn the_shown_keys_are_keys_the_file_can_name() {
        for f in &FUNCTIONS {
            assert!(KEYS.iter().any(|(n, _)| *n == f.key), "{}", f.key);
        }
        let mut ids: Vec<&str> = FUNCTIONS.iter().map(|f| f.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), FUNCTIONS.len());
        let mut names: Vec<&str> = KEYS.iter().map(|(n, _)| *n).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), KEYS.len());
    }
}
