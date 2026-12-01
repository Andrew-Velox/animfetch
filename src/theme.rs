//! Colour themes: a scheme for the whole terminal, with the fetch to match.
//!
//! The terminal is told its colours with the usual `OSC` sequences, so this
//! works in any terminal that lets a program set them, and touches none of its
//! files. The config only keeps the theme's name; the colours are sent again
//! each time animfetch draws on a terminal.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Deserialize;

use crate::bonsai::LeavesChoice;
use crate::color::{Color, Gradient, Rgb, parse_hex};
use crate::config::{ColorSource, Config};
use crate::palette;

/// The name that stands for no theme: the terminal's own colours.
pub const NONE: &str = "default";

macro_rules! builtin {
    ($($name:literal),+ $(,)?) => {
        &[$((
            $name,
            include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/themes/", $name, ".toml")),
        )),+]
    };
}

/// The themes that come with the program, in the order they are listed.
const BUILTIN: &[(&str, &str)] = builtin![
    "catppuccin-mocha",
    "catppuccin-latte",
    "dracula",
    "nord",
    "gruvbox-dark",
    "gruvbox-light",
    "tokyo-night",
    "rose-pine",
    "everforest",
    "solarized-dark",
    "solarized-light",
    "kanagawa",
];

/// A theme as its file writes it. Colours and nothing else, so a file passed
/// around can put no text of its own on a terminal.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    description: String,
    background: Color,
    foreground: Color,
    cursor: Option<Color>,
    selection_background: Option<Color>,
    selection_foreground: Option<Color>,
    colors: [Color; 16],
    accent: Option<Color>,
    value: Option<Color>,
    gradient: Option<Gradient>,
    #[serde(default)]
    leaves: LeavesChoice,
}

#[derive(Debug, Clone)]
pub struct Theme {
    pub name: String,
    pub description: String,
    background: Rgb,
    foreground: Rgb,
    cursor: Rgb,
    selection: (Rgb, Rgb),
    /// The terminal's sixteen, black first.
    colors: [Rgb; 16],
    accent: Rgb,
    value: Rgb,
    gradient: Gradient,
    leaves: LeavesChoice,
}

impl Theme {
    fn parse(name: &str, text: &str) -> Result<Self, String> {
        let file: File =
            toml::from_str(text).map_err(|e| format!("theme {name:?}: {}", e.message()))?;
        let colors = file.colors.map(|c| c.0);
        let (background, foreground) = (file.background.0, file.foreground.0);
        let or = |given: Option<Color>, otherwise| given.map_or(otherwise, |c| c.0);

        Ok(Self {
            name: name.to_string(),
            description: file
                .description
                .chars()
                .filter(|c| !c.is_control())
                .collect(),
            background,
            foreground,
            cursor: or(file.cursor, foreground),
            selection: (
                or(file.selection_background, foreground),
                or(file.selection_foreground, background),
            ),
            colors,
            accent: or(file.accent, colors[4]),
            value: or(file.value, foreground),
            gradient: file
                .gradient
                .filter(|g| !g.is_empty())
                .unwrap_or_else(|| Gradient::new(vec![colors[5], colors[4], colors[6]])),
            leaves: file.leaves,
        })
    }

    /// The colour that stands for it in a list.
    pub fn swatch(&self) -> Rgb {
        self.accent
    }

    /// What gives a terminal these colours.
    pub fn sequences(&self) -> String {
        let hex = |Rgb(r, g, b): Rgb| format!("#{r:02x}{g:02x}{b:02x}");
        let mut out = String::new();
        for (i, &color) in self.colors.iter().enumerate() {
            out.push_str(&format!("\x1b]4;{i};{}\x1b\\", hex(color)));
        }
        for (code, color) in [
            (10, self.foreground),
            (11, self.background),
            (12, self.cursor),
            (17, self.selection.0),
            (19, self.selection.1),
        ] {
            out.push_str(&format!("\x1b]{code};{}\x1b\\", hex(color)));
        }
        out
    }

