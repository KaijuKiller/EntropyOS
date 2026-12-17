//! Installed applications, from their freedesktop `.desktop` entries, and
//! launching them.

use std::{
    collections::BTreeMap,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Debug, Clone, PartialEq)]
pub struct App {
    /// File name, e.g. `org.ladybird.Ladybird.desktop`.
    pub id: String,
    pub name: String,
    pub exec: String,
    pub icon: Option<String>,
    pub categories: Vec<String>,
    pub terminal: bool,
    pub wm_class: Option<String>,
}

/// The step menu's Applications submenus: (title, freedesktop main categories).
pub const GROUPS: &[(&str, &[&str])] = &[
    ("Internet", &["Network"]),
    ("Office", &["Office"]),
    ("Graphics", &["Graphics"]),
    ("Sound & Video", &["AudioVideo", "Audio", "Video"]),
    ("Development", &["Development"]),
    ("Games", &["Game"]),
    ("Education", &["Education", "Science"]),
    ("System", &["System", "Settings"]),
    ("Utilities", &["Utility"]),
];

pub const OTHER: &str = "Other";

impl App {
    pub fn group(&self) -> &'static str {
        for (title, cats) in GROUPS {
            if self.categories.iter().any(|c| cats.contains(&c.as_str())) {
                return title;
            }
        }
        OTHER
    }

    /// The command line with the field codes (%f, %U, …) taken out.
    pub fn command(&self) -> String {
        let mut out = String::new();
        let mut chars = self.exec.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '%' {
                match chars.next() {
                    Some('%') => out.push('%'),
                    Some('c') => out.push_str(&shell_quote(&self.name)),
                    _ => {}
                }
            } else {
                out.push(c);
            }
        }
        let cmd = out.split_whitespace().collect::<Vec<_>>().join(" ");
        if self.terminal {
            let term = crate::config::ShellConfig::load().apps.terminal;
            in_terminal(&term, &self.window_id(), &cmd)
        } else {
            cmd
        }
    }

    /// The app id a terminal app's window gets (see [`in_terminal`]): the
    /// desktop file's name when it is already reverse-DNS, else
    /// `os.entropy.<name>`. Ghostty (GTK) only accepts dotted ids, so every
    /// terminal gets the same form.
    pub fn window_id(&self) -> String {
        window_id(self.id.trim_end_matches(".desktop"))
    }

    /// Whether a window's app id belongs to this app.
    pub fn matches_app_id(&self, app_id: &str) -> bool {
        let a = app_id.to_ascii_lowercase();
        let stem = self.id.trim_end_matches(".desktop").to_ascii_lowercase();
        a == stem
            || (self.terminal && a == self.window_id().to_ascii_lowercase())
            || stem.rsplit('.').next() == Some(a.as_str())
            || self
                .wm_class
                .as_deref()
                .is_some_and(|w| w.eq_ignore_ascii_case(app_id))
            || self
                .exec
                .split_whitespace()
                .next()
                .and_then(|e| e.rsplit('/').next())
                .is_some_and(|e| e.eq_ignore_ascii_case(app_id))
    }
}

