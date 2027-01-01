# Entropy_OS

A red-and-black desktop operating system built on **NixOS 26.11**. It has a tiling
Wayland desktop with **no taskbar**: a right-click **step menu** opens
anywhere on the desktop, and a small **dock** sits in one corner. The
programs it ships with are the Entropy **killer apps**, built for the same
look.

![The Entropy_OS boot splash](docs/style-guide/media/boot.gif)

The whole system, from the kernel up to the wallpaper, is one Nix flake. Every
computer built from the same commit runs the same system, and every update is
a new **system version**: if one breaks something, pick the previous version
in the boot menu.

## What's in it

| | |
|---|---|
| **Desktop** | Pinnacle (a Rust Wayland compositor) with Entropy's config; niri as a fallback session at the login screen |
| **Shell** | step menu (steps open on click, and tear off into panels), dock, desktop with live wallpapers, on-screen keyboard |
| **Settings** | a terminal app for appearance, displays, sound, network, Bluetooth, power, users and updates |
| **Apps** | text_killer, video_killer, file_killer, play_killer, chat_killer, bot_killer, app_killer, top_killer; Ladybird and Firefox; Ghostty as the terminal (Kitty on the Raspberry Pi) |
| **Games** | play_killer runs games through Proton and Wine; `/Games` is shared by every user (`Z:\Games` in Windows games) |
| **Other programs** | Linux programs downloaded from websites and AppImages run as on other distributions (PCs and the Raspberry Pi; programs must be built for the machine's processor); file_killer runs them (Enter → Run) |
| **Drives** | USB drives and SD cards mount by themselves when plugged in, as on a Steam Deck |
| **Controllers** | Steam Controller, DualSense, DualShock 4 and Xbox controllers can drive the desktop (not yet tried on real controllers) |
| **Look** | six colour themes, the Entropy icon and cursor themes, IBM Plex fonts, square corners everywhere |

## Install

1. **Get the ISO** from the [Releases](https://github.com/KaijuKiller/EntropyOS/releases)
   page. GitHub limits file sizes, so it comes in parts: download every
   `.part` file of one image and join them, then check it against `SHA256SUMS`:
   `cat entropy-os-0.1.0-x86_64-linux.iso.part* > entropy-os-0.1.0-x86_64-linux.iso`
   (on Windows: `copy /b` with the parts joined by `+`). Or build it, as
   described under "Building" below. There's one image for PCs, with game
   support (32-bit graphics drivers and gamemode) built in.
2. **Write it to a USB stick** with any image writer, or
   `dd if=entropy-os-0.1.0-x86_64-linux.iso of=/dev/sdX bs=4M status=progress`.
3. **Boot from it.** The live system starts straight into the desktop
   (user `nixos`, no password). It boots on UEFI and BIOS computers;
   installing needs **UEFI** with Secure Boot turned off.
4. **Run the installer**, the first block in the dock. It asks for Wi-Fi, a
   disk (erase it, erase and encrypt it, or install next to another system),
   your name and password, the time zone and the default browser. Nothing is
   downloaded: the system is copied from the USB stick.

## Updates

The installed system checks this repository once a day. When there's a newer
commit on the `nixos-port` branch, the dock's clock gets a red mark; then
use **Settings › Backups & updates › Update now**, or run `entropy-update` in a terminal.
Older system versions stay in the boot menu until you remove them.

## Hardware

Runs on 64-bit PCs and laptops with Intel or AMD graphics, and handhelds such
as the GPD Win Mini. NVIDIA graphics work with the open nouveau driver
(slowly). Wi-Fi and Bluetooth firmware that isn't free, such as older
Broadcom chips, is offered in **Settings › Network › Extra firmware**.

**Raspberry Pi 5** (8 GB): an SD card image, `entropy-os-0.1.0-rpi5.img.zst`, is
on the Releases page too. It's a **preview**: it hasn't been started on a real
Pi yet. Write it to a microSD card (or NVMe or USB drive) of 16 GB or more and
start the Pi from it; see the manual, T6a. There, play_killer runs PC games
through the FEX-Emu x86 emulator, and Firefox is the browser.

The full list, and fixes for common problems, is in the
[manual](docs/manual.md) (T15 and T16).

## Building

Needs [Nix](https://nixos.org/download/) with flakes, on x86_64 Linux.

```sh
nix build .#iso                                   # the live USB image, in result/iso/
nix build .#packages.aarch64-linux.rpi5-image     # the Raspberry Pi 5 SD card image (ARM or emulation)
```

Build from a committed tree: the system records the commit it was built
from, and updates compare against it.

To add the Entropy desktop to an existing NixOS system's flake instead:

```nix
inputs.entropy.url = "github:KaijuKiller/EntropyOS/nixos-port";
# in the system's modules:
imports = [ inputs.entropy.nixosModules.default ];
entropy.enable = true;
```

Tests run the system in virtual machines:

```sh
nix build .#checks.x86_64-linux.desktop -L        # the desktop session, with screenshots
nix build .#checks.x86_64-linux.installer -L      # all three install types (needs ~25 GB free)
nix build .#checks.x86_64-linux.boot-splash -L    # the boot splash
```

## Documentation

- [Manual](docs/manual.md): how the system works, installing, updates,
  going back, hardware, firmware and drivers
- [Style guide](docs/style-guide.md): how Entropy_OS and its apps look and behave
- [Keybindings](docs/keybindings.md)
- [Developing](docs/developing.md): how the pieces fit together, the theme
  generator, and updating Pinnacle
- [Status](docs/status.md): what works, what's in progress, what's next
- [Releasing](docs/releasing.md) and the [changelog](CHANGELOG.md)

## The killer apps

Each app has its own repository under [KaijuKiller](https://github.com/KaijuKiller)
and is pinned in `flake.nix`. Report a problem with an app in its own
repository, and a problem with the desktop, Settings or the installer here.
