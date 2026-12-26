# Knowing when Entropy_OS has an update. Each system records the Entropy_OS
# commit it was built from (/etc/entropy/revision); once a day a timer asks
# the GitHub repo for its newest commit. When they differ it leaves
# /var/lib/entropy/update-available, which puts a red mark on the dock's
# clock and a line in Settings › Backups & updates. Updating is Settings ›
# Update now, or `entropy-update` in a terminal.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.entropy.updates;
  flag = "/var/lib/entropy/update-available";

  check = pkgs.writeShellApplication {
    name = "entropy-update-check";
    runtimeInputs = with pkgs; [
      coreutils
      git
      gnugrep
    ];
    text = ''
      have=$(cat /etc/entropy/revision 2>/dev/null || true)
      # Only systems built from a known commit and installed with the
      # Entropy flake can update.
      [[ "$have" =~ ^[0-9a-f]{40}$ ]] || exit 0
      grep -q entropy.json ${config.entropy.system.flake}/flake.nix 2>/dev/null || exit 0
      # Offline, or the repo is private: say nothing.
      newest=$(timeout 60 git ls-remote ${lib.escapeShellArg cfg.repo} "refs/heads/${cfg.branch}" 2>/dev/null | cut -f1) || exit 0
      [[ "$newest" =~ ^[0-9a-f]{40}$ ]] || exit 0
      mkdir -p "$(dirname ${flag})"
      if [ "$newest" != "$have" ]; then
        echo "$newest" > ${flag}
        echo "An update is waiting: $newest"
      else
        rm -f ${flag}
        echo "Up to date."
      fi
    '';
  };

  update = pkgs.writeShellApplication {
    name = "entropy-update";
    text = ''
      case "''${1:-}" in
        --check)
          ${lib.getExe check}
          ;;
        "")
          echo "Updating Entropy_OS (the admin password is asked for)."
          /run/wrappers/bin/pkexec ${lib.getExe config.entropy.system.helper} update
          ;;
        *)
          echo "usage: entropy-update [--check]" >&2
          exit 2
          ;;
      esac
    '';
  };
in
{
  options.entropy.version = lib.mkOption {
    type = lib.types.str;
    default = lib.fileContents ../../VERSION;
    readOnly = true;
    description = "The Entropy_OS release this system comes from (VERSION in the repo).";
  };

  options.entropy.updates = {
    revision = lib.mkOption {
      type = lib.types.str;
      default = "unknown";
      description = "The Entropy_OS commit this system was built from (set by the flake).";
    };
    repo = lib.mkOption {
      type = lib.types.str;
      default = "https://github.com/KaijuKiller/EntropyOS";
      description = "Where updates come from.";
    };
    branch = lib.mkOption {
      type = lib.types.str;
      default = "nixos-port";
      description = "The branch the installed flake follows.";
    };
  };

  config = lib.mkIf config.entropy.enable {
    environment.etc."entropy/revision".text = cfg.revision;
    environment.etc."entropy/version".text = config.entropy.version + "\n";
    environment.systemPackages = [ update ];

    systemd.services.entropy-update-check = {
      description = "Check for an Entropy_OS update";
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];
      serviceConfig = {
        Type = "oneshot";
        ExecStart = lib.getExe check;
      };
    };
    systemd.timers.entropy-update-check = {
      wantedBy = [ "timers.target" ];
      timerConfig = {
        OnBootSec = "10min";
        OnUnitActiveSec = "1d";
        Persistent = true;
        RandomizedDelaySec = "30min";
      };
    };
    systemd.tmpfiles.rules = [ "d /var/lib/entropy 0755 root root -" ];
  };
}
