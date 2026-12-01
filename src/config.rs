//! User configuration. A missing or malformed file is never fatal: fall back to
//! defaults and report the problem afterwards.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::bonsai::{FormChoice, LeavesChoice};
use crate::color::{Color, Gradient, Rgb};
use crate::rows::{CustomRow, Override};

/// How the art is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// Half blocks: two vertical samples per cell, solid glyphs only.
    Half,
    /// Quadrant blocks: 2x2 samples per cell, for art with fine detail.
    Quad,
    /// A density ramp, configured by `ramp`. Use for a classic ASCII look.
    Ramp,
    /// The art's own characters, unresampled. For hand-drawn ASCII whose
    /// glyphs are the picture rather than a coverage mask.
    Raw,
}

/// Where the accent, value and gradient colours come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorSource {
    /// The `accent`, `value` and `gradient` keys below.
    Config,
    /// A palette file from matugen, pywal or wallust. Undefined roles fall back
    /// to the keys below, so this can only add colour, never remove it.
    Palette,
}

/// Where raw art gets its colour, when its frames carry SGR colours of their
/// own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtColor {
    /// The colours embedded in the frames.
    #[default]
    Own,
    /// Ignore the embedded colours; the gradient paints the art like plain art.
    Theme,
}

/// How a border image reaches the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BorderRender {
    /// The pictures where the terminal can show them, and no border where it
    /// cannot. Never text, unless that was asked for.
    #[default]
    Auto,
    /// Pictures, using the kitty graphics protocol.
    Image,
    /// Braille cells, which work in any terminal with colour.
    Cells,
}

impl Choice for BorderRender {
    const WORDS: &'static [(&'static str, Self)] = &[
        ("auto", BorderRender::Auto),
        ("image", BorderRender::Image),
        ("cells", BorderRender::Cells),
    ];
}

/// A setting written as one of a few words. The same table is what a config
/// file may hold, what a flag accepts, what `--save` writes back, and the list
/// of choices an error message offers, so none of them can disagree.
pub trait Choice: Copy + PartialEq + 'static {
    const WORDS: &'static [(&'static str, Self)];

    fn word(self) -> &'static str {
        Self::WORDS
            .iter()
            .find(|(_, v)| *v == self)
            .map_or("", |(w, _)| w)
    }

    fn from_word(word: &str) -> Option<Self> {
        Self::WORDS
            .iter()
            .find(|(w, _)| *w == word)
            .map(|(_, v)| *v)
    }

    /// `half, quad, ramp, or raw`, as an error message would put it.
    fn list() -> String {
        let words: Vec<&str> = Self::WORDS.iter().map(|(w, _)| *w).collect();
        match words.as_slice() {
            [] => String::new(),
            [only] => (*only).to_string(),
            [a, b] => format!("{a} or {b}"),
            [rest @ .., last] => format!("{}, or {last}", rest.join(", ")),
        }
    }
}

impl Choice for Style {
    const WORDS: &'static [(&'static str, Self)] = &[
        ("half", Style::Half),
        ("quad", Style::Quad),
        ("ramp", Style::Ramp),
        ("raw", Style::Raw),
    ];
}

impl Choice for ArtColor {
    const WORDS: &'static [(&'static str, Self)] =
        &[("own", ArtColor::Own), ("theme", ArtColor::Theme)];
}

impl Choice for InfoStyle {
    const WORDS: &'static [(&'static str, Self)] = &[
        ("classic", InfoStyle::Classic),
        ("boxed", InfoStyle::Boxed),
        ("tree", InfoStyle::Tree),
        ("sections", InfoStyle::Sections),
        ("chips", InfoStyle::Chips),
        ("iconic", InfoStyle::Iconic),
        ("card", InfoStyle::Card),
        ("minimal", InfoStyle::Minimal),
    ];
}

/// Which rows appear in the info pane, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Module {
    Os,
    Host,
    Kernel,
    Uptime,
    Packages,
    Shell,
    Wm,
    Terminal,
    Cpu,
    /// Graphics card name, with discrete or integrated when it can be told.
    Gpu,
    Memory,
    Swap,
    Disk,
    /// Resolution and refresh rate of each display with a mode set.
    Display,
    /// The desktop's UI font, from GTK's settings. Skipped without them.
    Font,
    /// Every local filesystem, one row each, as opposed to `disk`, which is
    /// the root alone.
    Disks,
    /// Charge and power state, one row per battery. Skipped on a machine
    /// without one.
    Battery,
    /// The rows you wrote under `custom`, placed where this stands.
    Custom,
    /// The CPU's temperature, from its hwmon sensor. Skipped without one.
    #[serde(rename = "temperature")]
    Temperature,
    /// The full path of `$SHELL`, as opposed to `shell`, its name.
    #[serde(rename = "shell_path")]
    ShellPath,
    /// Time since the root filesystem was created, which is when the system
    /// was installed.
    #[serde(rename = "os_age")]
    OsAge,
    /// The classic 8-swatch terminal palette strip.
    Colors,
}

/// How the info pane is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InfoStyle {
    /// `user@host`, a rule, then `Label: value` rows.
    #[default]
    Classic,
    /// Icons and short labels in a rounded box, values beside it. Reads fuller
    /// values (versions, filesystem) at the cost of a couple of subprocesses.
    Boxed,
    /// A user box over two groups, OS and PC, drawn as a tree of icons beside
    /// a column of `: value` lines. Shows a fixed set of rows.
    Tree,
    /// Titled sections (Hardware, Software, Uptime / Age) separated by rules,
    /// with a coloured dot row under them.
    Sections,
    /// Section headings and values as filled, rounded chips, with the colours
    /// as dots. Its values are short and bare, so it reads nothing extra.
    Chips,
    /// A bare coloured icon per row and no labels, under pill headings, with
    /// a row of outline shapes below.
    Iconic,
    /// A single rounded box: each row's label at the left edge and its value
    /// at the right, then a line of your own text below.
    Card,
    /// An icon and a value per row, in one colour, with no title, labels or
    /// frame: the plain list that sits beside a border ornament.
    Minimal,
}

