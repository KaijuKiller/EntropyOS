# Software checklist

What Entropy_OS needs before, and after, a build people can test. Tick items
as they land. "Ours" means an Entropy app to write (a ratatui TUI following
[the style guide](style-guide.md)); "borrowed" means an existing package we
ship and theme for now.

## Shell (this repo)

- [x] Step menu, real (Phase 3): Favorites, Applications, Settings step, right-click (add to Favorites, add a block to the Dock, add to the main menu)
- [x] Desktop background (`entropy-desktop`): wallpaper images (PNG, JPEG, WebP, SVG; five fit modes, picked in Settings › Appearance), and right-click on empty desktop opens the step menu. Seven built-in wallpapers, three of them live (Spiral, Descent, Signal)
- [x] Shared shell config, `~/.config/entropy/shell.toml` (menu, favorites, dock, workspaces)
- [x] Dock: blocks, L shape around a corner, under windows by default
- [x] `entropy_settings`: terminal settings app, categories in a side menu, editable Settings step (Displays, Sound, Network, Bluetooth, Keyboard & mouse, Power, Backups & updates, Users pages still to build)
- [ ] Global theme: colors, icons, fonts, applied to themed apps (`entropy-theme` crate). Done: theme choice, palette.toml, dock/menu/Settings follow it, SIGUSR1 to opted-in apps. Icon theme done (Entropy). To do: window borders, GTK/Qt, login screen, fonts
- [ ] Customizable workspaces: count, names, per-monitor, per-workspace layout and wallpaper. Done: count and names (Pinnacle, at login), dock switcher. To do: per-monitor, layouts, wallpapers, rules, niri names
- [ ] Installer browser page: Ladybird or Firefox as default, both installed (the option it sets exists; the page waits for Calamares, Phase 4)
- [x] Ladybird installed and set as the default browser
- [x] Firefox installed alongside, with `entropy.browser.default = "ladybird" | "firefox"`, and Settings › Default apps per user

## Important

- [ ] **System monitor** (ours, next up): CPU, memory, disks, network, GPU, processes, kill/renice, temperatures
- [ ] **Updates** (ours): one screen to see what changes, update, and reboot into it; optional automatic updates
- [ ] **Rollback** (ours, same app as updates): list earlier system versions (NixOS generations) by date, boot or switch back to one, pin a known-good one
- [ ] **Backups** (ours): as simple as possible. On by default, scheduled btrfs snapshots of `/home` (and the system), a plain list to browse and restore files from, plus copying to an external drive with one button. Clear warnings when a backup hasn't run
- [ ] **Archive tool** (ours): open, browse, extract and create zip / tar / 7z / zstd
- [ ] **Bluetooth** (ours or in `entropy_settings`): pairing, audio devices, file transfer
- [ ] **Password manager** (ours): local encrypted vault, autofill/type into apps, password generator, TOTP codes, import from Bitwarden/KeePass/browser CSV, optional sync through a file you choose

## Needed eventually

- [ ] Keyring / secrets prompt (GNOME Keyring or KeePassXC Secret Service, themed; maybe tied into the password manager)
- [ ] Wi-Fi and network settings (inside `entropy_settings`)
- [ ] Sound settings and per-app volume (inside `entropy_settings`)
- [ ] Display settings: resolution, scale, arrangement (inside `entropy_settings`)
- [ ] Printers and scanners (CUPS, SANE)
- [ ] Email and calendar
- [ ] Screen recorder (screenshots already work from the step menu)
- [ ] File manager (the menu's Files entry only runs `xdg-open ~` today)
- [ ] Disk manager (partitions, formatting USB drives)
- [ ] Software center front end for Nix packages and Flatpak

## Borrowed for now

- [ ] Image viewer: imv
- [ ] PDF viewer: zathura
- [ ] Calculator: qalculate (TUI: `qalc`)
- [ ] Clipboard history: cliphist

## Already covered

- Music and audio player: video_killer has one built in
- Text editor: text_killer
- Chat: chat_killer
- Apps and games: app_killer, play_killer
- Terminal: Ghostty
- Browser: Ladybird
