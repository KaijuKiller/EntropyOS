# The Entropy_OS login screen.
#
# greetd runs `entropy-greeter`, which starts a minimal niri session (the
# "kiosk") showing one full-screen Ghostty running tuigreet, with a small button
# in the bottom-right corner that opens the on-screen keyboard. Logging in quits the kiosk and greetd starts the session.
#
# If the graphical greeter can't start (no usable GPU, a broken driver),
# entropy-greeter falls back to the same tuigreet on the text console, which
# uses the same font (Terminus) and colors, so the login still looks the same
# apart from the keyboard.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.entropy.greeter;
  palette = lib.importTOML ../../theme/palette.toml;
  e = pkgs.entropy;

  tuigreet = lib.concatStringsSep " " [
    (lib.getExe pkgs.tuigreet)
    "--time --time-format '%H:%M  ·  %a %d %b'"
    "--greeting 'E N T R O P Y _ O S'"
    "--remember --remember-user-session"
    "--asterisks"
    # Settings › Users › Show the user list (entropy.system.settings.userMenu).
    (lib.optionalString (config.entropy.system.settings.userMenu or false) "--user-menu")
    "--sessions ${e.session}/share/wayland-sessions"
    "--window-padding 2 --container-padding 2 --width 60"
    "--theme 'border=red;title=lightred;greet=lightred;prompt=red;input=white;text=gray;time=red;action=red;button=lightred;container=black'"
  ];

  # The terminal the graphical greeter shows tuigreet in. Color 0 is the login
  # background, as on the text console, so tuigreet's box blends in.
  ansi = map (name: palette.ansi.${name}) [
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
  ghosttyConfig = pkgs.writeText "entropy-greeter-ghostty.conf" ''
    font-family = Terminus (TTF)
    font-size = 12
    font-feature = -calt
    background = ${palette.login.background}
    foreground = ${palette.fg.primary}
    cursor-color = ${palette.red.primary}
    palette = 0=${palette.login.background}
    ${lib.concatImapStringsSep "\n" (i: c: "palette = ${toString i}=${c}") ansi}
    window-decoration = none
    window-padding-x = 0
    window-padding-y = 0
    window-padding-balance = true
    window-padding-color = background
    confirm-close-surface = false
    quit-after-last-window-closed = true
    gtk-single-instance = false
    shell-integration = none
    resize-overlay = never
    mouse-hide-while-typing = true
  '';

  # The same login screen in Kitty (entropy.terminal = "kitty", the Pi).
  kittyConfig = pkgs.writeText "entropy-greeter-kitty.conf" ''
    font_family Terminus (TTF)
    font_size 12
    disable_ligatures always
    background ${palette.login.background}
    foreground ${palette.fg.primary}
    cursor ${palette.red.primary}
    color0 ${palette.login.background}
    ${lib.concatImapStringsSep "\n" (i: c: "color${toString i} ${c}") ansi}
    hide_window_decorations yes
    window_padding_width 0
    placement_strategy center
    confirm_os_window_close 0
    shell_integration disabled
    resize_debounce_time 0
    mouse_hide_wait 0.5
    update_check_interval 0
    allow_remote_control no
  '';

  terminalCmd =
    if config.entropy.terminal == "kitty" then
      "${lib.getExe pkgs.kitty} --config=${kittyConfig}"
    else
      "${lib.getExe pkgs.ghostty} --config-default-files=false --config-file=${ghosttyConfig}";

  # Runs inside the kiosk compositor: tuigreet in the terminal, then quit the
  # compositor (with $ENTROPY_GREETER_QUIT) so greetd can start the session.
  # The flag tells entropy-greeter the graphical login ran.
  kiosk = pkgs.writeShellScript "entropy-greeter-kiosk" ''
    # The terminal wants writable config and cache directories; the greeter has no home.
    HOME=$(mktemp -d) && export HOME XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache"
    ${terminalCmd} \
      -e ${pkgs.writeShellScript "entropy-greeter-tuigreet" ''
        touch "$ENTROPY_GREETER_FLAG"
        exec ${tuigreet}
      ''}
    eval "$ENTROPY_GREETER_QUIT"
  '';

  # niri starts even when it can't drive any screen (no GPU it will render
  # with: it skips software renderers), and then shows nothing. So check for
  # an output first, and if there is none quit without setting the flag, so
  # entropy-greeter falls back to the text login.
  niriQuit = "${lib.getExe pkgs.niri} msg action quit --skip-confirmation";
  niriKiosk = pkgs.writeShellScript "entropy-greeter-niri-kiosk" ''
    export ENTROPY_GREETER_QUIT=${lib.escapeShellArg niriQuit}
    for _ in $(seq 50); do
        if ${lib.getExe pkgs.niri} msg --json outputs | ${lib.getExe pkgs.jq} -e 'length > 0' >/dev/null; then
            exec ${kiosk}
        fi
        sleep 0.1
    done
    # niri discards its children's output, so log straight to the journal.
    echo "niri has no screen to show the login on" | ${pkgs.systemd}/bin/systemd-cat -t entropy-greeter
    exec ${niriQuit}
  '';

  niriConfig = pkgs.writeText "entropy-greeter-niri.kdl" ''
    // The Entropy_OS login screen: one full-screen terminal running tuigreet,
    // with a button in the corner that opens the on-screen keyboard. Generated by nix/modules/greeter.nix.
    input {
        keyboard {
            numlock
        }
        touchpad {
            tap
        }
    }

    layout {
        gaps 0
        default-column-width { proportion 1.0; }
        focus-ring { off; }
        border { off; }
        background-color "${palette.login.background}"
    }

    window-rule {
        open-maximized true
    }

    prefer-no-csd
    hotkey-overlay { skip-at-startup; }
    animations { off; }
    cursor {
        xcursor-theme "Entropy"
        xcursor-size 24
        hide-when-typing
    }
    screenshot-path null

    spawn-at-startup "${lib.getExe e.keyboard}"
    spawn-at-startup "${niriKiosk}"

    binds {
        Mod+Ctrl+K { spawn "${lib.getExe e.keyboard}" "--toggle"; }
    }
  '';

  greeter = pkgs.writeShellScriptBin "entropy-greeter" ''
    flag=$(mktemp -u "''${XDG_RUNTIME_DIR:-/tmp}/entropy-greeter.XXXXXX")
    export ENTROPY_GREETER_FLAG="$flag"
    ${lib.optionalString cfg.graphical ''
      # Logs go to the journal, not over the login screen.
      ${pkgs.systemd}/bin/systemd-cat -t entropy-greeter \
        ${pkgs.dbus}/bin/dbus-run-session ${lib.getExe pkgs.niri} --config ${niriConfig}
      if [ -e "$flag" ]; then
          rm -f "$flag"
          exit 0
      fi
      echo "entropy-greeter: the graphical login did not start; using the text login" >&2
    ''}
    exec ${tuigreet}
  '';
in
{
  options.entropy.greeter = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = config.entropy.enable;
      defaultText = lib.literalExpression "config.entropy.enable";
      description = "Whether to use the Entropy_OS login screen (greetd + tuigreet).";
    };
    kiosk = lib.mkOption {
      type = lib.types.package;
      default = kiosk;
      readOnly = true;
      internal = true;
      description = ''
        The script the login screen runs inside its compositor (Ghostty with
        tuigreet). It needs $ENTROPY_GREETER_FLAG and $ENTROPY_GREETER_QUIT.
        For the VM test, which runs it under sway.
      '';
    };
    graphical = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Whether to show the login screen graphically, with the on-screen
        keyboard. When false, or when the graphical greeter can't start,
        tuigreet runs on the text console instead.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    services.greetd = {
      enable = true;
      # Also right for the graphical greeter: its fallback is on the console.
      useTextGreeter = true;
      settings.default_session.command = lib.getExe greeter;
    };

    # Let udev finish setting up devices first: logind won't hand the login
    # screen a GPU udev hasn't processed yet ("No such device"). With the boot
    # splash, greetd can start that early on a slow machine.
    systemd.services.greetd.serviceConfig.ExecStartPre = [
      "-${pkgs.systemd}/bin/udevadm settle --timeout=30"
    ];

    # Checked at build time, so a bad config fails the build, not the login.
    system.checks = lib.optional cfg.graphical (
      pkgs.runCommand "entropy-greeter-configs" { } ''
        export HOME=$TMPDIR
        ${lib.getExe pkgs.niri} validate --config ${niriConfig}
        ${lib.optionalString (config.entropy.terminal == "ghostty") ''
          ${lib.getExe pkgs.ghostty} +validate-config --config-file=${ghosttyConfig}
        ''}
        touch $out
      ''
    );

    # tuigreet keeps the last user and session here for --remember.
    systemd.tmpfiles.rules = [ "d /var/cache/tuigreet 0755 greeter greeter - -" ];
  };
}
