# The Entropy_OS desktop session: Pinnacle (main), niri (fallback), the step
# menu and the background services both sessions share.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  e = pkgs.entropy;
  cfg = config.entropy;

  # Desktop-entry ids of the browsers the installer offers.
  browsers = {
    ladybird = "org.ladybird.Ladybird.desktop";
    firefox = "firefox.desktop";
  };

  # Started with either Entropy session (not with other desktops on the same
  # machine): the session launchers set ENTROPY_SESSION.
  # Services that launch apps (the dock, the desktop) need the user's PATH,
  # not the bare one NixOS gives services.
  userPath = [ "/run/wrappers" "/etc/profiles/per-user/%u" "/run/current-system/sw" ];

  sessionService = attrs: lib.recursiveUpdate {
    partOf = [ "graphical-session.target" ];
    after = [ "graphical-session.target" ];
    wantedBy = [ "graphical-session.target" ];
    unitConfig.ConditionEnvironment = "ENTROPY_SESSION";
    serviceConfig.Restart = "on-failure";
  } attrs;
  udiskieConfig = pkgs.writeText "udiskie.json" (
    builtins.toJSON {
      device_config = [
        {
          is_external = false;
          automount = false;
        }
      ];
    }
  );
in
{
  options.entropy.browser.default = lib.mkOption {
    type = lib.types.enum (lib.attrNames browsers);
    default = "ladybird";
    description = ''
      The default web browser. Ladybird and Firefox are both installed either
      way; the installer sets this, and each user can change it in Settings ›
      Default apps.
    '';
  };

  options.entropy.terminal = lib.mkOption {
    type = lib.types.enum [
      "ghostty"
      "kitty"
    ];
    default = "ghostty";
    description = ''
      The desktop's terminal: Super+Return, the step menu, the login screen,
      and the window every terminal app (Settings, the killer apps) opens in.
      Kitty on the Raspberry Pi 5, whose GPU driver offers OpenGL 3.1: Kitty
      needs 3.1, Ghostty 3.3. Both speak the kitty graphics protocol (images
      and video in the terminal). Users can still pick another in Settings.
    '';
  };

  options.entropy.browser.ladybird = lib.mkOption {
    type = lib.types.bool;
    default = true;
    description = ''
      Install Ladybird (the Entropy-styled build). Off on the Raspberry Pi
      image for now: it is built from source, and no ARM build is cached.
    '';
  };

  options.entropy.desktop.motionRate = lib.mkOption {
    type = lib.types.enum [ "full" "half" ];
    default = "full";
    description = ''
      The default frame rate of live wallpapers: full (Spiral and Descent at
      20 fps, Signal at 30) or half, for half the processor time. Users
      without their own choice get this; each can change it in Settings ›
      Appearance (Frame rate), which saves it in their shell.toml.
    '';
  };

  config = lib.mkIf cfg.enable {
    # System-wide shell defaults, read when a user has no shell.toml yet (and
    # carried into theirs when Settings first saves). Only written when
    # something differs from the built-in defaults.
    environment.etc."entropy/shell.toml" = lib.mkIf (cfg.desktop.motionRate != "full") {
      text = ''
        [desktop]
        motion_rate = "${cfg.desktop.motionRate}"
      '';
    };
    environment.etc = {
      "entropy/pinnacle".source = "${e.pinnacle-config}/share/entropy/pinnacle";
      "entropy/niri/config.kdl".source = "${e.theme}/share/entropy/theme/niri/config.kdl";
    };

    # Fallback session. Also brings in the GNOME portal (screencasts) and keyring.
    programs.niri.enable = true;
    # niri's module would make plain niri the default session; ours wins.
    services.displayManager.defaultSession = "entropy";
    services.displayManager.sessionPackages = [ e.session ];

    # Pinnacle's user units (pinnacle.service, pinnacle-shutdown.target).
    systemd.packages = [ e.pinnacle ];
    systemd.user.services.pinnacle = {
      restartIfChanged = false; # restarting it would end the session
      enableDefaultPath = false; # keep the PATH imported from the login session
    };

    # Not linked into the system profile by default; Settings looks here.
    environment.pathsToLink = [
      "/share/backgrounds"
      "/share/entropy/marks" # the marks Settings › Appearance offers
    ];

    environment.systemPackages = with pkgs; [
      e.session
      e.pinnacle
      e.pinnacle-config
      e.keyboard # on-screen keyboard: step menu › Keyboard, or Mod+Ctrl+K
      e.shell # step menu, dock and Settings
      e.wallpapers # share/backgrounds/entropy
      xwayland-satellite # X11 apps under niri
      # Both browsers, whichever is the default (entropy.browser.default).
      # Ladybird is pre-alpha: many sites still break in it.
      firefox
    ]
    ++ lib.optionals cfg.browser.ladybird [
      e.ladybird # the Entropy-styled build (nix/packages/ladybird.nix)
    ]
    ++ [
      # The default terminal (entropy.terminal). It draws the marks in
      # Settings; alacritty stays as a lighter choice.
      (if config.entropy.terminal == "kitty" then kitty else ghostty)
      alacritty
      brightnessctl
      fuzzel
      grim
      playerctl
      slurp
      e.swaylock # reads /etc/swaylock/config (flake.nix overlay)
      wl-clipboard
      xdg-utils
      # Settings › Displays (layout, screen off, night light).
      wlr-randr
      wlopm
      wlsunset
    ];

    environment.sessionVariables = {
      NIXOS_OZONE_WL = "1"; # Electron/Chromium apps on Wayland
      MOZ_ENABLE_WAYLAND = "1";
      QT_QPA_PLATFORM = "wayland;xcb";
      QT_WAYLAND_DISABLE_WINDOWDECORATION = "1";
      # The terminal Pinnacle, the step menu and Settings start by default.
      ENTROPY_TERMINAL = config.entropy.terminal;
    };

    # The default browser opens web links and HTML files.
    xdg.mime.defaultApplications = lib.mkMerge (
      map (type: { ${type} = lib.mkDefault browsers.${cfg.browser.default}; }) [
        "text/html"
        "application/xhtml+xml"
        "x-scheme-handler/http"
        "x-scheme-handler/https"
      ]
    );

    security.pam.services.swaylock = { };
    security.polkit.enable = true;
    security.rtkit.enable = true;
    services.pipewire = {
      enable = true;
      alsa.enable = true;
      pulse.enable = true;
      wireplumber.enable = true;
    };
    networking.networkmanager.enable = lib.mkDefault true;
    # /Games: one folder for games that every user can install into. Wine
    # and Proton show the root of the filesystem as Z:, so this is Z:\Games
    # in every prefix, where people expect to put games (and where an
    # installer otherwise fails: only root may create folders in /). The
    # default ACL keeps whatever anyone installs writable by all users.
    systemd.tmpfiles.settings."10-entropy-games"."/Games" = {
      d = {
        mode = "2775";
        user = "root";
        group = "users";
      };
      "A+".argument = "group:users:rwx,default:group:users:rwx,default:mask::rwx";
    };
    # Wi-Fi through iwd, as SteamOS does: some adapters stay "unavailable"
    # under wpa_supplicant and work under iwd.
    networking.networkmanager.wifi.backend = lib.mkDefault "iwd";
    hardware.graphics.enable = true;

    # Waking from sleep with a controller: USB devices may only wake the
    # computer if allowed, and Linux allows keyboards but not controllers.
    # Allow every connected controller (and its USB hubs, and the dongle of a
    # wireless one) and the Bluetooth adapter, for controllers on Bluetooth
    # (if the adapter can wake the computer at all).
    services.udev.extraRules =
      let
        wake = pkgs.writeShellScript "entropy-usb-wakeup" ''
          p=$1
          while [ "$p" != /sys ] && [ "$p" != / ] && [ -n "$p" ]; do
            if [ -f "$p/idVendor" ] && [ -w "$p/power/wakeup" ]; then
              echo enabled > "$p/power/wakeup"
            fi
            p=''${p%/*}
          done
        '';
      in
      ''
        ACTION=="add", SUBSYSTEM=="input", ENV{ID_INPUT_JOYSTICK}=="1", RUN+="${wake} %S%p"
        ACTION=="add", SUBSYSTEM=="bluetooth", ENV{DEVTYPE}=="host", RUN+="${wake} %S%p"
      '';
    # USB drives and SD cards mount on their own, as on a Steam Deck: udisks2
    # does the mounting (at /run/media/<user>/<label>) and udiskie, in the
    # session, asks it to whenever one is plugged in. Polkit lets whoever is
    # at the computer mount, unmount and eject removable drives without a
    # password (udisks2's own defaults).
    services.udisks2.enable = true;
    # Build icon-theme.cache for each icon theme. NixOS only does this by
    # default with X11; without the caches every GTK4 app (Ghostty most of
    # all) stats each icon file on start, and Ghostty took 30-50 s to open.
    gtk.iconCache.enable = true;

    xdg.portal = {
      enable = true;
      extraPortals = with pkgs; [
        xdg-desktop-portal-gtk
        xdg-desktop-portal-wlr
      ];
      configPackages = [ e.pinnacle ]; # pinnacle-portals.conf
    };

    systemd.user.services = {
      entropy-dock = sessionService {
        description = "Entropy_OS dock";
        serviceConfig.ExecStart = lib.getExe' e.shell "entropy-dock";
        path = userPath;
      };

      # Step-menu columns torn off into panels ([[menu.panels]] in
      # shell.toml), back where they were left at the last logout.
      entropy-menu-panels = sessionService {
        description = "Entropy_OS torn-off menu panels";
        serviceConfig = {
          Type = "oneshot";
          RemainAfterExit = true;
          ExecStart = "${lib.getExe' e.shell "entropy-stepmenu"} --restore-panels";
        };
        path = userPath;
      };

      # The background; right-clicking it opens the step menu.
      entropy-desktop = sessionService {
        description = "Entropy_OS desktop background";
        serviceConfig.ExecStart = lib.getExe' e.shell "entropy-desktop";
        path = userPath;
      };

      # Controller shortcuts (Settings › Controller): Guide + a button.
      # Steps aside while play_killer is open.
      entropy-pad = sessionService {
        description = "Entropy_OS controller shortcuts";
        serviceConfig = {
          ExecStart = lib.getExe' e.shell "entropy-pad";
          Restart = "on-failure";
          RestartSec = 5;
        };
        path = userPath;
      };

      # The on-screen keyboard's corner button, if Settings › Keyboard & mouse
      # turns it on ([keyboard] button); otherwise this exits at once.
      entropy-keyboard-button = sessionService {
        description = "Entropy_OS on-screen keyboard button";
        serviceConfig.ExecStart = "${lib.getExe e.keyboard} --sync";
      };

      entropy-notifications = sessionService {
        description = "Entropy_OS notifications (mako)";
        serviceConfig = {
          Type = "dbus";
          BusName = "org.freedesktop.Notifications";
          ExecReload = "${pkgs.mako}/bin/makoctl reload";
        };
        # The user's own ~/.config/mako/config wins if it exists.
        script = ''
          c="''${XDG_CONFIG_HOME:-$HOME/.config}/mako/config"
          [ -f "$c" ] || c=/etc/entropy/theme/mako/config
          exec ${pkgs.mako}/bin/mako --config "$c"
        '';
      };

      # Lock, screen off and sleep after the times set in Settings › Power
      # (entropy-settings --idle-args; ^S there restarts this).
      entropy-idle = sessionService {
        description = "Entropy_OS idle handling (lock, screen off, sleep)";
        path = userPath ++ [ pkgs.swayidle e.swaylock pkgs.wlopm ];
        script = ''
          args=$(${lib.getExe' e.shell "entropy-settings"} --idle-args)
          eval "exec swayidle -w $args"
        '';
      };

      # Settings › Displays › Night light; exits at once when it's off.
      entropy-night-light = sessionService {
        description = "Entropy_OS night light (wlsunset)";
        path = [ pkgs.wlsunset ];
        serviceConfig.ExecStart = "${lib.getExe' e.shell "entropy-settings"} --night-light";
      };

      # The display layout kept in Settings › Displays, at each login.
      entropy-displays = sessionService {
        description = "Entropy_OS display layout";
        path = [ pkgs.wlr-randr ];
        serviceConfig = {
          Type = "oneshot";
          Restart = lib.mkForce "no";
          ExecStart = "${lib.getExe' e.shell "entropy-settings"} --apply-displays";
        };
      };

      # Mount removable drives when they're plugged in, with a notification.
      # Internal disks (another system's partitions, say) are left alone, and
      # locked (encrypted) drives aren't unlocked without asking.
      entropy-automount = sessionService {
        description = "Entropy_OS automount for USB drives and SD cards (udiskie)";
        serviceConfig.ExecStart = lib.concatStringsSep " " [
          (lib.getExe pkgs.udiskie)
          "--config ${udiskieConfig}"
          "--automount --notify --no-tray --no-file-manager --no-terminal --no-password-prompt"
        ];
      };

      entropy-polkit = sessionService {
        description = "Entropy_OS polkit authentication agent";
        serviceConfig.ExecStart = "${pkgs.polkit_gnome}/libexec/polkit-gnome-authentication-agent-1";
      };
    };
  };
}