/// A valid GApplication id for `name`: kept if it already has a dot,
/// otherwise `os.entropy.<name>`, with characters GTK refuses made `_`.
pub fn window_id(name: &str) -> String {
    let full = if name.contains('.') { name.to_string() } else { format!("os.entropy.{name}") };
    full.split('.')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let p: String = p
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
                .collect();
            if p.starts_with(|c: char| c.is_ascii_digit()) { format!("_{p}") } else { p }
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// `cmd` in its own window of the terminal `term`, with the window's app id
/// set to `id`. Then the dock and window lists show the app's own block and
/// icon rather than one more terminal. Terminals we don't know just get `-e`.
pub fn in_terminal(term: &str, id: &str, cmd: &str) -> String {
    let prog = term.split_whitespace().next().unwrap_or("");
    let prog = prog.rsplit('/').next().unwrap_or(prog);
    let id = shell_quote(id);
    match prog {
        // Without single-instance off, a running Ghostty would open the
        // window itself, under its own id.
        "ghostty" => format!("{term} --class={id} --gtk-single-instance=false -e {cmd}"),
        "foot" => format!("{term} --app-id={id} {cmd}"),
        "kitty" => format!("{term} --class={id} {cmd}"),
        "alacritty" => format!("{term} --class {id} -e {cmd}"),
        "wezterm" => format!("{term} start --class {id} -- {cmd}"),
        _ => format!("{term} -e {cmd}"),
    }
}

pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn data_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut dirs = vec![
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share")),
    ];
    let sys =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    dirs.extend(sys.split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
    dirs
}

/// Every visible app, by id. Earlier data dirs win, as the spec says.
pub fn all_apps() -> BTreeMap<String, App> {
    let mut apps = BTreeMap::new();
    let mut hidden = std::collections::HashSet::new();
    for dir in data_dirs() {
        let dir = dir.join("applications");
        let Ok(entries) = walk(&dir) else { continue };
        for (id, path) in entries {
            if apps.contains_key(&id) || hidden.contains(&id) {
                continue;
            }
            match parse(&id, &path) {
                Some(Some(app)) => {
                    apps.insert(id, app);
                }
                Some(None) => {
                    hidden.insert(id);
                }
                None => {}
            }
        }
    }
    apps
}

pub fn find(id: &str) -> Option<App> {
    for dir in data_dirs() {
        let path = dir.join("applications").join(id.replace('-', "/"));
        let flat = dir.join("applications").join(id);
        for p in [flat, path] {
            if p.is_file() {
                return parse(id, &p).flatten();
            }
        }
    }
    None
}

/// Desktop files under `dir`; ids of files in subdirectories use `-`.
fn walk(dir: &Path) -> std::io::Result<Vec<(String, PathBuf)>> {
    let mut out = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), String::new())];
    while let Some((d, prefix)) = stack.pop() {
        for e in std::fs::read_dir(&d)?.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let p = e.path();
            if p.is_dir() {
                stack.push((p, format!("{prefix}{name}-")));
            } else if name.ends_with(".desktop") {
                out.push((format!("{prefix}{name}"), p));
            }
        }
    }
    Ok(out)
}

/// `None`: unreadable. `Some(None)`: hidden on purpose (NoDisplay/Hidden),
/// which also hides same-id entries in later dirs.
fn parse(id: &str, path: &Path) -> Option<Option<App>> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(parse_str(id, &text))
}

