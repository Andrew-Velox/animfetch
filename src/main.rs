//! animfetch: an animated system fetch that stays usable while it animates.
//!
//! Two ideas carry it. Raw mode plus a non-blocking poll means each loop draws a
//! frame then waits for input only until the next one is due, so typing stays
//! instant. A scroll region pins the art, so everything you run scrolls below.
//!
//! - [`cli`], [`config`]: what was asked for, and what is configured
//! - [`fetch`]: the system's facts, collected into rows
//! - [`anim`], [`render`]: the art and the composed frame
//! - [`bonsai`]: the art that is grown rather than read from frames
//! - [`layout`]: fitting both to the terminal
//! - [`modes`], [`pin`], [`prompt`], [`term`]: running it
//! - [`theme`], [`preset`]: terminal colours, and whole looks, under one name
//! - [`setting`]: the art style and info layout, chosen the same way
//! - [`picker`]: choosing any of them on screen, with a live preview

mod anim;
#[cfg(test)]
mod bench;
mod bonsai;
mod border;
mod cli;
mod color;
mod config;
mod fetch;
mod layout;
mod modes;
mod palette;
mod picker;
mod pin;
mod preset;
mod prompt;
mod render;
mod rows;
mod setting;
mod split;
mod term;
mod theme;

use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anim::{Animation, Kind};
use bonsai::LeavesChoice;
use cli::{Args, Parsed};
use config::{Choice, Config, Style};
use layout::Fetch;
use setting::Setting;
use theme::Theme;

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("animfetch: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> io::Result<ExitCode> {
    // The inside of a pin's kitty split, which is nobody's to type and so is
    // not among the options.
    let mut argv = std::env::args().skip(1);
    if argv.next().is_some_and(|a| a == split::HOLD_FLAG) {
        return split::hold(&argv.collect::<Vec<_>>()).map(|()| ExitCode::SUCCESS);
    }

    let args = match Args::parse() {
        Ok(Parsed::Run(args)) => args,
        Ok(Parsed::Help) => {
            print!("{}", cli::HELP);
            return Ok(ExitCode::SUCCESS);
        }
        Ok(Parsed::Version) => {
            println!("animfetch {}", env!("CARGO_PKG_VERSION"));
            return Ok(ExitCode::SUCCESS);
        }
        Err(e) => {
            eprintln!("animfetch: {e}\nTry 'animfetch --help'.");
            return Ok(ExitCode::FAILURE);
        }
    };

    let dir = config::config_dir();
    let (mut cfg, warning) = config::load(dir.as_deref());
    // A preset for this run goes under the flags, which `dispatch` lays over
    // it. One that takes a colour theme off has the terminal's colours put back.
    let mut args = args;
    if let Some(name) = &args.preset
        && args.preset_command.is_none()
    {
        let preset = preset::find(dir.as_deref(), name).map_err(io::Error::other)?;
        let themed = !cfg.theme.is_empty();
        cfg = preset.over(&preset::config_text(dir.as_deref()));
        if themed && cfg.theme.is_empty() && args.theme.is_none() {
            args.theme = Some(theme::NONE.to_string());
        }
    }

    let result = if args.theme_command.is_some() {
        theme_command(args, dir, cfg)
    } else if args.preset_command.is_some() {
        preset_command(args, dir)
    } else if let Some(named) = args.animation_command.clone() {
        animation_command(args, dir, cfg, named)
    } else if let Some((setting, named)) = args.setting_command.clone() {
        setting_command(args, dir, cfg, setting, named)
    } else {
        dispatch(args, dir, cfg)
    };

    // Every mode funnels through here. Reporting after the mode has finished is
    // what keeps a cleared screen or a first frame from wiping it, and routing
    // all of them through one exit is what stops `--pin`, `--play` and `--once`
    // from swallowing it entirely.
    if let Some(warning) = warning {
        eprintln!("animfetch: {warning}");
    }

    result
}

/// The config directory, or the error saying there is none.
fn require_dir(dir: Option<&Path>) -> io::Result<&Path> {
    dir.ok_or_else(|| io::Error::other("no config directory: set HOME or XDG_CONFIG_HOME"))
}

