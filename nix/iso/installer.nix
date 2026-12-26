# The Entropy_OS installer on the live USB: `entropy-install` (a terminal app
# in the Settings style, first in the dock and in Favorites) and its root
# helper `entropy-install-run`, which partitions, copies the ready-made
# system and sets up the first user. Nothing is built or downloaded: the
# installed systems (plain and encrypted) are on the USB already.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.entropy.installer;
  template = ../../templates/system;
  # The template's configuration.nix, with any extra options added.
  configuration = pkgs.writeText "configuration.nix" (
    builtins.replaceStrings
      [ "  system.stateVersion" ]
      [ (lib.optionalString (cfg.configuration != "") "  ${cfg.configuration}\n\n" + "  system.stateVersion") ]
      (builtins.readFile "${template}/configuration.nix")
  );

  run = pkgs.writeShellApplication {
    name = "entropy-install-run";
    runtimeInputs = with pkgs; [
      coreutils
      util-linux
      gptfdisk
      dosfstools
      e2fsprogs
      cryptsetup
      parted
      jq
      gnugrep
      gnused
      systemd
      nixos-install-tools
      nix
    ];
    text = ''
      export PATH="$PATH:/run/current-system/sw/bin"
      # Everything the commands say goes to a log, for when something fails
      # (the installer's screen shows only the STEP and ERROR lines).
      log=/tmp/entropy-install.log
      exec 2>>"$log"
      die() { echo "ERROR $* (details: $log)"; echo "$*" >&2; exit 1; }
      # Anything else that fails, in functions too (-E): say what, for the
      # installer's screen.
      set -E
      trap 'echo "ERROR This failed: $BASH_COMMAND (details: $log)"' ERR
      step() { echo "STEP $1 $2"; }
      part() { echo "/dev/disk/by-partlabel/$1"; }

      # The disk the live system started from (never offered).
      boot_disk() {
        local src
        src=$(findmnt -no SOURCE /iso 2>/dev/null || true)
        [ -n "$src" ] || src=$(blkid -L ENTROPY_OS 2>/dev/null || true)
        [ -n "$src" ] && lsblk -no PKNAME "$src" 2>/dev/null | head -1
      }

      probe() {
        local boot ss
        boot=$(boot_disk || true)
        lsblk -J -b -o PATH,NAME,SIZE,MODEL,TYPE,RM,TRAN,PTTYPE,FSTYPE,PARTLABEL |
          jq -c '.blockdevices[] | select(.type == "disk" and .size > 0 and (.name | test("^(loop|zram|sr|ram)") | not))' |
          while IFS= read -r d; do
            dev=$(jq -r .path <<<"$d")
            ss=$(blockdev --getss "$dev" 2>/dev/null || echo 512)
            free=$(sfdisk -F "$dev" 2>/dev/null |
              awk -v ss="$ss" '$1 ~ /^[0-9]+$/ && $3 ~ /^[0-9]+$/ { if ($3 * ss > m) m = $3 * ss } END { print m + 0 }')
            jq -c --arg boot "$boot" --argjson free "$free" '{
              path, size, model: ((.model // "") | gsub("^ +| +$"; "")), tran: (.tran // ""),
              removable: (.rm == true or .rm == "1"),
              boot_medium: (.name == $boot),
              gpt: (.pttype == "gpt"),
              parts: ((.children // []) | length),
              os: (if any(.children[]?; .fstype == "ntfs" or .fstype == "BitLocker") then "Windows"
                   elif any(.children[]?; (.partlabel // "") | startswith("entropy-")) then "Entropy_OS"
                   elif any(.children[]?; .fstype == "ext4" or .fstype == "btrfs" or .fstype == "xfs" or .fstype == "crypto_LUKS") then "Linux"
                   elif ((.children // []) | length) > 0 then "other"
                   else "" end),
              free: $free
            }' <<<"$d"
          done | jq -s .
      }

      install() {
        local plan disk mode encrypt user full tz browser system
        plan=$(cat)
        get() { jq -r --arg k "$1" '.[$k] // empty' <<<"$plan"; }
        disk=$(get disk); mode=$(get mode)
        # true or false, never empty (// would drop false): it goes into Nix.
        if [ "$(jq -r '.encrypt == true' <<<"$plan")" = true ]; then encrypt=true; else encrypt=false; fi
        user=$(get user); full=$(get fullname); tz=$(get timezone); browser=$(get browser)

        step 1 "Checking"
        [ -d /sys/firmware/efi ] || die "This computer started the USB in legacy (BIOS) mode. Entropy_OS installs for UEFI: restart and pick the USB's UEFI entry."
        [ -b "$disk" ] || die "No disk $disk."
        [ "$(lsblk -no TYPE "$disk" | head -1)" = disk ] || die "$disk is not a whole disk."
        [ "$(basename "$disk")" != "$(boot_disk || true)" ] || die "$disk is the USB Entropy_OS is running from."
        [[ "$user" =~ ^[a-z_][a-z0-9_-]{0,31}$ ]] || die "Not a valid user name: $user"
        case "$user" in root|nixos|nobody|greeter) die "$user is taken by the system." ;; esac
        [[ "$full" != *:* ]] || die "A name can't contain ':'."
        [ -z "$tz" ] || [ -e "/etc/zoneinfo/$tz" ] || die "Unknown time zone: $tz"
        [ -n "$(get password)" ] || die "A password is needed."
        if [ "$encrypt" = true ]; then
          system=${cfg.systems.encrypted}
          [ -n "$(get passphrase)" ] || die "An encryption password is needed."
        else
          system=${cfg.systems.plain}
        fi
        # Partitions are found by name, so no other disk may have ours.
        for p in entropy-boot entropy-root entropy-crypt; do
          if [ -e "$(part $p)" ]; then
            other=$(lsblk -no PKNAME "$(readlink -f "$(part $p)")")
            if [ "$mode" != erase ] || [ "/dev/$other" != "$disk" ]; then
              die "/dev/$other already has an Entropy_OS install (partition $p). Erase that disk, or remove its Entropy_OS partitions, first."
            fi
          fi
        done
        if mountpoint -q /mnt; then umount -R /mnt; fi
        if [ -e /dev/mapper/entropy-root ]; then cryptsetup close entropy-root; fi

        step 2 "Making partitions"
        rootname=entropy-root; roottype=8304
        if [ "$encrypt" = true ]; then rootname=entropy-crypt; roottype=8309; fi
        case "$mode" in
          erase)
            # Anything of the disk's still mounted (swap, an automount) goes first.
            lsblk -nro PATH "$disk" | tail -n +2 | while read -r p; do
              umount "$p" 2>/dev/null || true; swapoff "$p" 2>/dev/null || true
            done
            wipefs -a -q "$disk"* 2>/dev/null || true
            sgdisk --zap-all "$disk" >/dev/null
            sgdisk -n1:0:+1G -t1:ef00 -c1:entropy-boot \
              -n2:0:0 -t2:$roottype -c2:$rootname "$disk"
            ;;
          free)
            [ "$(lsblk -dno PTTYPE "$disk")" = gpt ] || die "$disk has no GPT partition table; Entropy_OS can only go next to other systems on GPT disks."
            sgdisk -n0:0:+1G -t0:ef00 -c0:entropy-boot "$disk"
            sgdisk -n0:0:0 -t0:$roottype -c0:$rootname "$disk"
            ;;
          *) die "Unknown mode: $mode" ;;
        esac
        partprobe "$disk" 2>/dev/null || true
        udevadm settle
        for _ in $(seq 20); do
          [ -e "$(part entropy-boot)" ] && [ -e "$(part $rootname)" ] && break
          sleep 0.5; udevadm settle
        done
        [ -e "$(part $rootname)" ] || die "The new partitions did not appear."

        step 3 "Formatting"
        # Free space can still hold old filesystems' signatures, which mkfs
        # doesn't all clear and mount would then guess from.
        wipefs -a -q "$(part entropy-boot)" "$(part $rootname)"
        mkfs.fat -F 32 -n ENTROPY "$(part entropy-boot)" >/dev/null
        root=$(part entropy-root)
        if [ "$encrypt" = true ]; then
          get passphrase | tr -d '\n' | cryptsetup luksFormat --type luks2 --batch-mode --key-file=- "$(part entropy-crypt)"
          get passphrase | tr -d '\n' | cryptsetup open --key-file=- "$(part entropy-crypt)" entropy-root
          root=/dev/mapper/entropy-root
        fi
        mkfs.ext4 -q -F -L entropy "$root"
        mkdir -p /mnt
        mount -t ext4 "$root" /mnt
        mkdir -p /mnt/boot
        mount -t vfat -o fmask=0077,dmask=0077 "$(part entropy-boot)" /mnt/boot

        step 4 "Copying Entropy_OS"
        # A few paths at a time: USB sticks are slow at many small reads.
        echo "--- install to $disk ($mode, encrypted: $encrypt) $(date)" >&2
        nixos-install --system "$system" --root /mnt --no-root-passwd --no-channel-copy \
          --option max-substitution-jobs 4 2>&1 | tee -a "$log"
        # The computer starts only if the boot loader and its entries are there.
        [ -f /mnt/boot/EFI/BOOT/BOOTX64.EFI ] || die "The boot loader wasn't put on $disk."
        entries=(/mnt/boot/loader/entries/nixos-*.conf)
        [ -f "''${entries[0]}" ] || die "The boot loader has no Entropy_OS entry on $disk."

        step 5 "Setting up $user"
        mkdir -p /mnt/etc/nixos
        cp ${template}/flake.nix /mnt/etc/nixos/flake.nix
        ${lib.optionalString (config.entropy.flakeLock != null) ''
          # Pinned to this USB stick's commit, whose source is on the new
          # system: rebuilding from Settings needs nothing from GitHub.
          cp ${pkgs.writeText "flake.lock" config.entropy.flakeLock} /mnt/etc/nixos/flake.lock
        ''}        cp ${template}/entropy.json /mnt/etc/nixos/entropy.json
        sed "s/encrypted = false;/encrypted = $encrypt;/" ${template}/hardware-configuration.nix \
          > /mnt/etc/nixos/hardware-configuration.nix
        cp ${configuration} /mnt/etc/nixos/configuration.nix
        chmod 644 /mnt/etc/nixos/*
        nixos-enter --root /mnt -- useradd -m -c "$full" -G users,wheel,networkmanager,video,audio "$user" >/dev/null
        printf '%s:%s\n' "$user" "$(get password)" | nixos-enter --root /mnt -- chpasswd >/dev/null
        if [ -n "$tz" ]; then ln -sfn "/etc/zoneinfo/$tz" /mnt/etc/localtime; fi
        home=/mnt/home/$user
        if [ "$browser" = firefox ]; then
          mkdir -p "$home/.config"
          {
            echo "[Default Applications]"
            for t in text/html application/xhtml+xml x-scheme-handler/http x-scheme-handler/https; do
              echo "$t=firefox.desktop"
            done
          } > "$home/.config/mimeapps.list"
          chown -R --reference="$home" "$home/.config"
        fi

        # Wi-Fi joined in the live session (the installer's Network step):
        # the new system joins it too. Only Wi-Fi, open to every user.
        nmdir=/etc/NetworkManager/system-connections
        if [ -d "$nmdir" ]; then
          for f in "$nmdir"/*.nmconnection; do
            if ! { [ -f "$f" ] && grep -q '^type=wifi' "$f"; }; then continue; fi
            # (`command`: this script's own install function would shadow it.)
            command install -D -m 600 -o root -g root /dev/null "/mnt$nmdir/$(basename "$f")"
            grep -v '^permissions=' "$f" > "/mnt$nmdir/$(basename "$f")"
          done
        fi

        step 6 "Finishing"
        mkdir -p /mnt/var/log
        cp "$log" /mnt/var/log/entropy-install.log || true
        sync
        # Something still using /mnt mustn't fail a finished install.
        umount -R /mnt || umount -R -l /mnt
        if [ "$encrypt" = true ]; then cryptsetup close entropy-root; fi
        echo "DONE"
      }

      case "''${1:-}" in
        probe) probe ;;
        install) install ;;
        *) echo "usage: entropy-install-run probe | install  (plan as JSON on stdin)" >&2; exit 2 ;;
      esac
    '';
  };

  desktopItem = pkgs.makeDesktopItem {
    name = "entropy-install";
    desktopName = "Install Entropy_OS";
    genericName = "Installer";
    comment = "Put Entropy_OS on this computer";
    exec = "entropy-install";
    icon = "system-software-install";
    terminal = true;
    categories = [ "System" ];
  };
in
{
  options.entropy.installer = {
    systems = {
      plain = lib.mkOption {
        type = lib.types.package;
        description = "The installed system (toplevel) for an unencrypted disk.";
      };
      encrypted = lib.mkOption {
        type = lib.types.package;
        description = "The installed system (toplevel) for an encrypted disk.";
      };
    };
    configuration = lib.mkOption {
      type = lib.types.str;
      default = "";
      description = "Nix text for the installed configuration.nix (extra options; none by default).";
    };
  };

  config = {
    environment.systemPackages = [
      run
      desktopItem
    ];
    # On the USB, so installing needs no network and builds nothing.
    isoImage.storeContents = [
      cfg.systems.plain
      cfg.systems.encrypted
    ];
    # The installer is the first thing in the dock and in Favorites.
    environment.etc."entropy/shell.toml".text = ''
      [favorites]
      apps = ["entropy-install.desktop"]

      [dock]
      blocks = ["entropy-install.desktop", "terminal", "browser", "files"]
    '';
  };
}
