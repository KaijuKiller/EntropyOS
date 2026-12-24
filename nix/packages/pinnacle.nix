# The Pinnacle compositor, built from the pinned upstream commit.
#
# Based on upstream's nix/packages/default.nix, minus the Lua config support
# and the Rust toolchain it puts on Pinnacle's PATH so configs can be compiled
# at runtime (about 1 GB). Entropy's config is compiled ahead of time instead.
{
  lib,
  src,
  rustPlatform,
  pkg-config,
  protobuf,
  makeWrapper,
  autoPatchelfHook,
  wayland,
  seatd,
  systemdLibs,
  libxkbcommon,
  libinput,
  libdisplay-info_0_3,
  libgbm,
  libglvnd,
  mesa,
  lua5_4,
  xwayland,
  libx11,
  libxcursor,
  libxi,
  libxrandr,
}:

rustPlatform.buildRustPackage (finalAttrs: {
  pname = "pinnacle";
  version = "0.2.4";
  inherit src;

  patches = [
    # zwp_virtual_keyboard_v1, so entropy-keyboard can type into windows.
    # Small enough to offer upstream; drop it once Pinnacle has it.
    ../patches/pinnacle-virtual-keyboard.patch
    # wp_drm_lease_v1: VR headsets (connectors with the DRM "non-desktop"
    # property) are offered to clients such as Monado instead of being used
    # as monitors. Follows niri's implementation.
    ../patches/pinnacle-drm-lease.patch
    # Start without GPU acceleration too (software rendering, such as a VM
    # without 3D): the device is then added under its primary node, which
    # the primary GPU has to follow. niri does the same.
    ../patches/pinnacle-software-render.patch
    # Screen edges: draws an output's whole picture smaller and centred, for
    # screens that cut off the edges (TV overscan). Sizes per output from
    # ~/.config/entropy/screen-edges, written by Settings ▸ Display.
    ../patches/pinnacle-screen-edges.patch
  ];

  cargoHash = "sha256-hM19RB2+ejC+OFU4keH+PKWYf5NRUXJ1W33eSUhKR/g=";
  cargoBuildFlags = [
    "--package"
    "pinnacle"
  ];

  nativeBuildInputs = [
    pkg-config
    protobuf
    makeWrapper
    autoPatchelfHook
  ];

  buildInputs = [
    wayland
    seatd
    systemdLibs
    libxkbcommon
    libinput
    # smithay's libdisplay-info-sys 0.3 needs libdisplay-info < 0.4
    libdisplay-info_0_3
    libgbm
    mesa
    lua5_4
    # The winit backend, used when Pinnacle runs nested in another desktop.
    libx11
    libxcursor
    libxi
    libxrandr
  ];

  # Loaded with dlopen at runtime, so autoPatchelf adds them to the RPATH.
  runtimeDependencies = [
    wayland
    mesa
    libglvnd
    libxkbcommon
  ];

  # The integration tests need a Wayland socket, which the build sandbox lacks.
  doCheck = false;

  postInstall = ''
    wrapProgram $out/bin/pinnacle --prefix PATH : ${lib.makeBinPath [ xwayland ]}

    install -Dm755 resources/pinnacle-session $out/bin/pinnacle-session
    patchShebangs $out/bin/pinnacle-session
    install -Dm644 resources/pinnacle.desktop $out/share/wayland-sessions/pinnacle.desktop
    install -Dm644 resources/pinnacle-portals.conf $out/share/xdg-desktop-portal/pinnacle-portals.conf

    install -Dm644 resources/pinnacle-shutdown.target $out/lib/systemd/user/pinnacle-shutdown.target
    install -Dm644 resources/pinnacle.service $out/lib/systemd/user/pinnacle.service
    substituteInPlace $out/lib/systemd/user/pinnacle.service \
      --replace-fail /usr/bin/pinnacle $out/bin/pinnacle

    # Protobuf API definitions, for `pinnacle client` and non-Rust configs.
    mkdir -p $out/share/pinnacle/snowcap
    cp -r api/protobuf $out/share/pinnacle/protobuf
    cp -r snowcap/api/protobuf $out/share/pinnacle/snowcap/protobuf
  '';

  doInstallCheck = true;
  installCheckPhase = ''
    export HOME=$TMPDIR  # pinnacle creates a log directory even for --version
    $out/bin/pinnacle --version | grep -F ${finalAttrs.version}
  '';

  passthru.providedSessions = [ "pinnacle" ];

  meta = {
    description = "Smithay-based Wayland compositor inspired by AwesomeWM (pinned for Entropy_OS)";
    homepage = "https://pinnacle-comp.github.io/pinnacle/";
    license = lib.licenses.gpl3Plus;
    mainProgram = "pinnacle";
    platforms = lib.platforms.linux;
  };
})