    /// Dress the fetch to match: its colours in place of the config's, and of
    /// any palette file's. `leaves` says whether the trees are to follow too.
    pub fn dress(&self, cfg: &mut Config, leaves: bool) {
        cfg.color_source = ColorSource::Config;
        cfg.accent = Color(self.accent);
        cfg.value = Color(self.value);
        cfg.gradient = self.gradient.clone();
        if leaves {
            cfg.bonsai_leaves = self.leaves;
        }
    }
}

/// What gives a terminal back the colours it is configured with.
pub fn reset() -> String {
    [104, 110, 111, 112, 117, 119]
        .map(|code| format!("\x1b]{code}\x1b\\"))
        .concat()
}

/// The name for following the desktop's colours as they change.
pub const AUTO: &str = "auto";

/// The terminal colours a desktop theming tool generated, from the first of
/// `files` that holds a whole set of them.
pub fn desktop(files: &[String]) -> Option<Theme> {
    files
        .iter()
        .map(|file| expand(file))
        .find_map(|path| from_terminal_file(&std::fs::read_to_string(path).ok()?))
}

/// Read a theme from the `name #rrggbb` lines of a kitty colour file, which is
/// what matugen, pywal and wallust all write. `None` unless the background,
/// the foreground and all sixteen are there: half a set, as a file caught while
/// being written holds, would leave a terminal unreadable.
fn from_terminal_file(text: &str) -> Option<Theme> {
    let mut found = std::collections::BTreeMap::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        if let (Some(name), Some(value)) = (words.next(), words.next())
            && value.starts_with('#')
            && let Some(color) = parse_hex(value)
        {
            found.insert(name, color);
        }
    }
    let get = |name: &str| found.get(name).copied();
    let background = get("background")?;
    let foreground = get("foreground")?;
    let mut colors = [background; 16];
    for (i, slot) in colors.iter_mut().enumerate() {
        *slot = get(&format!("color{i}"))?;
    }
    Some(Theme {
        name: AUTO.to_string(),
        description: String::new(),
        background,
        foreground,
        cursor: get("cursor").unwrap_or(foreground),
        selection: (
            get("selection_background").unwrap_or(foreground),
            get("selection_foreground").unwrap_or(background),
        ),
        colors,
        accent: colors[4],
        value: foreground,
        gradient: Gradient::new(vec![colors[5], colors[4], colors[6]]),
        leaves: LeavesChoice::default(),
    })
}

fn expand(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) if !home.is_empty() => Path::new(&home).join(rest),
        _ => PathBuf::from(path),
    }
}

/// Dress `cfg` to follow the desktop, and return what gives the terminal the
/// desktop's colours. The fetch takes the roles of a palette file where there
/// is one, as `--palette` does, and the terminal colours otherwise. `leaves`
/// says whether the trees are to follow too.
pub fn follow(cfg: &mut Config, leaves: bool) -> String {
    let colours = desktop(&cfg.theme_files);
    cfg.color_source = ColorSource::Palette;
    if palette::apply(cfg).is_none()
        && let Some(theme) = &colours
    {
        theme.dress(cfg, false);
    }
    if leaves {
        cfg.bonsai_leaves = LeavesChoice::nearest(cfg.accent.0);
    }
    // With no colours to be had, the terminal's own are the desktop's.
    colours.map_or_else(reset, |theme| theme.sequences())
}

/// Notices when the desktop's terminal colours are rewritten.
pub struct Follow {
    files: Vec<String>,
    seen: Vec<Option<SystemTime>>,
}

impl Follow {
    /// Watches nothing unless `cfg` is following the desktop.
    pub fn new(cfg: &Config) -> Self {
        let files = if cfg.theme == AUTO {
            cfg.theme_files.clone()
        } else {
            Vec::new()
        };
        let seen = times(&files);
        Self { files, seen }
    }

    /// True once after any of the files appears, goes or is rewritten.
    pub fn changed(&mut self) -> bool {
        let now = times(&self.files);
        let changed = now != self.seen;
        self.seen = now;
        changed
    }
}

fn times(files: &[String]) -> Vec<Option<SystemTime>> {
    files
        .iter()
        .map(|file| std::fs::metadata(expand(file)).ok()?.modified().ok())
        .collect()
}

