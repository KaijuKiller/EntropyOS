# Changelog

Each release's section is its GitHub release description.

## Unreleased

- **Other programs:** Linux programs downloaded from websites (built for
  other distributions) and AppImages now run, on PCs and the Raspberry Pi
  (built for that processor: x86_64 or ARM64). nix-ld provides the usual
  loader and about 40 common libraries; AppImages start directly.
- **Flakes:** Nix's flake commands are on, so in a project folder with a
  `flake.nix`, `nix run .` builds and starts the app and `nix profile add .`
  installs it into the app menu.
- **Kernel:** PCs run the newest Linux (7.3) instead of the 6.18
  long-term kernel, for new AMD and Intel GPUs and the latest graphics
  driver work. Mesa 26.3 and November 2026 firmware.
- **Raspberry Pi:** the terminal is Kitty instead of Ghostty, which
  doesn't start on the Pi 5's graphics (OpenGL 3.1). Settings and every
  killer app open again; image previews and video in the terminal work as
  on PCs. The display driver now loads early, so the boot and shutdown
  animation shows.
- **Settings:** the busy sign in Settings (updates, Bluetooth, Wi-Fi…) is
  a diamond whose filled half goes round, instead of a spinning circle.
- **Controller:** Settings › Controller has a **Guide shortcuts** switch.
  Off, Entropy_OS leaves controllers alone, so a Steam Controller's
  trackpad moves the mouse again.
- **file_killer:** pressing Enter on a program asks whether to **Run** it,
  **Run in terminal** or **Open** it, and scripts, programs and AppImages
  that aren't executable yet get **Make executable** in the right-click menu.

## 0.1.0

The first release of Entropy_OS on NixOS.

- **Desktop:** Pinnacle, a tiling Wayland compositor, with Entropy's config,
  and niri as a fallback session at the login screen. There's no taskbar: a
  right-click **step menu** opens anywhere on the desktop (steps open on click,
  with a "click to open" hint, and tear off into panels), and a **dock** sits in a corner.
- **Settings:** appearance (six themes, wallpapers, live wallpapers), dock,
  step menu, workspaces, displays (with night light and screen edges for TVs
  that cut off the picture), sound, network (with extra firmware for older
  Broadcom Wi-Fi and Bluetooth), Bluetooth (installed on demand), power,
  users, controllers, and backups and updates.
- **Apps:** the killer apps are the defaults: text_killer, video_killer,
  file_killer 0.4.0, play_killer, chat_killer and chat_killer-agent,
  bot_killer 1.1.0, app_killer 0.8.0 (with Flatpak set-up) and top_killer.
  Ladybird and Firefox are both installed; Ghostty is the terminal.
- **USB drives and SD cards** mount by themselves when plugged in, as on a
  Steam Deck, and file_killer lists them under Drives with their free space and an
  eject button.
- **Games:** play_killer runs games through Proton and Wine, with a memory
  limit per game; `/Games` (`Z:\Games` in Windows games) is shared by every
  user. Every PC system has 32-bit graphics drivers and gamemode for games.
- **Controllers:** shortcuts for Steam Controller, DualSense, DualShock 4
  and Xbox controllers (Guide held with another button), set in Settings ›
  Controller; play_killer has the controllers to itself while it's open. Not
  yet tried with real controllers.
- **Installer:** joins Wi-Fi, then erases a disk (optionally encrypted) or
  installs next to another system, and copies a ready-made system from the
  USB stick: nothing is downloaded.
- **Updates:** installed systems check for a newer commit once a day and
  update from Settings, and every update is a new system version in the boot
  menu, so a bad one is undone by starting the previous version.
- **Raspberry Pi 5 (preview):** an SD card image with the same desktop and
  apps, Raspberry Pi board support, and FEX-Emu so play_killer can run PC
  games. It starts as the user `nixos` with no password: set one in Settings ›
  Users. It hasn't been started on a real Pi yet.
- **Look:** the Entropy boot splash, login screen, cursors and icons, IBM
  Plex and Terminus fonts, red and black with square corners everywhere.
