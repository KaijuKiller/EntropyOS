# Entropy_OS style guide

How Entropy_OS and its apps look and behave. It is written for people designing
and building for the OS, and for tools and agents generating code or art for
it, so every rule gives the exact value where one exists.

- **Part 1, Foundations**: what everything shares: colour, themes, shape, type,
  symbols, the mark, motion.
- **Part 2, The OS**: boot, login, desktop, dock, step menu, Settings, keyboard,
  cursors, window frames.
- **Part 3, Applications**: the rules for Entropy apps (layouts, keys, popups,
  configuration, packaging), with a checklist.

Each rule has an id (`F3`, `OS4`, `A5`) to cite in reviews and commit messages.
Values come from `theme/palette.toml` and the code named in each section; if
this guide and the code disagree, fix one of them in the same change. The status
of the work is tracked in [status.md](status.md). A styled copy of this guide,
with specimens and the animations as GIFs, is the website in
[style-guide/](style-guide/index.html) (open `index.html`; it works offline).

---

# Part 1: Foundations

## F1. Colour

Everything is coloured by **role**, never by literal colour. These are the roles
and their values in **Entropy**, the default theme (`theme/palette.toml`), and in
**Entropy Bright**, its louder version (F2):

| Role | Palette key | Entropy | Entropy Bright | Used for |
|---|---|---|---|---|
| `void` | `bg.void` | `#000000` | `#000000` | the desktop behind the wallpaper, app backgrounds that meet the wallpaper |
| `bg` | `bg.base` | `#0b0a0a` | `#080404` | window background, the login screen |
| `surface` | `bg.surface` | `#110e0f` | `#0e0002` | panels, inputs, popups, the step menu, dock blocks |
| `raised` | `bg.raised` | `#1c1819` | `#241214` | neutral buttons, hover |
| `border` | `bg.line` | `#8a1420` | `#5a141e` | unfocused borders, separators |
| `fg` | `fg.primary` | `#d8d0d0` | `#ece2e2` | main text |
| `dim` | `fg.secondary` | `#aa9fa1` | `#c0acac` | descriptions, labels, text on bars |
| `muted` | `fg.muted` | `#857b7d` | `#877070` | hints, disabled, timestamps |
| `accent` | `red.primary` | `#d41f2f` | `#e11622` | focus, badges, headers, active tab, the Options button |
| `bright` | `red.bright` | `#ff3d4f` | `#ff4e4e` | highlights, unsaved, unread |
| `mid` | `red.mid` | `#8a1420` | `#a8101b` | brackets, numbers, secondary accent |
| `bar` | `red.dim` | `#3b0a10` | `#7d0c12` | top bar and status bar background, badge fills |
| `select` | `red.deep` | `#3b0a10` | `#5a0a12` | selected row or card without focus, the dock's corner block |
| `ok` / `warn` / `error` / `info` | `status.*` | `#7fa36b` / `#d9a441` / `#d27891` / `#8a9bb3` | `#78c878` / `#f0aa3c` / `#ff4e4e` / `#8a9bb3` | results, progress, alerts |

- **Entropy is calm**: dark maroon bars that don't glow, near-neutral greys,
  body text at 13:1 rather than 16:1. Bars and unfocused selections share one
  maroon; borders use the `mid` red. Errors are pink, so red stays the brand's.
- Red is the only strong colour on screen. Status colours stay soft so it
  stays dominant.
- `accent` on black is under 4.5:1 in both: use it for borders, fills and bold
  titles, never for small body text. `muted` is the faintest text that must be
  read (4.8:1 in Entropy).
- Use truecolor. Set every background explicitly; never rely on a terminal's
  default black.

## F2. Themes

Six themes, under these names and in this order, plus **System**, which follows
the desktop (A4). Entropy is the default; on Entropy_OS, apps default to System.
Each comes calm (the default) and **Bright**, which Settings › Appearance turns
on with one switch. Apps that list themes by name use `<name>` and
`<name> bright` ("cobalt bright").

| Name | Accent (calm) | Accent (Bright) |
|---|---|---|
| **Entropy** | `#d41f2f` red | `#e11622` |
| **Cobalt** | `#2f6fd4` blue | `#2f6fe0` |
| **Emerald** | `#3f9e4a` green | `#16b85a` |
| **Amber** | `#e0a43a` orange | `#e8891a` |
| **Amethyst** | `#9a4fd4` purple | `#9a3ee6` |
| **Mono** | `#b5abac` grey | `#c8c8c8` |

