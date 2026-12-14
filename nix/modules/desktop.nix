# The Entropy_OS desktop session: Pinnacle (main), niri (fallback), the step
# menu and the background services both sessions share.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  palette = lib.importTOML ../../theme/palette.toml;
  e = pkgs.entropy;

  # Started with either Entropy session (not with other desktops on the same
  # machine): the session launchers set ENTROPY_SESSION.
  sessionService = attrs: lib.recursiveUpdate {
    partOf = [ "graphical-session.target" ];
    after = [ "graphical-session.target" ];
    wantedBy = [ "graphical-session.target" ];
    unitConfig.ConditionEnvironment = "ENTROPY_SESSION";
    serviceConfig.Restart = "on-failure";
  } attrs;
in
{
  config = lib.mkIf config.entropy.enable {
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

    environment.systemPackages = with pkgs; [
      e.session
      e.pinnacle
      e.pinnacle-config
      e.keyboard # on-screen keyboard: step menu › Keyboard, or Mod+Ctrl+K
      xwayland-satellite # X11 apps under niri
      # The default browser. Pre-alpha: many sites still break in it.
      ladybird
      # Used by the key bindings and the step menu.
      alacritty
      brightnessctl
      fuzzel
      grim
      playerctl
      slurp
      swaylock
      wl-clipboard
      xdg-utils
    ];

    environment.sessionVariables = {
      NIXOS_OZONE_WL = "1"; # Electron/Chromium apps on Wayland
      MOZ_ENABLE_WAYLAND = "1";
      QT_QPA_PLATFORM = "wayland;xcb";
      QT_WAYLAND_DISABLE_WINDOWDECORATION = "1";
    };

    # Ladybird opens web links and HTML files.
    xdg.mime.defaultApplications = lib.mkMerge (
      map (type: { ${type} = lib.mkDefault "org.ladybird.Ladybird.desktop"; }) [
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
    hardware.graphics.enable = true;

    xdg.portal = {
      enable = true;
      extraPortals = with pkgs; [
        xdg-desktop-portal-gtk
        xdg-desktop-portal-wlr
      ];
      configPackages = [ e.pinnacle ]; # pinnacle-portals.conf
    };

    systemd.user.services = {
      entropy-wallpaper = sessionService {
        description = "Entropy_OS wallpaper";
        serviceConfig.ExecStart = "${lib.getExe pkgs.swaybg} --color '${palette.bg.void}'";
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

      entropy-idle = sessionService {
        description = "Entropy_OS idle handling (lock after 10 minutes and before sleep)";
        serviceConfig.ExecStart = lib.concatStringsSep " " [
          "${lib.getExe pkgs.swayidle} -w"
          "timeout 600 '${lib.getExe pkgs.swaylock} -f'"
          "before-sleep '${lib.getExe pkgs.swaylock} -f'"
        ];
      };

      entropy-polkit = sessionService {
        description = "Entropy_OS polkit authentication agent";
        serviceConfig.ExecStart = "${pkgs.polkit_gnome}/libexec/polkit-gnome-authentication-agent-1";
      };
    };
  };
}
