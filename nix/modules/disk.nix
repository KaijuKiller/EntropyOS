# The disk layout the Entropy_OS installer makes, found by GPT partition
# names rather than this machine's disk ids, so one system fits every
# computer: the live USB carries it ready-made and installs it without
# building anything.
#
#   entropy-boot    1 GiB EFI system partition, /boot (systemd-boot)
#   entropy-root    ext4, /                          (or, encrypted:)
#   entropy-crypt   LUKS2 holding entropy-root's ext4
#
# The installer writes  entropy.disk = { enable = true; encrypted = …; };
# into /etc/nixos/hardware-configuration.nix.
{ config, lib, ... }:
let
  cfg = config.entropy.disk;
  part = name: "/dev/disk/by-partlabel/${name}";
in
{
  options.entropy.disk = {
    enable = lib.mkEnableOption "the installer's disk layout (partitions found by name)";
    encrypted = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "The root partition is LUKS-encrypted; its password is asked for at boot.";
    };
  };

  config = lib.mkIf cfg.enable {
    fileSystems."/" = {
      device = if cfg.encrypted then "/dev/mapper/entropy-root" else part "entropy-root";
      fsType = "ext4";
    };
    fileSystems."/boot" = {
      device = part "entropy-boot";
      fsType = "vfat";
      options = [
        "fmask=0077"
        "dmask=0077"
      ];
    };
    boot.initrd.luks.devices = lib.mkIf cfg.encrypted {
      entropy-root = {
        device = part "entropy-crypt";
        allowDiscards = true;
      };
    };

    boot.loader.systemd-boot.enable = true;
    boot.loader.efi.canTouchEfiVariables = true;
    # Some firmware refuses a new boot entry (and some mini PCs' fills up);
    # don't stop there: systemd-boot is also at the fallback path
    # EFI/BOOT/BOOTX64.EFI, which firmware starts without an entry.
    boot.loader.systemd-boot.graceful = true;
    # Each system version in the boot menu keeps its kernel and initrd on the
    # 1 GiB boot partition (about 100 MB when they differ); 8 always fit.
    # Older versions are still kept, and Settings › Backups & updates can
    # switch to them.
    boot.loader.systemd-boot.configurationLimit = lib.mkDefault 8;

    # Drivers for whatever disk the system is on, so the initrd finds it on
    # any computer (nixos-generate-config would list only this one's).
    boot.initrd.availableKernelModules = [
      "nvme"
      "ahci"
      "ata_piix"
      "xhci_pci"
      "ehci_pci"
      "uhci_hcd"
      "thunderbolt"
      "usb_storage"
      "uas"
      "usbhid"
      "sd_mod"
      "sr_mod"
      "sdhci_pci"
      "sdhci_acpi"
      "mmc_block"
      "rtsx_pci_sdmmc"
      "vmd"
      "virtio_pci"
      "virtio_blk"
      "virtio_scsi"
    ];
    boot.kernelModules = [
      "kvm-intel"
      "kvm-amd"
    ];
    hardware.enableRedistributableFirmware = lib.mkDefault true;
    hardware.cpu.intel.updateMicrocode = lib.mkDefault true;
    hardware.cpu.amd.updateMicrocode = lib.mkDefault true;
    zramSwap.enable = lib.mkDefault true;
  };
}
