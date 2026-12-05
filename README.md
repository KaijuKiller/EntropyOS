# Entropy_OS

An Arch Linux–based distribution with a red-and-black, NeXTSTEP-inspired desktop:
a tiling Wayland compositor, **no taskbar**, and a right-click **step menu** whose
top step shows the usual taskbar information.

## Decisions

| Area | Choice | Notes |
|---|---|---|
| Base | Arch Linux + our own repo | `entropy` repo with `testing` → `stable` promotion |
| Compositor | **Pinnacle** (Rust, Smithay) | Pinned to an exact upstream commit; configured in Rust |
| Fallback session | **niri** (Rust) | Same theme; available at the login screen if Pinnacle breaks |
| Shell UI | **Step menu** (Rust, layer-shell + iced) | Standalone app with one adapter per compositor |
| Login | **greetd** + themed greeter | |
| Installer | **Calamares** | systemd-boot, btrfs layout, Entropy branding |
| Boot | **systemd-boot** + Plymouth | Plymouth does the branded splash |
| Filesystem | **btrfs** + snapper + snap-pac | Snapshot before every update. systemd-boot can't boot snapshots, so rollback happens from the niri session or a live USB |
| Theme | One palette file → generated configs | `theme/palette.toml`, the "Crimson" palette shared with the Entropy apps |
| Fonts | IBM Plex Sans (UI), IBM Plex Mono (mono) | Same as tv_killer; `ttf-ibm-plex` in Arch's official repos |

## Layout

```
entropyos/
├── theme/
│   ├── palette.toml          # ← every color in the OS comes from here
│   ├── generate.py           # renders templates/ → generated/
│   ├── templates/            # *.tmpl files, one per target app
│   ├── generated/            # output (committed, checked with --check)
│   └── static/               # theme files that need no palette values
├── config/
│   └── pinnacle/             # the desktop, as a Rust Pinnacle config client
├── session/                  # launchers, step menu stand-in, user services
├── greeter/                  # greetd + tuigreet login screen
├── packages/                 # one PKGBUILD per Entropy package
├── scripts/
│   ├── build-package.sh      # build a package in a clean Arch container
│   └── in-arch.sh            # run any command in a throwaway Arch container
├── tests/
│   └── live-session.sh       # run the real desktop headless and screenshot it
├── docs/
│   └── keybindings.md
└── out/                      # build output (not committed)
```

## Packages

| Package | Contents |
|---|---|
| `entropy-pinnacle` | Pinnacle compositor, pinned to an exact upstream commit |
| `entropy-theme` | Palette-generated configs: GTK, Qt, Alacritty, fuzzel, mako, swaylock, console colors, dconf defaults, `/etc/skel` |
| `entropy-session` | Compiled Pinnacle config, niri fallback config, session launchers, step menu stand-in, shared background services |
| `entropy-greeter` | greetd + tuigreet login screen (lists only Entropy sessions), themed console palette |

Build order matters, because later packages depend on earlier ones:
`entropy-pinnacle` → `entropy-theme` → `entropy-session` → `entropy-greeter`.
`build-package.sh` makes packages already in `out/packages/` available to the next build.

## How a session starts

1. greetd shows tuigreet on tty1, offering **Entropy** and **Entropy (fallback)**.
2. `entropy-session` sets `PINNACLE_CONFIG_DIR` (to `~/.config/pinnacle` if the user
   made one, otherwise `/usr/share/entropy/pinnacle`) and `ENTROPY_SESSION`, then runs
   `pinnacle-session`. The fallback does the same for niri with `NIRI_CONFIG`.
3. Pinnacle runs `/usr/lib/entropy/entropy-pinnacle-config`, which sets up binds,
   layouts, workspaces, NeXT-style titlebars and input.