The values live in `apps/shell/common/src/palette.rs`; the calm ones are
chat_killer's. A theme swaps the values, never the roles: design in roles and
every theme works.

**Bright is more than brighter values.** In a Bright theme
(`[meta] bright = true` in palette.toml) apps also add these details:

| Detail | Calm | Bright |
|---|---|---|
| Titles and section headers | `accent` capitals, in the border or on the line | badges: white on `bar`; the focused pane's on `accent` |
| Focused pane or popup | plain border in `accent` | heavy border (`┏━┓`, ratatui `BorderType::Thick`) in `accent` |
| Selected card or tile | `select` behind it | `select` behind it and a `mid` edge |
| Key hints, the current place in a path | `accent` | `bright` |
| Options button | flat `accent` | `accent` with a `bright` edge |

**Art is bright; chrome follows the theme.**

- **Always bright:** the icons (OS10), cursors (OS9), marks, boot splash and
  wallpapers use the Bright values whether or not Bright is on. They are small
  shapes on black and need to stand out.
- **Recoloured:** art that sits in the live shell takes the theme's colour.
  The icon theme has a copy per theme, and the dock and step menu recolour
  the marks' `#e11622` to the theme's `bright`.
- **Follows the theme:** bars, panes, menus, selections, borders, text and the
  Options button.
- Old names (Crimson, Ocean, Forest, Violet) are read as aliases.

## F3. Shape

| Token | Value | Note |
|---|---|---|
| Corner radius | `0` | everywhere: windows, menus, cards, buttons, cursors, art |
| Border | `2 px` | window frames, the step menu, popups (`ui.border_width`) |
| Thin border | `1 px` | dock blocks, separators, inner boxes |
| Gap | `6 px` | between windows and around the dock (`ui.gaps`) |

- Square corners always. No rounded rectangles, pills or circles as containers
  (a dot is a mark, not a container).
- Unfocused borders use `border`; focused or selected ones use `accent`.
- No shadows, blur, gradients on chrome, or transparency on windows. Depth is
  shown by `surface` over `bg` and by the accent border.
- One border style per screen; don't nest bordered boxes more than two deep.

## F4. Type

| Use | Font | Size |
|---|---|---|
| Shell (step menu, dock, keyboard), terminal, login, console | Terminus | 16 px menu text, 14 px headings, 12 px dock labels |
| The name ENTROPY_OS, boot splash, lockups | IBM Plex Mono SemiBold | per lockup (F6) |
| GTK and Qt apps | IBM Plex Sans / IBM Plex Mono | 11 pt |

- Terminal apps use whatever font the terminal has; check symbols render in both
  Terminus and IBM Plex Mono (F5).
- Headings in the shell are UPPERCASE in `muted`. Elsewhere, sentence case.

## F5. Text and symbols

- **App names** are lowercase with an underscore (`text_killer`), shown as
  written. The OS is always ENTROPY_OS in the wordmark and Entropy_OS in text.
- **Separators**: ` · ` (space, middle dot, space) between items on one line,
  and ` │ ` between bar sections.
- **Brackets** for status fields: `[Ln 5/14 Col 1]`.
- **Symbols**: `◆` app mark (in text), `●` active or running, `○` not chosen,
  `▸` opens a submenu, `◂ ▸` around a value you can step, `⏎ ← → ↑ ↓ ⌫` in hints.
- **Case**: sentence case for messages. UPPERCASE only for card tags, shell
  headings and (optionally) sidebar headers.
- **Messages** say what happened and what to do next:
  `Installer running for Foo — finish the setup window, then pick the game's .exe · Ctrl+K stops it`.
- **Confirmations** name the action (`Delete 3 files?` → `Delete` / `Cancel`),
  never Yes/No.

## F6. The mark and the name

**The official mark is Origin** (`theme/brand/origin.svg`): a diamond outline
with a dot at its centre, `accent` on black.

| Part | In the 120-unit box |
|---|---|
| Diamond | corners at (60,20) (100,60) (60,100) (20,60); stroke 4, miter joins |
| Dot | radius 7 at the centre |
| On red | `origin-mono.svg` (black) |

- Don't fill it, rotate it, outline it again or add effects. Below 24 px, keep the
  stroke and dot at least 2 px (the dock does this).
- **The name** is ENTROPY_OS, always in full: IBM Plex Mono SemiBold, capitals,
  tracking half the type size (16 px type, 8 px tracking). Where letters can't be
  tracked (a terminal, the login greeting), write `E N T R O P Y _ O S`.
