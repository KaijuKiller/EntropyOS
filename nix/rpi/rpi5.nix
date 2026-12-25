# Entropy_OS on a Raspberry Pi 5 (work in progress; not yet booted on one).
#
# Board support (vendor kernel, firmware, config.txt, boot partition) comes
# from github:nvmd/nixos-raspberrypi; everything else is the same Entropy_OS
# as on a PC. The flake builds it as an SD card image (also fine for NVMe or
# USB): flash it, boot, and the root partition grows to fill the card.
{
  lib,
  pkgs,
  nixos-raspberrypi,
  ...
}:
{
  imports = with nixos-raspberrypi.nixosModules; [
    nixos-raspberrypi.lib.inject-overlays
    # The Pi project's cache: kernel and firmware updates download prebuilt.
    trusted-nix-caches
    raspberry-pi-5.base
    # An HDMI screen is the primary display.
    raspberry-pi-5.display-vc4
    raspberry-pi-5.bluetooth
    raspberry-pi-5.wireless
    sd-image
  ];

  networking.hostName = lib.mkDefault "entropy";
  # Both Entropy and the board module set this as a default: quiet boot wins.
  boot.consoleLogLevel = 3;
  # The SD image's base profile adds ZFS, which would need its own module
  # built for the Pi kernel. Entropy doesn't use it.
  boot.supportedFilesystems.zfs = lib.mkForce false;
  entropy.enable = true;
  # Starts straight into the desktop as "nixos" (below), like the live USB.
  # The Pi has Bluetooth built in (raspberry-pi-5.bluetooth sets it up), so
  # it starts on.
  entropy.system.settings = lib.mkDefault {
    autoLogin = "nixos";
    bluetooth = true;
  };

  # Ladybird is built from source and has no ARM build cached yet: Firefox
  # is the browser here for now.
  entropy.browser.ladybird = false;
  entropy.browser.default = "firefox";

  # play_killer runs Windows games through x86-64 Proton or Wine, which on
  # ARM runs under FEX-Emu: registered with the kernel (binfmt_misc), as
  # play_killer looks for. FEX also needs an x86-64 root filesystem: run
  # FEXRootFSFetcher once (play_killer's diagnostics say so if it's missing).
  environment.systemPackages = [ pkgs.fex ];
  boot.binfmt.registrations = {
    x86_64-linux = {
      interpreter = "${pkgs.fex}/bin/FEXInterpreter";
      magicOrExtension = ''\x7fELF\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\x3e\x00'';
      mask = ''\xff\xff\xff\xff\xff\xfe\xfe\x00\xff\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff\xff'';
      fixBinary = true;
      wrapInterpreterInShell = false;
      preserveArgvZero = true;
    };
    i386-linux = {
      interpreter = "${pkgs.fex}/bin/FEXInterpreter";
      magicOrExtension = ''\x7fELF\x01\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\x03\x00'';
      mask = ''\xff\xff\xff\xff\xff\xfe\xfe\x00\xff\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff\xff'';
      fixBinary = true;
      wrapInterpreterInShell = false;
      preserveArgvZero = true;
    };
  };

  # The live/installer ISO's first-user setup isn't here yet: the image has
  # the same "nixos" user (no password) as the live USB until the Pi gets its
  # first-boot setup.
  users.users.nixos = {
    isNormalUser = true;
    extraGroups = [
      "wheel"
      "networkmanager"
      "video"
      "audio"
    ];
    initialHashedPassword = "";
  };
  security.sudo.wheelNeedsPassword = false;

  system.stateVersion = "26.11";
}
