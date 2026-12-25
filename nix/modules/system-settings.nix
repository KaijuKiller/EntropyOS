# Choices Settings makes for the whole computer, not one user: Bluetooth,
# the lid and power button, automatic login, the login screen's user list.
#
# They live in /etc/nixos/entropy.json, which the installed system's flake
# reads:
#
#   entropy.system.settings = builtins.fromJSON (builtins.readFile ./entropy.json);
#
# (the flake template does this: `nix flake init -t <entropy>`). Settings
# changes the file through `entropy-system`, a small root helper started with
# pkexec, so the admin password is asked for, and the helper rebuilds the
# system. The helper also rolls back to older system versions and manages
# users.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.entropy.system;
  s = cfg.settings;
  get = name: default: s.${name} or default;

  # Settings › Network › Extra firmware: firmware Entropy_OS can't ship (its
  # makers don't allow passing it on), so the computer downloads it from them
  # when it rebuilds. The flake's module allows these packages' licences.
  extraFirmware = {
    broadcom-bt = [ pkgs.broadcom-bt-firmware ];
    b43 = [
      pkgs.b43Firmware_5_1_138
      pkgs.b43Firmware_6_30_163_46
    ];
  };

  helper = pkgs.writeShellApplication {
    name = "entropy-system";
    runtimeInputs = with pkgs; [
      coreutils
      gnugrep
      jq
      nix
      shadow
      util-linux
    ];
    # Its own PATH: pkexec starts it with an empty environment.
    text = ''
      flake=${lib.escapeShellArg cfg.flake}
      json="$flake/entropy.json"
      profile=/nix/var/nix/profiles/system
      export PATH="$PATH:/run/current-system/sw/bin:/run/wrappers/bin"

      die() { echo "$*" >&2; exit 1; }

      # The user who asked, for the checks on users (pkexec sets PKEXEC_UID).
      caller=""
      if [ -n "''${PKEXEC_UID:-}" ]; then caller=$(id -nu "$PKEXEC_UID"); fi

      need_flake() {
        [ -f "$flake/flake.nix" ] || die "This computer can't be changed from Settings: $flake has no flake.nix. A live session can't install anything; install Entropy_OS first."
        grep -q 'entropy.json' "$flake/flake.nix" || die "$flake/flake.nix doesn't read entropy.json, so Settings can't change it. Add: entropy.system.settings = builtins.fromJSON (builtins.readFile ./entropy.json);"
      }

      rebuild() {
        echo "Rebuilding the system. This can take a few minutes."
        ${cfg.rebuildCommand}
      }

      start_bluetooth() {
        rfkill unblock bluetooth 2>/dev/null || true
        systemctl start bluetooth.service || die "The Bluetooth service didn't start: see journalctl -u bluetooth."
      }

      valid_user() { [[ "$1" =~ ^[a-z_][a-z0-9_-]{0,31}$ ]] || die "Not a valid user name: $1"; }
      real_user() { valid_user "$1"; id -u "$1" >/dev/null 2>&1 || die "No user called $1."; [ "$(id -u "$1")" -ge 1000 ] || die "$1 is a system account."; }

      cmd="''${1:-}"
      shift || true
      case "$cmd" in
        set)
          # set KEY VALUE: VALUE is JSON (true, "suspend", ...).
          key="''${1:-}"; value="''${2:-}"
          case "$key" in
            bluetooth|flatpak|userMenu) [[ "$value" == true || "$value" == false ]] || die "$key takes true or false." ;;
            lid|lidPlugged) [[ "$value" =~ ^\"(suspend|hibernate|poweroff|lock|ignore)\"$ ]] || die "Not a lid action: $value" ;;
            powerKey) [[ "$value" =~ ^\"(suspend|hibernate|poweroff|ignore)\"$ ]] || die "Not a power button action: $value" ;;
            swap) [[ "$value" =~ ^(\"auto\"|\"none\"|[1-9]|[1-5][0-9]|6[0-4])$ ]] || die "swap takes \"auto\", \"none\" or 1 to 64 (GB)." ;;
            firmware)
              jq -e 'type == "array" and all(.[]; . == "broadcom-bt" or . == "b43")' >/dev/null 2>&1 <<<"$value" \
                || die "firmware takes a list of: \"broadcom-bt\", \"b43\"." ;;
            autoLogin)
              [[ "$value" == '""' ]] || { u=$(jq -r . <<<"$value"); real_user "$u"; } ;;
            *) die "Unknown setting: $key" ;;
          esac
          need_flake
          [ -f "$json" ] || echo '{}' > "$json"
          cp "$json" "$json.old"
          jq --arg k "$key" --argjson v "$value" '.[$k] = $v' "$json.old" > "$json.new"
          mv "$json.new" "$json"
          if ! rebuild; then
            mv "$json.old" "$json"
            die "The rebuild failed; nothing was changed."
          fi
          rm -f "$json.old"
          # A rebuild adds the Bluetooth service but doesn't start it (it's
          # started when an adapter appears, which happened at boot).
          if [ "$key" = bluetooth ] && [ "$value" = true ]; then start_bluetooth; fi
          echo "Done."
          ;;
        bluetooth-start)
          start_bluetooth
          echo "Done."
          ;;
        rollback|boot)
          # rollback N: switch to system version N now; boot N: from the next start.
          n="''${1:-}"
          [[ "$n" =~ ^[0-9]+$ ]] && [ -e "$profile-$n-link" ] || die "There is no system version $n."
          nix-env -p "$profile" --switch-generation "$n"
          if [ "$cmd" = rollback ]; then
            "$profile/bin/switch-to-configuration" switch
          else
            "$profile/bin/switch-to-configuration" boot
          fi
          echo "Done."
          ;;
        keep)
          # keep N: delete all but the newest N system versions.
          n="''${1:-}"
          [[ "$n" =~ ^[0-9]+$ ]] && [ "$n" -ge 2 ] || die "Keep at least 2 versions."
          nix-env -p "$profile" --delete-generations "+$n"
          "$profile/bin/switch-to-configuration" boot
          echo "Done."
          ;;
        update)
          need_flake
          nix --extra-experimental-features 'nix-command flakes' flake update --flake "$flake"
          rebuild
          # The new system knows its own commit now.
          rm -f /var/lib/entropy/update-available
          echo "Done."
          ;;
        useradd)
          # useradd NAME "FULL NAME" admin|standard; the password comes on stdin.
          name="''${1:-}"; full="''${2:-}"; kind="''${3:-standard}"
          valid_user "$name"
          ! id -u "$name" >/dev/null 2>&1 || die "There is already a user called $name."
          [[ "$full" != *:* ]] || die "A name can't contain ':'."
          IFS= read -r password || true
          [ -n "$password" ] || die "A password is needed."
          groups=(-G "users,networkmanager,video,audio")
          [ "$kind" = admin ] && groups=(-G "users,wheel,networkmanager,video,audio")
          useradd -m -c "$full" "''${groups[@]}" "$name"
          printf '%s:%s\n' "$name" "$password" | chpasswd
          echo "Added $name."
          ;;
        userdel)
          name="''${1:-}"
          real_user "$name"
          [ "$name" != "$caller" ] || die "You can't remove yourself."
          userdel -r "$name" 2>&1 || true
          id -u "$name" >/dev/null 2>&1 && die "Could not remove $name (users set in the system configuration stay)."
          echo "Removed $name."
          ;;
        usertype)
          name="''${1:-}"; kind="''${2:-}"
          real_user "$name"
          case "$kind" in
            admin) gpasswd -a "$name" wheel >/dev/null ;;
            standard)
              [ "$name" != "$caller" ] || die "You can't take away your own admin rights."
              gpasswd -d "$name" wheel >/dev/null ;;
            *) die "Type is admin or standard." ;;
          esac
          echo "Done."
          ;;
        fullname)
          name="''${1:-}"; full="''${2:-}"
          real_user "$name"
          [[ "$full" != *:* ]] || die "A name can't contain ':'."
          usermod -c "$full" "$name"
          echo "Done."
          ;;
        *)
          die "usage: entropy-system set KEY JSON | rollback N | boot N | keep N | update | useradd NAME FULL TYPE | userdel NAME | usertype NAME TYPE | fullname NAME FULL"
          ;;
      esac
    '';
  };

  # pkexec asks for the admin password once, then keeps it for a few minutes.
  policy = pkgs.writeTextDir "share/polkit-1/actions/org.entropyos.system.policy" ''
    <?xml version="1.0" encoding="UTF-8"?>
    <!DOCTYPE policyconfig PUBLIC "-//freedesktop//DTD PolicyKit Policy Configuration 1.0//EN"
     "http://www.freedesktop.org/standards/PolicyKit/1/policyconfig.dtd">
    <policyconfig>
      <vendor>Entropy_OS</vendor>
      <action id="org.entropyos.system">
        <description>Change the system from Settings</description>
        <message>Settings needs the admin password to change this computer</message>
        <defaults>
          <allow_any>auth_admin</allow_any>
          <allow_inactive>auth_admin</allow_inactive>
          <allow_active>auth_admin_keep</allow_active>
        </defaults>
        <annotate key="org.freedesktop.policykit.exec.path">${lib.getExe helper}</annotate>
      </action>
    </policyconfig>
  '';