const CLASSIC_MODULES: &[Module] = &[
    Module::Os,
    Module::Host,
    Module::Kernel,
    Module::Uptime,
    Module::Packages,
    Module::Shell,
    Module::Wm,
    Module::Terminal,
    Module::Cpu,
    Module::Memory,
    Module::Swap,
    Module::Disk,
    Module::Colors,
];

const BOXED_MODULES: &[Module] = &[
    Module::Os,
    Module::Kernel,
    Module::Wm,
    Module::Terminal,
    Module::Shell,
    Module::Cpu,
    Module::Gpu,
    Module::Disk,
    Module::Memory,
    Module::Uptime,
    Module::OsAge,
];

/// What the tree style draws: the OS group (distro, shell, terminal) and the
/// PC group (host, gpu, memory, display). `cpu` is only the PC group's heading
/// on a machine whose firmware gives no usable host name.
const TREE_MODULES: &[Module] = &[
    Module::Os,
    Module::Shell,
    Module::Terminal,
    Module::Host,
    Module::Cpu,
    Module::Gpu,
    Module::Memory,
    Module::Display,
];

/// The sections style shows these, grouped by what it knows about them.
const SECTIONS_MODULES: &[Module] = &[
    Module::Host,
    Module::Cpu,
    Module::Gpu,
    Module::Memory,
    Module::Disks,
    Module::Os,
    Module::Kernel,
    Module::Packages,
    Module::Shell,
    Module::Wm,
    Module::OsAge,
    Module::Uptime,
    Module::Battery,
    Module::Colors,
];

const CHIPS_MODULES: &[Module] = &[
    Module::Os,
    Module::Kernel,
    Module::Uptime,
    Module::Packages,
    Module::Wm,
    Module::Shell,
    Module::Terminal,
    Module::Font,
    Module::Cpu,
    Module::Gpu,
    Module::Memory,
    Module::Disk,
    Module::Colors,
];

const ICONIC_MODULES: &[Module] = &[
    Module::Uptime,
    Module::Display,
    Module::Gpu,
    Module::Memory,
    Module::Swap,
    Module::Cpu,
    Module::Temperature,
    Module::Kernel,
    Module::Wm,
    Module::ShellPath,
    Module::Packages,
    Module::Colors,
];

const CARD_MODULES: &[Module] = &[
    Module::Os,
    Module::Kernel,
    Module::Uptime,
    Module::Shell,
    Module::Wm,
    Module::OsAge,
    Module::Memory,
    Module::Cpu,
    Module::Disks,
    Module::Packages,
    Module::Custom,
];

const MINIMAL_MODULES: &[Module] = &[
    Module::Os,
    Module::Kernel,
    Module::Wm,
    Module::Shell,
    Module::Terminal,
    Module::Cpu,
    Module::Gpu,
    Module::Memory,
    Module::OsAge,
];

impl InfoStyle {
    /// The rows this style shows when `modules` is not set.
    pub fn default_modules(self) -> &'static [Module] {
        match self {
            InfoStyle::Classic => CLASSIC_MODULES,
            InfoStyle::Boxed => BOXED_MODULES,
            InfoStyle::Tree => TREE_MODULES,
            InfoStyle::Sections => SECTIONS_MODULES,
            InfoStyle::Chips => CHIPS_MODULES,
            InfoStyle::Iconic => ICONIC_MODULES,
            InfoStyle::Card => CARD_MODULES,
            InfoStyle::Minimal => MINIMAL_MODULES,
        }
    }

    /// Whether rows should be collected with their fuller values. Not free:
    /// versions of the shell and window manager come from running them.
    pub fn wants_detail(self) -> bool {
        // Chips show names and bare figures, so they ask for nothing extra.
        !matches!(
            self,
            InfoStyle::Classic | InfoStyle::Chips | InfoStyle::Iconic | InfoStyle::Card
        )
    }
}

