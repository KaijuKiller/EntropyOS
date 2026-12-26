# Gaming: on in every Entropy_OS system (there are no separate editions).
#
# Deliberately no Steam or other proprietary launchers: play_killer comes with
# the killer apps. This prepares the system for games: 32-bit graphics drivers
# (PCs only; Steam and Proton games need them) and gamemode.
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
  };
}