in
{
  options.entropy.system = {
    settings = lib.mkOption {
      type = lib.types.attrsOf lib.types.anything;
      default = { };
      example = lib.literalExpression "builtins.fromJSON (builtins.readFile ./entropy.json)";
      description = ''
        Computer-wide choices made in Settings, normally read from
        /etc/nixos/entropy.json. Keys: bluetooth (bool), flatpak (bool), lid, lidPlugged and
        powerKey (logind actions), autoLogin (a user name, or ""), userMenu
        (bool: list users on the login screen), swap ("auto": compressed RAM;
        "none"; or a number: a swap file of that many GB on disk as well,
        which Wine and Proton programs see as their page file), firmware (a
        list of "broadcom-bt" and "b43": firmware downloaded from its makers,
        since Entropy_OS may not ship it).
      '';
    };
    flake = lib.mkOption {
      type = lib.types.str;
      default = "/etc/nixos";
      description = "The installed system's flake, which Settings changes and rebuilds.";
    };
    rebuildCommand = lib.mkOption {
      type = lib.types.str;
      default = "nixos-rebuild switch --flake ${cfg.flake}";
      defaultText = lib.literalExpression ''"nixos-rebuild switch --flake ''${config.entropy.system.flake}"'';
      description = "How the helper rebuilds the system after a change.";
    };
    helper = lib.mkOption {
      type = lib.types.package;
      default = helper;
      readOnly = true;
      internal = true;
    };
  };

  config = lib.mkIf config.entropy.enable {
    environment.systemPackages = [
      helper
      policy
    ];

    # Bluetooth stays off and uninstalled until Settings › Bluetooth installs it.
    hardware.bluetooth.enable = get "bluetooth" false;

    # Flatpak likewise, until an app (app_killer) asks for it: the service and
    # Flathub for everyone.
    services.flatpak.enable = get "flatpak" false;
    systemd.services.entropy-flathub = lib.mkIf (get "flatpak" false) {
      description = "Add the Flathub remote";
      wantedBy = [ "multi-user.target" ];
      wants = [ "network-online.target" ];
      after = [ "network-online.target" ];
      path = [ config.services.flatpak.package ];
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        Restart = "on-failure";
        RestartSec = 30;
      };
      script = "flatpak remote-add --system --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo";
    };

    services.logind.settings.Login = {
      HandleLidSwitch = get "lid" "suspend";
      HandleLidSwitchExternalPower = get "lidPlugged" (get "lid" "suspend");
      HandlePowerKey = get "powerKey" "poweroff";
    };

    services.greetd.settings.initial_session = lib.mkIf ((get "autoLogin" "") != "") {
      user = get "autoLogin" "";
      command = "/run/current-system/sw/bin/entropy-session";
    };

    hardware.firmware = lib.concatMap (id: extraFirmware.${id} or [ ]) (get "firmware" [ ]);

    # Settings › Memory: virtual memory (the page file Wine and Proton
    # programs see is RAM + swap).
    zramSwap.enable = lib.mkIf (get "swap" "auto" == "none") false;
    swapDevices = lib.mkIf (builtins.isInt (get "swap" "auto") && get "swap" "auto" > 0) [
      {
        device = "/var/lib/swapfile";
        size = get "swap" "auto" * 1024;
      }
    ];

    # Settings › Power: battery and power modes.
    services.upower.enable = lib.mkDefault true;
    services.power-profiles-daemon.enable = lib.mkDefault true;

    # Settings › Network: whoever is at the computer can connect to networks
    # without the admin password, as on other desktops.
    # Settings asks for the admin password through pkexec, whose setuid
    # wrapper NixOS leaves out unless a desktop asks for it.
    security.polkit.enablePkexecWrapper = true;
    security.polkit.extraConfig = ''
      polkit.addRule(function (action, subject) {
        if (action.id.indexOf("org.freedesktop.NetworkManager.") == 0 &&
            subject.local && subject.active) {
          return polkit.Result.YES;
        }
      });
    '';
  };
}