/// Run whichever mode the arguments selected.
fn dispatch(args: Args, dir: Option<PathBuf>, mut cfg: Config) -> io::Result<ExitCode> {
    args.apply(&mut cfg);

    // Before anything is drawn, so every mode gets the same colours.
    let worn = wear_theme(&args, dir.as_deref(), &mut cfg)?;
    palette::apply(&mut cfg);

    let to_terminal = io::stdout().is_terminal();
    let interactive = io::stdin().is_terminal() && to_terminal;
    // Meaningless when piped, and NO_COLOR is how you opt out.
    if !to_terminal || std::env::var_os("NO_COLOR").is_some() {
        cfg.color = false;
    }

    // Persist the overrides this run carried. Done after `apply`, so anything
    // the parser rejected never reaches the file, and before the modes so the
    // saved settings are the ones you also see this time.
    //
    // What it says is held back under `--pin`, whose setup clears the screen
    // and would take the line with it; it is said below the pane instead.
    let mut said = args.note.clone();
    let mut saved_nothing = false;
    if args.save {
        let dir = require_dir(dir.as_deref())?;
        // The preset first, so that a flag given beside it has the last word.
        if let Some(name) = &args.preset {
            let preset = preset::find(Some(dir), name).map_err(io::Error::other)?;
            preset::apply(dir, &preset)?;
        }
        let saved = args.saved();
        for (key, value) in &saved {
            config::set_key(dir, key, value)?;
        }

        if saved.is_empty() && args.preset.is_none() {
            saved_nothing = true;
            eprintln!("animfetch: --save needs a setting to save, such as --style raw");
        } else {
            let preset = args.preset.iter().map(|name| format!("the {name} preset"));
            let shown: Vec<String> = preset
                .chain(saved.iter().map(|(k, v)| format!("{k} = {v}")))
                .collect();
            let line = format!(
                "saved to {}: {}",
                dir.join("config.toml").display(),
                shown.join(", ")
            );
            if args.pin {
                said = Some(line);
            } else {
                println!("{line}");
            }
        }
    }

    let anim_dir = dir.as_ref().map(|d| d.join("anim"));

    if let Some(name) = &args.save_preset {
        let target = require_dir(dir.as_deref())?;
        let look = look_to_save(&args, dir.as_deref())?;
        let path = preset::save(target, name, &look).map_err(io::Error::other)?;
        println!("your look is saved as the preset {name}: {}", path.display());
        return Ok(ExitCode::SUCCESS);
    }

    if args.list_themes {
        list_themes(dir.as_deref(), &cfg);
        return Ok(ExitCode::SUCCESS);
    }

    if args.list_presets {
        list_presets(dir.as_deref());
        return Ok(ExitCode::SUCCESS);
    }

    if args.list_borders {
        list_borders(dir.as_deref(), &cfg);
        return Ok(ExitCode::SUCCESS);
    }

    if args.list {
        list_animations(anim_dir.as_deref(), &cfg.animation);
        return Ok(ExitCode::SUCCESS);
    }

    if let Some(name) = &args.set {
        // A config that breaks every future run is worse than an error now.
        Animation::load(anim_dir.as_deref(), name)?;

        let path = config::set_key(
            require_dir(dir.as_deref())?,
            "animation",
            &format!("{name:?}"),
        )?;
        println!("default animation set to {name:?} in {}", path.display());
        return Ok(ExitCode::SUCCESS);
    }

    let mut animation = Animation::load(anim_dir.as_deref(), &cfg.animation)?;
    if cfg.color && cfg.gray {
        animation.grayscale();
    }
    // Real pixels for a grown tree, on the terms a border picture gets them.
    if let Some(planting) = &animation.bonsai {
        planting.draw_for(&cfg, interactive);
    }

    // A border that cannot be read is an error now, like an unknown animation,
    // rather than a pane that quietly has no ornament.
    let borders = border::Borders::load(&cfg, dir.as_deref(), interactive, to_terminal)
        .map_err(io::Error::other)?;

    // Said, not run: a session started here would clear the screen over it.
    // Past the animation and border checks above, so a name that is wrong is
    // still reported, as it always was.
    if args.saves_only() {
        return Ok(if saved_nothing {
            ExitCode::from(2)
        } else {
            ExitCode::SUCCESS
        });
    }

    // The terminal's colours, for the runs that draw on it. Not for one that
    // is only taking a pin down.
    if to_terminal && cfg.color && !args.unpin {
        match &worn {
            Some(sequences) => recolour(sequences)?,
            // Asked for none by name: what an earlier theme set is undone.
            None if args.theme.as_deref() == Some(theme::NONE) => recolour(&theme::reset())?,
            None => {}
        }
    }

    let title = fetch::title();
    let items = fetch::gather(&cfg);
    let fetch = Fetch {
        animation: &animation,
        cfg: &cfg,
        title: &title,
        items: &items,
        borders: borders.as_ref(),
    };

    if !interactive || args.once {
        if let Some(line) = said.take() {
            println!("{line}");
        }
        return modes::draw_once(&fetch).map(|()| ExitCode::SUCCESS);
    }

    if args.unpin {
        if !pin::stop()? {
            eprintln!("animfetch: nothing pinned to this terminal");
        }
        return Ok(ExitCode::SUCCESS);
    }

    if args.pin {
        let existing = args.existing_pin();
        let started = pin::start(&fetch, existing, worn.as_deref())?;

        // Only the process the shell ran; the one drawing has nothing to add.
        if started != pin::Started::Finished {
            if let Some(line) = said.take() {
                println!("{line}");
            }
            if started == pin::Started::Kept && existing == pin::Existing::KeepAndSay {
                println!("{}", pin::KEPT_NOTE);
            }
        }
        return Ok(ExitCode::SUCCESS);
    }

    if args.play {
        return modes::play(&fetch).map(|()| ExitCode::SUCCESS);
    }

    let status = modes::shell_loop(&fetch)?;
    Ok(ExitCode::from(status))
}

