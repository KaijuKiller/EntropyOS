# Entropy's Pinnacle configuration (config/pinnacle), compiled ahead of time.
#
# Installs the binary plus share/entropy/pinnacle/pinnacle.toml pointing at it;
# the NixOS module links that directory to /etc/entropy/pinnacle.
{
  lib,
  rustPlatform,
  pinnacleSrc,
  pkg-config,
  protobuf,
  libxkbcommon,
}:

rustPlatform.buildRustPackage {
  pname = "entropy-pinnacle-config";
  version = "0.1.0";

  # The config includes the generated palette by relative path, so keep that layout.
  src = lib.fileset.toSource {
    root = ../..;
    fileset = lib.fileset.unions [
      ../../config/pinnacle/Cargo.toml
      ../../config/pinnacle/Cargo.lock
      ../../config/pinnacle/pinnacle.toml
      ../../config/pinnacle/src
      ../../theme/generated/rust/palette.rs
    ];
  };
  cargoRoot = "config/pinnacle";
  buildAndTestSubdir = "config/pinnacle";

  cargoHash = "sha256-IXCWO0DzNvFec7msEatHpRwmHmDkQXGq3B3QM36udu0=";

  # The API crates compile Pinnacle's protobuf definitions; point them at the
  # pinned source, since the vendored crates don't carry the files.
  env = {
    PINNACLE_PROTOBUF_API_DEFS = "${pinnacleSrc}/api/protobuf";
    PINNACLE_PROTOBUF_SNOWCAP_API_DEFS = "${pinnacleSrc}/snowcap/api/protobuf";
  };

  nativeBuildInputs = [
    pkg-config
    protobuf
  ];
  buildInputs = [ libxkbcommon ];

  postInstall = ''
    install -Dm644 config/pinnacle/pinnacle.toml $out/share/entropy/pinnacle/pinnacle.toml
    substituteInPlace $out/share/entropy/pinnacle/pinnacle.toml \
      --replace-fail @config@ $out/bin/entropy-pinnacle-config
  '';

  meta = {
    description = "Entropy_OS desktop: Pinnacle configuration";
    license = lib.licenses.gpl3Plus;
    mainProgram = "entropy-pinnacle-config";
    platforms = lib.platforms.linux;
  };
}