impl Module {
    /// The name the row goes by, which is what the styles look its icon and
    /// place up by. `None` for the two modules that are not a named row: the
    /// colour swatches, and the marker where your own rows go.
    pub fn label(self) -> Option<&'static str> {
        Some(match self {
            Module::Os => "OS",
            Module::Host => "Host",
            Module::Kernel => "Kernel",
            Module::Uptime => "Uptime",
            Module::Packages => "Packages",
            Module::Shell => "Shell",
            Module::Wm => "WM",
            Module::Terminal => "Terminal",
            Module::Cpu => "CPU",
            Module::Gpu => "GPU",
            Module::Memory => "Memory",
            Module::Swap => "Swap",
            // Every filesystem is a `Disk` row, as the one root disk is.
            Module::Disk | Module::Disks => "Disk",
            Module::Display => "Display",
            Module::Font => "Font",
            Module::Battery => "Battery",
            Module::Temperature => "Temperature",
            Module::ShellPath => "Shell Path",
            Module::OsAge => "OS Age",
            Module::Custom | Module::Colors => return None,
        })
    }

    /// Whether the row's value changes while the fetch is on screen. These are
    /// the only rows `live` re-reads; the rest (OS, kernel, CPU model...) are
    /// facts about the machine, and re-reading them would be wasted work.
    pub fn is_live(self) -> bool {
        matches!(
            self,
            Module::Uptime
                | Module::Memory
                | Module::Swap
                | Module::Disk
                | Module::Disks
                | Module::Battery
                | Module::Temperature
        )
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// A colour theme for the whole terminal, with the fetch to match. Empty
    /// is none.
    pub theme: String,
    /// Where `theme = "auto"` finds the desktop's terminal colours: kitty
    /// colour files, preferred first. `~/` is expanded.
    pub theme_files: Vec<String>,
    /// Set when a flag chose the leaf colour, which a theme then leaves alone.
    #[serde(skip)]
    pub leaves_chosen: bool,
    /// Directory name under `<config>/anim/`, or the bundled animation.
    pub animation: String,
    /// The style of bonsai, when `animation` is `bonsai`.
    pub bonsai_form: FormChoice,
    /// The leaf colour of a grown tree: `auto` is its own.
    pub bonsai_leaves: LeavesChoice,
    /// Which tree to grow: the same number grows the same one. `0` grows a new
    /// one every time.
    pub bonsai_seed: u32,
    /// How the bonsai is drawn: `auto` is real pixels where the terminal shows
    /// pictures and blocks of text elsewhere; `cells` is always text.
    pub bonsai_render: BorderRender,
    /// Frames per second. Also the cadence at which input is drained.
    pub fps: f32,
    /// How the art is drawn. `ramp` only applies when this is `"ramp"`.
    pub style: Style,
    /// Where raw art's colour comes from: the file's own, or the theme's.
    pub art_color: ArtColor,
    /// Density ramp, lowest coverage first. Must be at least one character.
    pub ramp: String,
    /// Vertical colour ramp applied down the art.
    pub gradient: Gradient,
    /// Scroll the gradient through the art as it animates.
    pub gradient_scroll: bool,
    /// Colour for `user@host` and info labels.
    pub accent: Color,
    /// Colour for info values.
    pub value: Color,
    /// Take the colours above as written, or look them up in a palette file.
    pub color_source: ColorSource,
    /// Candidate palette files, preferred first. `~/` is expanded.
    pub palette_files: Vec<String>,
    /// Names to look up in that file. Anything missing keeps the fixed colour.
    pub palette_accent: String,
    pub palette_value: String,
    /// Gradient stops, in order. An empty result keeps `gradient`.
    pub palette_gradient: Vec<String>,
    /// Blank columns between the art and the info pane.
    pub gap: usize,
    /// Largest box the art may occupy, aspect ratio kept. 0 means fill.
    /// Both caps matter: a wide, short animation slips under a height cap alone.
    pub width: usize,
    pub height: usize,
    /// Seconds the startup form (`--play`) animates before handing back.
    pub play_seconds: f32,
    /// Draw the animation. Off, the info (and any border) is the whole pane.
    pub art: bool,
    /// How the info pane is laid out.
    pub info_style: InfoStyle,
    /// Draw an icon beside each label in styles that have them. They are Nerd
    /// Font glyphs, which render as empty boxes without one.
    pub icons: bool,
    /// Keep the info rows whose numbers move current while the fetch is pinned
    /// or interactive. Off by default, so an update never changes a fetch.
    pub live: bool,
    /// Seconds between refreshes when `live` is on. Clamped to 0.5-60.
    pub live_interval: f32,
    /// Emit colour. Forced off when piped or when `NO_COLOR` is set. Off, the
    /// output carries no colour codes at all and so takes the terminal's own.
    pub color: bool,
    /// Draw in shades of grey: colour is still sent, with no hue in it, so the
    /// light and dark of the art and the text stay. Set by `--no-color`.
    pub gray: bool,
    /// Rows to show, in order. Unset means the preset for `info_style`; set,
    /// it wins whatever the style is.
    pub modules: Option<Vec<Module>>,
    /// Rows of your own text or command. They appear where `custom` is in
    /// `modules`, and only in the styles that list rows freely.
    pub custom: Vec<CustomRow>,
    /// Changes to built-in rows: a name of your own, and text or a command in
    /// place of the system's reading. Keyed by module name.
    #[serde(deserialize_with = "overrides_for_modules_with_a_label")]
    pub overrides: BTreeMap<Module, Override>,
    /// Seconds a `command` may take before its row is dropped. Clamped to
    /// 0.1-10. Commands start together, so this bounds all of them at once.
    pub command_timeout: f32,
    /// A line of your own text, in the styles that have room for one.
    pub footer: String,
    /// An ornament down the left edge of the fetch: the name of a bundled or
    /// your own image, or a path to a PNG. Empty is none.
    pub border_left: String,
    /// An ornament along the bottom. The image is upright and is turned a
    /// quarter clockwise.
    pub border_bottom: String,
    /// How borders are drawn.
    pub border_render: BorderRender,
    /// Rows to raise the bottom picture by, closer to the info. May be a
    /// fraction. Only pictures can be raised by part of a row.
    pub border_bottom_lift: f32,
    /// Columns to move the bottom picture to the right by, away from the left
    /// border's edge. May be a fraction; only pictures move by part of one.
    pub border_bottom_shift: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: String::new(),
            theme_files: vec![
                "~/.local/state/quickshell/user/generated/terminal/kitty-theme.conf".into(),
                "~/.cache/wal/colors-kitty.conf".into(),
                "~/.cache/wallust/colors-kitty.conf".into(),
                "~/.config/kitty/colors.conf".into(),
                "~/.config/kitty/themes/matugen.conf".into(),
            ],
            leaves_chosen: false,
            animation: crate::anim::DEFAULT_NAME.into(),
            bonsai_form: FormChoice::default(),
            bonsai_leaves: LeavesChoice::default(),
            bonsai_seed: 0,
            bonsai_render: BorderRender::Auto,
            fps: 12.0,
            style: Style::Half,
            art_color: ArtColor::Own,
            ramp: " ░▒▓█".into(),
            gradient: Gradient::new(vec![
                Rgb(0xf5, 0xc9, 0x5c),
                Rgb(0xf1, 0x7f, 0x5b),
                Rgb(0xf4, 0x5c, 0x82),
                Rgb(0xb0, 0x7c, 0xf4),
                Rgb(0x74, 0xa4, 0xff),
            ]),
            // Off by default: a gradient that crawls through the art draws the
            // eye away from the terminal, which is the thing you are meant to be
            // looking at.
            gradient_scroll: false,
            accent: Color(Rgb(0x74, 0xa4, 0xff)),
            value: Color(Rgb(0xc8, 0xcc, 0xd4)),
            // Off by default, so an update never repaints someone's fetch.
            color_source: ColorSource::Config,
            palette_files: vec![
                "~/.local/state/quickshell/user/generated/colors.json".into(),
                "~/.cache/wal/colors.json".into(),
                "~/.cache/wallust/colors.json".into(),
            ],
            // Material You names. pywal/wallust use `color0`..`color15`.
            palette_accent: "primary".into(),
            palette_value: "on_surface".into(),
            palette_gradient: vec!["primary".into(), "secondary".into(), "tertiary".into()],
            gap: 4,
            // About the size of a distro logo in a conventional fetch.
            width: 56,
            height: 20,
            play_seconds: 3.0,
            art: true,
            info_style: InfoStyle::Classic,
            icons: true,
            live: false,
            live_interval: 2.0,
            color: true,
            gray: false,
            modules: None,
            custom: Vec::new(),
            overrides: BTreeMap::new(),
            command_timeout: 1.0,
            footer: String::new(),
            border_left: String::new(),
            border_bottom: String::new(),
            border_render: BorderRender::Auto,
            border_bottom_lift: 2.15,
            border_bottom_shift: 12.0,
        }
    }
}