/// The folder your own themes go in.
fn folder(config_dir: &Path) -> PathBuf {
    config_dir.join("themes")
}

/// Every theme: the built-in ones, then your own. One of yours replaces a
/// built-in of the same name. The second list says what is wrong with any file
/// that could not be used.
pub fn all(config_dir: Option<&Path>) -> (Vec<Theme>, Vec<String>) {
    let mut themes = Vec::new();
    let mut wrong = Vec::new();
    for (name, text) in BUILTIN {
        match Theme::parse(name, text) {
            Ok(theme) => themes.push(theme),
            Err(why) => wrong.push(why),
        }
    }

    let mut files: Vec<PathBuf> = config_dir
        .and_then(|dir| std::fs::read_dir(folder(dir)).ok())
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "toml"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();

    for path in files {
        let Some(name) = path.file_stem().and_then(|n| n.to_str()) else {
            continue;
        };
        if name == NONE || name == AUTO {
            wrong.push(format!("theme {name:?}: that name already means something"));
            continue;
        }
        let read = std::fs::read_to_string(&path)
            .map_err(|e| format!("theme {name:?}: {e}"))
            .and_then(|text| Theme::parse(name, &text));
        match read {
            Ok(theme) => match themes.iter_mut().find(|t| t.name == theme.name) {
                Some(existing) => *existing = theme,
                None => themes.push(theme),
            },
            Err(why) => wrong.push(why),
        }
    }
    (themes, wrong)
}

