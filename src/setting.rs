//! The settings that have a list of their own to choose from: the art style
//! and the info layout, behind `animfetch style` and `animfetch layout`.

use crate::config::{Choice, Config, InfoStyle, Style};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    /// How the art is drawn.
    Style,
    /// How the info pane is laid out.
    Layout,
}

fn about_style(style: Style) -> &'static str {
    match style {
        Style::Half => "Solid half blocks with crisp edges",
        Style::Quad => "Quarter blocks, for the finest detail",
        Style::Ramp => "Shaded characters, denser where there is more ink",
        Style::Raw => "The art's own characters, and colours where it has them",
    }
}

fn about_layout(layout: InfoStyle) -> &'static str {
    match layout {
        InfoStyle::Classic => "Your name, a rule, then Label: value rows",
        InfoStyle::Boxed => "Icons and short labels in a rounded box",
        InfoStyle::Tree => "A user box over OS and PC trees",
        InfoStyle::Sections => "Titled Hardware, Software and Uptime blocks",
        InfoStyle::Chips => "Headings and values as filled pills",
        InfoStyle::Iconic => "A coloured icon for each row, no labels",
        InfoStyle::Card => "One box, labels left and values right",
        InfoStyle::Minimal => "An icon and a value for each row, nothing else",
    }
}

impl Setting {
    /// The command that opens its list, which is also what to call one choice.
    pub fn command(self) -> &'static str {
        match self {
            Setting::Style => "style",
            Setting::Layout => "layout",
        }
    }

    /// The key it is in the config.
    pub fn key(self) -> &'static str {
        match self {
            Setting::Style => "style",
            Setting::Layout => "info_style",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Setting::Style => "Styles",
            Setting::Layout => "Layouts",
        }
    }

    /// Every choice, as the word that asks for it and what it looks like.
    pub fn choices(self) -> Vec<(&'static str, &'static str)> {
        match self {
            Setting::Style => Style::WORDS
                .iter()
                .map(|&(word, style)| (word, about_style(style)))
                .collect(),
            Setting::Layout => InfoStyle::WORDS
                .iter()
                .map(|&(word, layout)| (word, about_layout(layout)))
                .collect(),
        }
    }

    /// The word for what `cfg` has now.
    pub fn current(self, cfg: &Config) -> &'static str {
        match self {
            Setting::Style => cfg.style.word(),
            Setting::Layout => cfg.info_style.word(),
        }
    }

    /// Put the choice called `word` into `cfg`, or say why there is none.
    pub fn set(self, cfg: &mut Config, word: &str) -> Result<(), String> {
        let unknown = |list: String| format!("unknown {}: {word} ({list})", self.command());
        match self {
            Setting::Style => {
                cfg.style = Style::from_word(word).ok_or_else(|| unknown(Style::list()))?;
            }
            Setting::Layout => {
                cfg.info_style =
                    InfoStyle::from_word(word).ok_or_else(|| unknown(InfoStyle::list()))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_is_described_set_and_read_back() {
        for setting in [Setting::Style, Setting::Layout] {
            let choices = setting.choices();
            assert!(choices.len() >= 4);
            for (word, about) in choices {
                assert!(!about.is_empty(), "{word}");
                let mut cfg = Config::default();
                setting.set(&mut cfg, word).unwrap();
                assert_eq!(setting.current(&cfg), word);
            }
        }
    }

    #[test]
    fn what_is_saved_is_what_the_config_reads() {
        for setting in [Setting::Style, Setting::Layout] {
            for (word, _) in setting.choices() {
                let text = format!("{} = \"{word}\"", setting.key());
                let cfg: Config = toml::from_str(&text).unwrap();
                assert_eq!(setting.current(&cfg), word);
            }
        }
    }

    #[test]
    fn an_unknown_choice_is_named_with_the_ones_there_are() {
        let mut cfg = Config::default();
        let why = Setting::Style.set(&mut cfg, "blocky").unwrap_err();
        assert_eq!(why, "unknown style: blocky (half, quad, ramp, or raw)");
        assert!(Setting::Layout.set(&mut cfg, "half").is_err());
        assert_eq!(cfg.style, Config::default().style, "left as it was");
    }
}
