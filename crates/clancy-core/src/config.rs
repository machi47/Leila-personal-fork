//! Where the user's files live: each from its environment variable, else
//! the default.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::policy::ensure_outside_repo;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct StoreConfig {
    /// Store IDs reported as owned offline (`[store] owned = [...]` in
    /// `clancy.toml`, overridden by `CLANCY_OWNED`).
    pub owned: Vec<String>,
}

#[derive(Debug, Default, Clone)]
pub struct Config {
    /// The user's dump of the title (`CLANCY_GAME_DIR`).
    pub game_dir: Option<PathBuf>,
    /// Root for all derived data (`CLANCY_CACHE_DIR`). Always outside the
    /// repository.
    pub cache_dir: PathBuf,
    /// What titles write and must keep, persistent local storage
    /// (`CLANCY_DATA_DIR`). Never inside the cache, which may be deleted at
    /// any time.
    pub data_dir: PathBuf,
    /// Offline store settings (`[store]` in `clancy.toml`, overridden by
    /// `CLANCY_OWNED`).
    pub store: StoreConfig,
}

impl Config {
    /// Loads configuration from `clancy.toml` (when present) and the environment.
    pub fn load() -> Result<Self> {
        let cache_dir = env_path("CLANCY_CACHE_DIR").map_or_else(|| default_dir("cache"), Ok)?;
        let data_dir = env_path("CLANCY_DATA_DIR").map_or_else(|| default_dir("data"), Ok)?;
        let from_file = match find_config_toml(&data_dir) {
            Some(path) => {
                let text = std::fs::read_to_string(&path)
                    .with_context(|| format!("reading {}", path.display()))?;
                parse_store_toml(&text)
                    .with_context(|| format!("parsing {}", path.display()))?
            }
            None => StoreConfig::default(),
        };
        let owned_env = std::env::var_os("CLANCY_OWNED")
            .map(|v| v.to_string_lossy().into_owned());
        let store = StoreConfig {
            owned: resolve_owned(from_file.owned, owned_env.as_deref()),
        };
        Ok(Config {
            game_dir: env_path("CLANCY_GAME_DIR"),
            cache_dir,
            data_dir,
            store,
        })
    }

    /// Returns `<cache>/<sub>`, creating it, after checking that it is outside the source tree.
    pub fn cache_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.cache_dir, sub)
    }

    /// Returns `<data>/<sub>`, creating it, after checking that it is outside the source tree.
    pub fn data_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.data_dir, sub)
    }
}

fn subdir(root: &Path, sub: &str) -> Result<PathBuf> {
    let dir = root.join(sub);
    ensure_outside_repo(&dir)?;
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

/// What asked for a pipelines folder other than `<cache>/pipelines`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelinesFrom {
    /// `CLANCY_PIPELINE_CACHE_DIR`.
    Env,
    /// `pipeline_cache_dir` in the title's settings file.
    Settings,
}

/// The pipelines folder asked for and what asked: the environment's
/// (`CLANCY_PIPELINE_CACHE_DIR`) before the settings file's
/// (`pipeline_cache_dir`). An empty value, or `default` in the file, asks
/// for none: `<cache>/pipelines` is then the folder.
pub fn pipelines_override(env: Option<&OsStr>, setting: Option<&str>) -> Option<(PathBuf, PipelinesFrom)> {
    // Surrounding spaces and quotes go, as cmd keeps them (`set X="D:\a b"`);
    // a value that is no Unicode is taken as it is.
    let env = env.map(|v| v.to_str().map_or(v, |s| OsStr::new(unquoted(s))));
    if let Some(dir) = env.filter(|v| !v.is_empty()) {
        return Some((PathBuf::from(dir), PipelinesFrom::Env));
    }
    let dir = setting
        .map(unquoted)
        .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("default"))?;
    Some((PathBuf::from(dir), PipelinesFrom::Settings))
}

fn unquoted(value: &str) -> &str {
    value.trim().trim_matches('"').trim()
}

/// The path variable `name` as [`Config::load`] reads it ([`env_path_value`]):
/// `None` when unset, or empty once its spaces and quotes are gone.
pub fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).and_then(|v| env_path_value(&v))
}

/// An environment value as a path: surrounding spaces and quotes go, as cmd
/// keeps them (`set CLANCY_CACHE_DIR="D:\my cache"`); a value that is no
/// Unicode is taken as it is. Empty after that, as unset.
fn env_path_value(v: &OsStr) -> Option<PathBuf> {
    let v = v.to_str().map_or(v, |s| OsStr::new(unquoted(s)));
    if v.is_empty() { None } else { Some(PathBuf::from(v)) }
}