/// Send the terminal new colours.
fn recolour(sequences: &str) -> io::Result<()> {
    let mut out = io::stdout();
    out.write_all(sequences.as_bytes())?;
    out.flush()
}

/// Dress `cfg` in the colour theme it names, and hand back what gives the
/// terminal those colours. A theme asked for on the command line must exist;
/// one the config names and cannot be had is said and done without.
fn wear_theme(args: &Args, dir: Option<&Path>, cfg: &mut Config) -> io::Result<Option<String>> {
    // `--palette` asks for the desktop's colours instead.
    if cfg.theme.is_empty() || args.palette {
        return Ok(None);
    }
    // A leaf colour asked for, by a flag or in the config, is kept; `auto`
    // leaves it to the theme.
    cfg.leaves_chosen |= cfg.bonsai_leaves != LeavesChoice::default();
    if cfg.theme == theme::AUTO {
        let leaves = !cfg.leaves_chosen;
        return Ok(Some(theme::follow(cfg, leaves)));
    }
    match theme::find(dir, &cfg.theme) {
        Ok(theme) => {
            let leaves = !cfg.leaves_chosen;
            theme.dress(cfg, leaves);
            Ok(Some(theme.sequences()))
        }
        Err(why) if args.theme.is_some() => Err(io::Error::other(why)),
        Err(why) => {
            eprintln!("animfetch: {why}");
            Ok(None)
        }
    }
}

fn is_interactive() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

/// A seed for the pickers, so that a tree keeps its shape from one preview to
/// the next and only what is being chosen changes.
fn preview_seed() -> u32 {
    std::process::id().max(1)
}

/// `animfetch theme`: choose the terminal's colours, on screen or by name.
fn theme_command(args: Args, dir: Option<PathBuf>, cfg: Config) -> io::Result<ExitCode> {
    let named = args.theme_command.clone().flatten();
    let in_use = cfg.theme.clone();

    let chosen = match named {
        Some(name) => {
            if name != theme::NONE && name != theme::AUTO {
                theme::find(dir.as_deref(), &name).map_err(io::Error::other)?;
            }
            name
        }
        // Nothing to draw a list on, so print it.
        None if !is_interactive() => {
            list_themes(dir.as_deref(), &cfg);
            return Ok(ExitCode::SUCCESS);
        }
        None => {
            let (themes, wrong) = theme::all(dir.as_deref());
            let desktop = theme::desktop(&cfg.theme_files);
            // First the one that keeps up by itself, then the way back.
            let mut entries = vec![
                picker::Entry {
                    name: theme::AUTO.to_string(),
                    description: auto_about(&cfg),
                    swatch: desktop.as_ref().map_or(cfg.accent.0, Theme::swatch),
                },
                picker::Entry {
                    name: theme::NONE.to_string(),
                    description: "Your terminal's own colours".to_string(),
                    swatch: cfg.value.0,
                },
            ];
            let before_themes = entries.len();
            entries.extend(themes.iter().map(|t| picker::Entry {
                name: t.name.clone(),
                description: t.description.clone(),
                swatch: t.swatch(),
            }));
            let current = if in_use.is_empty() {
                Some(1)
            } else {
                entries.iter().position(|e| e.name == in_use)
            };
            let colours = |i: usize| match i {
                0 => desktop.as_ref().map_or_else(theme::reset, Theme::sequences),
                _ => i
                    .checked_sub(before_themes)
                    .and_then(|i| themes.get(i))
                    .map_or_else(theme::reset, Theme::sequences),
            };
            let recolour = picker::Recolour {
                show: &colours,
                restore: colours(current.unwrap_or(1)),
            };
            let text = preset::config_text(dir.as_deref());
            let picked = picker::pick("Themes", &entries, current, Some(recolour), None, |i| {
                let mut cfg: Config = toml::from_str(&text).unwrap_or_default();
                cfg.theme = cli::theme_setting(&entries[i].name).to_string();
                prepare(&args, dir.as_deref(), cfg, |_| {})
            })?;
            for why in wrong {
                eprintln!("animfetch: {why}");
            }
            match picked {
                Some(picker::Picked::Entry(i)) => entries.swap_remove(i).name,
                _ => return Ok(ExitCode::SUCCESS),
            }
        }
    };

    let target = require_dir(dir.as_deref())?;
    let setting = cli::theme_setting(&chosen);
    let path = config::set_key(target, "theme", &format!("{setting:?}"))?;
    let mut note = format!("theme {chosen} saved to {}", path.display());
    if setting == theme::AUTO && theme::desktop(&cfg.theme_files).is_none() {
        note.push_str("\nno desktop colour file was found (see theme_files in the config)");
    }

    if io::stdout().is_terminal() {
        let mut now = cfg;
        now.theme = setting.to_string();
        let sequences = wear_theme(&args, dir.as_deref(), &mut now)?;
        recolour(&sequences.unwrap_or_else(theme::reset))?;
    }
    kept(dir, note)
}

