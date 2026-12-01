//! Presets: a whole look under one name.
//!
//! A preset is a small file holding some of the config's own keys. Trying one
//! lays those keys over your config; choosing one writes them into it, so what
//! you see afterwards is plain config you can go on editing. For colours alone,
//! see [`crate::theme`].

use std::io;
use std::path::{Path, PathBuf};

use crate::color::Rgb;
use crate::config::{self, Config};

/// The keys a preset may set: how the fetch looks, and nothing else.
///
/// A preset is a file people pass around, so it must not be able to reach a
/// `command` row, which runs in a shell, nor text printed to the terminal as
/// it stands.
const KEYS: &[&str] = &[
    "theme",
    "animation",
    "style",
    "art",
    "art_color",
    "info_style",
    "icons",
    "color",
    "gray",
    "color_source",
    "accent",
    "value",
    "gradient",
    "gradient_scroll",
    "fps",
    "gap",
    "bonsai_form",
    "bonsai_leaves",
    "bonsai_render",
    "border_left",
    "border_bottom",
    "border_render",
];

macro_rules! builtin {
    ($($name:literal),+ $(,)?) => {
        &[$((
            $name,
            include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/presets/", $name, ".toml")),
        )),+]
    };
}

/// The presets that come with the program, in the order they are listed.
const BUILTIN: &[(&str, &str)] = builtin![
    // the default look first: its keys are what an empty config comes to
    "classic",
    "wallpaper",
    // trees
    "zen",
    "sakura",
    "momiji",
    "autumn",
    "lavender",
    "sky",
    "golden",
    "paper",
    "latte",
    // everything else
    "retro",
    "midnight",
    "galaxy",
    "aurora",
    "ocean",
    "lagoon",
    "forest",
    "balance",
    "ember",
    "dragon",
    "neon",
    "inferno",
    "liftoff",
    "mono",
    "gothic",
];

#[derive(Debug, Clone)]
pub struct Preset {
    pub name: String,
    pub description: String,
    settings: toml::Table,
}

impl Preset {
    /// Read a preset file, or say what is wrong with it.
    fn parse(name: &str, text: &str) -> Result<Self, String> {
        let fail = |why: String| format!("preset {name:?}: {why}");
        let mut settings: toml::Table =
            toml::from_str(text).map_err(|e| fail(e.message().to_string()))?;

        let description = match settings.remove("description") {
            None => String::new(),
            Some(toml::Value::String(text)) => text.chars().filter(|c| !c.is_control()).collect(),
            Some(_) => return Err(fail("description must be text".into())),
        };
        if let Some(key) = settings.keys().find(|k| !KEYS.contains(&k.as_str())) {
            return Err(fail(format!(
                "{key:?} is not something a preset can set (it can set {})",
                KEYS.join(", ")
            )));
        }
        // A value the config would refuse is refused now, not after saving.
        settings
            .clone()
            .try_into::<Config>()
            .map_err(|e| fail(e.message().to_string()))?;

        Ok(Self {
            name: name.to_string(),
            description,
            settings,
        })
    }

    /// The config as it would be with this preset: `text` is the config file's,
    /// and where the two differ the preset wins. A broken file counts as empty.
    pub fn over(&self, text: &str) -> Config {
        let mut merged: toml::Table = toml::from_str(text)
            .ok()
            .filter(|t: &toml::Table| t.clone().try_into::<Config>().is_ok())
            .unwrap_or_default();
        merged.extend(self.settings.clone());
        merged.try_into().unwrap_or_default()
    }

    /// Whether `text`, a config file's, already says everything this preset does.
    pub fn matches(&self, text: &str) -> bool {
        let Ok(config) = toml::from_str::<toml::Table>(text) else {
            return false;
        };
        let mut said = defaults();
        said.extend(config);
        self.settings
            .iter()
            .all(|(key, value)| said.get(key) == Some(value))
    }

    /// The colour theme it sets: empty for none, and `None` where it leaves
    /// whatever theme is in use alone.
    pub fn theme(&self) -> Option<&str> {
        self.settings.get("theme").and_then(toml::Value::as_str)
    }

    fn has_border(&self) -> bool {
        ["border_left", "border_bottom"].iter().any(|key| {
            self.settings
                .get(*key)
                .and_then(toml::Value::as_str)
                .is_some_and(|name| !name.is_empty())
        })
    }

    /// The colour that stands for it in a list.
    pub fn swatch(&self) -> Rgb {
        self.over("").accent.0
    }