/// The theme called `name`, or why there is none to use.
pub fn find(config_dir: Option<&Path>, name: &str) -> Result<Theme, String> {
    let (themes, wrong) = all(config_dir);
    if let Some(theme) = themes.into_iter().find(|t| t.name == name) {
        return Ok(theme);
    }
    let mine = format!("theme {name:?}: ");
    Err(wrong
        .into_iter()
        .find(|why| why.starts_with(&mine))
        .unwrap_or_else(|| format!("no theme named {name:?}; try --list-themes")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Choice;

    #[test]
    fn every_built_in_theme_reads() {
        let (themes, wrong) = all(None);
        assert!(wrong.is_empty(), "{wrong:#?}");
        assert_eq!(themes.len(), BUILTIN.len());
        for theme in &themes {
            assert!(!theme.description.is_empty(), "{}", theme.name);
            // Text that cannot be told from its background is no theme.
            let apart = (theme.foreground.luma() - theme.background.luma()).abs();
            assert!(apart > 0.25, "{}: {apart}", theme.name);
        }
    }

    #[test]
    fn the_sequences_set_all_sixteen_and_the_rest() {
        let out = find(None, "nord").unwrap().sequences();
        for i in 0..16 {
            assert!(out.contains(&format!("\x1b]4;{i};#")), "colour {i}");
        }
        assert!(out.contains("\x1b]11;#2e3440\x1b\\"), "{out:?}");
        assert!(out.contains("\x1b]10;#d8dee9\x1b\\"), "{out:?}");
        assert_eq!(out.matches("\x1b]").count(), 21);
        assert_eq!(out.matches("\x1b\\").count(), 21);
    }

    #[test]
    fn reset_undoes_each_kind_of_colour_set() {
        let out = reset();
        for code in [104, 110, 111, 112, 117, 119] {
            assert!(out.contains(&format!("\x1b]{code}\x1b\\")), "{code}");
        }
    }

    #[test]
    fn the_fetch_is_dressed_to_match() {
        let theme = find(None, "dracula").unwrap();
        let mut cfg = Config {
            color_source: ColorSource::Palette,
            ..Config::default()
        };
        theme.dress(&mut cfg, true);
        assert_eq!(cfg.color_source, ColorSource::Config);
        assert_eq!(cfg.accent.0, Rgb(0xbd, 0x93, 0xf9));
        assert_eq!(cfg.bonsai_leaves.word(), "violet");

        let mut kept = Config::default();
        theme.dress(&mut kept, false);
        assert_eq!(kept.bonsai_leaves.word(), "auto");
    }

    /// A kitty colour file as a desktop tool writes it, comments and all.
    fn generated(background: &str, blue: &str) -> String {
        let mut text = format!(
            "background            {background}\nforeground            #e0e0e0\n"
        );
        for i in 0..16 {
            let colour = if i == 4 { blue } else { "#777777" };
            text.push_str(&format!("color{i}   {colour}\n"));
        }
        text + "cursor  #e0e0e0\ncolor232  #313300\ncolor240  #313300 // a note\n"
    }

    #[test]
    fn the_desktops_terminal_colours_are_read_whole_or_not_at_all() {
        let theme = from_terminal_file(&generated("#101010", "#88cc66")).unwrap();
        assert_eq!(theme.background, Rgb(0x10, 0x10, 0x10));
        assert_eq!(theme.accent, Rgb(0x88, 0xcc, 0x66));

        let whole = generated("#101010", "#88cc66");
        let half = &whole[..whole.find("color9").unwrap()];
        assert!(from_terminal_file(half).is_none(), "a file being written");
        assert!(from_terminal_file("").is_none());
    }

    #[test]
    fn following_the_desktop_dresses_the_fetch_and_the_leaves() {
        let dir = std::env::temp_dir().join(format!("animfetch-follow-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("kitty.conf");
        std::fs::write(&file, generated("#101010", "#3366ee")).unwrap();
        let base = Config {
            theme: AUTO.into(),
            theme_files: vec![dir.join("none").display().to_string(), file.display().to_string()],
            palette_files: Vec::new(),
            ..Config::default()
        };

        let mut cfg = base.clone();
        let sequences = follow(&mut cfg, true);
        assert!(sequences.contains("\x1b]11;#101010\x1b\\"), "{sequences:?}");
        assert_eq!(cfg.accent.0, Rgb(0x33, 0x66, 0xee));
        assert_eq!(cfg.bonsai_leaves.word(), "sky", "a blue desktop, blue leaves");

        let mut kept = base.clone();
        follow(&mut kept, false);
        assert_eq!(kept.bonsai_leaves.word(), "auto");

        // A rewrite is noticed once, and only while following.
        let mut watch = Follow::new(&base);
        let mut idle = Follow::new(&Config {
            theme: String::new(),
            ..base.clone()
        });
        assert!(!watch.changed());
        std::fs::remove_file(&file).unwrap();
        assert!(watch.changed());
        assert!(!watch.changed());
        assert!(!idle.changed());

        // Nothing to read: the terminal keeps the colours it is set up with.
        assert_eq!(follow(&mut base.clone(), true), reset());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_theme_holds_colours_and_nothing_else() {
        let good = "background = \"#000000\"\nforeground = \"#ffffff\"\ncolors = [".to_string()
            + &"\"#111111\",".repeat(16)
            + "]\n";
        let theme = Theme::parse("mine", &good).unwrap();
        assert_eq!(theme.cursor, theme.foreground);
        assert_eq!(theme.accent, theme.colors[4]);

        for bad in [
            good.clone() + "footer = \"hi\"\n",
            good.replace("\"#ffffff\"", "\"\\u001b]0;x\""),
            good.replacen("\"#111111\",", "", 1),
        ] {
            let why = Theme::parse("mine", &bad).unwrap_err();
            assert!(why.starts_with("theme \"mine\": "), "{why}");
        }
    }

    #[test]
    fn your_own_theme_is_listed_but_cannot_take_the_name_for_none() {
        let dir = std::env::temp_dir().join(format!("animfetch-colours-{}", std::process::id()));
        std::fs::create_dir_all(folder(&dir)).unwrap();
        let text = include_str!("../assets/themes/nord.toml");
        std::fs::write(folder(&dir).join("mine.toml"), text).unwrap();
        std::fs::write(folder(&dir).join("default.toml"), text).unwrap();
        std::fs::write(folder(&dir).join("auto.toml"), text).unwrap();

        let (themes, wrong) = all(Some(&dir));
        assert_eq!(themes.len(), BUILTIN.len() + 1);
        assert_eq!(wrong.len(), 2, "{wrong:?}");
        assert!(find(Some(&dir), "mine").is_ok());

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