- **Lockups**: mark beside the name, the mark 1.7–2.3× the type size (installer
  headers, the login screen); or mark above the name, centred (boot, About).
- **Other marks.** The 14 marks from the design rounds live in
  `theme/brand/marks` (Origin, Keystone, Descent, Decay, Vortex, Prompt, Split,
  Facet, Pixel, Hourglass, Brackets, Fold, Orbit, Ring). A user may put any of
  them on the dock's corner block and the step menu (OS5, OS6). Boot, login,
  the installer and About always show Origin.
- **Hourglass** is also the busy cursor (OS9). **Split** lends its scanline to
  the boot splash's outro (OS1).
- App icons keep their own marks; `◆` stays the in-text app symbol.

## F7. Motion

- Motion is slow, looping and quiet: it should be noticed on a second look,
  never pull the eye from work.
- Loops are seamless. No easing that "bounces"; use linear for drifts and
  ease-in-out for breathing.
- Anything that moves on its own holds still on battery and while the screen is
  locked, and can be turned off (Settings › Appearance › Motion).
- Frame rates are capped to what the motion needs: 20 fps for slow drifts,
  30 fps for sweeps, 50 fps only for the boot splash.
- The shell itself doesn't animate (menus and windows appear at once).

---

# Part 2: The OS

## OS1. Boot splash

Plymouth script theme (`theme/boot`). Frames are drawn by `generate.py` and
rendered at build time, so it needs no fonts at boot.

| Stage | When (from show) | What |
|---|---|---|
| Mark | 0–1.4 s | Origin's outline draws itself in, eased |
| Dot | 1.2–1.9 s | the centre dot pops in |
| Name | from 2.0 s | ENTROPY_OS types out, one letter per 0.14 s (IBM Plex Mono 600, 36 px, tracking 18) |
| Progress | from 3.4 s | a 1 px line under the name fades in and eases toward boot progress |
| Password | when asked | label at the line's place, one 14 px red square per character |
| Outro | just before login | the lockup splits along a red scanline (the Split mark) and the screen goes black, 0.8 s |
| Shutdown, reboot | | the still lockup |

- Layout scales with the screen: `k = min(1, height / 1600)`, at least 0.4. The
  mark is 264 px at full size.
- Background `void`. Only `accent`, `bright` and `deep` reds.

![The boot splash from start to the outro](style-guide/media/boot.gif)

## OS2. Login screen

tuigreet in Ghostty, under a niri kiosk (`nix/modules/greeter.nix`).

- Background `bg` (`login.background`), Terminus 12 pt.
- Greeting `E N T R O P Y _ O S`.
- The on-screen keyboard's button is always shown here (OS8).
- Cursor theme Entropy (OS9), hidden while typing.

## OS3. Window frames

Pinnacle draws NeXT-style frames (`config/pinnacle/src/frame.rs`):

- 2 px border and an 18 px titlebar with the title on the left and two
  square 18 px buttons on the right: maximise (an outline) and close (a
  cross). No minimise: Pinnacle has none.
- Default colours ("Dark"): focused bar `surface`, text `text`, edge and
  close button `accent`, close hover `bright`; unfocused bar `base`, text
  `muted`, edge `dim`, close button in the bar colour.
- Settings › Appearance › Window titlebar: Bar or Off (border only), and
  the colours as Dark, Accent bar, Deep accent bar or Black, each in the
  current theme. Settings writes them to `~/.config/entropy/compositor`
  and open windows change within a second.
- Server-side decorations; square corners; 6 px gaps.
- Focus follows the mouse.

## OS4. Desktop and wallpapers

`entropy-desktop` draws the background on every output: a wallpaper over `void`.

- **Fit**: Fill (default, crop to cover), Fit, Centre, Stretch, Tile. Uncovered
  space shows `void`.
- **Right-click** on empty desktop opens the step menu at the pointer.
- **Per workspace**: a workspace can have its own wallpaper (Settings ›
  Workspaces; "Same as desktop" by default). Switching fades between the two
  in 150 ms; a live wallpaper holds still during the fade.
- **Built-in wallpapers** (`theme/wallpapers`, 1280×800 SVG, `slice` so they
  fill any shape):

| File | What | Live |
|---|---|---|
| `ascii-spiral.svg` | Terminus characters riding six log-spiral arms into a bright core | Spiral |
| `ascii-vortex.svg` | the same with nine tighter arms | Spiral |
| `descent.svg` | concentric diamonds, each turned 4° more, into a tunnel | Descent |
| `signal.svg` | one large mark over scanlines, with the name | Signal |
| `entropy-field.svg` | an ordered grid on the left that comes apart to the right | |
| `glow-grid.svg` | a 64 px red grid over a soft red glow | |
| `lattice.svg` | the diamond tiled small and quiet | |