    /// Its settings as the config file writes them.
    fn lines(&self) -> Vec<(&str, String)> {
        // In the order of `KEYS`, so a file written from scratch reads well.
        KEYS.iter()
            .filter_map(|&key| Some((key, self.settings.get(key)?.to_string())))
            .collect()
    }
}

/// The keys every built-in preset sets, each at the value a config without it
/// comes to: those of the first, which is the default look.
fn defaults() -> toml::Table {
    let mut table: toml::Table = toml::from_str(BUILTIN[0].1).unwrap_or_default();
    table.remove("description");
    table
}

/// What saving under a name would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Name {
    Free,
    /// One of your own has it, and would be replaced.
    Taken,
    /// It cannot be used, and why.
    Refused(String),
}

/// Whether `name` will do for a preset of your own.
pub fn check_name(config_dir: &Path, name: &str) -> Name {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_';
    if name.is_empty() {
        Name::Refused("a preset needs a name".into())
    } else if name.len() > NAME_LIMIT || !name.chars().all(plain) || name.starts_with('-') {
        Name::Refused(format!(
            "use up to {NAME_LIMIT} small letters, digits, - and _"
        ))
    } else if BUILTIN.iter().any(|(built, _)| *built == name) {
        Name::Refused(format!("{name} is a built-in preset"))
    } else if folder(config_dir).join(format!("{name}.toml")).exists() {
        Name::Taken
    } else {
        Name::Free
    }
}

pub const NAME_LIMIT: usize = 18;