/// `overrides`, refusing the modules that are not a named row: there is no
/// row there to rename, and say so rather than accept a table that does nothing.
fn overrides_for_modules_with_a_label<'de, D>(de: D) -> Result<BTreeMap<Module, Override>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error;

    let map = BTreeMap::<Module, Override>::deserialize(de)?;
    for module in map.keys() {
        if module.label().is_none() {
            let name = format!("{module:?}").to_lowercase();
            return Err(D::Error::custom(format!(
                "`overrides.{name}`: {name} is not a row with a name to change \
                 (your own rows are set under `custom`)"
            )));
        }
    }
    Ok(map)
}

impl Config {
    /// Frame interval from `fps`, clamped to what a terminal can keep up with.
    pub fn frame_interval(&self) -> std::time::Duration {
        let fps = self.fps.clamp(1.0, 120.0);
        std::time::Duration::from_secs_f32(1.0 / fps)
    }

    /// The rows to show: the configured list, else the style's own.
    pub fn modules(&self) -> &[Module] {
        self.modules
            .as_deref()
            .unwrap_or_else(|| self.info_style.default_modules())
    }

    /// Whether the user has put their own text or command in place of this
    /// module's reading, which is then not the system's to refresh.
    pub fn is_replaced(&self, module: Module) -> bool {
        self.overrides
            .get(&module)
            .is_some_and(|o| o.source.is_some())
    }

    /// How long a `command` row may take, clamped so a typo can neither skip
    /// every command nor hold the fetch for a minute.
    pub fn command_timeout(&self) -> std::time::Duration {
        std::time::Duration::from_secs_f32(self.command_timeout.clamp(0.1, 10.0))
    }

    /// How often live rows are re-read, clamped so a typo can neither spin the
    /// loop nor leave the numbers frozen for minutes.
    pub fn live_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs_f32(self.live_interval.clamp(0.5, 60.0))
    }

    /// Columns the art may occupy, given how many are actually available.
    pub fn width(&self, available: usize) -> usize {
        if self.width == 0 {
            available
        } else {
            self.width.min(available)
        }
    }

    /// Rows the fetch may occupy, given how many are actually available.
    pub fn height(&self, available: usize) -> usize {
        if self.height == 0 {
            available
        } else {
            self.height.min(available)
        }
    }

    /// The density ramp as characters, never empty.
    pub fn ramp(&self) -> Vec<char> {
        let ramp: Vec<char> = self.ramp.chars().collect();
        if ramp.is_empty() {
            vec![' ', '█']
        } else {
            ramp
        }
    }

    /// A colour as it will be drawn: itself, or its grey under `gray`.
    pub fn tone(&self, color: Rgb) -> Rgb {
        if self.gray { color.gray() } else { color }
    }

    /// Whether the rows of the terminal's own palette colours are shown. They
    /// are nothing but colour, so grey has no use for them.
    pub fn swatches(&self) -> bool {
        self.color && !self.gray
    }

    /// How to turn coverage into glyphs, for the configured style.
    pub fn ink<'a>(&self, ramp: &'a [char]) -> crate::anim::Ink<'a> {
        match self.style {
            Style::Half => crate::anim::Ink::Half,
            Style::Quad => crate::anim::Ink::Quad,
            Style::Ramp => crate::anim::Ink::Ramp(ramp),
            // `theme` hands the art back plain, so the gradient applies to it
            // exactly as it would to escape-free art.
            Style::Raw => crate::anim::Ink::Raw {
                color: self.color && self.art_color == ArtColor::Own,
            },
        }
    }
}

/// `$XDG_CONFIG_HOME/animfetch`, else `$HOME/.config/animfetch`.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(Path::new(&xdg).join("animfetch"));
    }
    let home = std::env::var_os("HOME").filter(|v| !v.is_empty())?;
    Some(Path::new(&home).join(".config").join("animfetch"))
}

