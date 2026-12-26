# The Entropy_OS live ISO: boots straight into the Entropy desktop as the
# "nixos" live user (no password). The installer (installer.nix) is first in
# the dock and in Favorites.
{
  config,
  lib,
  pkgs,
  options,
  modulesPath,
  ...
}:
let
  # NixOS's boot menu recoloured: same layout and logo (boot-theme.py).
  bootTheme = pkgs.callPackage ../packages/boot-theme.nix {
    biosSplash = options.isoImage.splashImage.default;
    efiSplash = options.isoImage.efiSplashImage.default;
  };
in
{
  imports = [ "${modulesPath}/installer/cd-dvd/installation-cd-base.nix" ];

  entropy.enable = true;

  # The live user has no password, so a lock screen could never be opened:
  # no locking when idle or before sleep (the installed system locks).
  environment.etc."entropy/shell.toml".text = lib.mkForce ''
    [power]
    lock = 0
    lock_before_sleep = false
  '';

  isoImage = {
    volumeID = lib.mkForce "ENTROPY_OS";
    # e.g. entropy-os-26.11-x86_64-linux.iso
    edition = lib.mkForce "entropy";

    # UEFI (GRUB) and BIOS (syslinux) boot menus in Entropy colours.
    grubTheme = "${bootTheme}/grub-theme";
    efiSplashImage = "${bootTheme}/efi-background.png";
    splashImage = "${bootTheme}/bios-boot.png";
    # NixOS's syslinux menu with its colours swapped: light text on the dark
    # splash, a red selection.
    syslinuxTheme = ''
      MENU TITLE NixOS
      MENU RESOLUTION 800 600
      MENU CLEAR
      MENU ROWS 6
      MENU CMDLINEROW -4
      MENU TIMEOUTROW -3
      MENU TABMSGROW  -2
      MENU HELPMSGROW -1
      MENU HELPMSGENDROW -1
      MENU MARGIN 0

      #                                FG:AARRGGBB  BG:AARRGGBB   shadow
      MENU COLOR BORDER       30;40      #00000000    #00000000   none
      MENU COLOR SCREEN       37;40      #FFD8D0D0    #00000000   none
      MENU COLOR TABMSG       31;40      #80AA9FA1    #00000000   none
      MENU COLOR TIMEOUT      1;37;40    #FFD8D0D0    #00000000   none
      MENU COLOR TIMEOUT_MSG  37;40      #FFD8D0D0    #00000000   none
      MENU COLOR CMDMARK      1;31;40    #FFD41F2F    #00000000   none
      MENU COLOR CMDLINE      37;40      #FFD8D0D0    #00000000   none
      MENU COLOR TITLE        1;31;40    #00000000    #00000000   none
      MENU COLOR UNSEL        37;40      #FFAA9FA1    #00000000   none
      MENU COLOR SEL          7;37;41    #FFFFFFFF    #FF8A1420   std
    '';
  };
  # entropy-os-0.1.0-x86_64-linux.iso, or entropy-os-gaming-0.1.0-… for Gaming.
  image.baseName = lib.mkForce (
    "entropy-os-"
    + lib.optionalString config.entropy.profiles.gaming.enable "gaming-"
    + "${config.entropy.version}-x86_64-linux"
  );

  # Log the live user straight into the desktop; the greeter shows after logout.
  services.greetd.settings.initial_session = {
    user = "nixos";
    command = "/run/current-system/sw/bin/entropy-session";
  };
  # The minimal ISO logs into the console on tty1; greetd owns tty1 here.
  services.getty.autologinUser = lib.mkForce null;

  # The live ISO's NetworkManager replaces the minimal ISO's wpa_supplicant.
  networking.wireless.enable = lib.mkForce false;

  system.stateVersion = "26.11";
}
