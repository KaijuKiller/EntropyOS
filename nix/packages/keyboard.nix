# entropy-keyboard: the on-screen keyboard (apps/keyboard).
#
# The Terminus path is compiled in, so the keyboard finds its font in the
# greeter too, where no user font configuration exists.
{
  lib,
  rustPlatform,
  pkg-config,
  libxkbcommon,
  terminus_font_ttf,
}:

rustPlatform.buildRustPackage {
  pname = "entropy-keyboard";
  version = "0.1.0";

  # The keyboard includes the generated palette by relative path, so keep that layout.
  src = lib.fileset.toSource {
    root = ../..;
    fileset = lib.fileset.unions [
      ../../apps/keyboard/Cargo.toml
      ../../apps/keyboard/Cargo.lock
      ../../apps/keyboard/src
      ../../apps/keyboard/examples # the test driver; not installed
      ../../theme/generated/rust/palette.rs
    ];
  };
  cargoRoot = "apps/keyboard";
  buildAndTestSubdir = "apps/keyboard";

  cargoHash = "sha256-9N4VTric2Hu0MOZ8Z2T2rvgOv56B8cGZSH0jk8wz4QU=";

  env.ENTROPY_KEYBOARD_FONT = "${terminus_font_ttf}/share/fonts/truetype/TerminusTTF.ttf";

  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ libxkbcommon ];

  meta = {
    description = "Entropy_OS on-screen keyboard";
    license = lib.licenses.gpl3Plus;
    mainProgram = "entropy-keyboard";
    platforms = lib.platforms.linux;
  };
}
