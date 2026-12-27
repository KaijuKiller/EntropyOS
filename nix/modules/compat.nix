# Running programs made for other Linux systems: downloaded binaries and
# AppImages. NixOS keeps libraries in the Nix store, not where such programs
# look, so on its own a downloaded program stops with "Could not start
# dynamically linked executable".
#
# - nix-ld puts a loader at the usual path (/lib64/ld-linux-x86-64.so.2) that
#   finds the libraries below.
# - AppImages run directly (binfmt), through appimage-run.
#
# PCs only for now; the Raspberry Pi gets its own look later.
#
# On every system: Nix's flake commands are on, so `nix run .` in a project
# with a flake.nix builds and starts it (and `nix profile add .` installs it).
{
  config,
  lib,
  pkgs,
  ...
}:
{
  config = lib.mkMerge [
    (lib.mkIf config.entropy.enable {
      nix.settings.experimental-features = [
        "nix-command"
        "flakes"
      ];
    })
    (lib.mkIf (config.entropy.enable && pkgs.stdenv.hostPlatform.isx86_64) {
      programs.nix-ld = {
        enable = true;
        # What downloaded programs most often need: the C++ runtime,
        # compression, TLS, graphics, sound, fonts, windows (X11 and Wayland)
        # and GTK.
        libraries = with pkgs; [
          stdenv.cc.cc
          zlib
          zstd
          bzip2
          xz
          openssl
          curl
          libuuid
          icu
          expat
          dbus
          glib
          gtk3
          cairo
          pango
          gdk-pixbuf
          atk
          nss
          nspr
          fontconfig
          freetype
          libGL
          libdrm
          mesa
          vulkan-loader
          wayland
          libxkbcommon
          alsa-lib
          libpulseaudio
          pipewire
          libx11
          libxext
          libxrender
          libxcursor
          libxrandr
          libxi
          libxfixes
          libxcomposite
          libxdamage
          libxtst
          libxscrnsaver
          libxcb
        ];
      };
      programs.appimage = {
        enable = true;
        binfmt = true;
      };
    })
  ];
}
