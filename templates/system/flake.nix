# An installed Entropy_OS system. Lives in /etc/nixos with this machine's
# hardware-configuration.nix; the installer writes it.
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
        system = "x86_64-linux";
        modules = [
          entropy.nixosModules.default
          ./hardware-configuration.nix
          ./configuration.nix
          {
            networking.hostName = "entropy";
            entropy.enable = true;
            entropy.system.settings = builtins.fromJSON (builtins.readFile ./entropy.json);
          }
        ];
      };
    };
}
