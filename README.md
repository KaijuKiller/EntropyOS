# Entropy_OS

A NixOS-based distribution with a red-and-black, NeXTSTEP-inspired desktop:
a tiling Wayland compositor, **no taskbar**, and a right-click **step menu** whose
top step shows the usual taskbar information.

## Decisions

| Area | Choice | Notes |
|---|---|---|
| Base | **NixOS** (26.11) | Every update is a new boot entry, so a bad update is undone by picking the previous one |
| Distribution | This flake | Each app ships as a flake; Entropy pins them in `flake.lock` |
| Compositor | **Pinnacle** (Rust, Smithay) | Pinned to an exact upstream commit; configured in Rust |
| Fallback session | **niri** (Rust) | Same theme; available at the login screen if Pinnacle breaks |
| Shell UI | **Step menu**, **dock**, **Settings** (Rust; layer-shell, and a terminal app for Settings) | Work on any wlroots-protocol compositor: Pinnacle and niri both |
| Browser | **Ladybird** (default) and **Firefox**, both installed | `entropy.browser.default`; the installer will ask |
| Login | **greetd** + tuigreet, shown in Ghostty under a niri kiosk with the on-screen keyboard | Falls back to tuigreet on the console |
| Installer | **entropy-install** | A terminal app in the Settings style; copies a ready-made system (docs/manual.md, T6) |
| Boot | **systemd-boot** + Plymouth | Boot menu lists previous system generations |
| Filesystem | **btrfs** | Snapshots for `/home`; the system itself rolls back through generations |
| Theme | One palette file → generated configs | `theme/palette.toml`, the "Entropy" palette shared with the Entropy apps |
| Fonts | IBM Plex Sans (UI), IBM Plex Mono (mono) | Same as tv_killer |

## Editions

| Edition | What it adds | Status |
|---|---|---|
| **Entropy** | The desktop and the general apps | in progress |
| **Entropy Gaming** | play_killer and vr_killer, 32-bit graphics, gamemode. No Steam or other proprietary launchers | profile exists; the apps are added once they have Nix packages |
| **Entropy VR** | vr_killer and a VR compositor (headset as main display and input) | later |
| **Entropy Creative** | Creative production tools | future |
| **Entropy Agentic** | Agent-focused tooling | future |

Editions are NixOS profiles (`entropy.profiles.<name>.enable`), so they can be
switched on or off after installing, not just chosen at install time.

## Layout

```
entropyos/
├── flake.nix                 # inputs (NixOS, Pinnacle), packages, module, ISOs, checks
├── nix/
│   ├── packages/             # pinnacle, theme, pinnacle-config, session, keyboard, shell
│   ├── patches/              # patches carried on Pinnacle until upstream has them
│   ├── modules/              # the `entropy` NixOS module
│   │   ├── theme.nix         #   fonts, GTK, Qt, icons, console colors, app configs
│   │   ├── desktop.nix       #   sessions, portals, audio, shared user services
│   │   ├── greeter.nix       #   login screen: greetd, niri kiosk, Ghostty, tuigreet
│   │   └── profiles/         #   editions (gaming, ...)
│   └── iso/live.nix          # live ISO settings
├── theme/
│   ├── palette.toml          # ← every color in the OS comes from here
│   ├── generate.py           # renders templates/ → generated/
│   ├── templates/            # *.tmpl files, one per target app
│   ├── generated/            # output (committed, checked with --check)
│   └── static/               # theme files that need no palette values
├── config/
│   └── pinnacle/             # the desktop, as a Rust Pinnacle config client
├── apps/
│   ├── keyboard/             # entropy-keyboard, the on-screen keyboard
│   └── shell/                # entropy-stepmenu, entropy-dock, entropy-settings
├── session/                  # session launchers, step menu stand-in, session entries
├── tests/
│   └── desktop.nix           # boots a VM into the desktop and screenshots it
└── docs/
    ├── keybindings.md
    ├── style-guide.md        # how Entropy apps look and behave (Book 1)
    ├── manual.md             # technical manual: system, install, hardware, firmware (Book 2)
    ├── style-guide/          # the books as a website (build-style-guide.py)
    └── software-checklist.md # apps still to write or package
```

