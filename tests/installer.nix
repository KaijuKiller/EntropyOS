# The installer, for real: entropy-install-run partitions a blank disk,
# copies the ready-made system and makes the first user; then a second VM
# boots that disk with UEFI (systemd-boot) and the user must exist with the
# right password, time zone and /etc/nixos.
#
#   nix build .#checks.x86_64-linux.installer -L
#
# Three installs on the same disk, as people would do them:
#   1. erase and encrypt; the disk password is typed at boot
#   2. erase the whole disk
#   3. next to another system: a GPT disk with a partition already on it
#      and free space after it, which must survive
#
# The installed systems here are the real ones plus NixOS's test
# instrumentation (the shell the test drives them through); the installer
# itself is unchanged.
{
  pkgs,
  entropyModule,
  installerModule,
  installed,
}:
let
  plan =
    {
      mode,
      encrypt ? false,
    }:
    pkgs.writeText "plan-${mode}${if encrypt then "-encrypted" else ""}.json" (
      builtins.toJSON {
        disk = "/dev/vda";
        inherit mode encrypt;
        passphrase = if encrypt then "disk pass" else "";
        fullname = "Ada O'Lovelace";
        user = "ada";
        password = "ada's pass";
        timezone = "Europe/Berlin";
        browser = "firefox";
      }
    );
  # Exit 0 if HASH is PASS's (libc crypt, so yescrypt works). Run by the test
  # driver itself: the installed system has its own store, without this.
  checkPassword = pkgs.writeScript "check-password" ''
    #!${pkgs.perl}/bin/perl
    my ($h, $pass) = @ARGV;
    exit(crypt($pass, $h) eq $h ? 0 : 1);
  '';
  common = {
    # Both VMs use the same disk (NIX_DISK_IMAGE in the test script): the
    # installer writes it, the target boots it.
    virtualisation.diskImage = "./target.qcow2";
    virtualisation.diskSize = 24 * 1024;
    virtualisation.memorySize = 3072;
    virtualisation.cores = 4;
  };
