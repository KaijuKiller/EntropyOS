# This machine's own choices. Settings never edits this file.
{ ... }:
{
  boot.loader.systemd-boot.enable = true;
  boot.loader.efi.canTouchEfiVariables = true;

  users.users.me = {
    isNormalUser = true;
    description = "Me";
    extraGroups = [ "wheel" "networkmanager" "video" "audio" ];
    initialPassword = "change me";
  };

  system.stateVersion = "26.11";
}
