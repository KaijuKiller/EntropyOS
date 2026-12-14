# The Entropy_OS boot splash: a Plymouth script theme (theme/boot).
#
# generate.py draws the frames as SVG and resvg renders them here, so the
# splash is sharp and needs no fonts at boot (the wordmark is drawn from
# IBM Plex Mono SemiBold at build time).
{
  lib,
  stdenvNoCC,
  python3,
  resvg,
  ibm-plex,
}:

stdenvNoCC.mkDerivation {
  pname = "entropy-plymouth-theme";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../../theme/boot;
    fileset = ../../theme/boot;
  };

  nativeBuildInputs = [
    python3
    resvg
  ];

  buildPhase = ''
    runHook preBuild
    python3 generate.py svg
    mkdir png
    for f in svg/*.svg; do
      resvg --skip-system-fonts --use-fonts-dir ${ibm-plex}/share/fonts/truetype \
        "$f" "png/$(basename "$f" .svg).png"
    done
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    dir=$out/share/plymouth/themes/entropy
    install -Dm644 -t $dir png/*.png entropy.script
    substitute entropy.plymouth $dir/entropy.plymouth --subst-var out
    runHook postInstall
  '';

  meta = {
    description = "Entropy_OS boot splash for Plymouth";
    license = lib.licenses.gpl3Plus;
    platforms = lib.platforms.linux;
  };
}
