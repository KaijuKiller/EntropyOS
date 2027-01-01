# Entropy_OS technical manual

How Entropy_OS is put together, how to install, change, update and repair it,
what hardware it supports, and how to get the firmware and drivers it can't
ship. For how it looks, see the style guide; for every key, docs/keybindings.md.
Each section has an id (T1, T2…) to cite.

# Part 1: How it's built

## T1. Overview

Entropy_OS is NixOS 26.11 with its own desktop on top. The whole system,
from the kernel up to the wallpaper, is described in one Nix flake
(github.com/KaijuKiller/EntropyOS, branch `nixos-port`), so every computer
built from the same commit is the same system.

| Part | What it is |
|---|---|
| Base | NixOS 26.11; Linux 7.3 on PCs (the newest), 6.18 on the Raspberry Pi |
| Compositor | **Pinnacle** (Rust, Smithay), pinned to one upstream commit, with Entropy's patches |
| Fallback session | **niri**, chosen at the login screen if Pinnacle breaks |
| Login | greetd + tuigreet, in Ghostty (Kitty on the Pi) under a niri kiosk, with the on-screen keyboard |
| Shell | step menu, dock, desktop, Settings, on-screen keyboard (Rust, `apps/`) |
| Networking | NetworkManager with **iwd** for Wi-Fi |
| Boot | systemd-boot + Plymouth (installed); GRUB / syslinux on the USB |
| Disk | GPT: a 1 GiB EFI partition and ext4 root, optionally LUKS2-encrypted |
| Default apps | the killer apps, Ladybird and Firefox (T5) |

NixOS builds each change as a new **system version** (a generation). The
boot menu lists the recent ones, so a change that breaks the computer is
undone by starting the previous version (T10).

## T2. The flake

```
flake.nix                 inputs (nixpkgs, Pinnacle), packages, module, ISOs, checks
nix/modules/              the `entropy` NixOS module (T3–T9)
nix/packages/             Pinnacle, the shell, themes, the killer apps
nix/patches/              patches carried on Pinnacle and Ladybird (T17)
nix/iso/                  the live USB (live.nix) and its installer (installer.nix)
templates/system/         an installed computer's /etc/nixos (T7)
apps/                     the shell and the on-screen keyboard, in Rust
config/pinnacle/          the desktop's Pinnacle config (Rust)
theme/                    palette.toml → every colour in the OS (style guide F1)
tests/                    VM tests (T18)
docs/                     this manual, the style guide, key bindings, status
```

What the flake gives:

| Output | What it is |
|---|---|
| `nixosModules.default` | the Entropy module: `imports = [ entropy.nixosModules.default ]` and `entropy.enable = true` on any NixOS system |
| `nixosConfigurations.installed` | what the installer installs (also what an installed `/etc/nixos` builds) |
| `nixosConfigurations.live` | the live USB system |
| `packages.iso` | the live USB image |
| `templates.system` | an installed computer's `/etc/nixos`: `nix flake init -t <entropy>#system` |
| `checks` | the tests (T18) |

The module's options all start with `entropy.`: `entropy.enable`,
`entropy.profiles.gaming.enable`, `entropy.apps.killer`, `entropy.browser.default`,
`entropy.disk`, `entropy.updates`, `entropy.system`, `entropy.boot.splash`.

## T3. Sessions and login

greetd starts the login screen: tuigreet in Ghostty (Kitty on the Pi), inside a niri kiosk, with
the on-screen keyboard (`Super+Ctrl+K`). If that can't start, tuigreet runs on
the text console instead. Two sessions are offered:

- **Entropy** (Pinnacle), the main desktop. Its config is a Rust program
  (`config/pinnacle`), built into the system.
- **Entropy (fallback)**, niri: the same shell, theme and keys where niri
  has them.

They start through `entropy-session` and `entropy-niri-session`. The shell
runs as systemd user services tied to the graphical session, so a crashed dock
or step menu restarts by itself. A config in `~/.config/pinnacle/` replaces
the system's (`/etc/entropy/pinnacle`). Automatic login is a
Settings › Users choice (`autoLogin`, T7).

## T4. The shell

