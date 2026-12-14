# Entropy app style guide

How Entropy_OS terminal apps look and behave. It is drawn from the four apps
with the most refined interfaces (chat_killer, text_killer, app_killer and
play_killer), and it is the checklist for bringing the others (file_killer,
tv_killer, video_killer, bot_killer, vr_killer, EntropySEC, EntropyNET) and
new apps up to the same standard.

All four reference apps are ratatui TUIs running in the terminal, so this guide
is written for ratatui. Native apps (the keyboard, the dock, the step menu)
follow the same colors, corners and type, from `theme/palette.toml`.

## 1. Pick a layout family

There are two families. Use one; don't mix them in the same screen.

### IRC layout: for things you read and type into

Used by chat_killer and text_killer. It suits conversations, documents and logs.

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

- **Top bar** is one line on the bar color. The app name comes first, as a
  badge in the accent (`chat_killer`) or in bold white (`text_killer`), then a
  separator and the current context. Key hints go on the right.
- **Sidebar**: section headers are in accent, either UPPERCASE (`SESSIONS`) or
  lowercase (`windows`). Pick one per app. Entries are numbered `1`…`9`, and the
  number is the shortcut. The active entry is a full-width accent row; an
  unsaved or unread entry gets the bright accent. A one-line sidebar hint (for
  example `F6 · M-1..9`) sits at the bottom in dim accent.
- **Divider**: one vertical line in the border color between sidebar and main.
- **Status bar**: one line on the bar color, made of `[bracketed]` fields. The
  brackets are in the bracket color and the contents are in white.
- **Prompt line**: `[context]` in accent, then the input. When the input is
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
- **Buttons** sit to the header's right. Neutral buttons use the button color;
  the Options button is always red, whatever the theme.
- **Filter tabs** are numbered (`1 ALL (9)`). The active tab is filled with the
  accent and the others are plain text.
- **Cards** have square borders in the border color. The selected card gets an
  accent border and a selection background. The icon is on the left, then the
  bold name, a colored tag (`NATIVE` green, `FLATPAK` blue, `APPIMAGE` purple)
  and two lines of dim description.
- **Footer**: one line of key hints, in dim text.

## 2. Corners and borders

- **Square corners everywhere**: `Block::bordered()` with the default
  `BorderType::Plain`. No `Rounded`. This matches the desktop, which has
  `corner_radius = 0`.
  *play_killer uses `BorderType::Rounded` today; change it.*
- Unfocused borders use the border color (`bg.line`). The focused or selected
  border uses the accent (`red.primary`).
- One border style per screen. Don't nest bordered boxes more than two deep.

## 3. Color roles

Every app colors things by **role**, never by literal color. These are the
roles, with their Entropy values from `theme/palette.toml`:

| Role | Palette key | Entropy | Used for |
|---|---|---|---|
| `bg` | `bg.base` | `#080404` | window background |
| `surface` | `bg.surface` | `#0e0002` | panels, inputs, popups |
| `raised` | `bg.raised` | `#241214` | neutral buttons, hover |
| `border` | `bg.line` | `#5a141e` | unfocused borders, separators |
| `fg` | `fg.primary` | `#ece2e2` | main text |
| `dim` | `fg.secondary` | `#c0acac` | descriptions, labels |
| `muted` | `fg.muted` | `#877070` | hints, disabled, timestamps |
| `accent` | `red.primary` | `#e11622` | focus, badges, headers, active tab |
| `bright` | `red.bright` | `#ff4e4e` | highlights, nicks, unsaved, errors |
| `bar` | `red.dim` | `#7d0c12` | top bar and status bar background |
| `mid` | `red.mid` | `#a8101b` | brackets, numbers, secondary accent |
| `select` | `red.deep` | `#3a0006` | selected row/card background |
| `ok` / `warn` / `error` / `info` | `status.*` | | results, progress, alerts |

How the apps' current role names map onto these:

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

**Use truecolor (`Color::Rgb`)** from the palette. chat_killer and text_killer
use 256-color indexes (`Indexed(160)`, `Indexed(88)`), so their Entropy is a
slightly different red from the desktop's. Keep the indexed values only as a
fallback when `COLORTERM` isn't `truecolor`/`24bit`.

**Set the background explicitly** (`bg`). Don't rely on the terminal's default
or `Color::Black`, or the app shows a different black from the desktop.

## 4. Themes

Every app ships the same six themes, under the same names and in this order:

| Name | Accent |
|---|---|
| **Entropy** (default) | red |
| **Cobalt** | blue |
| **Emerald** | green |
| **Amber** | orange |
| **Amethyst** | purple |
| **Mono** | grey |

Plus **System**, which follows the desktop (section 5). On Entropy_OS it is the
default.

*Today the names disagree. app_killer has Ocean, Forest and Violet; play_killer
has Ocean; chat_killer and text_killer use lowercase ids; and the default was
called Crimson until it was renamed Entropy. Rename them, and keep the old names
(including "crimson") working as aliases when reading old configs.*

The theme menu shows a swatch, the name and a short blurb, for example
"Entropy: red & black (default)", as text_killer does.

## 5. Following the desktop theme

When an app's theme is **System**, it reads the desktop palette:

