# The disk layout the installer made (nix/modules/disk.nix): partitions are
# found by name, so this file is the same on every computer.
{ ... }:
{
  entropy.disk = {
    enable = true;
    encrypted = false;
  };
}