| Program | What it does |
|---|---|
| `entropy-stepmenu` | the step menu (`Super+Space`, right-click the desktop); its top step shows what a taskbar would |
| `entropy-dock` | the dock: favourites, open windows, workspace dots, the clock |
| `entropy-desktop` | the wallpaper and the desktop surface |
| `entropy-settings` | Settings, a terminal app; `--page NAME` opens one page |
| `entropy-install` | the installer on the live USB (T6) |
| `entropy-osd` | the volume and brightness overlay |
| `entropy-notice` | notices, such as an update waiting |
| `entropy-edges` | adjusts the screen edges for a display that cuts off the picture |
| `entropy-keyboard` | the on-screen keyboard |
| `entropy-pad` | controller shortcuts (a user service; below) |
| `entropy-workspace` | `next` or `previous` workspace on the focused monitor |

They use the wlroots protocols (layer shell, foreign toplevel), so they run on
Pinnacle and niri alike. The shared code is `apps/shell/common`.

**Screen edges.** A TV or monitor that cuts off the picture can be fixed in
Settings › Displays › Screen edges: the whole picture shrinks inside the
screen, as in a game's "adjust the edges" screen. Pinnacle carries a patch
for it (`pinnacle-screen-edges.patch`); niri, the login screen and the boot
screens don't follow it yet.

**Controller shortcuts.** `entropy-pad` (SDL 3) watches controllers for
Guide held with another button, set in Settings › Controller for each kind
of controller:

| Shortcut | Steam Controller, Deck | DualSense, DualShock 4 | Xbox and others |
|---|---|---|---|
| Volume up, down | Steam + Up, Down (d-pad or left stick; held, it repeats) | PS + Up, Down | Guide + Up, Down |
| Mute | Steam + L3 | PS + L3 | Guide + LS |
| Previous, next workspace | Steam + L4, R4 | PS + L1, R1 | Guide + LB, RB |
| Step menu | Steam + left trackpad click | PS + touchpad click | off |
| On-screen keyboard | off | off | off |

Any shortcut can take another combination (Enter, then press it on the
controller) or be turned off. While play_killer is open, `entropy-pad` closes
every controller and waits, so play_killer has them to itself. It reads the
Steam Controller and Deck through SDL's own drivers (the only way to get the
back buttons), which turn off their trackpad mouse ("lizard mode") while
open; Steam, when running, draws its own mouse. Turning **Guide shortcuts**
off (the first row of Settings › Controller; `[controller] enabled = false`
in `shell.toml`) closes every controller the same way, so each works as it
does on its own, trackpad mouse included. Controllers can wake the
computer from sleep (a udev rule allows wake-up from their USB port, their
wireless dongle, and the Bluetooth adapter).

## T5. Default apps

`entropy.apps.killer` (on by default) installs the killer apps and makes them
the default for their files:

