# Entropy Gaming: the base desktop plus play_killer and vr_killer.
#
# Deliberately no Steam or other proprietary launchers. The two apps are added
# here once they have Nix packages; until then this profile only prepares the
# system for games (32-bit graphics drivers, gamemode).
{ config, lib, ... }:
let
  cfg = config.entropy.profiles.gaming;
in
{
  options.entropy.profiles.gaming.enable = lib.mkEnableOption "the Entropy Gaming profile";

  config = lib.mkIf (config.entropy.enable && cfg.enable) {
    hardware.graphics.enable32Bit = true;
    programs.gamemode.enable = true;

    # TODO: environment.systemPackages = [ pkgs.play_killer pkgs.vr_killer ];
  };
}