pub fn parse_str(id: &str, text: &str) -> Option<App> {
    let mut in_main = false;
    let mut f: BTreeMap<&str, &str> = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            f.entry(k.trim()).or_insert(v.trim());
        }
    }
    if f.get("Type") != Some(&"Application")
        || f.get("NoDisplay") == Some(&"true")
        || f.get("Hidden") == Some(&"true")
    {
        return None;
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let mine = |list: &str| {
        list.split(';')
            .any(|d| !d.is_empty() && desktop.split(':').any(|x| x == d))
    };
    if f.get("OnlyShowIn").is_some_and(|l| !mine(l)) || f.get("NotShowIn").is_some_and(|l| mine(l))
    {
        return None;
    }
    Some(App {
        id: id.to_string(),
        name: unescape(f.get("Name")?),
        exec: f.get("Exec")?.to_string(),
        icon: f
            .get("Icon")
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty()),
        categories: f
            .get("Categories")
            .map(|c| {
                c.split(';')
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default(),
        terminal: f.get("Terminal") == Some(&"true"),
        wm_class: f.get("StartupWMClass").map(|s| s.to_string()),
    })
}

fn unescape(s: &str) -> String {
    s.replace("\\s", " ")
        .replace("\\n", " ")
        .replace("\\t", " ")
        .replace("\\\\", "\\")
}

/// Runs a shell command detached from us, so it outlives the menu.
/// Starts `cmd` detached. A short-lived shell starts it in the background
/// and exits at once; waiting on that shell means the program is handed to
/// the session's reaper instead of becoming our zombie when it exits.
pub fn spawn(cmd: &str) {
    let r = Command::new("/bin/sh")
        .arg("-c")
        .arg(format!("{cmd} &"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .status();
    if let Err(e) = r {
        eprintln!("entropy-shell: could not run {cmd:?}: {e}");
    }
}

pub fn launch(app: &App) {
    spawn(&app.command());
}

/// The app that opens `mime` by default (xdg-mime), if it is installed.
pub fn default_for(mime: &str) -> Option<App> {
    let out = Command::new("xdg-mime")
        .args(["query", "default", mime])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if id.is_empty() { None } else { find(&id) }
}

/// What the built-in Terminal / Browser / Files steps and dock blocks open.
pub fn builtin_command(id: &str) -> Option<String> {
    let cfg = crate::config::ShellConfig::load();
    Some(match id {
        "terminal" => cfg.apps.terminal,
        "browser" => default_for("x-scheme-handler/https")
            .map(|a| a.command())
            .unwrap_or_else(|| "xdg-open about:blank".into()),
        "files" => default_for("inode/directory")
            .map(|a| a.command())
            .unwrap_or_else(|| {
                format!(
                    "xdg-open {}",
                    shell_quote(&std::env::var("HOME").unwrap_or_else(|_| "/".into()))
                )
            }),
        "keyboard" => "entropy-keyboard --toggle --desktop".into(),
        "screenshot" => {
            r#"sh -c 'sleep 0.2; grim -g "$(slurp -d)" - | wl-copy --type image/png'"#.into()
        }
        _ => return None,
    })
}

/// The app id of Settings' terminal window.
pub const SETTINGS_ID: &str = "os.entropy.settings";

/// Opens Settings at a page, in the configured terminal, as its own app.
pub fn open_settings(page: &str) {
    let term = crate::config::ShellConfig::load().apps.terminal;
    spawn(&in_terminal(
        &term,
        SETTINGS_ID,
        &format!("entropy-settings --page {}", shell_quote(page)),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_strips_field_codes() {
        let a = parse_str(
            "firefox.desktop",
            "[Desktop Entry]\nType=Application\nName=Firefox\nExec=firefox --name firefox %U\nIcon=firefox\nCategories=Network;WebBrowser;\n\n[Desktop Action new-window]\nName=New Window\nExec=firefox --new-window %U\n",
        )
        .unwrap();
        assert_eq!(a.name, "Firefox");
        assert_eq!(a.command(), "firefox --name firefox");
        assert_eq!(a.group(), "Internet");
        assert!(a.matches_app_id("firefox"));
    }

    #[test]
    fn terminal_apps_get_their_own_window_id() {
        let a = parse_str(
            "app_killer.desktop",
            "[Desktop Entry]\nType=Application\nName=app_killer\nExec=app_killer\nTerminal=true\n",
        )
        .unwrap();
        assert_eq!(a.window_id(), "os.entropy.app_killer");
        assert!(a.matches_app_id("os.entropy.app_killer"));
        assert!(a.matches_app_id("app_killer"));
        assert!(!a.matches_app_id("com.mitchellh.ghostty"));
        assert_eq!(window_id("org.Foo.Bar"), "org.Foo.Bar");
        assert_eq!(window_id("9lives"), "os.entropy._9lives");
        assert_eq!(window_id("a b"), "os.entropy.a_b");
        assert_eq!(
            in_terminal("ghostty", "os.entropy.x", "x --y"),
            "ghostty --class='os.entropy.x' --gtk-single-instance=false -e x --y"
        );
        assert_eq!(in_terminal("/usr/bin/foot", "i", "x"), "/usr/bin/foot --app-id='i' x");
        assert_eq!(in_terminal("wezterm", "i", "x"), "wezterm start --class 'i' -- x");
        assert_eq!(in_terminal("xterm", "i", "x"), "xterm -e x");
    }

    #[test]
    fn hidden_entries() {
        assert!(
            parse_str(
                "x.desktop",
                "[Desktop Entry]\nType=Application\nName=X\nExec=x\nNoDisplay=true\n"
            )
            .is_none()
        );
    }
}