- **Making a wallpaper**: palette colours only, mostly `void`/`base` with red
  detail; keep the centre calm (windows and the menu sit there); characters are
  glyph outlines (no fonts needed). A wallpaper that turns must also fill the
  circle the screen sweeps, not just its frame.
- **Live wallpapers** are SVGs with `data-entropy-motion` on the root element:

| Motion | Loop | Spec |
|---|---|---|
| `spiral` | 120 s | turns clockwise once (the arms fall inward); the core glow (40 units) breathes 1→1.25× and 0.55→1 opacity every 4 s; a vignette clears inside 55% of an ellipse 62%×70% of the screen and darkens to 85% at its edge. 20 fps |
| `descent` | 5 s | scales 1→1.13636 and turns 0→−4° about the centre: one ring's step, so the loop is seamless. 20 fps |
| `signal` | 7 s / 2.4 s | a 160-unit band sweeps down, clear above, `accent` at 7% to `bright` at 22% at its lower edge; two square rings (18 units, 2-unit edge) grow to 7× and fade from 0.9, 1.2 s apart; the centre dot dims to 0.45 and back. 30 fps |

- **Frame rate**: the rates above are Full, the default. Half (Settings ›
  Appearance, or `entropy.desktop.motionRate` for the whole system) plays every
  motion at half its rate for half the processor time.

![Spiral](style-guide/media/live-spiral.gif) ![Vortex](style-guide/media/live-vortex.gif)
![Descent](style-guide/media/live-descent.gif) ![Signal](style-guide/media/live-signal.gif)

## OS5. Dock

`entropy-dock`: a row of square blocks in an L around one screen corner.