/// Returns `dir` as an absolute path, creating it, after checking that it is
/// outside the source tree: a cache folder kept elsewhere than under the
/// cache's root.
pub fn cache_dir_at(dir: &Path) -> Result<PathBuf> {
    let dir = std::path::absolute(dir).with_context(|| format!("resolving {}", dir.display()))?;
    ensure_outside_repo(&dir)?;
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

/// Parses a comma-separated list of store IDs (e.g. from `CLANCY_OWNED`).
pub fn parse_owned_list(value: &str) -> Vec<String> {
    unquoted(value)
        .split(',')
        .map(unquoted)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Resolves `store.owned`: `CLANCY_OWNED` overrides `clancy.toml` when set.
pub fn resolve_owned(from_file: Vec<String>, env: Option<&str>) -> Vec<String> {
    match env {
        Some(value) => parse_owned_list(value),
        None => from_file,
    }
}

/// Searches standard locations for an optional `clancy.toml`.
fn find_config_toml(data_dir: &Path) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        if exe_dir
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("bin"))
            && let Some(root) = exe_dir.parent()
        {
            candidates.push(root.join("clancy.toml"));
        }
        candidates.push(exe_dir.join("clancy.toml"));
    }
    if let Some(parent) = data_dir.parent() {
        candidates.push(parent.join("clancy.toml"));
    }
    candidates.push(data_dir.join("clancy.toml"));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("clancy.toml"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Parses `[store]` (`owned = [...]`) from a `clancy.toml` document.
/// Missing `[store]` or missing `owned` defaults to an empty list.
pub fn parse_store_toml(text: &str) -> Result<StoreConfig> {
    let mut p = TomlParser::new(text.trim_start_matches('\u{FEFF}'));
    let mut store = StoreConfig::default();
    let mut table = String::new();
    loop {
        p.skip_ws_and_comments();
        if p.eof() {
            break;
        }
        if p.peek() == Some(b'[') {
            p.pos += 1;
            let array_table = p.eat(b'[');
            let parts = p.parse_dotted_key()?;
            p.skip_inline_ws();
            if !p.eat(b']') || (array_table && !p.eat(b']')) {
                anyhow::bail!("expected closing `]` in table header");
            }
            table = parts.join(".");
            p.skip_to_eol();
            continue;
        }
        let key_parts = p.parse_dotted_key()?;
        p.skip_inline_ws();
        if !p.eat(b'=') {
            anyhow::bail!("expected `=` after key `{}`", key_parts.join("."));
        }
        p.skip_inline_ws();
        let full_key = if table.is_empty() {
            key_parts.join(".")
        } else {
            format!("{table}.{}", key_parts.join("."))
        };
        if full_key == "store.owned" {
            store.owned = p.parse_string_array()?;
        } else if full_key == "store" && p.peek() == Some(b'{') {
            if let Some(owned) = p.parse_store_inline_table()? {
                store.owned = owned;
            }
        } else {
            p.skip_value()?;
        }
        p.skip_to_eol();
    }
    Ok(store)
}

struct TomlParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> TomlParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn eat(&mut self, b: u8) -> bool {
        if self.peek() == Some(b) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn skip_inline_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.pos += 1;
        }
    }

    fn skip_to_eol(&mut self) {
        while let Some(b) = self.peek() {
            self.pos += 1;
            if b == b'\n' {
                break;
            }
        }
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
                self.pos += 1;
            }
            if self.peek() == Some(b'#') {
                self.skip_to_eol();
            } else {
                break;
            }
        }
    }

    fn parse_dotted_key(&mut self) -> Result<Vec<String>> {
        let mut parts = Vec::new();
        loop {
            self.skip_inline_ws();
            parts.push(self.parse_key_segment()?);
            self.skip_inline_ws();
            if !self.eat(b'.') {
                break;
            }
        }
        Ok(parts)
    }

    fn parse_key_segment(&mut self) -> Result<String> {
        match self.peek() {
            Some(b'"' | b'\'') => self.parse_string(),
            Some(_) => {
                let start = self.pos;
                while let Some(b) = self.peek() {
                    if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                if self.pos == start {
                    anyhow::bail!("unexpected token at byte {}", self.pos);
                }
                Ok(self.src[start..self.pos].to_owned())
            }
            None => anyhow::bail!("unexpected end of file while reading key"),
        }
    }

    fn parse_string(&mut self) -> Result<String> {
        match self.peek() {
            Some(b'"') => {
                self.pos += 1;
                let mut out = String::new();
                while let Some(b) = self.peek() {
                    if b == b'"' {
                        self.pos += 1;
                        return Ok(out);
                    }
                    if b == b'\\' {
                        self.pos += 1;
                        let esc = self.peek().context("unterminated escape sequence")?;
                        self.pos += 1;
                        match esc {
                            b'"' => out.push('"'),
                            b'\\' => out.push('\\'),
                            b'n' => out.push('\n'),
                            b'r' => out.push('\r'),
                            b't' => out.push('\t'),
                            other => {
                                out.push('\\');
                                out.push(other as char);
                            }
                        }
                    } else if b == b'\n' || b == b'\r' {
                        anyhow::bail!("unterminated string literal");
                    } else {
                        let ch = self.src[self.pos..].chars().next().context("unexpected EOF")?;
                        out.push(ch);
                        self.pos += ch.len_utf8();
                    }
                }
                anyhow::bail!("unterminated string literal")
            }
            Some(b'\'') => {
                self.pos += 1;
                let start = self.pos;
                while let Some(b) = self.peek() {
                    if b == b'\'' {
                        let s = self.src[start..self.pos].to_owned();
                        self.pos += 1;
                        return Ok(s);
                    }
                    if b == b'\n' || b == b'\r' {
                        anyhow::bail!("unterminated literal string");
                    }
                    self.pos += 1;
                }
                anyhow::bail!("unterminated literal string")
            }
            _ => anyhow::bail!("expected string at byte {}", self.pos),
        }
    }

    fn parse_string_array(&mut self) -> Result<Vec<String>> {
        if !self.eat(b'[') {
            anyhow::bail!("expected `[` for store.owned array");
        }
        let mut items = Vec::new();
        loop {
            self.skip_ws_and_comments();
            if self.eat(b']') {
                return Ok(items);
            }
            let item = self.parse_string()?;
            let trimmed = item.trim();
            if !trimmed.is_empty() {
                items.push(trimmed.to_owned());
            }
            self.skip_ws_and_comments();
            if self.eat(b',') {
                continue;
            }
            if self.eat(b']') {
                return Ok(items);
            }
            anyhow::bail!("expected `,` or `]` in store.owned array");
        }
    }

    fn parse_store_inline_table(&mut self) -> Result<Option<Vec<String>>> {
        if !self.eat(b'{') {
            anyhow::bail!("expected `{{` for inline table");
        }
        let mut owned = None;
        loop {
            self.skip_inline_ws();
            if self.eat(b'}') {
                return Ok(owned);
            }
            let parts = self.parse_dotted_key()?;
            self.skip_inline_ws();
            if !self.eat(b'=') {
                anyhow::bail!("expected `=` inside inline table");
            }
            self.skip_inline_ws();
            if parts.len() == 1 && parts[0] == "owned" {
                owned = Some(self.parse_string_array()?);
            } else {
                self.skip_value()?;
            }
            self.skip_inline_ws();
            if self.eat(b',') {
                continue;
            }
            if self.eat(b'}') {
                return Ok(owned);
            }
            anyhow::bail!("expected `,` or `}}` in inline table");
        }
    }

    fn skip_value(&mut self) -> Result<()> {
        match self.peek() {
            Some(b'[') => {
                self.pos += 1;
                let mut depth = 1usize;
                while depth > 0 && !self.eof() {
                    self.skip_ws_and_comments();
                    match self.peek() {
                        Some(b'"' | b'\'') => {
                            let _ = self.parse_string()?;
                        }
                        Some(b'[') => {
                            depth += 1;
                            self.pos += 1;
                        }
                        Some(b']') => {
                            depth -= 1;
                            self.pos += 1;
                        }
                        Some(_) => self.pos += 1,
                        None => anyhow::bail!("unterminated array"),
                    }
                }
            }
            Some(b'{') => {
                self.pos += 1;
                let mut depth = 1usize;
                while depth > 0 && !self.eof() {
                    match self.peek() {
                        Some(b'"' | b'\'') => {
                            let _ = self.parse_string()?;
                        }
                        Some(b'{') => {
                            depth += 1;
                            self.pos += 1;
                        }
                        Some(b'}') => {
                            depth -= 1;
                            self.pos += 1;
                        }
                        Some(_) => self.pos += 1,
                        None => anyhow::bail!("unterminated inline table"),
                    }
                }
            }
            Some(b'"' | b'\'') => {
                let _ = self.parse_string()?;
            }
            _ => {
                while let Some(b) = self.peek() {
                    if matches!(b, b'\n' | b'\r' | b'#' | b',' | b'}') {
                        break;
                    }
                    self.pos += 1;
                }
            }
        }
        Ok(())
    }
}