/// Load `config.toml`. Returns defaults plus a warning if the file is broken.
pub fn load(dir: Option<&Path>) -> (Config, Option<String>) {
    let Some(path) = dir.map(|d| d.join("config.toml")) else {
        return (Config::default(), None);
    };

    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        // Absent config is the normal case, not a problem worth reporting.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return (Config::default(), None);
        }
        Err(e) => {
            return (Config::default(), Some(format!("{}: {e}", path.display())));
        }
    };

    match toml::from_str(&text) {
        Ok(cfg) => (cfg, None),
        Err(e) => {
            // Which line, so a mistake in a long file is found without a hunt.
            let line = e
                .span()
                .map(|span| text[..span.start.min(text.len())].matches('\n').count() + 1)
                .map(|n| format!(":{n}"))
                .unwrap_or_default();
            (
                Config::default(),
                Some(format!("{}{line}: {}", path.display(), e.message())),
            )
        }
    }
}

/// Write `key = value` into the config, creating it if needed.
pub fn set_key(dir: &Path, key: &str, value: &str) -> std::io::Result<PathBuf> {
    set_keys(dir, &[(key, value.to_string())])
}

/// Write several top-level settings into the config, creating it if needed.
///
/// Edits the file as text so comments and every key left at its default
/// survive; reserialising the parsed config would discard both. A trailing
/// comment on a line being replaced is the one thing this loses.
pub fn set_keys(dir: &Path, settings: &[(&str, String)]) -> std::io::Result<PathBuf> {
    use std::io::{Error, ErrorKind};

    std::fs::create_dir_all(dir)?;
    let path = dir.join("config.toml");

    let existing = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let out = rewrite(&existing, settings);

    // A file that reads must go on reading. One already broken is its owner's
    // to mend, and still takes the setting.
    if toml::from_str::<Config>(&existing).is_ok()
        && let Err(e) = toml::from_str::<Config>(&out)
    {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!(
                "{} was left alone, as writing to it would break it: {}",
                path.display(),
                e.message()
            ),
        ));
    }

    std::fs::write(&path, out)?;
    Ok(path)
}