## Using it

Build the live ISO (boots straight into the desktop as user `nixos`, no password):

```sh
nix build .#iso            # or .#iso-gaming
```

Add Entropy to an existing NixOS system's flake:

```nix
inputs.entropy.url = "github:KaijuKiller/EntropyOS";
# in the system's modules:
imports = [ inputs.entropy.nixosModules.default ];
entropy.enable = true;
entropy.profiles.gaming.enable = true;  # optional
```

The NixOS module (`nix/modules`) sets up everything below; the four packages
(`nix build .#pinnacle`, `.#theme`, `.#pinnacle-config`, `.#session`) can also be
built on their own.

## How a session starts

1. greetd runs `entropy-greeter`: a minimal niri session showing tuigreet full
   screen in Ghostty (Terminus, login colors) with a corner button that opens the on-screen keyboard.
   It offers **Entropy** and **Entropy (fallback)**. Logging in quits the kiosk.
   If the graphical greeter can't start (no usable GPU: niri won't render in
   software, so it starts with no screen and the kiosk notices and quits), the
   same tuigreet runs on the text console instead, also in Terminus and the
   same colors. The VM test (`tests/greeter.nix`) checks both: the kiosk under
   a software-rendered sway, and the fallback under the real configuration.
   (`entropy.greeter.graphical = false` always uses the console.)
2. `entropy-session` sets `PINNACLE_CONFIG_DIR` (to `~/.config/pinnacle` if the user
   made one, otherwise `/etc/entropy/pinnacle`) and `ENTROPY_SESSION`, then runs
   `pinnacle-session`. The fallback does the same for niri with `NIRI_CONFIG`.
3. Pinnacle runs the compiled `entropy-pinnacle-config`, which sets up binds,
   layouts, workspaces, NeXT-style titlebars and input.
4. The session's systemd targets start the shared user services:
   the desktop background and dock, notifications (mako), idle lock (swayidle), the polkit agent,
   and a one-time copy of per-user theme defaults into `~/.config`. They only run
   when `ENTROPY_SESSION` is set, so other desktops on the same machine are unaffected.

Key bindings: [docs/keybindings.md](docs/keybindings.md).

## Theme

```sh
python3 theme/generate.py           # regenerate everything
python3 theme/generate.py --check   # fail if generated/ is stale (the theme package runs this)
```

Open `theme/generated/preview.html` in a browser to see the palette and a
mock-up of the step menu.

The installed theme lives at **`/etc/entropy/theme/`**, including `palette.toml`;
Entropy apps can read their colors from there. Currently generated:

| File | Used by |
|---|---|
| `rust/palette.rs` | Pinnacle config and step menu (shared Rust constants) |
| `niri/config.kdl` | The complete niri fallback config |
| `gtk/gtk.css`, `gtk/settings.ini` | GTK 3/4 and libadwaita |
| `qt/entropy.conf`, `user-defaults/qt6ct/qt6ct.conf` | qt5ct / qt6ct |
| `ghostty/entropy` | Ghostty, the default terminal (seeded `~/.config/ghostty/config.ghostty` includes it) |
| `alacritty/entropy.toml` | Alacritty |
| `fuzzel/fuzzel.ini` | App launcher and step menu stand-in |
| `mako/config` | Notifications |
| `swaylock/config` | Lock screen |
| `preview.html` | Your eyes |

The NixOS module reads `palette.toml` directly for the rest: console and login
colors, wallpaper color, fonts and the GTK settings in dconf. The login screen's
background is `login.background` (currently `bg.base`, #080404; set it to
`#1a0e10` for the earlier, warmer shade).