/// What the `auto` theme does, or why it would do little here.
fn auto_about(cfg: &Config) -> String {
    if theme::desktop(&cfg.theme_files).is_some() {
        "Follows your desktop: changes with the wallpaper".to_string()
    } else {
        "Follows your desktop (no colour file found here)".to_string()
    }
}

/// The name of the entry that keeps the look in use as a preset.
const SAVE_ENTRY: &str = "+ save mine";

/// The config in use, with the flags of this run laid over it as `--save`
/// would write them.
fn look_to_save(args: &Args, dir: Option<&Path>) -> io::Result<toml::Table> {
    let text = preset::config_text(dir);
    let mut table: toml::Table = toml::from_str(&text).map_err(|e| {
        io::Error::other(format!(
            "config.toml does not read, so there is no look to save: {}",
            e.message()
        ))
    })?;
    let flags: String = args
        .saved()
        .iter()
        .map(|(key, value)| format!("{key} = {value}\n"))
        .collect();
    table.extend(toml::from_str::<toml::Table>(&flags).unwrap_or_default());
    Ok(table)
}

/// `animfetch presets`: choose a whole look, on screen or by name, and keep it,
/// or save the one in use among them.
fn preset_command(args: Args, dir: Option<PathBuf>) -> io::Result<ExitCode> {
    let named = args.preset_command.clone().flatten();

    let preset = match &named {
        Some(name) => preset::find(dir.as_deref(), name).map_err(io::Error::other)?,
        None if !is_interactive() => {
            list_presets(dir.as_deref());
            return Ok(ExitCode::SUCCESS);
        }
        None => {
            let target = require_dir(dir.as_deref())?;
            let mut saved: Option<String> = None;
            // Round again after a save, to show it on the list.
            loop {
                let (mut presets, wrong) = preset::all(dir.as_deref());
                let text = preset::config_text(dir.as_deref());
                // The one just saved, though another may look the same.
                let current = presets
                    .iter()
                    .position(|p| Some(&p.name) == saved.as_ref())
                    .or_else(|| presets.iter().position(|p| p.matches(&text)));
                let mut entries = vec![picker::Entry {
                    name: SAVE_ENTRY.to_string(),
                    description: match &saved {
                        Some(name) => format!("Saved as {name}. Enter saves another"),
                        None => "Keep the look you have now on this list".to_string(),
                    },
                    swatch: toml::from_str::<Config>(&text)
                        .unwrap_or_default()
                        .accent
                        .0,
                }];
                entries.extend(presets.iter().map(|p| picker::Entry {
                    name: p.name.clone(),
                    description: p.description.clone(),
                    swatch: p.swatch(),
                }));
                let check = |name: &str| match preset::check_name(target, name) {
                    preset::Name::Free => Ok(false),
                    preset::Name::Taken => Ok(true),
                    preset::Name::Refused(why) => Err(why),
                };
                let naming = picker::Naming {
                    entry: 0,
                    check: &check,
                };
                let at = current.map(|i| i + 1);
                let now: Config = toml::from_str(&text).unwrap_or_default();
                let colours = |i: usize| {
                    let preset = i.checked_sub(1).and_then(|i| presets.get(i));
                    let theme = preset.and_then(|p| p.theme()).unwrap_or(&now.theme);
                    shown_colours(dir.as_deref(), &now, theme)
                };
                let recolour = picker::Recolour {
                    show: &colours,
                    restore: if now.theme.is_empty() {
                        theme::reset()
                    } else {
                        colours(0)
                    },
                };
                let picked =
                    picker::pick("Presets", &entries, at, Some(recolour), Some(naming), |i| {
                        let cfg = match i.checked_sub(1) {
                            Some(i) => presets[i].over(&text),
                            None => toml::from_str(&text).unwrap_or_default(),
                        };
                        prepare(&args, dir.as_deref(), cfg, |_| {})
                    })?;
                for why in wrong {
                    eprintln!("animfetch: {why}");
                }
                match picked {
                    Some(picker::Picked::Named(name)) => {
                        let look = look_to_save(&args, dir.as_deref())?;
                        preset::save(target, &name, &look).map_err(io::Error::other)?;
                        saved = Some(name);
                    }
                    Some(picker::Picked::Entry(i)) if i > 0 => break presets.swap_remove(i - 1),
                    _ => {
                        if let Some(name) = saved {
                            println!("your look is on the list as {name}");
                        }
                        return Ok(ExitCode::SUCCESS);
                    }
                }
            }
        }
    };

    let target = require_dir(dir.as_deref())?;
    let themed = !config::load(dir.as_deref()).0.theme.is_empty();
    let backup = preset::apply(target, &preset)?;
    let mut note = format!(
        "preset {} saved to {}",
        preset.name,
        target.join("config.toml").display()
    );
    if let Some(backup) = backup {
        note.push_str(&format!("\nyour settings before it: {}", backup.display()));
    }
    let (mut cfg, _) = config::load(dir.as_deref());
    if !cfg.theme.is_empty() {
        note.push_str(&format!(
            "\nit colours the terminal with the {} theme; `animfetch theme default` takes that off",
            cfg.theme
        ));
    }
    // This terminal takes the preset's colours now, or gives up the old ones.
    if io::stdout().is_terminal() {
        match wear_theme(&args, dir.as_deref(), &mut cfg)? {
            Some(sequences) => recolour(&sequences)?,
            None if themed => recolour(&theme::reset())?,
            None => {}
        }
    }
    kept(dir, note)
}

