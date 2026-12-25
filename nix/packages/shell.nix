# The Entropy_OS shell (apps/shell): entropy-stepmenu, entropy-dock, entropy-desktop,
# entropy-settings and entropy-pad (controller shortcuts).
#
# The Terminus path is compiled in, so the menu and dock find their font
# without any user font configuration.
{
  lib,
  rustPlatform,
  pkg-config,
  libxkbcommon,
  sdl3,
  terminus_font_ttf,
}:

rustPlatform.buildRustPackage {
  pname = "entropy-shell";
  version = "0.1.0";

  # The palette tests read theme/palette.toml and theme/icons/generate.py by
  # relative path; keep that layout.
  src = lib.fileset.toSource {
    root = ../..;
    fileset = lib.fileset.unions [
      ../../apps/shell/Cargo.toml
      ../../apps/shell/Cargo.lock
      ../../apps/shell/common
      ../../apps/shell/stepmenu
      ../../apps/shell/dock
      ../../apps/shell/settings
      ../../apps/shell/desktop
      ../../apps/shell/pad
      ../../theme/palette.toml
      ../../theme/icons/generate.py
    ];
  };
  cargoRoot = "apps/shell";
  buildAndTestSubdir = "apps/shell";

  # Each crate fetched on its own, so Cargo.lock changes need no new hash.
  cargoLock.lockFile = ../../apps/shell/Cargo.lock;

  env.ENTROPY_SHELL_FONT = "${terminus_font_ttf}/share/fonts/truetype/TerminusTTF.ttf";

  nativeBuildInputs = [ pkg-config ];
  buildInputs = [
    libxkbcommon
    sdl3
  ];

  meta = {
    description = "Entropy_OS step menu, dock and Settings";
    license = lib.licenses.gpl3Plus;
    mainProgram = "entropy-settings";
    platforms = lib.platforms.linux;
  };
}