/// `%LOCALAPPDATA%/clancy/<name>` (elsewhere the XDG or home cache).
fn default_dir(name: &str) -> Result<PathBuf> {
    let base = default_base(
        std::env::var_os("LOCALAPPDATA").as_deref(),
        std::env::var_os("XDG_CACHE_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
    .context("cannot determine a user directory; set CLANCY_CACHE_DIR and CLANCY_DATA_DIR")?;
    Ok(base.join("clancy").join(name))
}

/// The folder [`default_dir`] is under: `LOCALAPPDATA`, else
/// `XDG_CACHE_HOME`, else `.cache` in `HOME`. A value that is empty or not
/// absolute is as unset (the XDG base directory rule), so the folders are
/// never made relative to whatever folder clancy was started in.
fn default_base(
    local: Option<&OsStr>,
    xdg: Option<&OsStr>,
    home: Option<&OsStr>,
) -> Option<PathBuf> {
    let absolute = |v: Option<&OsStr>| v.map(PathBuf::from).filter(|p| p.is_absolute());
    absolute(local)
        .or_else(|| absolute(xdg))
        .or_else(|| absolute(home).map(|h| h.join(".cache")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(v: &str) -> Option<&OsStr> {
        Some(OsStr::new(v))
    }

    #[test]
    fn neither_asks_for_no_pipelines_folder() {
        assert_eq!(pipelines_override(None, None), None);
    }

    #[test]
    fn the_environment_names_the_pipelines_folder() {
        assert_eq!(
            pipelines_override(env(r"D:\pso"), None),
            Some((PathBuf::from(r"D:\pso"), PipelinesFrom::Env))
        );
    }

    #[test]
    fn the_settings_file_names_the_pipelines_folder() {
        assert_eq!(
            pipelines_override(None, Some(r"E:\clancy\pipelines")),
            Some((PathBuf::from(r"E:\clancy\pipelines"), PipelinesFrom::Settings))
        );
    }

    #[test]
    fn the_environment_wins_over_the_settings_file() {
        assert_eq!(
            pipelines_override(env(r"D:\pso"), Some(r"E:\clancy\pipelines")),
            Some((PathBuf::from(r"D:\pso"), PipelinesFrom::Env))
        );
    }

    #[test]
    fn an_empty_environment_value_is_as_unset() {
        assert_eq!(pipelines_override(env(""), None), None);
        assert_eq!(
            pipelines_override(env(""), Some(r"E:\clancy\pipelines")),
            Some((PathBuf::from(r"E:\clancy\pipelines"), PipelinesFrom::Settings))
        );
    }

    #[test]
    fn default_or_nothing_in_the_settings_file_is_as_unset() {
        for nothing in ["", "   ", "default", "Default", " default ", "\"\""] {
            assert_eq!(pipelines_override(None, Some(nothing)), None, "{nothing:?}");
        }
        assert_eq!(
            pipelines_override(env(r"D:\pso"), Some("default")),
            Some((PathBuf::from(r"D:\pso"), PipelinesFrom::Env))
        );
    }

    #[test]
    fn the_settings_file_value_is_trimmed_and_unquoted() {
        assert_eq!(
            pipelines_override(None, Some("  \"E:\\my cache\\pipelines\" ")),
            Some((PathBuf::from(r"E:\my cache\pipelines"), PipelinesFrom::Settings))
        );
    }

    /// cmd keeps the quotes of `set CLANCY_PIPELINE_CACHE_DIR="D:\my pso"` and
    /// the space before `&&`; the variable is read as the file's value is.
    #[test]
    fn the_environment_value_is_trimmed_and_unquoted() {
        for value in ["\"D:\\my pso\"", "D:\\my pso ", " \"D:\\my pso\" "] {
            assert_eq!(
                pipelines_override(env(value), None),
                Some((PathBuf::from(r"D:\my pso"), PipelinesFrom::Env)),
                "{value:?}"
            );
        }
        // Quotes alone are as unset.
        assert_eq!(pipelines_override(env("\"\""), None), None);
    }

    /// A plain, unquoted value passes through byte-identical.
    #[test]
    fn a_plain_environment_value_is_taken_as_it_is() {
        assert_eq!(env_path_value(OsStr::new(r"D:\pso")), Some(PathBuf::from(r"D:\pso")));
    }

    /// cmd keeps the quotes of `set CLANCY_CACHE_DIR="D:\my pso"`; the value is
    /// read as `pipelines_override` reads it, and quotes alone are as unset.
    #[test]
    fn an_environment_path_value_is_trimmed_and_unquoted() {
        assert_eq!(
            env_path_value(OsStr::new("\"D:\\my pso\"")),
            Some(PathBuf::from(r"D:\my pso"))
        );
        assert_eq!(env_path_value(OsStr::new("\"\"")), None);
    }

    /// A folder of this test's own under the system's temporary folder.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("clancy-core-config-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_cache_folder_elsewhere_is_created_and_absolute() {
        let root = scratch("made");
        let made = cache_dir_at(&root.join("a").join("pipelines")).expect("a folder under the temporary folder");
        assert!(made.is_absolute());
        assert!(made.is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_cache_folder_that_cannot_be_made_is_refused() {
        let root = scratch("refused");
        std::fs::create_dir_all(&root).expect("the scratch folder");
        let file = root.join("a-file");
        std::fs::write(&file, b"").expect("the scratch file");
        assert!(cache_dir_at(&file.join("pipelines")).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// An empty `XDG_CACHE_HOME` (exported blank by some session scripts)
    /// or `LOCALAPPDATA` is as unset, and a relative one is ignored, as the
    /// XDG base directory rule asks: the folders must not land relative to
    /// the current folder.
    #[cfg(unix)]
    #[test]
    fn an_empty_or_relative_base_folder_is_as_unset() {
        let home = env("/home/u");
        let cache = Some(PathBuf::from("/home/u/.cache"));
        assert_eq!(default_base(None, env(""), home), cache);
        assert_eq!(default_base(env(""), None, home), cache);
        assert_eq!(default_base(env(""), env(""), home), cache);
        assert_eq!(default_base(None, env("cache"), home), cache);
        assert_eq!(default_base(None, None, env("")), None);
        assert_eq!(
            default_base(None, env("/xdg"), home),
            Some(PathBuf::from("/xdg"))
        );
        assert_eq!(
            default_base(env("/local"), env("/xdg"), home),
            Some(PathBuf::from("/local"))
        );
    }

    #[test]
    fn a_cache_folder_inside_the_source_tree_is_refused() {
        let inside = Path::new(env!("CARGO_MANIFEST_DIR")).join("pipelines-never-made");
        assert!(cache_dir_at(&inside).is_err());
        assert!(!inside.exists());
    }

    #[test]
    fn store_toml_defaults_to_empty_when_section_or_key_is_missing() {
        assert_eq!(parse_store_toml("").unwrap(), StoreConfig::default());
        assert_eq!(
            parse_store_toml("# comment\n[other]\nfoo = \"bar\"\n").unwrap(),
            StoreConfig::default()
        );
        assert_eq!(
            parse_store_toml("[store]\n").unwrap(),
            StoreConfig::default()
        );
        assert_eq!(
            parse_store_toml("[store]\nowned = []\n").unwrap(),
            StoreConfig::default()
        );
    }

    #[test]
    fn store_toml_reads_table_multiline_dotted_and_inline_forms() {
        let table = parse_store_toml(
            "\u{FEFF}[store]\nowned = [\n  \"9NBLGGH4R2V6\", # dlc 1\n  '9P1234567890',\n]\n",
        )
        .unwrap();
        assert_eq!(table.owned, vec!["9NBLGGH4R2V6", "9P1234567890"]);

        let dotted = parse_store_toml("store.owned = [\"9AAA\", \"9BBB\"]\n").unwrap();
        assert_eq!(dotted.owned, vec!["9AAA", "9BBB"]);

        let inline = parse_store_toml("store = { owned = [\"9CCC\"] }\n").unwrap();
        assert_eq!(inline.owned, vec!["9CCC"]);
    }

    #[test]
    fn clancy_owned_env_parses_comma_separated_and_overrides_toml() {
        assert_eq!(
            parse_owned_list(" 9NBLGGH4R2V6 , 9P1234567890 , "),
            vec!["9NBLGGH4R2V6", "9P1234567890"]
        );
        assert_eq!(
            parse_owned_list("\"9AAA,9BBB\""),
            vec!["9AAA", "9BBB"]
        );
        assert!(parse_owned_list("").is_empty());

        let from_file = vec!["9FROM_FILE".to_owned()];
        assert_eq!(resolve_owned(from_file.clone(), None), vec!["9FROM_FILE"]);
        assert_eq!(
            resolve_owned(from_file.clone(), Some("9FROM_ENV1, 9FROM_ENV2")),
            vec!["9FROM_ENV1", "9FROM_ENV2"]
        );
        assert!(resolve_owned(from_file, Some("")).is_empty());
    }
}
