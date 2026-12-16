# The Entropy icon theme (theme/icons): apps, places and file types drawn in
# the style of the Entropy app icons. "Entropy" is red; Entropy-Cobalt,
# -Emerald, -Amber, -Amethyst and -Mono are the same icons in the other
# themes' colours, which Settings switches to by linking the user's
# ~/.local/share/icons/Entropy. Anything not drawn falls back to Papirus-Dark,
# Adwaita and hicolor.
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
    python3 generate.py $out/share/icons
    runHook postInstall
  '';

  meta = {
    description = "Entropy_OS icon theme";
    license = lib.licenses.gpl3Plus;
    platforms = lib.platforms.linux;
  };
}
