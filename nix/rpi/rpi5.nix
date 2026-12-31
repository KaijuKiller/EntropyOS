# Entropy_OS on a Raspberry Pi 5.
#
# Board support (vendor kernel, firmware, config.txt, boot partition) comes
# from github:nvmd/nixos-raspberrypi; everything else is the same Entropy_OS
# as on a PC. The flake builds it as an SD card image (also fine for NVMe or
# USB): flash it, boot, and the root partition grows to fill the card.
# The flake applies this to its nixos-raspberrypi input first
# (nixosModules.rpi5): the board modules are imported from it.
nixos-raspberrypi:
{
  config,
  lib,
  pkgs,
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

  # The Pi 5's GPU driver (Mesa v3d) offers OpenGL 3.1 only: it lacks
  # seamless cube maps, which 3.2 and up require. Ghostty needs 3.3 and
  # wouldn't start, and with it every terminal app (Settings, the killer
  # apps, the login screen). Ghostty doesn't use cube maps, so Mesa may
  # report 3.3. Set for every session (and the login screen) through PAM.
  environment.sessionVariables = {
    MESA_GL_VERSION_OVERRIDE = "3.3";
    MESA_GLSL_VERSION_OVERRIDE = "330";
  };

  # The display driver in the initrd, so Plymouth (the boot and shutdown
  # animation) has a screen from the start, as i915/amdgpu give PCs.
  boot.initrd.kernelModules = [ "vc4" ];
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

  # entropy-os-0.1.0-rpi5.img.zst, beside the ISOs' names.
  image.baseName = lib.mkForce "entropy-os-${config.entropy.version}-rpi5";

  # The board modules take the flake as an argument too.
  _module.args.nixos-raspberrypi = nixos-raspberrypi;

  # /etc/nixos on the card, as the installer makes on a PC: Settings'
  # system pages and updates rebuild from it. flake.lock pins Entropy_OS to
  # the commit the image was built from, and the sources it names are in the
  # image, so rebuilding needs no download.
  sdImage.populateRootCommands = lib.mkAfter (
    ''
      mkdir -p ./files/etc/nixos
      cp ${../../templates/rpi5/flake.nix} ./files/etc/nixos/flake.nix
      cp ${../../templates/rpi5/configuration.nix} ./files/etc/nixos/configuration.nix
      cp ${../../templates/rpi5/entropy.json} ./files/etc/nixos/entropy.json
    ''
    + lib.optionalString (config.entropy.flakeLock != null) ''
      cp ${pkgs.writeText "flake.lock" config.entropy.flakeLock} ./files/etc/nixos/flake.lock
    ''
    + ''
      chmod 644 ./files/etc/nixos/*
    ''
  );
}
