# The Entropy_OS NixOS module. Turn the whole desktop on with
#
#   entropy.enable = true;
#
# Gaming support (entropy.profiles.gaming) is on by default.
{ lib, ... }:
{
  imports = [
    ./theme.nix
    ./desktop.nix
    ./apps.nix
    ./disk.nix
    ./updates.nix
    ./greeter.nix
    ./boot.nix
    ./system-settings.nix
    ./compat.nix
    ./profiles/gaming.nix
  ];

  options.entropy = {
    enable = lib.mkEnableOption "the Entropy_OS desktop (Pinnacle, with niri as fallback)";
    flakeLock = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      internal = true;
      description = "flake.lock for an installed system's /etc/nixos, pinning this commit (set by the flake).";
    };
  };
}