/// What the list says about an animation, under `style`.
fn about_animation(entry: &anim::Entry, style: Style) -> String {
    let mut about = match entry.frames {
        0 => "Grown on the spot".to_string(),
        1 => "1 frame".to_string(),
        n => format!("{n} frames"),
    };
    if entry.coloured {
        about.push_str(", in its own colours");
        if style != Style::Raw {
            about.push_str(" (sets the raw style)");
        }
    }
    if entry.path.is_some() {
        about.push_str(", yours");
    }
    about
}

/// The style `entry` is shown and kept in: art with colours of its own needs
/// `raw` to wear them, and any other art takes the style in use.
fn style_for(entry: &anim::Entry, style: Style) -> Style {
    if entry.coloured { Style::Raw } else { style }
}

/// Choose among the sorts of animation, then among the animations of one, on
/// the screen. Leaving a sort's list goes back to the sorts. `open` starts in
/// one of them.
fn browse_animations(
    args: &Args,
    dir: Option<&Path>,
    cfg: &Config,
    found: &[anim::Entry],
    mut open: Option<Kind>,
) -> io::Result<Option<usize>> {
    let text = preset::config_text(dir);
    let preview = |entry: &anim::Entry| {
        let base: Config = toml::from_str(&text).unwrap_or_default();
        prepare(args, dir, base, |cfg| {
            // Over the flags: the entry being looked at is the point.
            cfg.animation = entry.name.clone();
            cfg.style = style_for(entry, cfg.style);
        })
    };
    let entry = |name: String, description: String| picker::Entry {
        name,
        description,
        swatch: cfg.accent.0,
    };
    let in_use = found.iter().find(|e| e.name == cfg.animation);
    // Where each sort's animations are in `found`, for the sorts that have any.
    let sorts: Vec<(Kind, Vec<usize>)> = Kind::ALL
        .iter()
        .map(|&kind| {
            let of_it = (0..found.len()).filter(|&i| found[i].kind() == kind);
            (kind, of_it.collect::<Vec<_>>())
        })
        .filter(|(_, of_it)| !of_it.is_empty())
        .collect();
    let categories: Vec<picker::Entry> = sorts
        .iter()
        .map(|(kind, of_it)| {
            let about = format!("{} ({})", kind.about(), of_it.len());
            entry(kind.word().to_string(), about)
        })
        .collect();
    let used = sorts
        .iter()
        .position(|(kind, _)| in_use.is_some_and(|e| e.kind() == *kind));
    let mut at = used;

    let screen = picker::Screen::hold()?;
    loop {
        let sort = match open
            .take()
            .and_then(|kind| sorts.iter().position(|(k, _)| *k == kind))
        {
            Some(sort) => sort,
            None => {
                let picked = screen.pick("Animations", &categories, at, "cancel", |i| {
                    // The one in use stands for its sort, else a showpiece.
                    let (kind, of_it) = &sorts[i];
                    let named = |name: &str| of_it.iter().find(|&&e| found[e].name == name);
                    let shown = named(&cfg.animation)
                        .or_else(|| named(kind.showpiece()))
                        .unwrap_or(&of_it[0]);
                    preview(&found[*shown])
                })?;
                match picked {
                    Some(sort) => sort,
                    None => return Ok(None),
                }
            }
        };
        at = Some(sort);

        let (kind, of_it) = &sorts[sort];
        let entries: Vec<picker::Entry> = of_it
            .iter()
            .map(|&i| {
                let about = about_animation(&found[i], cfg.style);
                entry(found[i].name.clone(), about)
            })
            .collect();
        let current = of_it.iter().position(|&i| found[i].name == cfg.animation);
        let title = format!("Animations > {}", kind.word());
        let picked = screen.pick(&title, &entries, current, "back", |i| {
            preview(&found[of_it[i]])
        })?;
        if let Some(i) = picked {
            return Ok(Some(of_it[i]));
        }
    }
}