/// Keep the look `config` describes, a config file's table, as a preset of your
/// own called `name`. It holds every key a built-in does, so that choosing it
/// later brings back the whole look, and any other look key the config sets.
/// Returns the file written.
pub fn save(config_dir: &Path, name: &str, config: &toml::Table) -> Result<PathBuf, String> {
    if let Name::Refused(why) = check_name(config_dir, name) {
        return Err(why);
    }
    let mut settings = defaults();
    for &key in KEYS {
        if let Some(value) = config.get(key) {
            settings.insert(key.to_string(), value.clone());
        }
    }
    let mut text = String::from("description = \"Saved from your settings\"\n\n");
    for &key in KEYS {
        if let Some(value) = settings.get(key) {
            text.push_str(&format!("{key} = {value}\n"));
        }
    }
    // Never write what would not read back.
    Preset::parse(name, &text)?;

    let path = folder(config_dir).join(format!("{name}.toml"));
    std::fs::create_dir_all(folder(config_dir))
        .and_then(|()| std::fs::write(&path, text))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// The folder your own presets go in.
fn folder(config_dir: &Path) -> PathBuf {
    config_dir.join("presets")
}

/// Every preset: the built-in ones, then your own. One of yours replaces a
/// built-in of the same name. The second list says what is wrong with any file
/// that could not be used.
pub fn all(config_dir: Option<&Path>) -> (Vec<Preset>, Vec<String>) {
    let mut presets = Vec::new();
    let mut wrong = Vec::new();
    for (name, text) in BUILTIN {
        match Preset::parse(name, text) {
            // A build without the border pictures cannot keep a preset that
            // names one: every run after would fail to find it.
            Ok(preset) if !cfg!(feature = "bundled-borders") && preset.has_border() => {}
            Ok(preset) => presets.push(preset),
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
        let read = std::fs::read_to_string(&path)
            .map_err(|e| format!("preset {name:?}: {e}"))
            .and_then(|text| Preset::parse(name, &text));
        match read {
            Ok(preset) => match presets.iter_mut().find(|t| t.name == preset.name) {
                Some(existing) => *existing = preset,
                None => presets.push(preset),
            },
            Err(why) => wrong.push(why),
        }
    }
    (presets, wrong)
}

/// The preset called `name`, or why there is none to use.
pub fn find(config_dir: Option<&Path>, name: &str) -> Result<Preset, String> {
    let (presets, wrong) = all(config_dir);
    if let Some(preset) = presets.into_iter().find(|t| t.name == name) {
        return Ok(preset);
    }
    let mine = format!("preset {name:?}: ");
    Err(wrong
        .into_iter()
        .find(|why| why.starts_with(&mine))
        .unwrap_or_else(|| format!("no preset named {name:?}; try --list-presets")))
}

/// The config file's text, empty when there is none.
pub fn config_text(config_dir: Option<&Path>) -> String {
    config_dir
        .and_then(|dir| std::fs::read_to_string(dir.join("config.toml")).ok())
        .unwrap_or_default()
}

/// Write a preset's settings into the config, keeping a copy of what was there.
/// Returns where the copy went, if there was anything to copy.
pub fn apply(config_dir: &Path, preset: &Preset) -> io::Result<Option<PathBuf>> {
    let path = config_dir.join("config.toml");
    let backup = match std::fs::read_to_string(&path) {
        // Applying the preset already in place must not overwrite the copy of
        // what came before it with a copy of itself.
        Ok(text) if preset.matches(&text) => None,
        Ok(text) => {
            let backup = config_dir.join("config.toml.before-preset");
            std::fs::write(&backup, text)?;
            Some(backup)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    config::set_keys(config_dir, &preset.lines())?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::Animation;
    use crate::config::{InfoStyle, Module};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("animfetch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_built_in_preset_reads_and_names_art_that_exists() {
        let (presets, wrong) = all(None);
        assert!(wrong.is_empty(), "{wrong:#?}");
        // Without the border pictures, the one preset that wears them is left out.
        let without = usize::from(!cfg!(feature = "bundled-borders"));
        assert_eq!(presets.len(), BUILTIN.len() - without);
        for preset in &presets {
            assert!(!preset.description.is_empty(), "{}", preset.name);
            let cfg = preset.over("");
            Animation::load(None, &cfg.animation)
                .unwrap_or_else(|e| panic!("{}: {e}", preset.name));
        }
    }

    #[test]
    fn every_built_in_preset_fits_together() {
        for theme in all(None).0 {
            let name = &theme.name;
            let cfg = theme.over("");

            // The colour theme it asks for is one there is.
            let colours = theme.theme().expect("every built-in sets a theme");
            assert!(
                colours.is_empty()
                    || colours == crate::theme::AUTO
                    || crate::theme::find(None, colours).is_ok(),
                "{name}: no theme {colours:?}"
            );
            // Art with colours of its own is shown in the style that wears them.
            let coloured = crate::anim::list(None)
                .iter()
                .any(|e| e.name == cfg.animation && e.coloured);
            if coloured {
                assert_eq!(cfg.style, crate::config::Style::Raw, "{name}");
            }
            for (slot, border) in [
                (crate::border::Slot::Left, &cfg.border_left),
                (crate::border::Slot::Bottom, &cfg.border_bottom),
            ] {
                if cfg!(feature = "bundled-borders") && !border.is_empty() {
                    crate::border::check(slot, border, None)
                        .unwrap_or_else(|e| panic!("{name}: {e}"));
                }
            }
        }
    }

    #[test]
    fn every_built_in_preset_sets_the_same_keys() {
        // Or choosing one after another would leave bits of the first behind.
        let (presets, _) = all(None);
        let keys = |t: &Preset| t.settings.keys().cloned().collect::<Vec<_>>();
        for preset in &presets {
            assert_eq!(keys(preset), keys(&presets[0]), "{}", preset.name);
        }
    }

    #[test]
    fn a_preset_wins_over_the_config_and_leaves_the_rest_of_it() {
        let preset = find(None, "sakura").unwrap();
        let cfg = preset.over("info_style = \"minimal\"\nfps = 30\nmodules = [\"os\"]\n");
        assert_eq!(cfg.info_style, InfoStyle::Card);
        assert_eq!(cfg.fps, 30.0);
        assert_eq!(cfg.modules(), [Module::Os]);
    }

    #[test]
    fn a_preset_cannot_set_what_runs_a_command_or_prints_text() {
        for sneaky in [
            "[[custom]]\nlabel = \"x\"\ncommand = \"touch /tmp/owned\"",
            "[overrides.os]\ncommand = \"true\"",
            "footer = \"hi\"",
            "command_timeout = 9",
        ] {
            let why = Preset::parse("bad", sneaky).unwrap_err();
            assert!(why.contains("not something a preset can set"), "{why}");
        }
    }

    #[test]
    fn a_value_the_config_refuses_is_refused_in_a_preset() {
        let why = Preset::parse("bad", "info_style = \"fancy\"").unwrap_err();
        assert!(why.starts_with("preset \"bad\": "), "{why}");
    }

    #[test]
    fn your_own_preset_is_listed_and_replaces_a_built_in_of_its_name() {
        let dir = scratch("presets");
        std::fs::create_dir_all(folder(&dir)).unwrap();
        std::fs::write(folder(&dir).join("mine.toml"), "animation = \"saturn\"").unwrap();
        std::fs::write(folder(&dir).join("zen.toml"), "animation = \"tree\"").unwrap();
        std::fs::write(folder(&dir).join("broken.toml"), "animation = ").unwrap();

        let (presets, wrong) = all(Some(&dir));
        assert_eq!(presets.len(), all(None).0.len() + 1);
        assert_eq!(find(Some(&dir), "zen").unwrap().over("").animation, "tree");
        assert_eq!(wrong.len(), 1);
        assert!(find(Some(&dir), "broken").unwrap_err().contains("broken"));
        assert!(find(Some(&dir), "nowhere").unwrap_err().contains("no preset named"));

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn your_look_is_saved_listed_and_brought_back_whole() {
        let dir = scratch("save");
        let mine = "animation = \"saturn\"\ninfo_style = \"card\"\nfps = 20\n\
                    [[custom]]\nlabel = \"x\"\ncommand = \"true\"\n";
        std::fs::write(dir.join("config.toml"), mine).unwrap();

        assert_eq!(check_name(&dir, "evening"), Name::Free);
        let path = save(&dir, "evening", &toml::from_str(mine).unwrap()).unwrap();
        assert_eq!(check_name(&dir, "evening"), Name::Taken);
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(!written.contains("command"), "a command got into a preset: {written}");

        let (presets, wrong) = all(Some(&dir));
        assert!(wrong.is_empty(), "{wrong:?}");
        let saved = presets.iter().find(|p| p.name == "evening").expect("listed");
        assert!(saved.matches(mine), "it is the look in use");

        // Another look, then back: nothing of the other is left over.
        apply(&dir, &find(Some(&dir), "mono").unwrap()).unwrap();
        apply(&dir, saved).unwrap();
        let cfg: Config = toml::from_str(&config_text(Some(&dir))).unwrap();
        assert_eq!(cfg.animation, "saturn");
        assert_eq!(cfg.info_style, InfoStyle::Card);
        assert!(!cfg.gray && cfg.fps == 20.0 && cfg.custom.len() == 1);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_name_that_cannot_be_a_file_or_hides_a_built_in_is_refused() {
        let dir = scratch("names");
        for bad in ["", "zen", "../up", "a/b", "Caps", "two words", "-flag", "a-name-far-too-long-to-list"] {
            assert!(
                matches!(check_name(&dir, bad), Name::Refused(_)),
                "{bad:?}"
            );
            assert!(save(&dir, bad, &toml::Table::new()).is_err(), "{bad:?}");
        }
        assert!(!folder(&dir).exists(), "something was written");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_empty_config_is_the_default_look() {
        assert!(find(None, "classic").unwrap().matches(""));
        assert!(!find(None, "zen").unwrap().matches(""));
        let cfg = find(None, "classic").unwrap().over("");
        let plain = Config::default();
        assert_eq!((cfg.animation, cfg.info_style), (plain.animation, plain.info_style));
        assert_eq!((cfg.accent.0, cfg.value.0), (plain.accent.0, plain.value.0));
    }

    #[test]
    fn applying_writes_the_preset_and_keeps_what_was_there() {
        let dir = scratch("apply");
        let before = "# mine\nanimation = \"tree\"\nfps = 8\n\n[[custom]]\nlabel = \"Me\"\nvalue = \"here\"\n";
        std::fs::write(dir.join("config.toml"), before).unwrap();
        let preset = find(None, "momiji").unwrap();

        let backup = apply(&dir, &preset).unwrap().expect("a copy");
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), before);

        let after = std::fs::read_to_string(dir.join("config.toml")).unwrap();
        assert!(preset.matches(&after), "{after}");
        assert!(after.contains("# mine") && after.contains("fps = 8"), "{after}");
        let cfg: Config = toml::from_str(&after).expect("still a config");
        assert_eq!(cfg.animation, "maple");
        // The row of their own keeps its text, though a preset has a `value` too.
        assert_eq!(cfg.custom.len(), 1);
        assert!(after.contains("value = \"here\""), "{after}");

        // Again: nothing to copy, and the copy of the original stays.
        assert_eq!(apply(&dir, &preset).unwrap(), None);
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), before);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn applying_one_preset_after_another_leaves_only_the_second() {
        let dir = scratch("twice");
        for name in ["mono", "wallpaper", "ember"] {
            let preset = find(None, name).unwrap();
            apply(&dir, &preset).unwrap();
            let text = std::fs::read_to_string(dir.join("config.toml")).unwrap();
            assert!(preset.matches(&text), "{name}: {text}");
            assert_eq!(all(None).0.iter().filter(|t| t.matches(&text)).count(), 1);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
