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

  # The palette test reads theme/palette.toml by relative path; keep that layout.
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
    ];
  };
  cargoRoot = "apps/shell";
  buildAndTestSubdir = "apps/shell";

  cargoHash = "sha256-aZGVswcKk9ukemPJyowpHIcdKC/4zGbeD/BhZbAGJgY=";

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