/// `animfetch animation`: choose the art, on screen or by name, and keep it.
fn animation_command(
    args: Args,
    dir: Option<PathBuf>,
    cfg: Config,
    named: Option<String>,
) -> io::Result<ExitCode> {
    let anim_dir = dir.as_ref().map(|d| d.join("anim"));
    let mut found = anim::list(anim_dir.as_deref());

    let mut open = None;
    let mut chosen = None;
    if let Some(name) = named {
        chosen = found.iter().position(|e| e.name == name);
        // An animation of that name comes first, then a sort of that name.
        if chosen.is_none() {
            open = Kind::ALL.into_iter().find(|k| k.word() == name);
            if open.is_none() {
                // The loader says where it looked.
                Animation::load(anim_dir.as_deref(), &name)?;
                return Err(io::Error::other(format!("no animation named {name:?}")));
            }
        }
    }

    let chosen = match chosen {
        Some(i) => i,
        // Nothing to draw a list on, so print it.
        None if !is_interactive() => {
            print_by_kind(&found, &cfg.animation, open);
            return Ok(ExitCode::SUCCESS);
        }
        None => match browse_animations(&args, dir.as_deref(), &cfg, &found, open)? {
            Some(i) => i,
            None => return Ok(ExitCode::SUCCESS),
        },
    };
    let entry = found.swap_remove(chosen);

    // Art that cannot be read is an error now, not at every start afterwards.
    Animation::load(anim_dir.as_deref(), &entry.name)?;

    let target = require_dir(dir.as_deref())?;
    let style = style_for(&entry, cfg.style);
    let mut settings = vec![("animation", format!("{:?}", entry.name))];
    if style != cfg.style {
        settings.push(("style", format!("{:?}", style.word())));
    }
    let path = config::set_keys(target, &settings)?;

    let mut note = format!("animation {} saved to {}", entry.name, path.display());
    if style != cfg.style {
        note.push_str(&format!(
            "\nstyle set to raw for its colours; `animfetch style {}` puts yours back",
            cfg.style.word()
        ));
    }
    kept(dir, note)
}

/// The animations under their sorts, or those of one sort.
fn print_by_kind(found: &[anim::Entry], current: &str, only: Option<Kind>) {
    for kind in Kind::ALL.into_iter().filter(|&k| only.is_none_or(|o| o == k)) {
        let of_it: Vec<&anim::Entry> = found.iter().filter(|e| e.kind() == kind).collect();
        if of_it.is_empty() {
            continue;
        }
        println!("{}: {}", kind.word(), kind.about().to_lowercase());
        for entry in of_it {
            let mark = if entry.name == current { "*" } else { " " };
            println!("  {mark} {}", entry.name);
        }
    }
}

