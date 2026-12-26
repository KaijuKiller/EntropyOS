# Entropy_OS on a Raspberry Pi 5. The SD card image puts this in /etc/nixos.
#
#   sudo nixos-rebuild switch --flake /etc/nixos
#
# entropy.json holds the computer-wide choices made in Settings (Bluetooth,
# lid and power button, automatic login); Settings edits it and rebuilds.
{
  inputs.entropy.url = "github:KaijuKiller/EntropyOS/nixos-port";

  outputs =
    { entropy, ... }:
    {
      # Named after the host name, so nixos-rebuild finds it.
      nixosConfigurations.entropy = entropy.inputs.nixpkgs.lib.nixosSystem {
        modules = [
          entropy.nixosModules.default
          entropy.nixosModules.rpi5
          ./configuration.nix
          {
            nixpkgs.hostPlatform = "aarch64-linux";
            networking.hostName = "entropy";
            entropy.enable = true;
            entropy.system.settings = builtins.fromJSON (builtins.readFile ./entropy.json);
          }
        ];
      };
    };
}
