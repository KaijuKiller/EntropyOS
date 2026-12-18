# Entropy_OS session launchers, the (stand-in) step menu and the session
# entries shown by the login screen.
{
  lib,
  stdenvNoCC,
  makeWrapper,
  pinnacle,
  theme,
  niri,
  keyboard,
  shell,
  # used by the step menu
  ghostty,
  coreutils,
  fuzzel,
  gawk,
  gnugrep,
  grim,
  slurp,
  swaylock,
  systemd,
  wireplumber,
  wl-clipboard,
  xdg-utils,
}:

stdenvNoCC.mkDerivation {
  pname = "entropy-session";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../../session;
    fileset = ../../session;
  };

  nativeBuildInputs = [ makeWrapper ];
  dontBuild = true;

  installPhase = ''
    runHook preInstall
    install -Dm755 -t $out/bin bin/*

    wrapProgram $out/bin/entropy-session --prefix PATH : ${lib.makeBinPath [ pinnacle ]}
    wrapProgram $out/bin/entropy-niri-session --prefix PATH : ${
      lib.makeBinPath [
        niri
        coreutils
        gawk
      ]
    }
    # Prefix, so the menu always finds its tools; niri comes from the session.
    wrapProgram $out/bin/entropy-menu --prefix PATH : ${
      lib.makeBinPath [
        ghostty
        keyboard
        shell # entropy-stepmenu: the real menu; the script below is its fallback
        coreutils
        fuzzel
        gawk
        gnugrep
        grim
        slurp
        swaylock
        systemd
        wireplumber
        wl-clipboard
        xdg-utils
      ]
    }

    for f in wayland-sessions/*.desktop; do
      install -Dm644 "$f" "$out/share/wayland-sessions/$(basename "$f")"
      substituteInPlace "$out/share/wayland-sessions/$(basename "$f")" \
        --replace-fail "Exec=entropy-" "Exec=$out/bin/entropy-"
    done
    runHook postInstall
  '';

  # The fallback session's config must be valid for the installed niri.
  doInstallCheck = true;
  installCheckPhase = ''
    ${lib.getExe niri} validate --config ${theme}/share/entropy/theme/niri/config.kdl
  '';

  passthru.providedSessions = [
    "entropy"
    "entropy-niri"
  ];

  meta = {
    description = "Entropy_OS desktop session (Pinnacle, with niri as fallback)";
    license = lib.licenses.gpl3Plus;
    platforms = lib.platforms.linux;
  };
}