| Token | Value |
|---|---|
| Block | 56 px (40–72), 6 px margin |
| Block fill / border | `surface` / 1 px `border`; hover `raised` / `accent` |
| Corner block | `select` fill, 2 px `accent` border, the chosen mark in `bright`, label "Entropy" |
| Mark size | the diamond spans 48% of the block (Origin's half-width is 6/25 of it); 2 px minimum stroke and dot |
| Labels | Terminus 12 px, `muted`, 21 px from the block's bottom |
| Default | bottom-left; side arm: workspaces, clock; main arm: terminal, browser, files |

- Under windows by default (Settings › Dock can put it above).
- Workspaces: one square per workspace; active filled `accent`, urgent `select`
  with a `bright` edge, others a `border` outline. The squares are the
  workspaces of the monitor under the pointer. The active workspace's layout is
  drawn 12×8 px in the bottom-right corner (1 px outlines: the main window in
  `accent`, the rest `muted`); the "a · n" label centres in the space left of it.
- **Layout notice** (`entropy-notice`, on cycling layouts): centred overlay,
  `surface` box with a 2 px `accent` border, 14 px padding; a 48×30 layout
  drawing (main window `accent`, others `mid`) beside its name in Terminus
  16 px; shows for 1.1 s, takes no input, and a new one replaces the last.

## OS6. Step menu

`entropy-stepmenu`: NeXTSTEP-style columns, each step opening the next to its
right.

| Token | Value |
|---|---|
| Column | `surface`, 2 px `accent` border |
| Rows | 26 px items, 24 px headings, 7 px separators (1 px `border` line) |
| Type | Terminus 16 px items, 14 px UPPERCASE headings in `muted` |
| Selected row | `select` in the focused column, `raised` in others; `accent` with white text in a right-click menu |
| Status lines | time and date in `bright` first, then network · battery, then volume in `dim` |
| Mark | 20 px, right of the first status line, in `bright` |
| Item icons | glyphs in `mid`, `bright` when selected; `▸` at the right when it opens a step |
| Strip | 20 px across each step's top: `raised` with its title in `muted` and a pin (12 px square in `mid`, a `bright` dot) at the right |
| Panel strip | the same strip in `accent`, white title and × box, on a torn-off panel |

- Opens beside the dock's corner block, or at the pointer on right-click.
- Main column: status, Favorites ▸, Applications ▸, then commands, Settings ▸,
  Session ▸ (grouped by separators).
- Any step tears off into a panel: the pin keeps it in place, a drag on the
  strip drops it anywhere. Panels sit above windows and come back at login.

## OS7. Settings

`entropy-settings` is a terminal app and follows Part 3, with the IRC layout
(A1): categories in a sidebar, the page on the right.

- Pages are built from rows: a heading (`THEME`, `WALLPAPER`, `MARK` in `accent`
  bold, with its keys after it in `muted`), a check (`[x] label`), a choice
  (`label  ◂ value ▸`), and notes in `muted`.
- Each section ends with a short note saying what changes and where.
- `Ctrl+S` saves; quitting with unsaved changes asks first. The shell follows
  `shell.toml` within two seconds of a save.

## OS8. On-screen keyboard

`entropy-keyboard` (`apps/keyboard`): square Terminus keys. A pressed key is
`select` with an `accent` border and a `bright` label; a locked modifier is
`mid` with a `bright` border.

- A 40×28 px tab in the corner opens it. At login the tab is always there; on
  the desktop it's off by default (Settings › Keyboard).
- Mod+Ctrl+K and the step menu toggle it everywhere.

## OS9. Cursors

The cursor theme is **Entropy** (`theme/cursors`, XCursor), set for Pinnacle,
niri, the login screen, GTK and `XCURSOR_THEME`.

| Token | Value |
|---|---|
| Grid | 32 units; rendered at 24 (default), 32, 48, 64 px |
| Fill / edge | `#080404` / `accent`, edge 1.5 units, miter joins |
| Shapes | arrow; blocky hand (pointer), open hand, fist; square I-beam; crosshair; four-way and two-way arrows; the diamond with a bar (not allowed); arrow + square badge (help `?`, copy `+`, link `↗`, menu `≡`) |
| `wait` | the Hourglass: sand runs down in 8 steps of 120 ms, then the glass flips over in 6 steps of 35 ms (1.17 s loop) |
| `progress` | the arrow with a small Hourglass running the same loop |

- Black with a red edge reads on light, dark and red backgrounds alike.
- Every cursor answers to its standard names and the common aliases
  (`left_ptr`, `xterm`, `watch`, …), so apps never fall back to another theme.

![wait](style-guide/media/cursor-wait.gif) ![progress](style-guide/media/cursor-progress.gif)

## OS10. Icons

The icon theme is **Entropy** (`theme/icons`, scalable SVG), set for GTK, Qt,
fuzzel, mako and the dock and step menu. It shares `share/icons/Entropy` with
the cursors. What it doesn't draw comes from Papirus-Dark, then Adwaita and
hicolor.

**Icons follow the theme.** The system also installs `Entropy-Cobalt`,
`Entropy-Emerald`, `Entropy-Amber`, `Entropy-Amethyst` and `Entropy-Mono`, the
same icons in each theme's Bright colours. Choosing a theme in Settings links
`~/.local/share/icons/Entropy` to that copy (Entropy removes the link), so every
app asking for "Entropy" gets the theme's colours without being told. A real
folder of that name is left alone. Icons are art, so they use the Bright values
whether or not Bright is on (F2).

| Token | Value |
|---|---|
| Grid | 256 units, one scalable SVG per icon |
| Tile | the Bright theme's `bg`, edge to edge, square |
| Outline | the Bright theme's `accent`, 14 units, miter joins, filled `base`; its shape names the kind of thing (screen, folder, page, bin, speech bubble, box, drive) |
| Glyph | one, in the Bright theme's `bright`: solid blocks and 10–16-unit strokes, inside the outline |
| Detail | at most two small marks in `fg.primary` (a bar, a cursor, a button) |
| Never | gradients, shadows, round corners, a second red, text |

| Group | Outline | Icons |
|---|---|---|
| Apps | screen | terminal (`>_`), settings (sliders), browser (title bar and the diamond), text editor (lines and a block cursor), play_killer (controller) |
| | other | file manager (folder with files), app_killer (bag with a down arrow), chat_killer (bubble with three blocks), chat_killer agent (the same with a square badge) |
| Places | folder | folder; Downloads, Documents, Pictures, Music, Videos and Desktop each add their glyph under the flap |
| | other | home (house), trash (bin; full: filled bright), hard disk, removable drive |
| File types | page with a folded corner | text (lines), executable and scripts (`>_`), image, audio, video, unknown (`?`); archives are a taped box |

- Each icon answers to the common names too (`Alacritty`, `org.gnome.Nautilus`,
  `inode-directory`, `application-zip`, …). Brand icons such as Firefox's are
  left to the app.
- An app's own icon (A8) follows this table: if the app ships one in this
  style, the theme's copy and the app's look the same.
- Add an icon by adding an entry to `ICONS` in `theme/icons/generate.py`; a
  theme's colours are in `THEMES` there and must match its Bright palette.

---

# Part 3: Applications

Drawn from the four Entropy apps with the most refined interfaces (chat_killer,
text_killer, app_killer and play_killer). It is the checklist for bringing the
others (file_killer, tv_killer, video_killer, bot_killer, vr_killer, EntropySEC,
EntropyNET) and new apps up to the same standard. The reference apps are ratatui
TUIs, so this part is written for ratatui; native apps follow Part 1.

## A1. Layout families

There are three families. Use one; don't mix them in the same screen.

### IRC layout: for things you read and type into

Used by chat_killer and text_killer, and by Settings. It suits conversations,
documents, logs and settings.

```
┌──────────────────────────────────────────────────────────────────────────┐
│ app_name │ context (#channel, path)              F1 help · F2 menu · …    │ top bar
├──────────┬───────────────────────────────────────────────────────────────┤
│ SECTION  │                                                               │
│ 1 #item  │   main area: messages, text, log                              │
│ 2 #item  │                                                               │ sidebar +
│          │                                                               │ main
│ SECTION  │                                                               │
│ ● item   │                                                               │
├──────────┴───────────────────────────────────────────────────────────────┤
│ [02:10] [user] [1:#main 1/4] [state]                                     │ status bar
│ [#main] hint text · /help · drop a file                                  │ prompt line
└──────────────────────────────────────────────────────────────────────────┘
```

- **Top bar** is one line on `bar`. The app name comes first, as a badge in
  `accent` (`chat_killer`) or in bold white (`text_killer`), then a separator and
  the current context. Key hints go on the right.
- **Sidebar**: section headers in `accent`, either UPPERCASE (`SESSIONS`) or
  lowercase (`windows`); pick one per app. Entries are numbered `1`…`9`, and the
  number is the shortcut. The active entry is a full-width `accent` row; an
  unsaved or unread entry gets `bright`. A one-line hint (`F6 · M-1..9`) sits at
  the bottom in `mid`.
- **Divider**: one vertical line in `border` between sidebar and main.
- **Status bar**: one line on `bar`, made of `[bracketed]` fields; brackets in
  `mid`, contents in white.
- **Prompt line**: `[context]` in `accent`, then the input. When the input is
  empty, a hint shows: `type a message · /help · drop a .gguf file`.

### Card layout: for things you browse and pick

Used by app_killer and play_killer. It suits libraries, stores and launchers.

```
┌─ ◆ app_name  9 applications · drop a .flatpak to install ─┐ ┌Flathub┐ ┌Options┐   header + buttons
┌─ Search ───────────┐  1 ALL (9)  2 NATIVE (5)  3 FLATPAK (3) …                    search + filter tabs
┌──────────────┐ ┌──────────────┐ ┌──────────────┐
│ icon  Name   │ │ icon  Name   │ │ icon  Name   │                                     card grid
│       TAG    │ │       TAG    │ │       TAG    │
│       text   │ │       text   │ │       text   │
└──────────────┘ └──────────────┘ └──────────────┘
←↑↓→ move · Enter open · / search · 1-5 filter · Tab top buttons · q quit             key-hint footer
```

- **Header**: a bordered box holding `◆ app_name` in bold, then a summary in
  normal text (`9 applications · drop a .flatpak to install`).
- **Buttons** sit to the header's right. Neutral buttons use `raised`. The
  Options button is filled with `accent`, so it follows the theme; in Bright it
  also gets a `bright` edge.
- **Filter tabs** are numbered (`1 ALL (9)`). The active tab is filled with
  `accent`; the others are plain text.
- **Cards** have square borders in `border`. The selected card gets an `accent`
  border and `select` behind it. The icon is on the left, then the bold name, a
  coloured tag (`NATIVE` green, `FLATPAK` blue, `APPIMAGE` purple) and two lines
  of `dim` description.
- **Footer**: one line of key hints, in `muted`.

### Pane layout: for things you move around, inspect and act on

Taken from file_killer. It suits file managers, disk and process views, package
managers: anything with a tree or list, details beside it, and actions on the
selection.

```
┌─ ◆ app_name ──────────────────────────────────────────────┐ ┌Options┐   top box
│ ◂ ▸ ▴  ~/Projects/entropy/docs             ≡ list  ▦ grid │
└───────────────────────────────────────────────────────────┘
┌─ PLACES ───────┐┌─ DOCS ──────────────────── 12 ┐┌─ PREVIEW ───────┐
│ 1 ~ home       ││ ▸ style-guide/                ││      ▣          │
│ 2 Documents    ││   style-guide.md        46 K  ││  style-guide.md │    panes
│ 3 Downloads    ││   status.md             12 K  ││ size     46 K   │
│                ││   build-style-guide.py   9 K  ││ modified today  │
└────────────────┘└───────────────────────────────┘└─────────────────┘
 12 items · 1 selected · 46 K                                             status bar
 Tab pane · Enter open · Space select · / filter · . hidden · ? help      key hints
```

- **Top box**: a bordered box with `◆ app_name` in its top border. Inside: the
  navigation keys `◂ ▸ ▴`, then the path in `dim` with the current place in
  `accent` (`bright` in Bright), then view toggles on the right.
- **Options** sits outside the top box, to its right, as in the Card layout.
- **Panes** are boxed and titled in their top border in `accent` capitals
  (badges in Bright, F2), with a count in `muted` on the right of the border.
- **Focus**: only the focused pane has an `accent` border (heavy in Bright) and
  an `accent` selection. The others use `border` borders and a `select`
  selection, so you can tell at a glance where keys go. `Tab` moves focus.
- **Sidebar**: places numbered `1`…`9` in `muted`; the number is the shortcut.
- **Preview pane**: a large icon and a one-line summary, then fields: labels in
  `muted`, values in `fg`.
- **Status bar**: one line on `bar`: counts, selection, free space.
- **Key hints**: the key in `accent` bold, its label in `muted`.
- **Narrow screens**: the preview hides first, then the sidebar; the path
  shortens to `…/last`.

## A2. Borders in ratatui

- `Block::bordered()` with the default `BorderType::Plain`. Never `Rounded`
  (F3). *play_killer uses `Rounded` today; change it.*
- Unfocused `border`, focused `accent`. In Bright, the focused pane or popup
  uses `BorderType::Thick` (F2).

## A3. Colour roles in the reference apps

How the apps' current role names map onto F1:

| Shared role | app_killer | play_killer | chat_killer | text_killer |
|---|---|---|---|---|
| bg | `bg` | `bg` | (terminal default) | `bg` |
| surface | `surface` | `surface` | — | `popup` |
| border | `border` | `border` | `mid` | `border` |
| fg | `fg` | `fg` | (terminal default) | `fg` |
| dim | `dim` | `dim` | — | `sidebar` |
| accent | `accent` | `accent` | `accent` | `sidebar_active` bg |
| bright | `accent2` | `danger` | `bright` | `sidebar_focus` bg |
| bar | `tab` | — | `dark` | `bar` bg |
| select | `sel_bg` | `select_bg` | `dark` | `selection_bg` |
| raised | `button` | — | — | — |

- **Truecolor (`Color::Rgb`)** from the palette. chat_killer and text_killer use
  256-colour indexes (`Indexed(160)`, `Indexed(88)`), a slightly different red
  from the desktop's; keep those only as a fallback when `COLORTERM` isn't
  `truecolor`/`24bit`.
- **Set the background** to `bg`, not `Color::Black` or the terminal default.

## A4. Following the desktop theme

When an app's theme is **System**, it reads the desktop palette:

1. `$XDG_CONFIG_HOME/entropy/palette.toml` (the user's, written by Settings)
2. otherwise `/etc/entropy/theme/palette.toml` (the system default)
3. otherwise the built-in Entropy (calm)

It maps the palette keys onto the roles in F1. If `[meta] bright = true`, it
also applies the Bright details in F2 (badge titles, heavy focus borders, edged
selections). Unknown keys are ignored and
missing ones fall back to Entropy. The app reloads the palette on `SIGUSR1`, so
Settings can recolour running apps; Settings signals every process listed in
`$XDG_CONFIG_HOME/entropy/themed-apps` (one name per line). A small shared crate
(`entropy-theme`, to be published from this repo) will do the reading and
mapping.

The theme menu shows a swatch, the name and a short blurb, for example
"Entropy: red & black (default)", as text_killer does.

## A5. Keys

Same keys, same meaning, in every app:

| Key | Does |
|---|---|
| `F1` | help |
| `F2` / `Ctrl+P` | menu / command palette |
| `Esc` | back or close the topmost popup; never quits from the main screen |
| `q` | quit, only on screens without a text input |
| `Ctrl+Q` | quit from anywhere |
| `/` | search or filter |
| `Tab` / `Shift+Tab` | next / previous area |
| `←↑↓→` and `h j k l` | move |
| `Enter` | open, confirm |
| `1`…`9` | jump to the numbered item, tab or window |
| `Ctrl+S` / `Ctrl+O` | save / open, where there are files |
| `o` | options, in card apps |

- Every screen shows its keys, in the top bar (IRC) or the footer (card), as
  `key action · key action`.
- Mouse: click selects, double-click opens, the wheel scrolls, right-click opens
  a context menu wherever one makes sense.
- Gamepad (play_killer): the same actions as the arrows, Enter and Esc.

## A6. Popups and menus

- Centred, square, with an `accent` border and the title in the border
  (`┌ Theme ┐`). The background is `surface`.
- The selected row is filled with `accent`, with bold text. Other rows are plain;
  hints inside are `dim`.
- A hint line at the bottom: `⏎ select · ← back · Esc close`.
- Confirmations name the action (F5). The destructive choice is in `bright`.

## A7. Configuration

- Config at `$XDG_CONFIG_HOME/<app_name>/`, data and caches under the matching
  XDG directories. play_killer's portable mode (beside the executable) is fine
  as an extra.
- Keep a `theme` key; `system` is a valid value.
- New apps use TOML. Existing JSON and `key = value` files are fine; don't
  migrate them just for this.

## A8. Packaging for Entropy_OS

- A `.desktop` file with `Name`, `Comment`, `Icon`, `Categories` and
  `Terminal=true`. The step menu and dock read these. Terminal apps open in
  Ghostty.
- An icon at `share/icons/hicolor/scalable/apps/<app_name>.svg` in the OS10
  style and palette, readable at 24 px. The Entropy theme already draws
  app_killer, play_killer, chat_killer and chat_killer-agent; standalone
  releases should ship the same drawings.
- A Nix flake output (`packages.<system>.default`) so the OS can include it.

## A9. Cursors and motion in apps

- Use the system cursor theme (OS9); don't ship your own. Ask for cursors by
  their standard names (`default`, `pointer`, `text`, `wait`, `progress`,
  `not-allowed`, the `*-resize` family). Show `wait` only when the window can't
  take input, and `progress` when it can.
- Follow F7 for anything that moves; respect the user's Motion setting where
  the app has idle animation.

## Checklist for bringing an app up to standard

- [ ] One layout family (A1)
- [ ] Square borders, `accent` when focused (F3, A2)
- [ ] Colours only through roles; truecolor with an indexed fallback; explicit
      background (F1, A3)
- [ ] The six standard themes, each calm and Bright, plus System, under the
      standard names (F2)
- [ ] In Bright: badge titles, heavy focus borders, edged selections (F2)
- [ ] Reads the desktop palette and reloads on `SIGUSR1` (A4)
- [ ] Symbols, separators, brackets and messages as in F5
- [ ] The standard keys, shown on every screen (A5)
- [ ] Popups as in A6
- [ ] XDG config with a `theme` key (A7)
- [ ] `.desktop` file, icon and flake (A8)

## What each reference app needs

| App | To change |
|---|---|
| chat_killer | Truecolor roles in place of 256-colour indexes; explicit background; theme names (cobalt is already right); System falls back to calm Entropy, not Entropy Bright |
| text_killer | `Color::Black` → palette `bg`; truecolor; System theme |
| app_killer | Rename Ocean → Cobalt, Forest → Emerald, Violet → Amethyst; System theme |
| play_killer | `BorderType::Rounded` → plain; rename Ocean → Cobalt; add `bright`/`bar` roles; System theme |
| file_killer | The Pane layout's reference (A1); theme names; System theme |

---

## Where the art lives

| Element | Source | Built by |
|---|---|---|
| Palette and themes | `theme/palette.toml` | `theme/generate.py` |
| Marks | `theme/brand/origin.svg`, `theme/brand/marks/*.svg` | drawn by hand |
| Wallpapers | `theme/wallpapers/*.svg` | `theme/wallpapers/generate.py` |
| Boot splash | `theme/boot` | `theme/boot/generate.py`, `nix/packages/plymouth-theme.nix` |
| Cursors | `theme/cursors` | `theme/cursors/generate.py`, `nix/packages/cursor-theme.nix` |
| Icons | `theme/icons` | `theme/icons/generate.py`, `nix/packages/icon-theme.nix` |
| Mock-ups | the design canvas (marks, lockups, wallpapers, live wallpapers, boot, picker) | by hand |