/// `text` with each setting in place of the line that made it, or added where
/// a top-level key can still go: above the first table.
fn rewrite(text: &str, settings: &[(&str, String)]) -> String {
    // The key itself, not another that begins with it: `live` must not take
    // over the `live_interval` line.
    let assigns = |line: &str, key: &str| {
        line.trim_start()
            .strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    };
    let mut done = vec![false; settings.len()];
    let mut out = String::with_capacity(text.len() + settings.len() * 32);
    let add_missing = |out: &mut String, done: &mut [bool]| {
        for ((key, value), done) in settings.iter().zip(done) {
            if !*done {
                *done = true;
                out.push_str(&format!("{key} = {value}\n"));
            }
        }
    };

    let mut lines = text.lines();
    let mut in_table = false;
    while let Some(line) = lines.next() {
        if !in_table && line.trim_start().starts_with('[') {
            if done.contains(&false) {
                add_missing(&mut out, &mut done);
                out.push('\n');
            }
            in_table = true;
        }
        // Below a table a key of the same name is the table's own.
        if in_table {
            out.push_str(line);
            out.push('\n');
            continue;
        }

        // One setting, with every line its value runs on to.
        let mut whole = vec![line];
        let mut open = Open::default();
        open.read(line);
        while open.unfinished() {
            let Some(next) = lines.next() else { break };
            open.read(next);
            whole.push(next);
        }

        let found = settings
            .iter()
            .enumerate()
            .position(|(i, (key, _))| !done[i] && assigns(line, key));
        match found {
            Some(i) => {
                done[i] = true;
                let (key, value) = &settings[i];
                out.push_str(&format!("{key} = {value}\n"));
            }
            None => {
                for line in whole {
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
    }
    if !in_table {
        add_missing(&mut out, &mut done);
    }
    out
}

/// What of a TOML value is still open at the end of a line.
#[derive(Default)]
struct Open {
    brackets: i32,
    /// The quotes a many-lined string will be closed by.
    string: Option<&'static str>,
}

impl Open {
    fn unfinished(&self) -> bool {
        self.brackets > 0 || self.string.is_some()
    }

    fn read(&mut self, line: &str) {
        const LONG: [&str; 2] = [r#"""""#, "'''"];

        let mut rest = line;
        loop {
            if let Some(quotes) = self.string {
                let Some(end) = rest.find(quotes) else { return };
                rest = &rest[end + quotes.len()..];
                self.string = None;
            }
            if let Some(quotes) = LONG.into_iter().find(|q| rest.starts_with(q)) {
                self.string = Some(quotes);
                rest = &rest[quotes.len()..];
                continue;
            }
            let Some(c) = rest.chars().next() else { return };
            rest = &rest[c.len_utf8()..];
            match c {
                '#' => return,
                '[' | '{' => self.brackets += 1,
                ']' | '}' => self.brackets -= 1,
                // Skip a string, so what is inside it is not counted.
                '"' | '\'' => {
                    let mut chars = rest.char_indices();
                    let mut end = rest.len();
                    while let Some((i, s)) = chars.next() {
                        if s == '\\' && c == '"' {
                            chars.next();
                        } else if s == c {
                            end = i + 1;
                            break;
                        }
                    }
                    rest = &rest[end..];
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rows::Source;

    #[test]
    fn saving_a_key_leaves_the_rest_of_the_config_alone() {
        // The point of editing as text: comments and untouched keys survive.
        // Reserialising the parsed config would discard both.
        let dir = std::env::temp_dir().join(format!("animfetch-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.toml"),
            "# keep me\nanimation = \"tree\"\nstyle = \"half\"\nwidth = 62\n",
        )
        .unwrap();

        set_key(&dir, "style", "\"quad\"").unwrap();
        let out = std::fs::read_to_string(dir.join("config.toml")).unwrap();

        assert!(out.contains("# keep me"), "comment lost: {out}");
        assert!(out.contains("style = \"quad\""), "not replaced: {out}");
        assert!(
            out.contains("animation = \"tree\""),
            "other key lost: {out}"
        );
        assert!(out.contains("width = 62"), "other key lost: {out}");
        assert_eq!(out.matches("style =").count(), 1, "duplicated: {out}");

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_key_goes_above_the_first_table_and_a_tables_key_is_left_alone() {
        let text = "fps = 8\n\n[[custom]]\nlabel = \"Me\"\nvalue = \"here\"\n";
        let out = rewrite(text, &[("value", "\"#ffffff\"".to_string())]);
        assert!(
            out.find("value = \"#ffffff\"") < out.find("[[custom]]"),
            "{out}"
        );
        assert!(out.contains("value = \"here\""), "{out}");
        let cfg: Config = toml::from_str(&out).unwrap();
        assert_eq!(cfg.custom.len(), 1);
    }

    #[test]
    fn replacing_a_value_written_over_several_lines_takes_all_of_them() {
        let text = r##"gradient = [
  "#000000", # [ a bracket in a comment
  "#111111",
]
footer = """
[not a table]
"""
fps = 8
"##;
        let settings = [
            ("gradient", "[\"#ffffff\"]".to_string()),
            ("fps", "9".to_string()),
        ];
        let out = rewrite(text, &settings);
        assert!(!out.contains("#111111"), "{out}");
        assert!(out.contains("[not a table]"), "{out}");
        let cfg: Config = toml::from_str(&out).unwrap();
        assert_eq!(cfg.fps, 9.0);
        assert_eq!(out.matches("fps =").count(), 1, "{out}");
    }

    #[test]
    fn saving_a_key_the_file_lacks_appends_it() {
        let dir = std::env::temp_dir().join(format!("animfetch-add-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.toml"), "animation = \"tree\"\n").unwrap();

        set_key(&dir, "fps", "8").unwrap();
        let out = std::fs::read_to_string(dir.join("config.toml")).unwrap();

        assert!(out.contains("animation = \"tree\""));
        assert!(out.contains("fps = 8"));

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saving_a_key_does_not_take_over_one_that_merely_begins_with_it() {
        let dir = std::env::temp_dir().join(format!("animfetch-prefix-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.toml"),
            "live_interval = 5.0\n# live = false\nlive = false\n",
        )
        .unwrap();

        set_key(&dir, "live", "true").unwrap();
        let out = std::fs::read_to_string(dir.join("config.toml")).unwrap();

        assert!(out.contains("live_interval = 5.0"), "clobbered: {out}");
        assert!(out.contains("# live = false"), "comment rewritten: {out}");
        assert!(out.contains("\nlive = true\n"), "not set: {out}");
        assert_eq!(out.matches("live = ").count(), 2, "{out}");

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_word_tables_agree_with_what_a_config_file_accepts() {
        // `Choice` and serde each know these words. Drift would mean a flag
        // that works and a config key that does not.
        fn agrees<T: Choice + std::fmt::Debug + for<'de> Deserialize<'de>>() {
            for (word, value) in T::WORDS {
                #[derive(Deserialize)]
                struct One<T> {
                    v: T,
                }
                let parsed: One<T> = toml::from_str(&format!("v = {word:?}"))
                    .unwrap_or_else(|e| panic!("config rejects {word:?}: {e}"));
                assert_eq!(parsed.v, *value, "{word}");
                assert_eq!(value.word(), *word);
                assert_eq!(T::from_word(word), Some(*value));
            }
        }
        agrees::<Style>();
        agrees::<ArtColor>();
        agrees::<InfoStyle>();
        agrees::<BorderRender>();
    }

    #[test]
    fn choices_read_the_way_an_error_message_would_say_them() {
        assert_eq!(Style::list(), "half, quad, ramp, or raw");
        assert_eq!(ArtColor::list(), "own or theme");
        // The shape is what is pinned; which styles there are is not.
        let words: Vec<&str> = InfoStyle::WORDS.iter().map(|(w, _)| *w).collect();
        let (last, rest) = words.split_last().unwrap();
        assert_eq!(InfoStyle::list(), format!("{}, or {last}", rest.join(", ")));
        assert_eq!(Style::from_word("nonsense"), None);
    }

    #[test]
    fn a_broken_file_falls_back_but_says_so() {
        // The fallback is deliberate: a stray comma should not stop the fetch
        // drawing. Reporting it is not optional though, or the user's settings
        // vanish with nothing said. `run` prints this for every mode.
        let dir = std::env::temp_dir().join(format!("animfetch-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.toml"), "animation = \"tree\"\ngap = = 3\n").unwrap();

        let (cfg, warning) = load(Some(&dir));
        assert_eq!(
            cfg.animation,
            Config::default().animation,
            "should be defaults"
        );
        assert!(warning.is_some(), "a broken config must not fail silently");
        assert!(
            warning.unwrap().contains(":2:"),
            "it should say which line the mistake is on"
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_valid_file_warns_about_nothing() {
        let dir = std::env::temp_dir().join(format!("animfetch-ok-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.toml"), "animation = \"tree\"\n").unwrap();

        let (cfg, warning) = load(Some(&dir));
        assert_eq!(cfg.animation, "tree");
        assert!(warning.is_none());

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn partial_config_keeps_defaults_for_the_rest() {
        let cfg: Config = toml::from_str("fps = 30.0").unwrap();
        assert_eq!(cfg.fps, 30.0);
        assert_eq!(cfg.animation, "cat-run");
        assert!(!cfg.modules().is_empty());
    }

    #[test]
    fn width_cap_is_bounded_by_what_is_available() {
        let cfg: Config = toml::from_str("width = 56").unwrap();
        assert_eq!(cfg.width(120), 56);
        assert_eq!(cfg.width(30), 30);
        assert_eq!(
            toml::from_str::<Config>("width = 0").unwrap().width(120),
            120
        );
    }

    #[test]
    fn height_cap_is_bounded_by_what_is_available() {
        let cfg: Config = toml::from_str("height = 20").unwrap();
        assert_eq!(cfg.height(40), 20, "cap applies when there is room");
        assert_eq!(cfg.height(12), 12, "never exceeds the space available");

        let uncapped: Config = toml::from_str("height = 0").unwrap();
        assert_eq!(uncapped.height(40), 40, "0 means fill");
    }

    #[test]
    fn style_selects_the_renderer() {
        let cfg: Config = toml::from_str(r#"style = "ramp""#).unwrap();
        assert!(matches!(cfg.ink(&[' ', '#']), crate::anim::Ink::Ramp(_)));
        assert!(matches!(
            Config::default().ink(&[' ', '#']),
            crate::anim::Ink::Half
        ));
    }

    #[test]
    fn art_color_selects_whose_colour_raw_art_wears() {
        let own: Config = toml::from_str(r#"style = "raw""#).unwrap();
        assert!(matches!(
            own.ink(&[' ', '#']),
            crate::anim::Ink::Raw { color: true }
        ));

        // `theme` hands the art back plain so the gradient applies, but the
        // global colour switch still wins over both.
        let theme: Config = toml::from_str("style = \"raw\"\nart_color = \"theme\"").unwrap();
        assert!(matches!(
            theme.ink(&[' ', '#']),
            crate::anim::Ink::Raw { color: false }
        ));

        let off: Config = toml::from_str("style = \"raw\"\ncolor = false").unwrap();
        assert!(matches!(
            off.ink(&[' ', '#']),
            crate::anim::Ink::Raw { color: false }
        ));
    }

    #[test]
    fn live_is_off_unless_asked_for() {
        // An update must not start re-reading the system under anyone.
        let cfg = Config::default();
        assert!(!cfg.live);
        assert_eq!(cfg.live_interval(), std::time::Duration::from_secs(2));
    }

    #[test]
    fn live_interval_is_clamped_both_ways() {
        let fast: Config = toml::from_str("live_interval = 0.0").unwrap();
        assert_eq!(fast.live_interval(), std::time::Duration::from_millis(500));

        let slow: Config = toml::from_str("live_interval = 9999.0").unwrap();
        assert_eq!(slow.live_interval(), std::time::Duration::from_secs(60));
    }

    #[test]
    fn only_rows_that_move_are_live() {
        assert!(Module::Memory.is_live());
        assert!(Module::Uptime.is_live());
        assert!(Module::Battery.is_live(), "charge moves while it is shown");
        assert!(Module::Temperature.is_live());
        assert!(!Module::Cpu.is_live());
        assert!(!Module::Os.is_live());
        assert!(!Module::Colors.is_live());
    }

    #[test]
    fn classic_is_the_default_and_keeps_its_rows() {
        // An update must not change what an existing fetch shows.
        let cfg = Config::default();
        assert_eq!(cfg.info_style, InfoStyle::Classic);
        assert_eq!(cfg.modules(), CLASSIC_MODULES);
        assert!(!cfg.modules().contains(&Module::Gpu));
    }

    #[test]
    fn a_style_brings_its_own_rows_unless_modules_is_set() {
        let boxed: Config = toml::from_str(r#"info_style = "boxed""#).unwrap();
        assert_eq!(boxed.modules(), BOXED_MODULES);

        // An explicit list always wins, whichever style is chosen.
        let own: Config =
            toml::from_str("info_style = \"boxed\"\nmodules = [\"os\", \"os_age\"]").unwrap();
        assert_eq!(own.modules(), [Module::Os, Module::OsAge]);
    }

    #[test]
    fn the_bottom_border_is_raised_and_moved_in_unless_told_otherwise() {
        assert_eq!(Config::default().border_bottom_lift, 2.15);
        assert_eq!(Config::default().border_bottom_shift, 12.0);
        let cfg: Config = toml::from_str("border_bottom_shift = 3.5").unwrap();
        assert_eq!(cfg.border_bottom_shift, 3.5);
        let cfg: Config = toml::from_str("border_bottom_lift = 1.25").unwrap();
        assert_eq!(cfg.border_bottom_lift, 1.25);
    }

    #[test]
    fn the_art_is_on_unless_it_is_turned_off() {
        assert!(Config::default().art);
        assert!(!toml::from_str::<Config>("art = false").unwrap().art);
    }

    #[test]
    fn borders_default_to_none_and_are_read_from_the_config() {
        let none = Config::default();
        assert!(none.border_left.is_empty() && none.border_bottom.is_empty());
        assert_eq!(none.border_render, BorderRender::Auto);

        let cfg: Config = toml::from_str(
            "border_left = \"03\"\nborder_bottom = \"~/x.png\"\nborder_render = \"cells\"",
        )
        .unwrap();
        assert_eq!(cfg.border_left, "03");
        assert_eq!(cfg.border_bottom, "~/x.png");
        assert_eq!(cfg.border_render, BorderRender::Cells);
        assert!(toml::from_str::<Config>("border_render = \"sixel\"").is_err());
    }

    #[test]
    fn custom_rows_and_a_footer_are_read_from_the_config() {
        let cfg: Config = toml::from_str(
            "footer = \"hello\"\ncustom = [{ label = \"Owner\", value = \"me\" }]\nmodules = [\"os\", \"custom\"]",
        )
        .unwrap();

        assert_eq!(cfg.footer, "hello");
        assert_eq!(
            cfg.custom,
            [CustomRow {
                label: "Owner".into(),
                source: Source::Text("me".into()),
            }]
        );
        assert_eq!(cfg.modules(), [Module::Os, Module::Custom]);
    }

    #[test]
    fn a_custom_row_can_be_a_command() {
        let cfg: Config = toml::from_str(
            "[[custom]]\nlabel = \"IP\"\ncommand = \"hostname -I\"\n\n\
             [[custom]]\nlabel = \"Owner\"\nvalue = \"me\"",
        )
        .unwrap();

        assert_eq!(cfg.custom[0].source, Source::Command("hostname -I".into()));
        assert_eq!(cfg.custom[1].source, Source::Text("me".into()));
    }

    #[test]
    fn overrides_are_keyed_by_module_and_default_to_none() {
        assert!(Config::default().overrides.is_empty());

        let cfg: Config = toml::from_str(
            "[overrides.os]\nlabel = \"Distro\"\n\n\
             [overrides.uptime]\ncommand = \"uptime -p\"\n\n\
             [overrides.shell_path]\nvalue = \"zsh\"",
        )
        .unwrap();

        assert_eq!(cfg.overrides.len(), 3);
        assert_eq!(cfg.overrides[&Module::Os].label.as_deref(), Some("Distro"));
        assert_eq!(
            cfg.overrides[&Module::Uptime].source,
            Some(Source::Command("uptime -p".into()))
        );
        assert!(cfg.overrides.contains_key(&Module::ShellPath));
    }

    #[test]
    fn overrides_refuse_what_cannot_be_changed_and_say_why() {
        // Not a module at all.
        let err = toml::from_str::<Config>("[overrides.nope]\nlabel = \"x\"").unwrap_err();
        assert!(err.message().contains("nope"), "{}", err.message());

        // A module that is not a named row.
        for module in ["colors", "custom"] {
            let err = toml::from_str::<Config>(&format!("[overrides.{module}]\nlabel = \"x\""))
                .unwrap_err();
            assert!(err.message().contains(module), "{}", err.message());
        }

        // And a table that changes nothing is a mistake, not a no-op.
        assert!(toml::from_str::<Config>("[overrides.os]").is_err());
    }

    #[test]
    fn every_module_with_a_row_has_a_name_and_the_two_without_do_not() {
        let named = [
            (Module::Os, "OS"),
            (Module::Wm, "WM"),
            (Module::Cpu, "CPU"),
            (Module::OsAge, "OS Age"),
            (Module::ShellPath, "Shell Path"),
            (Module::Disks, "Disk"),
        ];
        for (module, label) in named {
            assert_eq!(module.label(), Some(label));
        }
        assert_eq!(Module::Colors.label(), None);
        assert_eq!(Module::Custom.label(), None);
    }

    #[test]
    fn a_command_may_take_a_moment_but_not_forever() {
        let slow: Config = toml::from_str("command_timeout = 9999.0").unwrap();
        assert_eq!(slow.command_timeout(), std::time::Duration::from_secs(10));
        let none: Config = toml::from_str("command_timeout = 0.0").unwrap();
        assert!(none.command_timeout() >= std::time::Duration::from_millis(100));
        assert_eq!(
            Config::default().command_timeout(),
            std::time::Duration::from_secs(1)
        );
    }

    #[test]
    fn a_custom_row_needs_a_source_and_rejects_strays() {
        assert!(toml::from_str::<Config>("custom = [{ label = \"x\" }]").is_err());
        assert!(
            toml::from_str::<Config>("custom = [{ label = \"x\", value = \"y\", oops = 1 }]")
                .is_err()
        );
    }

    #[test]
    fn only_the_boxed_style_pays_for_detail() {
        assert!(InfoStyle::Boxed.wants_detail());
        assert!(InfoStyle::Tree.wants_detail());
        assert!(
            !InfoStyle::Chips.wants_detail()
                && !InfoStyle::Iconic.wants_detail()
                && !InfoStyle::Card.wants_detail(),
            "bare-value styles must not pay for versions"
        );
        assert!(!InfoStyle::Classic.wants_detail());
    }

    #[test]
    fn empty_ramp_falls_back() {
        let cfg: Config = toml::from_str(r#"ramp = """#).unwrap();
        assert_eq!(cfg.ramp(), vec![' ', '█']);
    }

    #[test]
    fn fps_is_clamped_away_from_zero() {
        let cfg: Config = toml::from_str("fps = 0.0").unwrap();
        assert_eq!(cfg.frame_interval(), std::time::Duration::from_secs(1));
    }

    #[test]
    fn bad_gradient_entries_are_skipped_not_fatal() {
        // Extra hashes: the TOML itself contains a `"#` sequence.
        let cfg: Config = toml::from_str(r##"gradient = ["#ff0000", "nonsense"]"##).unwrap();
        assert_eq!(cfg.gradient.sample(0.0), Some(Rgb(255, 0, 0)));
    }

    #[test]
    fn unknown_key_is_reported_rather_than_silently_ignored() {
        assert!(toml::from_str::<Config>("fpz = 30.0").is_err());
    }

    #[test]
    fn the_shipped_example_config_parses() {
        // `deny_unknown_fields` means a drifted key breaks the shipped example.
        let text = include_str!("../config.example.toml");
        let cfg: Config = toml::from_str(text).expect("config.example.toml must parse");
        assert_eq!(
            cfg.color_source,
            ColorSource::Config,
            "the example must not change behaviour"
        );
    }

    #[test]
    fn gray_is_a_setting_and_it_hides_the_swatches_with_colour_off() {
        assert!(!Config::default().gray);
        let cfg: Config = toml::from_str("gray = true").unwrap();
        assert!(cfg.gray && cfg.color);
        assert!(!cfg.swatches(), "palette colours in a grey fetch");

        assert!(Config::default().swatches());
        let plain: Config = toml::from_str("color = false").unwrap();
        assert!(!plain.swatches());

        let c = Rgb(200, 30, 30);
        assert_eq!(Config::default().tone(c), c);
        assert_eq!(cfg.tone(c), c.gray());
    }
}
