# The Entropy_OS live ISO: boots straight into the Entropy desktop as the
# "nixos" live user (no password). The graphical installer arrives in Phase 4;
# until then `sudo nixos-install` works from the live session.
{
  lib,
  modulesPath,
  ...
}:
{
  imports = [ "${modulesPath}/installer/cd-dvd/installation-cd-base.nix" ];

  entropy.enable = true;

  isoImage = {
    volumeID = lib.mkForce "ENTROPY_OS";
    # e.g. entropy-os-26.11-x86_64-linux.iso
    edition = lib.mkForce "entropy";
  };
  image.baseName = lib.mkForce "entropy-os-x86_64-linux";

  # Log the live user straight into the desktop; the greeter shows after logout.
  services.greetd.settings.initial_session = {
    user = "nixos";
    command = "/run/current-system/sw/bin/entropy-session";
  };
  # The minimal ISO logs into the console on tty1; greetd owns tty1 here.
  services.getty.autologinUser = lib.mkForce null;

  # The live ISO's NetworkManager replaces the minimal ISO's wpa_supplicant.
  networking.wireless.enable = lib.mkForce false;

  system.stateVersion = "26.11";
}
