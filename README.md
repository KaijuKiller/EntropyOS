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
| Theme | One palette file → generated configs | `theme/palette.toml` |
| Fonts | Inter (UI), JetBrains Mono (mono) | Both in Arch's official repos |

## Layout

```
entropy-os/
├── theme/
│   ├── palette.toml          # ← every color in the OS comes from here
│   ├── generate.py           # renders templates/ → generated/
│   ├── templates/            # *.tmpl files, one per target app
│   └── generated/            # output (committed, checked in CI with --check)
├── packages/
│   └── entropy-pinnacle/     # PKGBUILD: Pinnacle pinned to an exact commit
├── scripts/
│   └── build-package.sh      # build any package in a clean Arch container
└── out/                      # build output (not committed)
```

Coming in later phases: `stepmenu/`, `config/pinnacle/`, `config/niri/`,
`packages/entropy-{branding,theme,desktop,calamares-config,keyring}/`, `iso/`, `ci/`.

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
| `niri/theme.kdl` | niri fallback session |
| `gtk/gtk.css` | GTK 4 / libadwaita, GTK 3 via adw-gtk3 |
| `qt/entropy.conf` | qt5ct / qt6ct color scheme |
| `alacritty/entropy.toml` | Default terminal |
| `preview.html` | Your eyes |

Template syntax: `{{ red.primary }}` → `#d41f2f`; filters `nohash`, `rgb`,
`rgbf` (0–1 floats) and `argb` (Qt format). To theme a new app, add a `.tmpl`
file under `theme/templates/` and rerun the generator.

## Building packages

On any Linux machine with Docker or Podman:

```sh
scripts/build-package.sh entropy-pinnacle
```

On an Arch machine you can also just run `makepkg -si` in `packages/<name>/`.

### Updating Pinnacle (the one manual step)

1. Read upstream `CHANGELOG.md` and `wiki/configuration/breaking-changes-and-migrations.md`.
2. Get the commit for the new tag:
   `git ls-remote https://github.com/pinnacle-comp/pinnacle "refs/tags/vX.Y.Z^{}"`
3. Update `pkgver` and `_commit` in the PKGBUILD and reset `pkgrel=1`.
4. Bump `pinnacle-api` in the Entropy Pinnacle config to match. A broken API
   shows up as a compile error here, not on a user's desktop.
5. Build, test in a VM, publish to `testing`, then promote to `stable`.

Upstream promises the compositor will keep accepting configs built against API
versions up to three releases older, so a compositor update and a config
update don't have to land on the same day.

## Roadmap

- [x] **Phase 1, foundation:** layout, palette and generator, pinned Pinnacle package, container build script
- [ ] **Phase 2, desktop:** Pinnacle Rust config (binds, layouts, right-click hook), niri config, GTK/Qt/icons/cursor, greetd
- [ ] **Phase 3, step menu:** status step, submenus, Pinnacle adapter, niri adapter, tear-off menus
- [ ] **Phase 4, distribution:** branding, meta-package, Calamares config (systemd-boot and btrfs), archiso profile, CI
- [ ] **Phase 5, polish:** Plymouth, greeter theme, installer slideshow, wallpapers
- [ ] **Phase 6, bundled apps:** package the projects from other sessions as Entropy defaults
