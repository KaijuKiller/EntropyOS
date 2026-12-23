# The Entropy_OS NixOS module. Turn the whole desktop on with
#
#   entropy.enable = true;
#
# and pick extras with entropy.profiles.<name>.enable.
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
    ./profiles/gaming.nix
  ];

  options.entropy = {
    enable = lib.mkEnableOption "the Entropy_OS desktop (Pinnacle, with niri as fallback)";
  };
}
