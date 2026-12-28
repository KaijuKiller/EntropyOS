# Gaming: on in every Entropy_OS system (there are no separate editions).
#
# Deliberately no Steam or other proprietary launchers: play_killer comes with
# the killer apps. This prepares the system for games: 32-bit graphics drivers
# (PCs only; Steam and Proton games need them), gamemode, and on PCs the
# newest kernel.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.entropy.profiles.gaming;
in
{
  options.entropy.profiles.gaming.enable = lib.mkOption {
    type = lib.types.bool;
    default = true;
    description = "32-bit graphics drivers (on PCs) and gamemode, for games.";
  };

  config = lib.mkIf (config.entropy.enable && cfg.enable) {
    hardware.graphics.enable32Bit = pkgs.stdenv.hostPlatform.isx86_64;
    programs.gamemode.enable = true;
    # The newest kernel on PCs, not the long-term one: the AMD (and Intel)
    # graphics drivers live in the kernel, and new GPUs and their speed-ups
    # arrive there first. (The Raspberry Pi keeps its own kernel.)
    boot.kernelPackages = lib.mkIf pkgs.stdenv.hostPlatform.isx86_64 (
      lib.mkDefault pkgs.linuxPackages_latest
    );
  };
}