/// The animation a style is shown on when the one in use has none.
const STYLED: &str = anim::DEFAULT_NAME;

/// `animfetch style` and `animfetch layout`: choose one setting, on screen or
/// by name, and keep it.
fn setting_command(
    args: Args,
    dir: Option<PathBuf>,
    cfg: Config,
    setting: Setting,
    named: Option<String>,
) -> io::Result<ExitCode> {
    let choices = setting.choices();
    let anim_dir = dir.as_ref().map(|d| d.join("anim"));
    // A grown tree is drawn its own way, whatever the style says.
    let grown = setting == Setting::Style
        && Animation::load(anim_dir.as_deref(), &cfg.animation)
            .is_ok_and(|a| a.bonsai.is_some());

    let chosen = match named {
        Some(word) => {
            setting
                .set(&mut Config::default(), &word)
                .map_err(io::Error::other)?;
            word
        }
        // Nothing to draw a list on, so print it.
        None if !is_interactive() => {
            let width = choices.iter().map(|(word, _)| word.len()).max().unwrap_or(0);
            for (word, about) in &choices {
                let mark = if *word == setting.current(&cfg) { "*" } else { " " };
                println!("{mark} {word:width$}  {about}");
            }
            return Ok(ExitCode::SUCCESS);
        }
        None => {
            let text = preset::config_text(dir.as_deref());
            let entries: Vec<picker::Entry> = choices
                .iter()
                .map(|&(word, about)| picker::Entry {
                    name: word.to_string(),
                    description: if grown {
                        format!("{about}  (shown on {STYLED}: {} has no styles)", cfg.animation)
                    } else {
                        about.to_string()
                    },
                    swatch: cfg.accent.0,
                })
                .collect();
            let current = choices
                .iter()
                .position(|(word, _)| *word == setting.current(&cfg));
            let picked = picker::pick(setting.title(), &entries, current, None, None, |i| {
                let mut cfg: Config = toml::from_str(&text).unwrap_or_default();
                if grown {
                    cfg.animation = STYLED.to_string();
                }
                prepare(&args, dir.as_deref(), cfg, |cfg| {
                    // Over the flags: the entry being looked at is the point.
                    let _ = setting.set(cfg, choices[i].0);
                })
            })?;
            match picked {
                Some(picker::Picked::Entry(i)) => choices[i].0.to_string(),
                _ => return Ok(ExitCode::SUCCESS),
            }
        }
    };

    let target = require_dir(dir.as_deref())?;
    let path = config::set_key(target, setting.key(), &format!("{chosen:?}"))?;
    let mut note = format!(
        "{} {chosen} saved to {}",
        setting.command(),
        path.display()
    );
    if grown {
        note.push_str(&format!(
            "\n{} is grown and has no styles: this applies to the other animations",
            cfg.animation
        ));
    }
    kept(dir, note)
}

/// What shows a terminal the theme called `name`, while a list is open over a
/// config that is `now`.
fn shown_colours(dir: Option<&Path>, now: &Config, name: &str) -> String {
    if name == theme::AUTO {
        return theme::desktop(&now.theme_files).map_or_else(theme::reset, |t| t.sequences());
    }
    match theme::find(dir, name) {
        Ok(found) => found.sequences(),
        // No theme. Where there was none to begin with, nothing would change,
        // so show the terminal as it was found.
        Err(_) if now.theme.is_empty() => theme::reset() + picker::ORIGINAL_COLOURS,
        Err(_) => theme::reset(),
    }
}

/// After something was chosen and saved: show it on this terminal if a fetch is
/// pinned here, which would otherwise go on showing the old look, and say so.
fn kept(dir: Option<PathBuf>, note: String) -> io::Result<ExitCode> {
    if is_interactive() && pin::pinned_here() {
        let (cfg, _) = config::load(dir.as_deref());
        let again = Args {
            pin: true,
            note: Some(note),
            ..Args::default()
        };
        return dispatch(again, dir, cfg);
    }
    println!("{note}");
    if is_interactive() {
        println!("new terminals will use it; `animfetch --pin` shows it here");
    }
    Ok(ExitCode::SUCCESS)
}

