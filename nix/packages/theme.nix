# The Entropy_OS theme: every config generated from theme/palette.toml.
#
# Installed to share/entropy/theme; the NixOS module links it to
# /etc/entropy/theme, the stable path the configs refer to.
{
  lib,
  stdenvNoCC,
  python3,
}:

stdenvNoCC.mkDerivation {
  pname = "entropy-theme";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../../theme;
    fileset = ../../theme;
  };

  nativeBuildInputs = [ python3 ];

  # Refuse to ship generated files that are out of date with palette.toml.
  buildPhase = ''
    runHook preBuild
    python3 generate.py --check
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    share=$out/share/entropy/theme
    mkdir -p $share
    cp -r generated/. $share/
    rm -r $share/rust
    install -Dm644 palette.toml $share/palette.toml
    install -Dm644 static/alacritty/alacritty.toml $share/alacritty/alacritty.toml

    # Copied into each user's ~/.config on first login when missing
    # (the entropy-user-defaults service); after that they're the user's.
    cp -r static/user-defaults/. $share/user-defaults/
    install -Dm644 $share/user-defaults/qt6ct/qt6ct.conf $share/user-defaults/qt5ct/qt5ct.conf

    # The marks the dock corner and step menu can show (Settings › Appearance).
    install -Dm644 -t $out/share/entropy/marks brand/marks/*.svg

    # Listed as a color scheme in qt5ct/qt6ct.
    install -Dm644 generated/qt/entropy.conf $out/share/qt6ct/colors/entropy.conf
    install -Dm644 generated/qt/entropy.conf $out/share/qt5ct/colors/entropy.conf
    runHook postInstall
  '';

  meta = {
    description = "Entropy_OS theme: palette-generated configs for GTK, Qt, terminal, launcher and more";
    license = lib.licenses.gpl3Plus;
    platforms = lib.platforms.all;
  };
}
