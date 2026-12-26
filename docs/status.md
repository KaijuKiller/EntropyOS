# Where Entropy_OS stands

One page to keep track: what works, what's half done, what's next, and what is
waiting on a decision. Tick items as they land and move them up. The longer
list of apps to write or borrow is [software-checklist.md](software-checklist.md);
how things should look is [style-guide.md](style-guide.md).

*Last updated: 23 December 2026, on the `nixos-port` branch.*

## Done

### Base system
- [x] NixOS flake: packages, NixOS module, live ISO and gaming ISO
- [x] Pinnacle as the compositor (pinned, with the virtual-keyboard and
      virtual-pointer patches); niri as the fallback session
- [x] Palette (`theme/palette.toml`) and the generator for every app config
- [x] Six themes plus System; the default theme is called Entropy
- [x] Calm Entropy (chat_killer's colours) is the default; each theme has a
      Bright version behind one switch in Settings (red bars, badge titles,
      heavy focus borders); art (icons, cursors, marks, boot) stays bright
- [x] VM tests: desktop session, login screen, boot splash

### Brand
- [x] Origin chosen as the official mark (`theme/brand/origin.svg`, mono version too)
- [x] Wordmark: ENTROPY_OS in IBM Plex Mono SemiBold, tracked at half the size
- [x] Lockups (mark beside name, mark above name)
- [x] All 14 marks from the design rounds kept in `theme/brand/marks`

### Boot and login
- [x] Plymouth boot splash: Origin draws itself in, the name types out, a thin
      progress line, the disk password prompt, and the split outro
- [x] Login screen: tuigreet in Ghostty under a niri kiosk, `E N T R O P Y _ O S`
      greeting, on-screen keyboard button always shown
- [x] Login waits for the graphics device (udev settle) so it never starts blind

### Desktop
- [x] `entropy-desktop`: wallpaper images (PNG, JPEG, WebP, SVG; five fit modes),
      right-click on empty desktop opens the step menu
- [x] Seven built-in wallpapers (`theme/wallpapers`); the default stays plain
      black (decided 16 December)
- [x] Live wallpapers: Spiral turns, Descent falls, Signal scans; holds still on
      battery and when locked; Motion switch in Settings › Appearance
- [x] Live wallpaper frame rate: Full (20 fps) by default, Half (10 fps) in
      Settings › Appearance for half the processor time, and a system default
      (`entropy.desktop.motionRate`) (decided 18 December)
- [x] Settings lists the built-in wallpapers by name, the live ones first and
      marked "live" (found missing on the GPD Win Mini, 22 December)
- [x] Step menu: status lines, favorites, applications, settings, session,
      right-click actions, opens beside the dock or at the pointer
- [x] Dock: blocks in an L around a corner, under windows by default, the
      chosen mark on its corner block
- [x] Mark picker: Settings › Appearance › Mark (dock corner and step menu).
      In kitty and Ghostty (both checked in the VM test) it shows the 14 marks drawn in a grid (kitty
      graphics); other terminals get the `‹ name ›` row (decided 17 December)
- [x] Ghostty is the default terminal (Super+Return, step menu, dock), in
      the palette's colours; alacritty, foot, kitty and wezterm can be chosen
      in Settings › Default apps (17 December)
- [x] Ghostty closes without "are you sure?" and shows the Entropy terminal
      icon (`>_` on a screen) instead of its own (22 December)
- [x] Ladybird in the Entropy style: its tabs, toolbar, address bar and
      menus in the palette with square corners, in our frame instead of its
      own window buttons (`nix/packages/ladybird.nix`, patch made by
      `nix/patches/ladybird-entropy.py`). Built from source, about 45 min on
      4 cores; web pages untouched. Stays Entropy red under other themes
      (22 December)
- [x] Window titlebar drawn by our Pinnacle config: square maximise and
      close buttons, Dark colours by default; Settings › Appearance turns it
      off (border only) or picks Accent bar, Deep or Black, in the current
      theme (GPD Win Mini feedback, 22 December)
- [x] Terminal apps open as their own app: the launcher gives each window
      the app's id (`os.entropy.<app>`), so the dock shows it on the app's
      block, not as one more terminal. `entropy-stepmenu --launch APP`
      opens an app the same way
- [x] Dock dots per workspace: filled for windows on the visible
      workspace, outlined for ones elsewhere (decided 17 December). The
      Pinnacle config writes `$XDG_RUNTIME_DIR/entropy/windows`; under niri
      the dock follows niri's IPC event stream and writes the same list.
      The niri side is checked against a stand-in niri socket, not a real
      niri session: niri won't draw on the test VM's software GPU
- [x] Tear-off menus (decided 17 December: a strip on every step, panels
      above windows, kept across logins, the main menu too). The pin on a
      step's strip tears it off where it is; dragging the strip drops it
      anywhere. A panel is its own small process, saved as `[[menu.panels]]`
      in shell.toml and reopened at login (`entropy-menu-panels`); drag its
      red strip to move it, × to close it for good. Its submenus and
      right-click menus open the full menu over it
- [x] The dock's workspace grid switches workspace (it used to add the
      tapped one to those shown, since Pinnacle's activate keeps the rest)
- [x] GTK icon-theme caches are built: without them GTK4 apps scanned every
      icon file on start, and Ghostty took 30-50 s to open a window
- [x] Cursor theme "Entropy": square black-and-red pointers, the Hourglass as the
      busy cursor (runs, then flips)
- [x] Icon theme "Entropy": apps, places and file types in the style of the
      Entropy app icons, Papirus-Dark behind it for the rest; one copy per
      theme, and the icons follow the theme chosen in Settings
- [x] On-screen keyboard (`entropy-keyboard`); on the desktop its corner button
      is off by default (Settings › Keyboard turns it on), always on at login
- [x] Named workspaces (count and names, applied at login), dock switcher
- [x] Workspaces per monitor (each has its own 1–9; the dock's grid follows the
      monitor under the pointer), a layout per workspace remembered across
      logins with a notice when cycling and a glyph on the dock, a wallpaper
      per workspace with a 150 ms fade, niri named workspaces from Settings
- [x] Ladybird default browser, Firefox alongside, per-user choice in Settings

### Settings (`entropy-settings`)
- [x] Appearance: theme, Bright switch, apps that follow it, wallpaper, fit, motion, mark
- [x] Dock, Step menu, Workspaces, Default apps, Keyboard, About
- [x] Log out, reboot and power off go straight through; "are you sure?" is
      a switch in Settings › Step menu, off by default (also Super+Shift+Q)
- [x] Displays (arrangement, mode, scale, rotation, position, keep-or-go-back
      after 15 s, night light), Sound, Network (Wi-Fi, wired, WireGuard)
- [x] Bluetooth: off and not installed by default; the page says so and
      installs it after the admin password (pairing, trust, remove)
- [x] Power (battery, mode, screen/lock/sleep times, lid and power button),
      Users (add, remove, admin, autologin, user list at login)
- [x] Backups & updates: update now, system versions, remove old versions
- [x] `/etc/nixos/entropy.json` for whole-computer choices, read by the
      installed flake (`templates/system`); `entropy-system` helper via pkexec
- [x] Daily update check (`entropy-update-check`): compares the commit the
      system was built from with the repo's branch; a red mark on the dock's
      clock and a line in Backups & updates when one is waiting;
      `entropy-update` in a terminal. Needs the repo to be public
- [ ] Left for later: backups (the installer uses ext4 for now), user
      pictures, guest session

### Apps, installer, boot menu (23 December)
- [x] The killer apps are installed and are the default apps: text_killer
      (text, code, documents), video_killer (audio, video), file_killer
      (folders), plus app_killer, chat_killer, chat_killer-agent, play_killer
      and top_killer. Built from source at their release tags
      (`flake.nix` inputs); chat_killer on llama.cpp's Vulkan backend;
      play_killer's controller rules and uinput
- [x] Installer (`entropy-install`): first in the live USB's dock and
      Favorites. Disk (erase, or next to Windows in free space; optional
      encryption), account, time zone, browser. Offline and quick: the
      installed systems are on the USB ready-made (`nix/modules/disk.nix`
      finds partitions by name, so one system fits every computer), and
      /etc/nixos gets the flake that builds the same system for updates.
      UEFI only. VM test (`tests/installer.nix`, passing): erase,
      next to another system (which survives), and encrypted; each
      installed disk then boots and its user, password, time zone and
      /etc/nixos are checked. Not tested yet: that /etc/nixos rebuilds to
      the same system on a real machine (first update)
- [x] USB boot menu (GRUB and syslinux) in Entropy colours, same layout and
      NixOS logo (`nix/packages/boot-theme.py`)
- [x] Volume and brightness overlay in the Trinitron style (`entropy-osd`)

### Live USB feedback (24 December)
- [x] Installer Network step, first and optional: joins Wi-Fi (password
      prompt, r searches again, Tab skips), opens on Disk when the computer is
      already online. Wi-Fi joined there is copied to the new system
      (root-only, open to every user); checked in `tests/installer.nix`
      (passing; it caught a bug that stopped the install when Wi-Fi was joined)
- [x] Wi-Fi says why there are no networks, in Settings › Network and the
      installer: no adapter or no driver, switched off by a switch or key,
      turned off, adapter not ready (firmware), still searching
      (`apps/shell/common/src/wifi.rs`)
- [x] Screen edges, for screens that cut off the picture: Settings ›
      Display › Screen edges opens `entropy-edges` (←→ width, ↑↓ height,
      Enter keeps, Esc or 15 s without a key goes back). Pinnacle shrinks the
      whole picture, centred with black around it, and maps the pointer and
      touch to match (`pinnacle-screen-edges.patch`); saved per screen in
      `~/.config/entropy/screen-edges`. Checked in the desktop VM test and
      by hand on the live ISO's own display path in QEMU. Not yet: niri, the login screen and
      the boot screens (those draw before the desktop)
- [x] Wi-Fi through iwd (as SteamOS) instead of wpa_supplicant.
      "Needs firmware" only when the kernel log shows a Wi-Fi firmware load
      failing, naming the file
- [ ] Why the live USB found no Wi-Fi on the test computer: waiting on its
      `nmcli device`, `lspci -nnk`, `lsusb` and kernel log output

### Games (25 December)
- [x] `/Games`, writable by every user (setgid, group users, default ACL):
      Wine and Proton show the filesystem root as Z:, so Z:\Games works in
      any installer, where it failed with permission errors before
- [x] Settings › Memory: virtual memory as Windows programs see it (Wine
      reports RAM + swap as RAM + page file). Automatic (compressed RAM), a
      custom size (a swap file on disk as well) or none, as in Windows'
      Virtual memory window; `swap` in entropy.json
- [x] play_killer: a memory limit per game (Proton options › Performance &
      overlay), a systemd user scope with MemoryMax. In play_killer
      1.2.0, which Entropy_OS now builds from its main branch

### Firmware and docs (25 December)
- [x] Firmware Entropy_OS may not ship (Broadcom Bluetooth, older Broadcom
      Wi-Fi b43) downloads onto the computer from Settings › Network ›
      Extra firmware (`firmware` in entropy.json); the ISO carries only
      firmware that may be passed on, so it can be hosted anywhere.
      `checks.firmware-setting` evaluates it
- [x] Fixed: entropy-system refused `swap`, so Settings › Memory couldn't
      apply; the desktop test now checks both keys through the helper
- [x] The docs are three books on one site (docs/style-guide/): Book 1 the
      style guide, Book 2 the technical manual (docs/manual.md: system,
      install, /etc/nixos, updates, hardware, firmware and drivers and how
      to get the ones not shipped, building and tests), Book 3 Hardware &
      firmware (empty for now)

### Mini PC and TV feedback (25 December)
- [x] Wi-Fi and screen edges work on the test TV
- [x] The install on a mini PC (one NVMe drive, Erase) erased the disk but
      didn't boot, and the screen showed "stopped" over a success line.
      Fixed: systemd-boot no longer stops when firmware refuses a boot
      entry (graceful; the fallback BOOTX64.EFI is there); the helper's
      errors reach the screen (set -E); full log in
      /tmp/entropy-install.log, kept in /var/log; a check that the boot
      loader and its entry are on the disk. Installing into free space with
      old filesystem signatures fixed too. The installer test installs once
      with read-only EFI variables
- [ ] The boot splash isn't seen on a TV: the graphics driver loads after the
      splash starts, switching the screen mode, and the TV re-syncs. Could
      load the Intel and AMD drivers in the initrd (one mode switch, before
      the splash); not tried yet
- [ ] Later: GE-Proton built into the ISO for play_killer would add about
      460 MiB to the ISO (1.6 GB installed); not built in

### Second round of mini PC feedback (25 December)
- [x] Install and first boot work on the mini PC
- [x] Bluetooth didn't come on: installing it didn't start its service until a
      restart, and a radio switched off (rfkill) stayed off. The helper now
      starts the service and unblocks the radio; Settings › Bluetooth says
      when the service isn't running or a key has switched the radio off
- [x] Rounded buttons in GTK right-click menus (Ghostty's): square, for
      every GTK app
- [x] System side of Flatpak: a `flatpak` setting turns on the service and
      Flathub (for app_killer to switch on)
- [x] bot_killer v1.1.0 joins the killer apps (local LLM browser)
- [x] Settings' rebuilds 404'd: the installed /etc/nixos fetched the private
      repository. It now has a flake.lock pinned to the install's commit,
      whose source is kept on the computer
- [x] app_killer (mockup A): opening Flathub or dropping a .flatpak without
      Flatpak offers "Set up Flatpak" (pkexec entropy-system set flatpak
      true); Options › Flatpak sets it up or turns it off (app_killer v0.8.0)
- [x] Settings › Controller (mockup A): Guide + a button for volume, mute,
      workspaces, the step menu (Steam: left trackpad click; PlayStation:
      touchpad click) and the keyboard; per-layout defaults for the Steam
      Controller, DualSense/DualShock 4 and Xbox; record any combination;
      steps aside while play_killer is open. entropy-pad (SDL 3) and
      entropy-workspace next|previous. Not yet tried with real controllers
- [x] Controllers may wake the computer (udev: USB, dongles, Bluetooth adapter)
- [x] Waking from sleep showed a white screen on the mini PC: that was the
      lock screen, unstyled (swaylock never read /etc/swaylock/config, so it
      showed its default gray with no text until you type). swaylock now reads
      it: black, with the red ring showing from the start. The live USB (no
      password) no longer locks at all
- [x] Steps open on click instead of on hover, so the pointer can cross
      other steps on its way to a submenu; Settings › Step menu › Open steps
      switches back to on hover. While on click, resting the pointer on a
      step for half a second shows a small "click to open" box beside it
      (mockup A)

### Removable drives
- [x] USB drives and SD cards mount by themselves (udisks2 + udiskie) at
      /run/media/<user>/<label>, with a notification; no password to eject
- [x] file_killer: a Drives section with free space and Eject (mockup B; in file_killer
      0.4.0)

## In progress

- [ ] **Raspberry Pi 5 (8 GB):** `packages.aarch64-linux.rpi5-image`, an SD
      card image with board support from nvmd/nixos-raspberrypi (vendor
      kernel and firmware, from its binary cache), FEX-Emu registered for
      play_killer's Proton and Wine, and /etc/nixos (templates/rpi5) so
      Settings and updates work. Ladybird is left out there for now
      (Firefox is the default). In 0.1.0 as a preview; not yet booted on a
      Pi. Next: a first-start setup (user, password, time zone) instead of
      the passwordless "nixos" user

- [ ] **Style guide** grows into the reference for the OS and the apps
      (OS and application sections now exist; keep adding as things are built;
      the Pane layout from file_killer is the third layout family)
- [ ] **Theme everywhere:** done for the shell and Settings; still to reach
      window borders, GTK and Qt apps and the login screen's colours

## Next up

- [ ] System monitor (first new app; see the software checklist)
- [ ] **Raspberry Pi first-start setup:** name, password and time zone on
      the first start, instead of the passwordless "nixos" user (the
      installer's pages, without the disk step; mockup first)
- [ ] **More themes, in one place:** gather the themes that only some apps
      have (play_killer's, app_killer's and others' extra palettes) into
      Settings › Appearance so every app and the desktop share them, and add
      a few new ones, including a classic olive green in the style of the old
      Steam look

## Later

- [ ] Installer, later: keyboard layout and language pages; resizing
      Windows from the installer (for now it uses free space made in
      Windows' Disk Management); btrfs with snapshots; maybe Calamares
- [ ] **Distribution:** release pipeline and binary cache
- [ ] **VR:** test the DRM-lease patch on a headset; output chooser
- [ ] Bring each killer app up to the style guide
- [ ] Apps from the [software checklist](software-checklist.md): updates and
      rollback, backups, archive tool, password manager, and more

## Known rough edges

- [ ] In the VM test Ghostty takes about 20 s to open and handles keys
      seconds late: it draws with software OpenGL there, which holds up its
      event loop (every key arrives, none are lost). Check on real hardware
- [ ] In the VM test the step menu takes about 8 s to build its first step
      (locally 25 ms); its status commands now run side by side and give up
      after 2 s, so the rest is the starved VM. ENTROPY_TRACE=1 logs each
      start-up step. Check on real hardware
- [ ] The keyboard crate has two old clippy warnings (a collapsible `if`, a
      function with too many arguments)
- [ ] "splash" appears twice on the ISO's kernel command line (harmless)
- [ ] The VM tests run Pinnacle nested in sway, so its own display path (DRM,
      as on hardware) isn't covered by them. Checked by hand on 18 December:
      the live ISO boots to the desktop under UEFI on a GPU without 3D, after
      patching Pinnacle to start on software rendering
      (`pinnacle-software-render.patch`). A test that boots Pinnacle on the
      VM's own display would catch this kind of failure
- [ ] Icons are one scalable drawing each; at 16 px the small details (the
      agent badge, play_killer's buttons) blur. Hand-drawn 16 and 24 px
      versions would fix it
- [ ] The boot splash outro holds the login screen back by 0.8 s on purpose
