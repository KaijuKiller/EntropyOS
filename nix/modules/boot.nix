# The boot splash: Plymouth with the Entropy theme, and a quiet boot so
# kernel and systemd messages don't scroll over it (they're still in the
# journal, and Esc during boot shows them).
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.entropy.boot;
  plymouth = config.boot.plymouth.package;
in
{
  options.entropy.boot.splash = lib.mkOption {
    type = lib.types.bool;
    default = config.entropy.enable;
    defaultText = lib.literalExpression "config.entropy.enable";
    description = "Show the Entropy_OS boot splash (Plymouth) instead of boot messages.";
  };

  config = lib.mkIf cfg.splash {
    boot.plymouth = {
      enable = true;
      theme = "entropy";
      themePackages = [ pkgs.entropy.plymouth-theme ];
      # Used for the disk password prompt and messages.
      font = "${pkgs.ibm-plex}/share/fonts/truetype/IBMPlexMono-SemiBold.ttf";
    };

    # Early graphics drivers (Intel, AMD): the screen switches to its own
    # mode once, in the initrd, before the splash starts, instead of while
    # it plays. A TV re-syncing then missed the whole animation. (Each driver
    # only takes its own hardware; NVIDIA stays on the firmware's screen
    # until later.)
    boot.initrd.kernelModules = lib.optionals pkgs.stdenv.hostPlatform.isx86 [
      "i915"
      "amdgpu"
    ];

    boot.consoleLogLevel = lib.mkDefault 3;
    boot.kernelParams = [
      "quiet"
      "splash"
      "udev.log_level=3"
    ];

    # Just before Plymouth hands the screen to the login screen, tell the
    # theme to play its outro (the split) and give it time to finish.
    systemd.services.plymouth-quit.serviceConfig.ExecStartPre = [
      "-${plymouth}/bin/plymouth update --status=entropy-outro"
      "${pkgs.coreutils}/bin/sleep 0.8"
    ];
  };
}
