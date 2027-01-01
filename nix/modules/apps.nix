# The killer apps (github.com/KaijuKiller) as Entropy_OS's default apps:
# text_killer for text, video_killer for audio and video, file_killer for
# folders. Each user can pick others in Settings › Default apps.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  k = pkgs.entropy.killer;
  cfg = config.entropy.apps;

  # The types each app's own desktop entry lists.
  text = [
    "text/plain"
    "text/markdown"
    "text/css"
    "text/x-python"
    "text/x-csrc"
    "text/x-c++src"
    "text/x-shellscript"
    "application/json"
    "application/xml"
    "application/x-yaml"
    "application/rtf"
    "application/vnd.oasis.opendocument.text"
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
  ];
  media = [
    "audio/mpeg"
    "audio/flac"
    "audio/ogg"
    "audio/x-wav"
    "audio/mp4"
    "video/mp4"
    "video/x-matroska"
    "video/webm"
    "video/x-msvideo"
    "video/quicktime"
    "audio/x-mpegurl"
    "audio/x-scpls"
  ];
  defaults = app: types: lib.genAttrs types (_: lib.mkDefault app);
in
{
  options.entropy.apps.killer = lib.mkOption {
    type = lib.types.bool;
    default = true;
    description = "Install the killer apps and make them the default apps for text, media and folders.";
  };

  config = lib.mkIf (config.entropy.enable && cfg.killer) {
    environment.systemPackages = with k; [
      app_killer
      bot_killer
      chat_killer
      chat_killer-agent
      file_killer
      play_killer
      text_killer
      top_killer
      video_killer
    ];

    xdg.mime.defaultApplications = lib.mkMerge [
      (defaults "text_killer.desktop" text)
      (defaults "video_killer.desktop" media)
      (defaults "file_killer.desktop" [ "inode/directory" ])
    ];

    # Opening a terminal app's file from another app (xdg-open, gio) starts
    # it in the desktop's terminal (entropy.terminal).
    xdg.terminal-exec = {
      enable = true;
      settings.default = [
        (
          if config.entropy.terminal == "kitty" then "kitty.desktop" else "com.mitchellh.ghostty.desktop"
        )
      ];
    };

    # play_killer: controllers through hidraw, and uinput for its remapper.
    services.udev.packages = [ k.play_killer ];
    boot.kernelModules = [ "uinput" ];
  };
}
