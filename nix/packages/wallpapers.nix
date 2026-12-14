# The built-in wallpapers (theme/wallpapers, made by its generate.py).
#
# Installed to share/backgrounds/entropy, one of the folders Settings ›
# Appearance lists wallpapers from.
{
  lib,
  stdenvNoCC,
}:

stdenvNoCC.mkDerivation {
  pname = "entropy-wallpapers";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../../theme/wallpapers;
    fileset = lib.fileset.fileFilter (f: f.hasExt "svg") ../../theme/wallpapers;
  };

  dontBuild = true;
  installPhase = ''
    runHook preInstall
    install -Dm644 -t $out/share/backgrounds/entropy *.svg
    runHook postInstall
  '';

  meta = {
    description = "Entropy_OS wallpapers";
    license = lib.licenses.gpl3Plus;
    platforms = lib.platforms.all;
  };
}