Template syntax: `{{ red.primary }}` → `#d41f2f`; filters `nohash`, `rgb`,
`rgbf` (0–1 floats), `argb` (Qt format) and `r`/`g`/`b` (one decimal channel). To theme
a new app, add a `.tmpl` file under `theme/templates/` and rerun the generator.

## Mark and boot splash

The official mark is **Origin**: a diamond outline with a dot at its centre
(`theme/brand/origin.svg`; `origin-mono.svg` for one colour on red). The name is
always written in full, ENTROPY_OS, in IBM Plex Mono SemiBold capitals tracked at
half the type size. The dock's corner block draws the mark, and it sits at the
top of the step menu. Settings › Appearance can swap those two for any of the 14
marks from the design rounds (`theme/brand/marks`, installed to
`share/entropy/marks`), drawn in the theme's red; boot, login and About always
show Origin.

The boot splash is a Plymouth theme (`theme/boot`, on with `entropy.enable`; turn
it off with `entropy.boot.splash = false`). The mark draws itself in, the name
types out under it and a thin line tracks boot progress. The disk password is
asked in the same place, one red square per character. Just before the login
screen appears, the lockup splits along a red scanline, the way the Split mark
does, and the screen goes black. That outro holds back the login screen by
0.8 s. `generate.py` draws the frames; the package renders them with resvg, so
the splash needs no fonts at boot. Shutdown and reboot show the lockup at rest.

## Cursors

The cursor theme is **Entropy** (`theme/cursors`), set for Pinnacle, niri, the
login screen, GTK and XCursor apps. Pointers are black with a red edge and square
corners, so they read on light windows, dark ones and red. The busy cursor is the
Hourglass mark: the sand runs down for about a second, then the glass flips over
and starts again; the "working in the background" cursor is the arrow with a
small hourglass. `generate.py` draws every cursor as SVG; the package renders
them at 24, 32, 48 and 64 px with resvg and packs them with xcursorgen, with the
usual alias names (`left_ptr`, `xterm`, `watch` and so on).

## Icons

The icon theme is also **Entropy** (`theme/icons`), set for GTK, Qt, fuzzel,
mako, the dock and the step menu. Each icon is a black tile with one red outline
whose shape says what it is (a screen, folder, page, bin or speech bubble) and a
bright red glyph inside, the style of the Entropy app icons. It covers the
common apps, places and file types, plus app_killer, play_killer and
chat_killer; anything else falls back to Papirus-Dark. `generate.py` writes the
SVGs and the alias names, once per theme (`Entropy`, `Entropy-Cobalt`, …).
Icons follow the theme: Settings links `~/.local/share/icons/Entropy` to the
chosen theme's copy, so everything that asks for "Entropy" changes colour.

## Testing

```sh
nix flake check                                   # builds packages and the system
nix build .#checks.x86_64-linux.desktop -L        # VM test; screenshots in ./result/
nix build .#checks.x86_64-linux.boot-splash -L    # the boot splash, stage by stage
```

