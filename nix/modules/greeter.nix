# The Entropy_OS login screen: greetd with tuigreet, in the console colors
# set by the theme module.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.entropy.greeter;
in
{
  options.entropy.greeter.enable = lib.mkOption {
    type = lib.types.bool;
    default = config.entropy.enable;
    defaultText = lib.literalExpression "config.entropy.enable";
    description = "Whether to use the Entropy_OS login screen (greetd + tuigreet).";
  };

  config = lib.mkIf cfg.enable {
    services.greetd = {
      enable = true;
      useTextGreeter = true;
      settings.default_session.command = lib.concatStringsSep " " [
        (lib.getExe pkgs.tuigreet)
        "--time --time-format '%H:%M  ·  %a %d %b'"
        "--greeting 'E N T R O P Y _ O S'"
        "--remember --remember-user-session"
        "--asterisks"
        "--sessions ${pkgs.entropy.session}/share/wayland-sessions"
        "--window-padding 2 --container-padding 2 --width 60"
        "--theme 'border=red;title=lightred;greet=lightred;prompt=red;input=white;text=gray;time=red;action=red;button=lightred;container=black'"
      ];
    };

    # tuigreet keeps the last user and session here for --remember.
    systemd.tmpfiles.rules = [ "d /var/cache/tuigreet 0755 greeter greeter - -" ];
  };
}