4. Reaching `graphical-session.target` starts the shared user services:
   wallpaper (swaybg), notifications (mako), idle lock (swayidle) and the polkit agent.
   They only run when `ENTROPY_SESSION` is set, so other desktops on the same machine
   are unaffected.

Key bindings: [docs/keybindings.md](docs/keybindings.md).

## Theme

```sh
python3 theme/generate.py           # regenerate everything
python3 theme/generate.py --check   # fail if generated/ is stale (CI)
```

Open `theme/generated/preview.html` in a browser to see the palette and a
mock-up of the step menu.

Currently generated:

| File | Used by |
|---|---|
| `rust/palette.rs` | Pinnacle config and step menu (shared Rust constants) |
| `niri/config.kdl` | The complete niri fallback config |
| `gtk/gtk.css`, `skel/gtk-settings.ini`, `dconf/00-entropy` | GTK 3/4 and libadwaita |
| `qt/entropy.conf`, `skel/qt6ct.conf` | qt5ct / qt6ct |
| `alacritty/entropy.toml` | Terminal |
| `fuzzel/fuzzel.ini` | App launcher and step menu stand-in |
| `mako/config` | Notifications |
| `swaylock/config` | Lock screen |
| `vt/vtrgb` | Console and login screen colors |
| `session/entropy-wallpaper.service` | Wallpaper color |
| `preview.html` | Your eyes |

Template syntax: `{{ red.primary }}` → `#d41f2f`; filters `nohash`, `rgb`,
`rgbf` (0–1 floats), `argb` (Qt format) and `r`/`g`/`b` (one decimal channel). To theme a new app, add a `.tmpl`
file under `theme/templates/` and rerun the generator.

## Building packages

On any Linux machine with Docker or Podman:

```sh
for p in entropy-pinnacle entropy-theme entropy-session entropy-greeter; do
  scripts/build-package.sh "$p"
done
```

Behind an HTTPS proxy, set `EXTRA_CA`, `CONTAINER_NET=host` and optionally
`ARCH_MIRROR` (see the top of the script).

### Smoke test

With all packages built, this installs them in a fresh Arch container, runs
Pinnacle with the Entropy config nested in a headless compositor, opens a few
windows and the step menu, and saves screenshots to `out/test/`:

```sh
scripts/in-arch.sh "bash /repo/tests/live-session.sh"
```

On an Arch machine you can also just run `makepkg -si` in `packages/<name>/`.

### Updating Pinnacle (the one manual step)

1. Read upstream `CHANGELOG.md` and `wiki/configuration/breaking-changes-and-migrations.md`.
2. Get the commit for the new tag:
   `git ls-remote https://github.com/pinnacle-comp/pinnacle "refs/tags/vX.Y.Z^{}"`
3. Update `pkgver` and `_commit` in the PKGBUILD and reset `pkgrel=1`.
4. Update the `rev` in `config/pinnacle/Cargo.toml` to the same commit and run
   `cargo update` there. A broken API shows up as a compile error here, not on a
   user's desktop.
5. Build, test in a VM, publish to `testing`, then promote to `stable`.

Upstream promises the compositor will keep accepting configs built against API
versions up to three releases older, so a compositor update and a config
update don't have to land on the same day.

## Roadmap

- [x] **Phase 1, foundation:** layout, palette and generator, pinned Pinnacle package, container build script
- [x] **Phase 2, desktop:** Pinnacle Rust config (binds, layouts, titlebars, Super+right-click hook), niri config, GTK/Qt/icons/cursor, launcher, notifications, lock screen, greetd
- [ ] **Phase 3, step menu:** status step, submenus, Pinnacle adapter, niri adapter, tear-off menus
- [ ] **Phase 4, distribution:** branding, meta-package, Calamares config (systemd-boot and btrfs), archiso profile, CI
- [ ] **Phase 5, polish:** Plymouth, greeter theme, installer slideshow, wallpapers
- [ ] **Phase 6, bundled apps:** package the projects from other sessions as Entropy defaults