/// Everything a picker needs to draw `cfg`, as a run with these arguments would
/// draw it, with `last` having the final say over the settings.
fn prepare(
    args: &Args,
    dir: Option<&Path>,
    mut cfg: Config,
    last: impl FnOnce(&mut Config),
) -> Result<picker::Prepared, String> {
    args.apply(&mut cfg);
    last(&mut cfg);
    wear_theme(args, dir, &mut cfg).map_err(|e| e.to_string())?;
    palette::apply(&mut cfg);
    if std::env::var_os("NO_COLOR").is_some() {
        cfg.color = false;
    }
    if cfg.bonsai_seed == 0 {
        cfg.bonsai_seed = preview_seed();
    }

    let anim_dir = dir.map(|d| d.join("anim"));
    let mut animation =
        Animation::load(anim_dir.as_deref(), &cfg.animation).map_err(|e| e.to_string())?;
    if cfg.color && cfg.gray {
        animation.grayscale();
    }
    if let Some(planting) = &animation.bonsai {
        planting.draw_for(&cfg, true);
    }
    let borders = border::Borders::load(&cfg, dir, true, true)?;

    Ok(picker::Prepared {
        title: fetch::title(),
        items: fetch::gather(&cfg),
        animation,
        borders,
        cfg,
    })
}

/// Print every colour theme, marking the one in use.
fn list_themes(dir: Option<&Path>, cfg: &Config) {
    let in_use = cfg.theme.as_str();
    let (themes, wrong) = theme::all(dir);
    let width = themes.iter().map(|t| t.name.len()).max().unwrap_or(0);
    let mark = |name: &str| if name == in_use { "*" } else { " " };
    println!(
        "{} {:width$}  {}",
        mark(theme::AUTO),
        theme::AUTO,
        auto_about(cfg)
    );
    println!(
        "{} {:width$}  Your terminal's own colours",
        mark(""),
        theme::NONE
    );
    for theme in &themes {
        println!(
            "{} {:width$}  {}",
            mark(&theme.name),
            theme.name,
            theme.description
        );
    }
    for why in wrong {
        eprintln!("animfetch: {why}");
    }
    if let Some(dir) = dir {
        println!("\nyour own go in {}/themes/<name>.toml", dir.display());
    }
}

/// Print every preset, marking the one the config holds.
fn list_presets(dir: Option<&Path>) {
    let (presets, wrong) = preset::all(dir);
    let text = preset::config_text(dir);
    let width = presets.iter().map(|p| p.name.len()).max().unwrap_or(0);
    for preset in &presets {
        let mark = if preset.matches(&text) { "*" } else { " " };
        println!("{mark} {:width$}  {}", preset.name, preset.description);
    }
    for why in wrong {
        eprintln!("animfetch: {why}");
    }
    if let Some(dir) = dir {
        println!("\nyour own go in {}/presets/<name>.toml", dir.display());
    }
}

/// Print every available border image, marking the ones in effect.
///
/// One list, since any image goes on either edge: `L` marks the one in use on
/// the left and `B` the one along the bottom.
fn list_borders(config: Option<&Path>, cfg: &Config) {
    println!("{}\n", border::report());

    // The two edges share everything but a folder of your own for one of them.
    let mut entries = border::list(border::Slot::Left, config);
    for entry in border::list(border::Slot::Bottom, config) {
        if !entries.iter().any(|e| e.name == entry.name) {
            entries.push(entry);
        }
    }

    println!("borders (any can go on either edge; the bottom one is turned a quarter):");
    let width = entries.iter().map(|e| e.name.len()).max().unwrap_or(0);
    for entry in &entries {
        let left = if entry.name == cfg.border_left { 'L' } else { ' ' };
        let bottom = if entry.name == cfg.border_bottom { 'B' } else { ' ' };
        let source = match &entry.source {
            border::Source::Bundled => "built in".to_string(),
            border::Source::File(path) => path.display().to_string(),
        };
        println!("{left}{bottom} {:width$}  {source}", entry.name);
    }
    if entries.is_empty() {
        println!("  none");
    }

    if let Some(dir) = config {
        println!(
            "\nyour own go in {}/border/, and are for either edge; one in \
             border/left_border or border/bottom_border is for that edge only",
            dir.display()
        );
    }
}

/// Print every available animation, marking the one currently in effect.
fn list_animations(dir: Option<&Path>, current: &str) {
    let entries = anim::list(dir);
    let width = entries.iter().map(|e| e.name.len()).max().unwrap_or(0);

    for entry in &entries {
        let mark = if entry.name == current { "*" } else { " " };
        let source = match &entry.path {
            Some(path) => path.display().to_string(),
            None => "built in".to_string(),
        };
        // The one animation with no frames to count is grown on the spot.
        let frames = match entry.frames {
            0 => "    grown".to_string(),
            n => format!("{n:>2} frames"),
        };
        println!("{mark} {:width$}  {frames}  {source}", entry.name);
    }

    if entries.is_empty() {
        println!("no animations found");
    }
}
