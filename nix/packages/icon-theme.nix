# The Entropy icon theme (theme/icons): apps, places and file types drawn in
# the style of the Entropy app icons, in the OS palette. Anything it does not
# draw falls back to Papirus-Dark, Adwaita and hicolor.
#
# It shares share/icons/Entropy with the cursor theme (cursor-theme.nix) and
# owns that folder's index.theme.
{
  lib,
  stdenvNoCC,
  python3,
}:

stdenvNoCC.mkDerivation {
  pname = "entropy-icon-theme";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../../theme/icons;
    fileset = ../../theme/icons/generate.py;
  };

  nativeBuildInputs = [ python3 ];

  dontBuild = true;

  installPhase = ''
    runHook preInstall
    python3 generate.py $out/share/icons/Entropy
    runHook postInstall
  '';

  meta = {
    description = "Entropy_OS icon theme";
    license = lib.licenses.gpl3Plus;
    platforms = lib.platforms.linux;
  };
}
