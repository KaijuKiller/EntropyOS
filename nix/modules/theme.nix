# The Entropy_OS look, system-wide: fonts, GTK, Qt, icons, cursor, console
# colors and the palette-generated app configs.
#
# Everything comes from theme/palette.toml, either through the generated files
# in pkgs.entropy.theme or read directly here.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  palette = lib.importTOML ../../theme/palette.toml;
  ui = palette.ui;
  theme = "${pkgs.entropy.theme}/share/entropy/theme";
  noHash = lib.removePrefix "#";
in
{
  config = lib.mkIf config.entropy.enable {
    fonts = {
      packages = with pkgs; [
        # Only the families the desktop uses; Noto covers other scripts.
        (ibm-plex.override {
          families = [
            "sans"
            "sans-condensed"
            "serif"
            "mono"
          ];
        })
        noto-fonts
        noto-fonts-color-emoji
        terminus_font_ttf # the login screen and the on-screen keyboard
      ];
      fontconfig.defaultFonts = {
        sansSerif = [ ui.font_ui ];
        monospace = [ ui.font_mono ];
        emoji = [ "Noto Color Emoji" ];
      };
    };

    environment.systemPackages = with pkgs; [
      entropy.theme
      adw-gtk3
      adwaita-icon-theme
      entropy.cursor-theme
      entropy.icon-theme # falls back to Papirus-Dark, kept below
      # Apps that ignore XCURSOR_THEME look up the "default" theme.
      (writeTextDir "share/icons/default/index.theme" ''
        [Icon Theme]
        Inherits=Entropy
      '')
      papirus-icon-theme
    ];

    # GTK and libadwaita apps, and anything asking the settings portal.
    programs.dconf = {
      enable = true;
      profiles.user.databases = [
        {
          settings."org/gnome/desktop/interface" = {
            color-scheme = "prefer-dark";
            gtk-theme = "adw-gtk3-dark";
            icon-theme = "Entropy";
            cursor-theme = "Entropy";
            cursor-size = lib.gvariant.mkInt32 24;
            font-name = "${ui.font_ui} ${toString ui.font_size}";
            monospace-font-name = "${ui.font_mono} ${toString ui.font_size}";
          };
        }
      ];
    };

    # Qt apps use qt6ct with the Entropy color scheme (seeded per user, below).
    qt = {
      enable = true;
      platformTheme = "qt5ct"; # installs qt5ct and qt6ct
    };
    environment.variables.QT_QPA_PLATFORMTHEME = lib.mkForce "qt6ct";

    environment.sessionVariables = {
      XCURSOR_THEME = "Entropy";
      XCURSOR_SIZE = "24";
    };

    # The text console: Terminus, and the 16 ANSI colors with color 0 (the
    # console's background) set to the login background.
    console.packages = [ pkgs.terminus_font ];
    console.font = "ter-v16n";
    console.colors = [ (noHash palette.login.background) ] ++ map (name: noHash palette.ansi.${name}) [
      "red"
      "green"
      "yellow"
      "blue"
      "magenta"
      "cyan"
      "white"
      "bright_black"
      "bright_red"
      "bright_green"
      "bright_yellow"
      "bright_blue"
      "bright_magenta"
      "bright_cyan"
      "bright_white"
    ];

    environment.etc = {
      # The theme's stable home. Configs and the Entropy apps read from here.
      "entropy/theme".source = theme;

      # System-wide app defaults; a user's own config in ~/.config wins.
      "xdg/gtk-3.0/settings.ini".source = "${theme}/gtk/settings.ini";
      "xdg/gtk-4.0/settings.ini".source = "${theme}/gtk/settings.ini";
      "xdg/fuzzel/fuzzel.ini".source = "${theme}/fuzzel/fuzzel.ini";
      "swaylock/config".source = "${theme}/swaylock/config";
      "xdg/alacritty/alacritty.toml".source = "${theme}/alacritty/alacritty.toml";
      # Kitty reads $XDG_CONFIG_DIRS/kitty/kitty.conf when the user has none.
      "xdg/kitty/kitty.conf".text = ''
        include /etc/entropy/theme/kitty/entropy.conf
      '';
    };

    # Ghostty only reads ~/.config/ghostty; the seeded config.ghostty points
    # it at the theme's file. Checked at build time like the greeter's.
    system.checks = lib.optionals (config.entropy.terminal == "ghostty") [
      (pkgs.runCommand "entropy-ghostty-config" { } ''
        export HOME=$TMPDIR
        ${lib.getExe pkgs.ghostty} +validate-config --config-file=${theme}/ghostty/entropy
        touch $out
      '')
    ];

    # A few apps only read per-user config (GTK's gtk.css, qt5ct/qt6ct). Copy
    # the defaults into ~/.config at login when missing; after that they're
    # the user's to edit. The copies import or point at /etc/entropy/theme,
    # so palette changes still reach them.
    systemd.user.services.entropy-user-defaults = {
      description = "Entropy_OS per-user theme defaults";
      wantedBy = [ "graphical-session-pre.target" ];
      before = [ "graphical-session-pre.target" ];
      unitConfig.ConditionEnvironment = "ENTROPY_SESSION";
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
      };
      script = ''
        dest="''${XDG_CONFIG_HOME:-$HOME/.config}"
        cd ${theme}/user-defaults
        find . -type f | while read -r f; do
          if [ ! -e "$dest/$f" ]; then
            ${pkgs.coreutils}/bin/install -Dm644 "$f" "$dest/$f"
          fi
        done
      '';
    };
  };
}