1. `$XDG_CONFIG_HOME/entropy/palette.toml` (the user's, written by Settings)
2. otherwise `/etc/entropy/theme/palette.toml` (the system default)
3. otherwise the built-in Entropy

It maps the palette keys onto the roles in section 3. Unknown keys are ignored,
and missing ones fall back to Entropy. The app should reload the palette when it
receives `SIGUSR1`, so Settings can recolor running apps. Settings sends that
signal to every process that has opted in by listing its name in
`$XDG_CONFIG_HOME/entropy/themed-apps` (one name per line).

A small shared crate (`entropy-theme`, to be published from this repo) will do
the reading and mapping, so each app needs only a few lines.

## 6. Text and symbols

- **App names** are lowercase with an underscore (`text_killer`), shown as
  written.
- **Separators**: ` · ` (space, middle dot, space) between items on one line,
  and ` │ ` between bar sections.
- **Brackets** for status fields: `[Ln 5/14 Col 1]`.
- **Symbols**: `◆` app mark, `●` active/running, `⏎ ← → ↑ ↓ ⌫` in hints, and
  `▸` for an item that opens a submenu. Check new symbols render in both Terminus
  and IBM Plex Mono before using them.
- **Case**: sentence case for messages. UPPERCASE only for card tags and
  (optionally) sidebar headers.
- **Messages** say what happened and what to do next:
  `Installer running for Foo — finish the setup window, then pick the game's .exe · Ctrl+K stops it`.

## 7. Keys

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

- Every screen shows its keys, in the top bar (IRC family) or the footer (card
  family), formatted as `key action · key action`.
- Mouse: click selects, double-click opens, and the wheel scrolls. Right-click
  opens a context menu wherever one would make sense.
- Gamepad (play_killer): the same actions as the arrows, Enter and Esc.

## 8. Popups and menus

- Centered, square, with an accent border and the title in the border
  (`┌ Theme ┐`). The background is `surface`.
- The selected row is filled with the accent, with bold text. Other rows are
  plain, and the hints inside are dim.
- A hint line at the bottom: `⏎ select · ← back · Esc close`.
- Confirmations name the action: `Delete 3 files?` with the choices
  `Delete` / `Cancel`, never Yes/No. The destructive choice is in `bright`.

## 9. Configuration

- Store config at `$XDG_CONFIG_HOME/<app_name>/`, and data and caches under
  the matching XDG directories. play_killer's portable mode (beside the
  executable) is fine as an extra.
- Keep a `theme` key; `system` is a valid value.
- New apps should use TOML. Existing JSON and `key = value` files are fine;
  don't migrate them just for this.

## 10. Packaging for Entropy_OS

- A `.desktop` file with `Name`, `Comment`, `Icon`, `Categories` and
  `Terminal=true`. The step menu and dock read these. On Entropy_OS, terminal
  apps open in Ghostty.
- An icon in `share/icons/hicolor/scalable/apps/<app_name>.svg`, square-edged,
  red on black.
- A Nix flake output (`packages.<system>.default`) so the OS can include it.

## 11. The Entropy_OS mark

- **The mark** is Origin (`theme/brand/origin.svg`): a diamond outline with a
  dot at its centre, in `accent` red on black. On a red ground use
  `origin-mono.svg`. Don't fill it, rotate it or add effects.
- **The name** is ENTROPY_OS, always in full: IBM Plex Mono SemiBold,
  capitals, tracking half the type size (16 px type, 8 px tracking). In a
  terminal, where letters can't be tracked, write `E N T R O P Y _ O S`.
- **Lockups**: mark beside the name, 1.7–2.3× the type size (installer
  headers, the login screen), or mark above the name (boot, About).
- App icons keep their own marks; `◆` stays the in-text app symbol.

## 12. Cursors

Use the system cursor theme, Entropy; don't ship your own. Ask for cursors by
their standard names (`default`, `pointer`, `text`, `wait`, `progress`,
`not-allowed`, the `*-resize` family) so the theme can answer. Show `wait` only
when the window can't take input, and `progress` when it can.

## Checklist for bringing an app up to standard

- [ ] Uses one layout family (section 1)
- [ ] Square borders, accent when focused (section 2)
- [ ] Colors only through roles; truecolor with an indexed fallback; explicit
      background (section 3)
- [ ] The six standard themes plus System, under the standard names (section 4)
- [ ] Reads the desktop palette and reloads on `SIGUSR1` (section 5)
- [ ] Symbols, separators and brackets as in section 6
- [ ] The standard keys, and keys shown on every screen (section 7)
- [ ] Popups as in section 8
- [ ] XDG config with a `theme` key (section 9)
- [ ] `.desktop` file, icon and flake (section 10)

## What each reference app needs

| App | To change |
|---|---|
| chat_killer | Truecolor roles in place of 256-color indexes; explicit background; theme names (cobalt is already right); System theme |
| text_killer | `Color::Black` → palette `bg`; truecolor; System theme |
| app_killer | Rename Ocean → Cobalt, Forest → Emerald, Violet → Amethyst; System theme |
| play_killer | `BorderType::Rounded` → plain; rename Ocean → Cobalt; add `bright`/`bar` roles; System theme |