The VM test boots Entropy_OS, logs in through greetd, checks Pinnacle, its config
and the shared services come up, shows the dock, Settings, windows and the step
menu (also opened from the dock's corner block), and screenshots each. It's much faster on a machine with KVM.

**Graphics requirement:** Pinnacle (and niri) drive the display through the GPU's
render node, which every real GPU has. In a virtual machine, turn on 3D
acceleration (virt-manager: Video "Virtio" with OpenGL; VirtualBox: VMSVGA with
3D; VMware: "Accelerate 3D graphics"), or the session won't start. The test VM
has no 3D acceleration, so it runs the session nested inside a software-rendered
sway instead.

## Step menu, dock and Settings

All three read `~/.config/entropy/shell.toml` (missing keys take defaults;
`/etc/entropy/shell.toml` is used when the user has none). Settings writes it,
and the dock reloads when it changes.

- **Step menu** (`entropy-stepmenu`): opens with Super+Space, Super+right-click
  (at the pointer), a **right-click on the empty desktop**, or the dock's corner block. The top step shows time,
  network, battery and volume. Steps open on hover or click; keys are arrows
  or hjkl, Enter and Esc. **Right-click an app** (or press Menu / `m`) to add it
  to Favorites, to the dock, or to the main menu. Running the command again
  closes the menu.
- **Tear-off menus:** every step has a strip along its top. Click its pin to
  keep that step open as a **panel** right where it is, or drag the strip to
  drop it anywhere (the main menu tears off the same way). Panels sit above
  windows, stay until you close them with ×, and come back at the next login
  (`[[menu.panels]]` in shell.toml). Drag a panel's red strip to move it.
- **Dock** (`entropy-dock`, a user service): square blocks in an **L around a
  corner** (bottom-left by default) or along one edge. The corner block opens
  the step menu; the short arm holds the workspace grid and the clock; the long
  arm holds apps, with a red dot per open window. Click an app to raise it (again
  to cycle its windows) or start it; middle-click starts another; right-click
  opens Settings › Dock. It sits **under windows** by default.
- **Desktop** (`entropy-desktop`, a user service): the background on every
  output: a wallpaper (PNG, JPEG, WebP or SVG; fill, fit, centre, stretch or
  tile) over the theme's void colour. Pick one in Settings › Appearance, from
  `~/Pictures/Wallpapers` and the usual `backgrounds/` folders, or type a path.
  Seven built-in wallpapers (`theme/wallpapers`, made by its `generate.py`)
  install to `share/backgrounds/entropy`. Windows sit above it, so a right-click
  reaches it only on empty desktop; there it opens the step menu where you
  clicked (Settings › Step menu turns this off).
  Three of the built-ins are live: Spiral turns so its arms fall into the core,
  Descent zooms down its tunnel, Signal sweeps a scanline and pulses its centre.
  An SVG asks for this with `data-entropy-motion` on its root. Motion is on by
  default ("Motion for live wallpapers" in Appearance turns it off), holds still
  on battery and while swaylock runs, and follows the compositor's frame
  callbacks. Spiral and Descent run at 20 fps and cost about a quarter of one
  core at 1080p in software; Signal runs at 30 fps for well under a tenth.
  "Frame rate" in Appearance halves that (Half: 10 fps, Signal 15) for about
  half the processor time; it's saved with your settings, and
  `entropy.desktop.motionRate = "half"` makes Half the system-wide default
  for users who haven't chosen.
- **Settings** (`entropy-settings`, in the terminal): Appearance (the six themes,
  Entropy first, a Bright switch for the louder version of each, which apps follow them, the wallpaper, and the mark, drawn in a grid in kitty and Ghostty), Dock, Step menu (main steps, Settings categories,
  favorites), Workspaces (count, names, and each one's default layout and
  own wallpaper; the session reads names and layouts at login),
  Default apps (browser, terminal: Ghostty by default), Keyboard & mouse (the on-screen keyboard's
  corner button) and About. ^S applies.
  The system pages read and change the running computer:
  - **Displays:** an arrangement diagram, then resolution, refresh rate,
    scale, rotation and position per output (wlr-randr). Changes apply at
    once, then a popup asks to keep them and goes back after 15 s.
    Night light (wlsunset) is here too.
  - **Sound:** output and input devices, volume and mute, per-app volume
    (PipeWire).
  - **Network:** Wi-Fi, hidden networks, wired, WireGuard files, metered and
    auto-connect (NetworkManager).
  - **Bluetooth** is **off and not installed** by default. The page says so
    and offers "Install Bluetooth…", which asks for the admin password and
    rebuilds the system with BlueZ. Once installed, it pairs, trusts and
    connects devices, and "Remove Bluetooth…" takes it out again.
  - **Power:** battery, power mode, screen-off, lock and sleep times
    (swayidle), and the lid and power button (logind).
  - **Users:** add and remove users, admin or standard, full name, password,
    automatic login, and whether the login screen lists users.
  - **Backups & updates:** update now, the list of system versions (switch
    now or from the next start), and removing old versions. Backups wait
    for the installer's btrfs layout.

  Changes to the whole computer go into `/etc/nixos/entropy.json`, which the
  installed system's flake reads (see `templates/system`). The `entropy-system`
  helper writes it and rebuilds, through pkexec, so the admin password comes
  up in the usual polkit dialog. The helper only accepts a fixed list of keys
  and values.

The dock and menu use wlr-foreign-toplevel-management (running apps) and
ext-workspace-v1 (workspaces) when the compositor has them, and work without.
Terminal apps (`Terminal=true`) open in the default terminal with the app's
own window id, `os.entropy.<app>` (Ghostty `--class`, foot `--app-id`, kitty
and Alacritty `--class`, WezTerm `start --class`), so each shows on its own
dock block rather than counting as one more terminal.
Each window is a dot under its app's block, up to three: filled when it is
on the workspace you're looking at, outlined when it is on another. Under
Pinnacle the config keeps `$XDG_RUNTIME_DIR/entropy/windows` up to date for
this (`1<TAB>app id` per visible window, `0` otherwise); under niri the dock
writes the same list itself from niri's IPC event stream (`$NIRI_SOCKET`).

**Workspaces** are per monitor: each one has its own 1–9 (`Super+1…9` act on
the monitor under the pointer, and the dock's grid follows that monitor).
Under Pinnacle each workspace keeps its own layout: it starts in the default
from Settings › Workspaces, `Super+.` / `Super+,` change it, and the change is
remembered across logins (`~/.local/state/entropy/layouts`) until the default
is changed in Settings. Cycling shows a brief centred notice
(`entropy-notice`) with the layout's name and drawing; the dock's grid block
draws the active layout small in its corner. A workspace can have its own
wallpaper, and the desktop fades to it in 150 ms on switching. Both read
`$XDG_RUNTIME_DIR/entropy/outputs` (`NAME<TAB>FOCUSED<TAB>ACTIVE<TAB>layouts`
per monitor), written by the Pinnacle config, or by the dock under niri.
Under niri the names become named workspaces: `entropy-niri-session` writes
`$XDG_RUNTIME_DIR/entropy/niri.kdl` at login, which includes the system config
and adds a `workspace "NAME"` per name (unless you keep your own niri config).

## On-screen keyboard

`entropy-keyboard` (`apps/keyboard`) is a layer-shell panel along the bottom of
the screen, drawn in Terminus and the palette. It never takes keyboard focus, so
the window you were typing in keeps it; keys go out through the
`zwp_virtual_keyboard_v1` protocol.

- **Open it:** step menu › Keyboard, or Mod+Ctrl+K. `entropy-keyboard --toggle`
  and `--show` control a running instance (or start one, open).
- A plain `entropy-keyboard` starts **collapsed** to a small keyboard button in
  the bottom-right corner; tap it to open the keyboard (`--shown` starts open).
  The login screen starts it this way.
- **Modifiers are sticky:** tap Shift, Ctrl, Alt or Fn once for the next key, twice
  to lock, again to release. Fn turns the number row into Esc and F1–F12, Bksp
  into Del and the arrows into Home/PgDn/PgUp/End.
- **Hide** collapses it back to the button. `--no-tab` hides it completely
  instead.
- **On the desktop** it's started with `--desktop`, and by default hiding it
  removes it completely. Settings › Keyboard & mouse turns the corner button
  back on (`[keyboard] button = true` in shell.toml); `entropy-keyboard --sync`
  applies a change to a running keyboard, and the session runs it at login.
  The login screen always has the button.
- It takes the compositor's own keymap, so it types and labels its keys in the
  layout set in Pinnacle or niri (a German layout shows ö, ä, ü). Smithay-based
  compositors read virtual keys with the seat keymap anyway, so this is also what
  makes keys come out right there; tools that bring their own keymap, such as
  `wtype`, don't type correctly under Pinnacle for that reason.

Pinnacle doesn't support virtual keyboards upstream yet, so the build carries a
small patch (`nix/patches/pinnacle-virtual-keyboard.patch`) that turns on
Smithay's implementation. niri supports it already.

`apps/keyboard/examples/vpointer.rs` is a test driver that clicks keys through a
virtual pointer.

## VR headsets (DRM leasing)

A VR runtime such as Monado drives the headset itself, so the compositor has to
lend it the headset's display connector instead of using it as a monitor. That
is the `wp_drm_lease_v1` protocol. niri supports it; Pinnacle doesn't upstream,
so the build carries `nix/patches/pinnacle-drm-lease.patch`, which follows
niri's implementation:

- Connectors with the DRM `non-desktop` property (which the kernel sets for
  known headsets) are not turned into outputs. They're offered for leasing
  instead, and withdrawn when unplugged.
- A lease gets the connector, a free CRTC and its primary plane. Leases are
  suspended when you switch VTs and come back afterwards.

This is not tested yet: the VM test has no headset, so only "it builds and
Pinnacle still starts" is checked. Next for vr_killer's desktop view: a
virtual-pointer patch (clicking on the theater screen) and an output chooser.

## Updating Pinnacle (the one manual step)

1. Read upstream `CHANGELOG.md` and `wiki/configuration/breaking-changes-and-migrations.md`.
2. Get the commit for the new tag:
   `git ls-remote https://github.com/pinnacle-comp/pinnacle "refs/tags/vX.Y.Z^{}"`
3. Update the `rev` of the `pinnacle` input in `flake.nix` and `version` in
   `nix/packages/pinnacle.nix`, then `nix flake lock --update-input pinnacle`.
4. Update the `rev` in `config/pinnacle/Cargo.toml` to the same commit and run
   `cargo update` there. A broken API shows up as a compile error here, not on a
   user's desktop.
5. Set both `cargoHash`es to `""`, build, and paste in the hashes Nix reports.
6. Check the patches in `nix/patches/` still apply, and drop any that upstream
   has merged.
7. Run the VM test.

Upstream promises the compositor will keep accepting configs built against API
versions up to three releases older, so a compositor update and a config
update don't have to land on the same day.

## Roadmap

Where everything stands is [docs/status.md](docs/status.md); apps still to write or package are tracked in [docs/software-checklist.md](docs/software-checklist.md); how things should look is [docs/style-guide.md](docs/style-guide.md).

- [x] **Phase 1, foundation:** layout, palette and generator, pinned Pinnacle package
- [x] **Phase 2, desktop:** Pinnacle Rust config (binds, layouts, titlebars, Super+right-click hook), niri config, GTK/Qt/icons/cursor, launcher, notifications, lock screen, greetd
- [x] **Move to NixOS:** flake, NixOS module, live ISO, VM test (replaces the Arch packages)
- [x] **On-screen keyboard:** `entropy-keyboard`, Pinnacle virtual-keyboard patch
- [ ] **VR:** Pinnacle DRM-lease patch (written, untested on a headset), virtual-pointer patch, output chooser
- [x] **Login screen:** tuigreet in Ghostty under a niri kiosk, with the keyboard; Terminus on the console
- [x] **Phase 3, shell:** step menu (status step, submenus, right-click actions), dock, Settings, named workspaces
- [ ] **Phase 3b:** ~~tear-off menus~~ (done), ~~Settings system pages~~ (done), theme for borders, GTK and the login screen
- [ ] **Phase 4, distribution:** branding, Calamares (systemd-boot, btrfs, edition choice, offline install), release pipeline and binary cache
- [ ] **Phase 5, polish:** ~~Plymouth~~ (done), greeter theme, installer slideshow, ~~wallpapers~~ (done), ~~live wallpapers~~ (done), ~~cursors~~ (done)
- [ ] **Phase 6, bundled apps:** flakes for the Entropy apps, added to their editions
