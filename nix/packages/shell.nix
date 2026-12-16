# The Entropy_OS shell (apps/shell): entropy-stepmenu, entropy-dock, entropy-desktop and
# entropy-settings.
#
# The Terminus path is compiled in, so the menu and dock find their font
# without any user font configuration.
{
  lib,
  rustPlatform,
  pkg-config,
  libxkbcommon,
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
      ../../theme/palette.toml
      ../../theme/icons/generate.py
    ];
  };
  cargoRoot = "apps/shell";
  buildAndTestSubdir = "apps/shell";

  cargoHash = "sha256-fx/0nM4WoO7KyWGAFITrhsM5wmFD72kyoluYjaEhae8=";

  env.ENTROPY_SHELL_FONT = "${terminus_font_ttf}/share/fonts/truetype/TerminusTTF.ttf";

  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ libxkbcommon ];

  meta = {
    description = "Entropy_OS step menu, dock and Settings";
    license = lib.licenses.gpl3Plus;
    mainProgram = "entropy-settings";
    platforms = lib.platforms.linux;
  };
}
