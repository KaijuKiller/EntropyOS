# The Entropy cursor theme (theme/cursors): square-cornered black and red
# pointers, and the Hourglass mark as the busy cursor, which runs and then
# flips over.
#
# generate.py draws each cursor as SVG frames on a 32-unit grid; resvg
# renders them at every size and xcursorgen packs them into XCursor files.
{
  lib,
  stdenvNoCC,
  python3,
  resvg,
  xcursorgen,
}:

stdenvNoCC.mkDerivation {
  pname = "entropy-cursor-theme";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../../theme/cursors;
    fileset = ../../theme/cursors;
  };

  nativeBuildInputs = [
    python3
    resvg
    xcursorgen
  ];

  buildPhase = ''
    runHook preBuild
    python3 generate.py svg
    mkdir -p png cursors
    for desc in svg/*.cursor; do
      name=$(basename "$desc" .cursor)
      read -r _ hx hy < <(grep '^hotspot' "$desc")
      delays=($(grep '^delays' "$desc" | cut -d' ' -f2-))
      : > "$name.in"
      for size in 24 32 48 64; do
        for i in "''${!delays[@]}"; do
          png="png/$name-$size-$i.png"
          resvg -w $size -h $size "svg/$name-$i.svg" "$png"
          line="$size $(( hx * size / 32 )) $(( hy * size / 32 )) $png"
          [ "''${#delays[@]}" -gt 1 ] && line="$line ''${delays[$i]}"
          echo "$line" >> "$name.in"
        done
      done
      xcursorgen "$name.in" "cursors/$name"
      for alias in $(grep '^aliases' "$desc" | cut -d' ' -s -f2-); do
        ln -s "$name" "cursors/$alias"
      done
    done
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    dir=$out/share/icons/Entropy
    mkdir -p $dir
    cp -P -r cursors $dir/
    printf '[Icon Theme]\nName=Entropy\nComment=Entropy_OS cursors\n' > $dir/index.theme
    printf '[Icon Theme]\nName=Entropy\nComment=Entropy_OS cursors\n' > $dir/cursor.theme
    runHook postInstall
  '';

  meta = {
    description = "Entropy_OS cursor theme";
    license = lib.licenses.gpl3Plus;
    platforms = lib.platforms.linux;
  };
}
