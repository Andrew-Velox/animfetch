<h1 align="center">animfetch 🧊</h1>
<div align="center">

An animated system fetch you can work inside. The art stays pinned at the top of
the screen while your prompt and command output scroll below it. Linux and
macOS.


[![version](https://img.shields.io/github/v/release/Andrew-Velox/animfetch?color=5cd5fb&style=flat-square)](https://github.com/Andrew-Velox/animfetch/releases)
[![stars](https://img.shields.io/github/stars/Andrew-Velox/animfetch?label=stars&color=5cd5fb&style=flat-square)](https://github.com/Andrew-Velox/animfetch)
[![license](https://img.shields.io/github/license/Andrew-Velox/animfetch?color=5cd5fb&style=flat-square)](LICENSE)
[![platform](https://img.shields.io/badge/platform-Linux%20%7C%20macOS-5cd5fb?style=flat-square)](https://github.com/Andrew-Velox/animfetch)
[![issues](https://img.shields.io/github/issues/Andrew-Velox/animfetch?color=5cd5fb&style=flat-square)](https://github.com/Andrew-Velox/animfetch/issues)<!-- loc-start -->
<!-- ![Lines of Rust](https://img.shields.io/badge/lines_of_Rust-4307-orange?style=flat-square) -->

<!-- loc-end -->

</div>

![animfetch running with a pinned fetch above a working shell](.github/assets/animfetch-demo.gif)

## Animations


### Non-colored
|   |   |   |   |   |
|:---:|:---:|:---:|:---:|:---:|
|cat-run|cat-tail|fox-run|dolphin-swim|blackhole|
| ![](.github/assets/cat-run.gif) | ![](.github/assets/cat-tail.gif) | ![](.github/assets/fox-run.gif) | ![](.github/assets/dolphin-swim.gif) | ![](.github/assets/blackhole.gif) |
|butterfly|icosahedron|rabbit-run|mew|yin-yang|
| ![](.github/assets/butterfly.gif) | ![](.github/assets/icosahedron.gif) | ![](.github/assets/rabbit-run.gif) | ![](.github/assets/mew.gif) | ![](.github/assets/yin-yang.gif) |
|tree|boxing|chicken-run|deer-run|horse-run|
| ![](.github/assets/tree.gif) | ![](.github/assets/boxing.gif) | ![](.github/assets/chicken-run.gif) | ![](.github/assets/deer-run.gif) | ![](.github/assets/horse-run.gif) |
|squirrel-run|earth|saturn|||
| ![](.github/assets/squirrel-run.gif) | ![](.github/assets/earth.gif) | ![](.github/assets/saturn.gif) | ![](.github/assets/rocket.gif) | ![](.github/assets/fire.gif) |
| ![](.github/assets/morty-dance.gif) | ![](.github/assets/bird.gif) |

### Coloured
<details>
<summary>Click to expand</summary>

|   |   |   |   |   |
|:---:|:---:|:---:|:---:|:---:|
|dragon|mew|fire|rocket|rabbit-sit|
| ![](.github/assets/coloured/dragon.gif) | ![](.github/assets/coloured/mew.gif) | ![](.github/assets/coloured/fire.gif) | ![](.github/assets/coloured/rocket.gif) | ![](.github/assets/coloured/rabbit-sit.gif) |
|gojo-dance|gojo-dance2|morty-dance|mew|conjito|
| ![](.github/assets/coloured/gojo-dance.gif) | ![](.github/assets/coloured/gojo-dance2.gif) | ![](.github/assets/coloured/morty-dance.gif) | ![](.github/assets/coloured/mew.gif) | ![](.github/assets/coloured/conjito.gif) |
|boxing|coelho|
| ![](.github/assets/coloured/boxing.gif) | ![](.github/assets/coloured/coelho.gif) |

</details>


Pick one with `-a <name>`, or set the default with `--set <name>`.

### Bonsai

```sh
animfetch --pin -a bonsai                  # a new tree every time
animfetch --pin -a bonsai --form kengai    # in a style of your choosing
animfetch --pin -a bonsai --seed 42        # the same tree every time
animfetch --set bonsai                     # make it the default
animfetch --pin -a maple                   # a spreading maple instead
animfetch --pin -a bonsai --leaves sakura  # any leaf colour on either
```

There are two trees. The **bonsai** is a trunk on a mossy rock, in one of
eleven styles. The **maple** stands in the ground among its fallen leaves: a
short trunk that divides low into climbing, forking limbs under a broad crown.

`--leaves` (or `bonsai_leaves`) colours either one: `auto` (the default, pine
on a bonsai and maple on a maple), `pine`, `juniper`, `matcha`, `mint`,
`maple`, `autumn`, `gold`, `sakura`, `blush`, `rose`, `peach`, `coral`,
`lavender`, `violet`, `sky` or `white`. The other `bonsai_` settings apply to
both too, except `bonsai_form`, which a maple has no use for.

A tree is grown when animfetch starts. Its leaves ripple and fall
and the grass leans in the wind. It also answers what you do:

| | default mode (`animfetch`) | `--pin` |
|---|---|---|
| a command succeeds | a breeze | a breeze |
| a command fails | leaves shaken loose | a breeze |
| typing `regrow` | a new tree | (run `animfetch --pin -a bonsai` again) |

A pinned fetch cannot know how a command ended, and does not read your keyboard.
It notices that a command finished, so one quicker than a frame goes unseen.

`--form` (or `bonsai_form`) is `random` (the default, which invents a trunk),
`moyogi`, `chokkan`, `shakan`, `fukinagashi`, `sokan`, `hokidachi`,
`ishitsuki`, `nejikan`, `hankengai`, `kengai` or `bunjin`. `--seed` (or
`bonsai_seed`) keeps one tree.

In kitty, WezTerm and Ghostty it is drawn in real pixels, as Nozomi draws it.
Elsewhere, including inside tmux, it is drawn with blocks of text, which keeps
the shape and loses the detail; it needs truecolor. `bonsai_render = "cells"`
forces the text form and `"image"` the pixels. Either way it takes up to 60 by
20 cells and ignores `--style`; `--width` and `--height` make it smaller.

The bonsai and the leaf colours are ported from
[Nozomi](https://github.com/Andrew-Velox/nozomi).

## Install

Arch Linux:

```sh
paru -S animfetch-bin      # or animfetch-git to build from source
```
Nix / NixOS:

Run without installing:

```sh
nix run github:Andrew-Velox/animfetch
```

Or add animfetch to your own `flake.nix`:

```nix
{
  inputs.animfetch.url = "github:Andrew-Velox/animfetch";
}
```

Then add it to your NixOS packages:

```nix
environment.systemPackages = [
  inputs.animfetch.packages.${pkgs.stdenv.hostPlatform.system}.default
];
```

or with Home Manager:

```nix
home.packages = [
  inputs.animfetch.packages.${pkgs.stdenv.hostPlatform.system}.default
];
```

Any Linux or macOS, prebuilt binary, no Rust needed:

```sh
curl -fsSL https://raw.githubusercontent.com/Andrew-Velox/animfetch/main/install.sh | sh
```

Goes to `~/.local/bin`, or `/usr/local/bin` as root; `ANIMFETCH_BINDIR`
overrides. Tarballs are on the [releases page][releases]. macOS support is
new; if something looks off there, please open an issue.

From source, with Rust 1.88 or newer:

```sh
cargo install --locked --git https://github.com/Andrew-Velox/animfetch
```

[releases]: https://github.com/Andrew-Velox/animfetch/releases/latest

## Usage

```sh
animfetch --pin      # pin above your own shell, keep animating in background
animfetch --play     # animate in place for a few seconds, then exit
animfetch --once     # print one static frame and exit
animfetch            # interactive: animfetch owns the prompt
```

`--pin` is the one you want. It sets a scroll region so the top rows never
scroll, then detaches and paints them while your own shell runs underneath with
its history, completion and aliases intact. Undo with `animfetch --unpin`.

Output that scrolls away under the art cannot be scrolled back to. In kitty it
can be kept: see [Keeping your scrollback](#keeping-your-scrollback-kitty).

A terminal holds one pin. A bare `animfetch --pin`, which is what a shell's
startup file runs, leaves a pin that is already there alone, so nested shells
stay quiet. `--pin` with settings (`animfetch --pin --no-color`) replaces it,
so a line you type takes effect at once. A run with `--save` does not: it
writes the settings, says so, and leaves this terminal as it is; terminals you
open after that start with them.

```sh
animfetch -a cat-tail        # different animation, this run only
animfetch --style quad       # half (default), quad, ramp, or raw
animfetch --width 40         # cap the art width (0 fills the screen)
animfetch --height 12        # both caps apply, aspect ratio is kept
animfetch --fps 20
animfetch --play -s 1.5      # shorter intro
animfetch --no-color         # everything in shades of grey
animfetch --def-color        # the default colours, from your theme: undoes --no-color
```

Piping the output, or `NO_COLOR=1`, drops to the static path automatically.

`--style` picks how the art is drawn. `half` and `quad` render it as solid
blocks and rescale to any terminal. `ramp` maps coverage onto the characters in
`ramp`. `raw` prints the art's own characters untouched, which suits hand-drawn
and pre-coloured ASCII like `earth`; frames may carry their own truecolor
escapes, and `--art-color own|theme` picks between those and the theme gradient.

### In your shell startup

`~/.bashrc` or `~/.zshrc`:

```sh
[[ $- == *i* ]] && command -v animfetch >/dev/null && animfetch --pin
```

`~/.config/fish/config.fish`:

```fish
status is-interactive; and type -q animfetch; and animfetch --pin
```

The guards keep it out of scripts and `scp`, which break on unexpected output.
Never use bare `animfetch` here, since it waits for input.

### Keeping your scrollback (kitty)

Terminals save to scrollback only what leaves the top row of the screen, and a
pinned fetch is in the way: output scrolled off below it is gone. In kitty,
animfetch can instead draw the art in a split of its own above your shell. The
art stays at the top, and the shell below it scrolls back as far as ever.

Tested with kitty 0.48.2 on Linux. It takes four lines of settings, once.

**1.** Add these to `~/.config/kitty/kitty.conf`:

```conf
# animfetch: pin into a split, and keep the scrollback
allow_remote_control socket-only
listen_on unix:${XDG_RUNTIME_DIR}/kitty-{kitty_pid}.sock
confirm_os_window_close -2
window_border_width 0
```

| Line | Needed | What it is for |
|---|---|---|
| `allow_remote_control socket-only` | yes | lets animfetch ask kitty for the split |
| `listen_on …` | yes | the socket it asks through |
| `confirm_os_window_close -2` | recommended | without it, closing a pinned window asks whether you are sure, as the art counts as a running program |
| `window_border_width 0` | optional | no outline around the splits, so art and shell read as one window. It applies to all your kitty splits |

With `-2`, kitty asks only if something besides the art is running. It still asks
when one window holds two or more pinned tabs or splits. Leave the line out if
you have set `confirm_os_window_close 0`.

> [!IMPORTANT]
> The first line lets any program running as you control kitty through that
> socket, including reading its windows and typing into them. Programs that only
> reach your terminal, such as those on a machine you `ssh` into, cannot. Add it
> only if you are content with that.

**2.** Quit kitty, closing every window, and start it again. Reloading the
settings is not enough.

**3.** Try it, then scroll up. You should reach `1`, with the art still on top.

```sh
animfetch --pin
seq 200
```

Nothing else changes: `animfetch --pin` in your [shell
startup](#in-your-shell-startup) now opens the split by itself, and `animfetch
--unpin` closes it.

#### How the split behaves

- The tab is switched to kitty's `splits` layout. Windows already in a tab that
  used another layout are rearranged.
- The art closes along with its shell.
- Full-screen programs, such as `vim`, get the room below the art, which goes on
  animating.
- Resizing the window refits the art. Typing into the art's split sends the
  keyboard back to the shell.

#### If it does not work

Where kitty cannot be used this way, `--pin` shares the screen as it always has.

| What you see | What to do |
|---|---|
| Old output still disappears, with no message | Run `echo $KITTY_LISTEN_ON`. It should print a path starting `unix:`. If it is empty, check the two required lines and restart kitty. The split is also not used inside tmux, or if `TERM` is not `xterm-kitty` |
| `no kitty split … The layout splits is unknown or disabled` | Add `splits` to your `enabled_layouts` |
| `no kitty split …` with another reason | Use `allow_remote_control socket-only` or `yes`. Password-protected remote control is not supported |
| Nothing changes in a window that was already pinned | Run `animfetch --unpin`, then `animfetch --pin` |

**macOS** has not been tested. It does not set `XDG_RUNTIME_DIR`, so name another
directory that only you can write to, for example
`listen_on unix:${TMPDIR}/kitty-{kitty_pid}.sock`.

**To turn it off**, remove the lines and restart kitty. To pin in place just
once, run `animfetch --unpin`, then `env -u KITTY_LISTEN_ON animfetch --pin`.

## Themes

Colour themes for the whole terminal, with the fetch to match.

```sh
animfetch theme                  # pick one, previewed live
animfetch theme auto             # follow your desktop's colours
animfetch theme nord             # keep one by name
animfetch theme default          # back to your terminal's own colours
animfetch --list-themes
```

`animfetch theme` recolours the terminal as you move through the list with the
arrows or the mouse: background, text and the sixteen terminal colours, shown by
the fetch above and a sample below it. `Enter` or a click keeps the one shown;
`Esc` puts your colours back.

`auto`, first on the list, follows your desktop. It takes the terminal colours
a theming tool generated (matugen with Quickshell, pywal, wallust, or whatever
`theme_files` points at), dresses the fetch from the palette file as
`--palette` does, and picks the leaf colour nearest the accent. A pinned fetch
changes when those files do, so a new wallpaper recolours it by itself.

The other themes are `catppuccin-mocha`, `catppuccin-latte`, `dracula`, `nord`,
`gruvbox-dark`, `gruvbox-light`, `tokyo-night`, `rose-pine`, `everforest`,
`solarized-dark`, `solarized-light` and `kanagawa`. Their colours are those of
[kitty-themes](https://github.com/kovidgoyal/kitty-themes); each file in
`assets/themes` names whose they are.

Keeping one writes `theme = "<name>"` to the config. animfetch then sends the
colours to each terminal it draws on, so the shell startup line above is what
colours new terminals. It changes no terminal's settings files. A theme also
sets the fetch's `accent`, `value` and `gradient`, over what the config says, and
the leaf colour where `bonsai_leaves` is `auto`; `--palette` and `--leaves`
still win for a run.

Anything else that recolours open terminals, such as a wallpaper tool, will
override a fixed theme there until animfetch draws on a new one. That is what
`auto` is for.

Your own go in `~/.config/animfetch/themes/<name>.toml`: copy one from
`assets/themes`.

## Presets

A preset is a whole look: colour theme, animation, info layout and borders.

```sh
animfetch presets                # pick one, previewed live
animfetch presets sakura         # keep one by name
animfetch --preset zen --pin     # try one, changing nothing
animfetch --list-presets
animfetch --save-preset evening  # keep the look you have now
```

| presets | what they are |
|---|---|
| `classic` | the default look, on your terminal's own colours |
| `wallpaper` | a bonsai following your desktop's colours (`theme = "auto"`) |
| `zen` `sakura` `lavender` `paper` `latte` | bonsai; the last two are light |
| `momiji` `autumn` `sky` `golden` | maples in four colours |
| `midnight` `galaxy` `aurora` `ocean` | Saturn, a black hole, a turning solid, the earth |
| `retro` `lagoon` `forest` `balance` | a cat, dolphins, a fox, yin and yang |
| `ember` `dragon` `neon` `inferno` `liftoff` | coloured art |
| `mono` `gothic` | grey, the second with silver borders |

Each sets a colour theme, so the list recolours the terminal as you move through
it and `Esc` puts your colours back. `classic`, `mono` and `gothic` set none.

To keep the look you have, choose `+ save mine` at the head of the list and
give it a name (small letters, digits, `-` and `_`), or use `--save-preset`.
It joins the list. Saving a name of your own again replaces it, and deleting its
file takes it off.

Keeping a preset writes its settings into `config.toml`, replacing those of the
same names, and leaves the rest of the file as it was. What was there before is
copied to `config.toml.before-preset`. The settings are ordinary ones, so you
can change any of them afterwards: `animfetch theme default` keeps a preset's
art and layout and takes its colours off.

Your own go in `~/.config/animfetch/presets/<name>.toml`, using the same keys
as the config. A preset can set only how things look (`theme`, `animation`, `style`,
`art`, `art_color`, `info_style`, `icons`, `color`, `gray`, `color_source`,
`accent`, `value`, `gradient`, `gradient_scroll`, `fps`, `gap`, the `bonsai_`
and `border_` keys) and a `description`. It cannot add rows or run commands.

## Styles and layouts

```sh
animfetch style                  # how the art is drawn: pick, previewed live
animfetch layout                 # how the info is laid out: the same
animfetch style quad             # keep one by name
animfetch layout card
```

Both lists work as the theme list does: arrows or the mouse to preview, `Enter`
or a click to keep, `Esc` to cancel. Keeping one writes `style` or `info_style`
to the config, and a fetch pinned in that terminal changes to it.

The styles are `half`, `quad`, `ramp` and `raw`. A bonsai or maple has none, so
while one is your animation the list shows them on `cat-run`. The layouts are
`classic`, `boxed`, `tree`, `sections`, `chips`, `iconic`, `card` and
`minimal`. `--style` and `--info` still change either for a single run.

## Choosing an animation

```sh
animfetch animation              # pick a sort, then one of it
animfetch animation trees        # go straight to one sort's list
animfetch animation maple        # keep one by name
```

Animations come in three sorts, listed first:

| sort | what it is |
|---|---|
| `coloured` | art with colours of its own |
| `plain` | art of characters alone, which takes your theme's colours |
| `trees` | the bonsai and maple, grown on the spot |

Choose one to see its animations. Each is shown moving as you reach it, with the
arrows or the mouse. `Enter` or a click opens a sort or keeps an animation;
`Esc` or `Backspace` goes back from a list to the sorts, and leaves from there.
Your own art is sorted by whether its frames carry colour. `animfetch anim` is
the same command.

Art with colours of its own needs the `raw` style to wear them, so the list
shows it that way and keeping it sets `style = "raw"`, saying so. `-a` still
changes the animation for a single run.

## Interactive mode keys

| Key | Action |
| --- | --- |
| `<text>` `Enter` | Run the command, output appears below the fetch |
| `Ctrl-C` | Interrupt a running command; at an idle prompt, quit |
| `Esc` | Quit |
| `Ctrl-D` | Quit, when the line is empty |
| `Ctrl-U` | Clear the line |
| `Ctrl-W` | Delete the last word |

`cd` and `exit` are handled internally, everything else runs under `$SHELL -c`.
No aliases, no history, no completion: a launcher with a prompt, not a shell.


## Borders

An ornament can run down the left of the data (between the art and the info)
and another along its bottom, drawn from PNG line art:

```sh
animfetch --pin --border-left 00 --border-bottom 03
animfetch --pin --lb 00 --db 03   # the same, shorter: --lb left, --db down
animfetch --list-borders          # what is built in, and your own
animfetch --pin --no-border       # for this run only
```
```toml
border_left   = "00"      # a built-in name, one of your own, or a path to a PNG
border_bottom = "03"
border_render = "auto"    # auto | image | cells
border_bottom_lift = 2.15 # raise the bottom ornament toward the info, in rows
border_bottom_shift = 12.0 # move the bottom ornament to the right, in columns
```

The images are drawn as the pictures they are, using the kitty graphics
protocol, which kitty, WezTerm and Ghostty speak: over the cells and under the
text, scaled to a whole number of cells so nothing is stretched. Terminals that
do not speak it (VS Code's included) get **no border**; nothing is converted to
text unless you ask. `animfetch --list-borders` begins by saying which kind of
terminal you are in.

`border_render = "cells"` is that request: it redraws the image as braille
characters, which is coarse and works anywhere with colour. `"image"` forces
pictures even where they are not detected.

A bottom image is stored upright, hilt at the top, and is turned a quarter
clockwise so it lies along the bottom. The art and the info give up the room a
border takes, and it is left out on a terminal under 60 columns and when the
output is not a terminal. `--no-color` draws the pictures in grey, like the
rest. `NO_COLOR` and `color = false` leave the pictures as they are, which have
no colour to turn off, and remove the `"cells"` drawing, which is coloured
text.

Put your own PNGs in `~/.config/animfetch/border/left_border/` and
`.../bottom_border/`; a file of yours shadows a built-in of the same name. They
should be mostly transparent line art in light strokes, drawn for a dark
terminal, as the built-in ones are. The built-in images add about 950 KiB to the
binary; `cargo build --no-default-features` leaves them out, and borders still
work from your own files.

The protocol is not passed through by tmux or screen, so inside them there is
no border either. To check a terminal, `kitten icat assets/border/00.png` in
kitty should show the image, and `animfetch --list-borders` should say it shows
pictures.

### The look with a border

`minimal` is made to sit beside a border ornament. For the whole look, turn the
animation off so the ornament and the list are the pane:

```sh
animfetch --pin --info minimal --no-art --border-left 00 --border-bottom 00
```
```toml
info_style    = "minimal"
art           = false
border_left   = "00"
border_bottom = "00"
```

Its values are the fuller ones (`zsh 5.9.2`, `kitty 0.48.2`, `mango (Wayland)`),
which cost the same few milliseconds as `boxed`. A terminal's version comes from
its environment where it sets one, and from `--version` for kitty, alacritty and
foot, which are the ones known to answer.

## Configuration

Optional. Copy [`config.example.toml`][example] to
`~/.config/animfetch/config.toml`. Every key is optional, and a malformed file
falls back to defaults.

[example]: https://github.com/Andrew-Velox/animfetch/blob/main/config.example.toml

### Info styles

Eight layouts for the info pane, picked with `info_style` or `--info`:

| Style | Looks like |
| --- | --- |
| `classic` (default) | `user@host`, a rule, then `Label: value` rows |
| `boxed` | icons and short labels in a rounded box, values beside it |
| `tree` | a user box over OS and PC groups: a tree of icons beside `: value` lines |
| `sections` | Hardware, Software and Uptime / Age blocks under titled rules, then the colours as dots |
| `chips` | SYSTEM, SOFTWARE and HARDWARE as filled, rounded pills with two-letter keys |
| `iconic` | a bare coloured icon per row, no labels, under pill headings, then outline shapes |
| `card` | one rounded box, labels at the left edge and values at the right, then your own line of text |
| `minimal` | an icon and a value per row, nothing else: the plain list that sits beside a border |

`boxed` also shows fuller values (kernel name, terminal, shell and window
manager versions, the filesystem under `disk`), colours usage percentages by how
full they are, and adds the `gpu` and `os_age` rows. `tree` draws a fixed set of
rows (os, shell, terminal, host, gpu, memory, display) and leaves other modules
out. `sections` draws its own fixed three blocks, with the CPU and GPU as bare
model names, every local disk on its own line (`disks`), and a line per battery
(`battery`, none on a desktop). Its section keys take the far end of the
gradient as their colour, so they follow a palette too.

`chips` and `iconic` read nothing extra: their values are short and bare
(`Arch Linux`, `1h 40m`, `AMD Ryzen 5 5600X`), so they cost no more than
`classic`. `iconic` colours its icons along your `gradient` and fills its
headings from it, shows only the user's name (no host), and says uptime to the
second. Its `temperature` row needs a hwmon chip that reports the CPU
(`k10temp`, `coretemp`); without one the row is skipped.

`card` lists rows in the order of `modules`, so it is the style you shape
yourself. Memory is `Ram` and each disk is named for where it is mounted. Two
config keys feed it: `custom` (rows of your own text, placed where `custom`
stands in `modules`) and `footer` (a line under the rows). Both are plain
config, so they cost nothing:

```toml
info_style = "card"
footer = "we are free!"
custom = [{ label = "Owner", value = "POKKITA" }]
```

`chips` fills its pills with your `value` colour darkened and its headings with
your `accent`, so it follows a palette like everything else. The rounded ends
are Powerline glyphs and need both `icons` and colour; without either the
chips are square. Its `font` row comes from GTK's `settings.ini`, so a machine
with no GTK settings file shows none.

The `display` row reads each screen's current mode from the kernel, so it needs
access to `/dev/dri`, which a plain SSH session lacks; the row is skipped there.

Icons are Nerd Font glyphs; set `icons = false` if you see empty boxes. The
versions of the shell and window manager come from running them, about 7 ms on a
typical machine, which `classic` never spends. Leave `modules` unset to get each
style's own rows.

Set `live = true` (or pass `--live`) and the uptime, memory, swap and disk
rows keep updating while the fetch is pinned, every `live_interval` seconds
(default 2). It is off by default, only touches those four rows, and pauses
while a full-screen program like `vim` has the terminal.

Set `color_source = "palette"` and the fetch follows your desktop theme, reading
a matugen, pywal or wallust palette. Under `--pin` it re-reads on change, so
retheming recolours the running animation. Try it with `animfetch --once
--palette`.

### Renaming and replacing rows

Any built-in row can be given a name of your own, or text or a command in place
of what the machine says, under `[overrides.<module>]`. The names are the ones
`modules` takes:

```toml
modules = ["os", "kernel", "uptime", "custom", "shell"]

[overrides.os]
label = "Distro"                  # the name shown for the row

[overrides.kernel]
value = "my-own-kernel 1.0"       # shown instead of what the machine reports

[overrides.uptime]
label = "Up"
command = "uptime -p"             # the first line this prints is the value

[[custom]]                        # a row of your own, from text or a command
label = "Public IP"
command = "curl -s --max-time 1 ifconfig.me"

[[custom]]
label = "Editor"
value = "helix"
```

- `label`, `value` and `command` are each optional, but an override has to say
  at least one, and `value` and `command` are alternatives.
- A rename is only the name. The row keeps its icon, its place and its live
  updates, and the styles that print no names (`iconic`, `tree`, `sections`
  headings) are unchanged by it.
- A `value` or `command` is shown as a plain line in every style, so the usage
  bars and figures a style would draw for a memory or disk row are replaced by
  your text. The row is not refreshed by `live`, since it is not the machine's
  reading any more. A module the machine cannot read (a `battery` on a desktop)
  still shows your text, since you wrote the row.
- A command runs with `sh -c`, with your privileges, like anything in your
  shell's startup files; nothing in animfetch's own files runs one. Only the
  first non-empty line is used, with control characters removed, and its
  exit status is not asked about. Commands all start together, so the wait is
  the slowest, and one that prints nothing or takes longer than
  `command_timeout` seconds (default 1, at most 10) leaves its row out. Each
  runs once, at startup.
- A mistake (an unknown module, a `value` with a `command`, an empty table) is
  reported with its line number and the config is not used, like any other
  config error.


## Stargazers ⭐

![Stargazers](.github/assets/stargazers.svg)


## Credits

Some animations are redrawn as ASCII from [RunCat][runcat] by
[kyome22][kyome], used under the Apache License 2.0.

[runcat]: https://github.com/kyome22/menubar_runcat
[kyome]: https://github.com/kyome22


<hr>