| App | For |
|---|---|
| text_killer | text files |
| video_killer | audio and video |
| file_killer | folders |
| play_killer | games (Proton, Wine, emulators) |
| chat_killer, chat_killer-agent | chat |
| bot_killer | the language models on this computer (Ollama, GGUF), and downloading more |
| app_killer | finding and installing apps (offers to set up Flatpak the first time it's needed) |
| top_killer | processes and system load |

The browser is Ladybird or Firefox (both installed); the installer asks,
and `entropy.browser.default` sets it. The terminal is Ghostty on PCs and Kitty on the Raspberry Pi 5 (`entropy.terminal`): the Pi's GPU driver offers OpenGL 3.1, which Kitty needs and Ghostty (3.3) doesn't get. Both speak the kitty graphics protocol, so image previews and video in the terminal work on both. `$ENTROPY_TERMINAL` tells Pinnacle, the step menu and Settings which one to start; Settings › Default apps can pick another.

# Part 2: Installing and running

## T6. Live USB and installer

The live USB boots straight into the desktop as the user `nixos`, with no
password. It boots on UEFI and BIOS computers; the installed system needs
**UEFI** (it uses systemd-boot).

The installer (`entropy-install`, first in the dock) asks, in order:

1. **Network**: joins Wi-Fi (skipped if already online). The network is
   copied to the installed system.
2. **Disk**: erase a disk, erase and encrypt it, or go next to another
   system on a GPT disk (the other system survives).
3. **You**: your name, user name and password.
4. **Time zone.**
5. **Browser**: Ladybird or Firefox.
6. **Install.**

Nothing is downloaded or built: both installed systems (plain and encrypted)
are on the USB already, and the installer copies one. It makes:

| Partition (GPT name) | Size | What |
|---|---|---|
| `entropy-boot` | 1 GiB | EFI system partition, `/boot`, systemd-boot |
| `entropy-root` | the rest | ext4, `/` |
| `entropy-crypt` | the rest (encrypted) | LUKS2 holding `entropy-root`; the password is asked at boot |

The system finds its partitions by these names, not by disk ids, which is why
one ready-made system fits every computer.

systemd-boot goes on the disk twice: as itself, with a boot entry in the
firmware, and at the fallback path `EFI/BOOT/BOOTX64.EFI`, which firmware
starts without an entry. Some firmware refuses new entries; the install then
carries on, and the computer still starts.

If an install fails, the screen says which step, and everything it did is in
`/tmp/entropy-install.log` on the live USB (gone after a restart). A finished
install keeps its log in `/var/log/entropy-install.log`.

### T6a. Raspberry Pi 5

The Pi has its own image, `entropy-os-<version>-rpi5.img.zst`, instead of
the live USB and installer: the image is the installed system.

1. Unpack it (`zstd -d`, or 7-Zip on Windows) and write the `.img` to a
   microSD card, NVMe drive or USB drive of 16 GB or more with Raspberry Pi
   Imager ("Use custom") or balenaEtcher. On Linux, in one step:
   `zstdcat entropy-os-<version>-rpi5.img.zst | sudo dd of=/dev/sdX bs=4M status=progress`.
2. Start the Pi from it, with an HDMI screen on the port nearest the power
   socket. On the first start the system grows to fill the card, then starts
   the desktop as the user `nixos`, with no password.
3. Set a password in **Settings › Users** (and add your own user there).
   Until then anyone at the Pi can use it as an administrator.

It's the same Entropy_OS as on a PC, with these differences:

- Board support (kernel, firmware, `config.txt`) comes from
  [nixos-raspberrypi](https://github.com/nvmd/nixos-raspberrypi); its kernel
  updates come prebuilt from that project's cache.
- **/etc/nixos** comes with the image (templates/rpi5), so Settings and
  updates work as on a PC. Building an update on the Pi takes a long time
  when Entropy's own programs change, since they compile on the Pi.
- **Games:** play_killer runs PC games through **FEX-Emu**, which runs x86
  programs on ARM. FEX needs an x86 root filesystem once: run
  `FEXRootFSFetcher` in a terminal (play_killer's diagnostics say when it's missing).
- **Browser:** Firefox. Ladybird isn't built for ARM yet.
- **Bluetooth** is on from the start (it's built in).

## T7. /etc/nixos

| File | Who changes it | What it holds |
|---|---|---|
| `flake.nix` | nobody, normally | follows the Entropy flake; builds `nixosConfigurations.entropy` |
| `flake.lock` | updates (T9) | the exact Entropy commit this computer runs |
| `configuration.nix` | you | this computer's own NixOS options; Settings never edits it |
| `hardware-configuration.nix` | the installer | `entropy.disk = { enable = true; encrypted = …; }` |
| `entropy.json` | Settings | the computer-wide choices below |

`entropy.json` keys:

| Key | Values | Settings page |
|---|---|---|
| `bluetooth` | `true`, `false` (off and not installed) | Bluetooth |
| `lid`, `lidPlugged` | `"suspend"`, `"hibernate"`, `"poweroff"`, `"lock"`, `"ignore"` | Power |
| `powerKey` | `"suspend"`, `"hibernate"`, `"poweroff"`, `"ignore"` | Power |
| `autoLogin` | a user name, or `""` | Users |
| `userMenu` | `true`: list users on the login screen | Users |
| `swap` | `"auto"`, `"none"`, or 1–64 (GB, a swap file) | Memory (T11) |
| `firmware` | a list of `"broadcom-bt"`, `"b43"` | Network (T14) |
| `flatpak` | `true`: the Flatpak service, and Flathub for everyone | app_killer (Set up Flatpak, Options › Flatpak) |

To change the system by hand, edit `configuration.nix`, then:

```
sudo nixos-rebuild switch --flake /etc/nixos
```

## T8. entropy-system

Settings changes the computer through `entropy-system`, a small root helper.
It's started with pkexec, so it asks for an administrator's password, and it
checks every value before writing it.

| Command | Does |
|---|---|
| `set KEY JSON` | writes one `entropy.json` key and rebuilds; if the rebuild fails, the old value comes back |
| `rollback N` | switches to system version N now |
| `boot N` | starts system version N from the next start |
| `keep N` | deletes all but the newest N system versions (at least 2) |
| `update` | updates `flake.lock` to the newest Entropy commit and rebuilds |
| `useradd`, `userdel`, … | Settings › Users |

From a terminal: `pkexec entropy-system set bluetooth true`.

## T9. Updates

Each system knows the commit it was built from (`/etc/entropy/revision`).
Once a day a timer asks GitHub for the branch's newest commit; when they
differ, the dock's clock gets a red mark and Settings › Backups & updates says
so. **Update now** there, or `entropy-update` in a terminal, updates and
rebuilds. `entropy-update --check` checks straight away.

## T10. Going back

Every rebuild and update is a new system version; the old ones stay until
they're deleted.

- **At boot:** pick an older version in the boot menu, which shows for 5
  seconds at every start. It lists the newest 8 (each needs room on the
  1 GiB boot partition); older kept versions are in Settings.
- **In Settings › Backups & updates:** switch to an older version now, or from
  the next start, and choose how many to keep.
- **In a terminal:** `pkexec entropy-system rollback N`.

Going back changes the system, not your files in `/home`.

## T11. Memory and swap

Settings › Memory works like Windows' virtual memory (page file) settings.
Wine and Proton programs see RAM + swap as RAM + page file, so the size of
the swap is what they see as the page file.

| Choice | `swap` | What it is |
|---|---|---|
| Automatic | `"auto"` | compressed RAM (zram), half the memory |
| Custom size | 1–64 | a swap file `/var/lib/swapfile` of that many GB, plus compressed RAM |
| None | `"none"` | no swap; some installers and games fail |

Big repacks and some games need more than Automatic gives: 16–32 GB is a
good start. play_killer can also limit one game's memory (Proton options ›
Performance & overlay › Memory limit): past the limit the game uses swap,
and if that runs out only the game is stopped.

## T12. The Games folder

`/Games` is for games and their installers, writable by every user without
permission problems. In Wine and Proton, drive Z: is the whole Linux file
system, so it's **Z:\Games**. It belongs to the `users` group, which every
user is in, with inherited ACLs, so whatever is installed there stays
writable by everyone.

### USB drives and SD cards

A USB drive or SD card mounts by itself when it's plugged in, as on a Steam
Deck, at `/run/media/<user>/<label>` (Z:\run\media\... in Wine
and Proton), and a notification says so. file_killer lists it under Drives, with its free space and an eject button.
udisks2 does the mounting and `entropy-automount` (udiskie, in the session)
asks it to; whoever is at the computer can mount, unmount and eject without
the admin password. Internal disks, such as another system's partitions, are
left alone, and encrypted drives aren't unlocked. To eject from a terminal:
`udisksctl unmount -b /dev/sdX1`, then `udisksctl power-off -b /dev/sdX`.

# Part 3: Hardware, firmware and drivers

## T13. What's included

| What | Status |
|---|---|
| Processor | x86_64 (64-bit Intel and AMD); microcode updates for both are included |
| Kernel | the newest Linux (`linuxPackages_latest`, 7.3 now), not the long-term one, so new AMD and Intel GPUs and their driver speed-ups arrive early; set `boot.kernelPackages = pkgs.linuxPackages;` in `/etc/nixos/configuration.nix` for the long-term kernel. The Raspberry Pi keeps its own kernel |
| Firmware | the **linux-firmware** bundle: everything in it that may be passed on (Intel, AMD, Realtek, MediaTek, Qualcomm/Atheros, newer Broadcom Wi-Fi, …) |
| Graphics | Intel and AMD through Mesa, their drivers loaded early (in the initrd) so the screen changes mode once, before the boot splash; NVIDIA through nouveau (slow, see T15) |
| Wi-Fi | NetworkManager + iwd, as SteamOS |
| Bluetooth | off and not installed until Settings › Bluetooth turns it on |
| Sound | PipeWire |
| Boot | the USB: UEFI and BIOS; installed: UEFI only |
| Other programs | Linux programs made for other distributions start: **nix-ld** gives them the usual loader (`/lib64/ld-linux-x86-64.so.2` on PCs, `/lib/ld-linux-aarch64.so.1` on the Raspberry Pi) and about 40 common libraries (C++ runtime, zlib, OpenSSL, curl, GLib, GTK 3, OpenGL, Vulkan, X11, Wayland, ALSA, PulseAudio, PipeWire). **AppImages** run directly (binfmt through `appimage-run`). A program that needs a library outside the list says which; add it with `programs.nix-ld.libraries = [ pkgs.<name> ];` in `/etc/nixos/configuration.nix` (T7). PCs and the Raspberry Pi; a program must be built for the processor (x86_64 for PCs, ARM64 / aarch64 for the Pi) |
| Flakes | Nix's `nix-command` and `flakes` are on (every system). In a folder with a `flake.nix`: `nix run .` builds and starts it; `nix profile add .` installs it for you, and an app that ships a `.desktop` file appears in the app menu the next time the menu opens; `nix profile list` / `nix profile remove <name>` list and remove |

Entropy_OS ships only firmware and drivers that may be passed on, so the USB
image may be hosted and shared anywhere.

## T14. Not included: how to get it

Some firmware and drivers can't be shipped: their makers don't allow passing
them on. You may still use them; your computer downloads them from the
maker.

**From Settings** (Settings › Network › Extra firmware, needs the admin
password and the internet; turning one on adds it to `entropy.json`'s
`firmware` and rebuilds, which downloads it):

| Firmware | Id | For | Downloaded from |
|---|---|---|---|
| Broadcom Bluetooth | `broadcom-bt` | Broadcom Bluetooth chips (BCM20702 and others), common in laptops of the 2010s | Broadcom's Windows driver, on Microsoft's Windows Update servers |
| Older Broadcom Wi-Fi | `b43` | Broadcom Wi-Fi chips driven by `b43` (BCM43xx, older laptops and Macs) | Broadcom's old Linux driver |

From a terminal: `pkexec entropy-system set firmware '["broadcom-bt","b43"]'`.
If that Broadcom Wi-Fi is your only connection, use a cable or your phone
(USB tethering) once. The live USB can't install these.

**By hand** (add to `/etc/nixos/configuration.nix`, then rebuild, T7). These
packages are non-free, so each one's name has to be allowed. Your own
`nixpkgs.config.allowUnfreePredicate` replaces Entropy's, so keep Entropy's
two names in it:

```
nixpkgs.config.allowUnfreePredicate = pkg: builtins.elem (lib.getName pkg) [
  "broadcom-bt-firmware" "b43-firmware"   # Entropy's (Settings › Network)
  # …and the names below that you add
];
```

(`configuration.nix` then needs `lib`: start it with `{ lib, config, ... }:`.)

| For | Add | Names to allow |
|---|---|---|
| Xbox wireless dongle | `hardware.xone.enable = true;` | `xone-dongle-firmware` |
| MacBook FaceTime HD camera | `hardware.facetimehd.enable = true;` | `facetimehd-firmware`, `facetimehd-calibration` |
| NVIDIA's own driver | `services.xserver.videoDrivers = [ "nvidia" ];` `hardware.nvidia.open = true;` (GTX 16xx / RTX 20xx and newer; `false` for older cards) | `nvidia-x11`, `nvidia-settings` |
| Broadcom `wl` Wi-Fi driver (BCM4311–4360, when b43 and brcmfmac don't drive the chip) | `boot.extraModulePackages = [ config.boot.kernelPackages.broadcom_sta ];` `boot.blacklistedKernelModules = [ "b43" "bcma" "ssb" ];` | `broadcom-sta`; NixOS also marks it insecure, so allow it in `nixpkgs.config.permittedInsecurePackages` by the name the error gives |
| Every non-free firmware NixOS has | `hardware.enableAllFirmware = true;` | everything it asks for; simplest is `nixpkgs.config.allowUnfree = true;` |

Building any of these downloads it from its maker (Microsoft, Apple, NVIDIA,
Broadcom). Entropy_OS hasn't tested Pinnacle on NVIDIA's driver.

## T15. Hardware status

| Hardware | Status |
|---|---|
| Intel and AMD graphics | works |
| NVIDIA graphics | nouveau works, slowly; NVIDIA's driver by hand (T14), untested with Pinnacle |
| Intel, Realtek, MediaTek, Atheros Wi-Fi | works (linux-firmware) |
| Newer Broadcom Wi-Fi (`brcmfmac`) | works (linux-firmware) |
| Older Broadcom Wi-Fi (`b43`) | Settings › Network › Extra firmware |
| Broadcom `wl`-only Wi-Fi | by hand (T14) |
| Broadcom Bluetooth | Settings › Network › Extra firmware, then Settings › Bluetooth |
| Other Bluetooth | Settings › Bluetooth |
| Xbox wireless dongle | by hand (T14); Xbox controllers over USB work without it |
| MacBook FaceTime HD camera | by hand (T14) |
| Controllers (Steam Controller, DualSense, DualShock 4, Xbox) | desktop shortcuts (T4), through SDL; not yet tried with real controllers |
| On-screen keyboard | works (touchscreens: tested in VMs only) |
| Handhelds (GPD Win Mini tried) | boots to the desktop |
| Screens that cut off the picture | Settings › Displays › Screen edges (T4) |
| Secure Boot | not supported: turn it off in the firmware setup |
| BIOS-only computers | the USB boots; installing needs UEFI |
| Raspberry Pi 5 | preview: an SD card image (T6a); not yet tried on a real Pi |
| Other ARM (older Pis, Apple Silicon) | not supported |

## T16. Hardware problems

Settings › Network says why no Wi-Fi networks show: no adapter, an adapter
that needs firmware Entropy_OS doesn't have (with the file's name), or one
that didn't start. To see more, run in a terminal:

```
nmcli device; lspci -nnk | grep -iA3 net; lsusb; journalctl -b | grep -iE "firmware|iwd|wlan|wifi" | tail -40
```

`lspci -nnk` shows each device's id (`[14e4:43b1]`: 14e4 is Broadcom) and
the driver in use. A line like `firmware: failed to load …` names the
missing file. Search the id or the file to find which entry in T14 it needs.

# Part 4: Building and testing

## T17. Building

Needs Nix with flakes, on x86_64 Linux.

```
nix build .#iso            # the live USB image, in result/iso/
nix build .#nixosConfigurations.installed.config.system.build.toplevel
```

Build the ISO from a committed tree: the system records the commit
(`entropy.updates.revision`) and updates compare against it. Write it to a
USB stick with any image writer, or `dd if=… of=/dev/sdX bs=4M status=progress`.

Carried patches (`nix/patches/`), until their projects have them:

| Patch | On | For |
|---|---|---|
| `pinnacle-screen-edges.patch` | Pinnacle | the screen-edges setting (T4) |
| `pinnacle-virtual-keyboard.patch` | Pinnacle | the on-screen keyboard |
| `pinnacle-drm-lease.patch` | Pinnacle | VR headsets (DRM leases) |
| `pinnacle-software-render.patch` | Pinnacle | computers and VMs without GPU acceleration |
| `ladybird-entropy.patch` | Ladybird | the Entropy look |

## T18. Tests

`nix flake check`, or one test with `nix build .#checks.x86_64-linux.NAME`.
The VM tests need KVM.

| Check | What it does |
|---|---|
| `desktop` | boots a VM, logs in, checks the shell, Settings pages, helper, `/Games`, memory limits, screen edges; takes screenshots |
| `installer` | installs on a blank disk three ways (erase, encrypt, next to another system) and boots each |
| `boot-splash` | plays the boot splash and screenshots it |
| `memory-setting`, `firmware-setting` | evaluates the installed system with each Settings › Memory and Extra firmware choice |
| `system` | the live system builds |
| `theme`, `session`, `keyboard` | their packages build (the theme checks its generated files) |

The VM tests can't use swap files or download non-free firmware, which is why
those two settings are checked by evaluating instead.