in
pkgs.testers.runNixOSTest {
  name = "entropy-installer";
  # Three installs and three boots; without KVM each takes 15-25 minutes.
  globalTimeout = 3 * 3600;

  nodes.installer =
    { lib, ... }:
    {
      imports = [
        common
        entropyModule
        installerModule
      ];
      # Only the installer's tools, not the desktop.
      entropy.enable = false;
      entropy.installer.systems = {
        plain = installed false;
        encrypted = installed true;
      };
      # No ISO here, so nothing to put on one.
      isoImage.storeContents = lib.mkForce [ ];
      virtualisation.useEFIBoot = true;
      # The store on a disk image, as on the USB stick. (Shared from the host
      # over virtiofs, copying the system runs out of file handles: virtiofsd
      # holds one per file, and the build's limit is 20,000.)
      virtualisation.useNixStoreImage = true;
      virtualisation.mountHostNixStore = false;
      # Registered in the Nix database, so nixos-install can copy from it.
      virtualisation.writableStore = true;
      # Its own root on a small third disk, so /dev/vda is the target.
      virtualisation.emptyDiskImages = [ 1024 ];
      virtualisation.rootDevice = "/dev/vdc"; # vdb: the store image
      virtualisation.fileSystems."/".autoFormat = true;
      virtualisation.additionalPaths = [
        (installed false)
        (installed true)
      ];
    };

  nodes.target = {
    imports = [ common ];
    virtualisation.useBootLoader = true;
    virtualisation.useEFIBoot = true;
    virtualisation.useDefaultFilesystems = false;
    virtualisation.efi.keepVariables = false;
    virtualisation.fileSystems."/" = {
      device = "/dev/disk/by-label/not-used";
      fsType = "ext4";
    };
  };

  # isoImage.storeContents exists only with the ISO module.
  defaults =
    { lib, ... }:
    {
      options.isoImage.storeContents = lib.mkOption {
        type = lib.types.listOf lib.types.package;
        default = [ ];
      };
    };

  testScript = ''
    import os
    import subprocess
    import time

    # One disk for both VMs: each would find its own ./target.qcow2 in its
    # own state directory.
    os.environ["NIX_DISK_IMAGE"] = os.path.abspath("target.qcow2")

    def fresh_disk():
        # Both VMs are off. An image never shrinks, so each install starts
        # from a new, empty one instead of piling up on the last (that
        # needed more room than test machines have).
        if os.path.exists(os.environ["NIX_DISK_IMAGE"]):
            os.remove(os.environ["NIX_DISK_IMAGE"])

    def install(plan):
        installer.start()
        installer.wait_for_unit("multi-user.target")
        status, out = installer.execute(f"entropy-install-run install < {plan} 2>&1")
        print(out)
        if status != 0:
            print(installer.execute("cat /tmp/entropy-install.log")[1])
            raise Exception(f"the install failed: {out}")
        assert "DONE" in out, out
        installer.shutdown()

    def check_target(encrypted=False, wifi=False):
        target.start()
        if encrypted:
            # The disk password, typed at the prompt. (The prompt has no line
            # end, so wait for the line before it; then type until it's taken.)
            target.wait_for_console_text("Starting Cryptography Setup for entropy-root")
            for attempt in range(6):
                time.sleep(10)
                target.send_chars("disk pass\n")
                try:
                    target.wait_for_console_text("Finished Cryptography Setup for entropy-root", timeout=60)
                    break
                except Exception:
                    print(f"password not taken yet (attempt {attempt + 1})")
        target.wait_for_unit("multi-user.target")
        target.succeed("id ada")
        target.succeed("id -nG ada | grep -w wheel")
        # Z:\Games in Wine and Proton: ada can install games there.
        target.succeed("id -nG ada | grep -w users")
        target.succeed("su ada -c 'mkdir -p /Games/Test && touch /Games/Test/game.exe && rm -r /Games/Test'")
        # The name and password, apostrophes and all, survived.
        target.succeed("getent passwd ada | grep \"Ada O'Lovelace\"")
        shadow = target.succeed("getent shadow ada | cut -d: -f2").strip()
        assert subprocess.run(["${checkPassword}", shadow, "ada's pass"]).returncode == 0, "password"
        assert subprocess.run(["${checkPassword}", shadow, "wrong"]).returncode != 0, "wrong password"
        target.succeed("readlink /etc/localtime | grep Europe/Berlin")
        target.succeed("grep -q 'entropy.disk' /etc/nixos/hardware-configuration.nix")
        target.succeed("grep -q 'encrypted = " + ("true" if encrypted else "false") + "' /etc/nixos/hardware-configuration.nix")
        target.succeed("grep -q github:KaijuKiller/EntropyOS /etc/nixos/flake.nix")
        # Pinned to the installer's commit, and that source is on the computer:
        # Settings' rebuilds evaluate with no network (the repo is private).
        target.succeed("grep -q '\"repo\": *\"EntropyOS\"' /etc/nixos/flake.lock || grep -q '\"repo\":\"EntropyOS\"' /etc/nixos/flake.lock")
        target.succeed("nix --extra-experimental-features 'nix-command flakes' eval --offline --raw /etc/nixos#nixosConfigurations.entropy.config.system.build.toplevel.drvPath")
        target.succeed("grep -q firefox.desktop /home/ada/.config/mimeapps.list")
        target.succeed("test \"$(stat -c %U /home/ada/.config)\" = ada")
        target.succeed("bootctl status | grep -i systemd-boot")
        target.succeed("grep -q 'installation finished' /var/log/entropy-install.log")
        if wifi:
            conn = "/etc/NetworkManager/system-connections/Home-5G.nmconnection"
            target.succeed(f"grep -q ssid=Home-5G {conn}")
            target.fail(f"grep -q permissions= {conn}")
            target.succeed(f"test \"$(stat -c %a:%U {conn})\" = 600:root")
            target.fail("test -e /etc/NetworkManager/system-connections/Wired.nmconnection")
        if encrypted:
            target.succeed("findmnt -no SOURCE / | grep mapper/entropy-root")
        else:
            target.succeed("test \"$(findmnt -no SOURCE /)\" = \"$(readlink -f /dev/disk/by-partlabel/entropy-root)\"")
        target.shutdown()

    with subtest("erase and encrypt (first: the slowest to go wrong)"):
        install("${plan { mode = "erase"; encrypt = true; }}")
        check_target(encrypted=True)

    with subtest("erase the whole disk"):
        fresh_disk()
        # Wi-Fi joined in the live session goes to the new system.
        installer.start()
        installer.wait_for_unit("multi-user.target")
        installer.succeed(
            "mkdir -p /etc/NetworkManager/system-connections",
            "printf '[connection]\\nid=Home-5G\\ntype=wifi\\npermissions=user:nixos;\\n[wifi]\\nssid=Home-5G\\n' > /etc/NetworkManager/system-connections/Home-5G.nmconnection",
            "printf '[connection]\\nid=Wired\\ntype=ethernet\\n' > /etc/NetworkManager/system-connections/Wired.nmconnection",
        )
        # Firmware that refuses a new boot entry (some mini PCs): the install
        # goes on, and the computer starts from the fallback boot loader.
        installer.succeed("mount -o remount,ro /sys/firmware/efi/efivars")
        install("${plan { mode = "erase"; }}")
        check_target(wifi=True)

    with subtest("next to another system, which survives"):
        fresh_disk()
        installer.start()
        installer.wait_for_unit("multi-user.target")
        # A GPT disk with one 'other system' partition and free space after it.
        installer.succeed(
            "${pkgs.gptfdisk}/bin/sgdisk --zap-all /dev/vda",
            "${pkgs.gptfdisk}/bin/sgdisk -n1:0:+2G -t1:0700 -c1:windows /dev/vda",
            # As the installer does: have the kernel read the new table first.
            "${pkgs.parted}/bin/partprobe /dev/vda",
            "udevadm settle",
            "mkfs.ext4 -q -L keepme /dev/vda1",
            "udevadm settle",
            "mount /dev/vda1 /mnt && echo precious > /mnt/file && umount /mnt",
        )
        probe = installer.succeed("entropy-install-run probe")
        print(probe)
        assert '"gpt":true' in probe.replace(" ", ""), probe
        installer.shutdown()
        install("${plan { mode = "free"; }}")
        installer.start()
        installer.wait_for_unit("multi-user.target")
        installer.succeed("mount /dev/disk/by-label/keepme /mnt && grep precious /mnt/file && umount /mnt")
        installer.shutdown()
        check_target()

  '';
}
