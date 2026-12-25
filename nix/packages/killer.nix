# The killer apps (github.com/KaijuKiller), built from source at the release
# tags pinned in flake.nix. Each follows the app's own packaging: its desktop
# entry, icon, licences and the helper programs it runs.
{
  lib,
  stdenv,
  rustPlatform,
  makeWrapper,
  installShellFiles,
  pkg-config,
  python3,
  cmake,
  shaderc,
  spirv-headers,
  vulkan-headers,
  vulkan-loader,
  sdl3,
  curl,
  hwdata,
  vlc,
  zip,
  unzip,
  p7zip,
  srcs,
}:

let
  version = src: (lib.importTOML "${src}/Cargo.toml").package.version;

  mk =
    name: src: args:
    rustPlatform.buildRustPackage (
      {
        pname = name;
        version = version src;
        inherit src;
        cargoLock.lockFile = "${src}/Cargo.lock";
        # The apps' own CI runs the tests; here they would only add build time.
        doCheck = false;
        meta = {
          homepage = "https://github.com/KaijuKiller/${name}";
          mainProgram = name;
          platforms = lib.platforms.linux;
        }
        // (args.meta or { });
      }
      // removeAttrs args [ "meta" ]
    );

  # chat_killer runs models with llama.cpp (vendored in its repo), built here
  # with the Vulkan backend so any GPU with a Vulkan driver is used.
  chat =
    {
      agent ? false,
    }:
    let
      name = if agent then "chat_killer-agent" else "chat_killer";
    in
    mk name srcs.chat_killer {
      buildFeatures = [ "vulkan" ] ++ lib.optional agent "agent";
      cargoBuildFlags = [
        "-p"
        "chat_killer"
      ];
      nativeBuildInputs = [
        cmake
        shaderc # glslc, for the Vulkan shaders
        rustPlatform.bindgenHook
      ];
      buildInputs = [
        vulkan-headers
        vulkan-loader
      ];
      # cargo drives llama.cpp's CMake build itself. Its build script empties
      # CMAKE_PREFIX_PATH, but CMake also looks next to each PATH entry, which
      # is how it finds SPIRV-Headers.
      dontUseCmakeConfigure = true;
      preBuild = ''
        export PATH="$PATH:${spirv-headers}/bin"
      '';
      postInstall = ''
        ${lib.optionalString agent "mv $out/bin/chat_killer $out/bin/chat_killer-agent"}
        rm -f $out/bin/chat_killer_launcher
        install -Dm644 packaging/desktop/${name}.desktop $out/share/applications/${name}.desktop
        install -Dm644 packaging/desktop/${name}.svg $out/share/icons/hicolor/scalable/apps/${name}.svg
        install -Dm644 -t $out/share/doc/${name} README.md MANUAL.txt THIRD-PARTY-NOTICES.txt
        install -Dm644 LICENSE $out/share/licenses/${name}/LICENSE
      '';
      meta = {
        description =
          if agent then
            "Local LLM coding agent: chat_killer whose models can use tools in a workspace folder"
          else
            "Terminal chat client for local LLMs";
        license = lib.licenses.mit;
        mainProgram = name;
      };
    };
in
{
  app_killer = mk "app_killer" srcs.app_killer {
    nativeBuildInputs = [
      makeWrapper
      installShellFiles
    ];
    postInstall = ''
      installManPage packaging/app_killer.1
      install -Dm644 packaging/app_killer.desktop $out/share/applications/app_killer.desktop
      install -Dm644 packaging/app_killer.svg $out/share/icons/hicolor/scalable/apps/app_killer.svg
      install -Dm644 -t $out/share/doc/app_killer README.md THIRD-PARTY-LICENSES.md
      install -Dm644 -t $out/share/licenses/app_killer LICENSE-MIT LICENSE-APACHE
      wrapProgram $out/bin/app_killer --suffix PATH : ${lib.makeBinPath [ curl ]}
    '';
    meta = {
      description = "Terminal app browser for NixOS packages, Flatpaks, AppImages and apps from GitHub releases";
      license = with lib.licenses; [
        mit
        asl20
      ];
    };
  };

  # No helper programs: it reads model files and talks to Ollama's API itself.
  bot_killer = mk "bot_killer" srcs.bot_killer {
    postInstall = ''
      install -Dm644 packaging/bot_killer.desktop -t $out/share/applications
      install -Dm644 packaging/icons/bot_killer.svg -t $out/share/icons/hicolor/scalable/apps
      install -Dm644 -t $out/share/doc/bot_killer README.md CHANGELOG.md
      install -Dm644 -t $out/share/licenses/bot_killer LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES.txt
    '';
    meta = {
      description = "Terminal browser for the LLMs on this computer (Ollama, GGUF, safetensors), with optional Hugging Face and Ollama downloads";
      license = with lib.licenses; [
        mit
        asl20
      ];
    };
  };

  chat_killer = chat { };
  chat_killer-agent = chat { agent = true; };

  file_killer = mk "file_killer" srcs.file_killer {
    nativeBuildInputs = [
      python3
      makeWrapper
    ];
    postBuild = ''
      python3 scripts/third_party_licenses.py THIRD_PARTY_LICENSES \
        ${stdenv.hostPlatform.rust.rustcTarget}
    '';
    postInstall = ''
      install -Dm644 packaging/file_killer.desktop $out/share/applications/file_killer.desktop
      install -Dm644 packaging/icons/file_killer.svg $out/share/icons/hicolor/scalable/apps/file_killer.svg
      install -Dm644 README.md $out/share/doc/file_killer/README.md
      install -Dm644 -t $out/share/licenses/file_killer LICENSE THIRD_PARTY_LICENSES
      # Archive helpers go last on PATH, so the system's own versions win.
      wrapProgram $out/bin/file_killer --suffix PATH : ${
        lib.makeBinPath [
          zip
          unzip
          p7zip
        ]
      }
    '';
    meta = {
      description = "Terminal file manager with an icon view, SMB browsing, themes and image thumbnails";
      license = lib.licenses.mit;
    };
  };

  # Controllers through SDL3; the NixOS module adds its udev rules and uinput.
  play_killer = mk "play_killer" srcs.play_killer {
    nativeBuildInputs = [ pkg-config ];
    buildInputs = [ sdl3 ];
    postInstall = ''
      install -Dm644 packaging/play_killer.desktop $out/share/applications/play_killer.desktop
      install -Dm644 packaging/play_killer.svg $out/share/icons/hicolor/scalable/apps/play_killer.svg
      install -Dm644 packaging/70-play-killer-controllers.rules $out/lib/udev/rules.d/70-play-killer-controllers.rules
      install -Dm644 -t $out/share/doc/play_killer README.md CHANGELOG.md
      install -Dm644 -t $out/share/licenses/play_killer LICENSE THIRD_PARTY_LICENSES.md
    '';
    meta = {
      description = "Terminal game launcher with controller support";
      license = lib.licenses.mit;
    };
  };

  text_killer = mk "text_killer" srcs.text_killer {
    nativeBuildInputs = [ installShellFiles ];
    postInstall = ''
      substitute packaging/text_killer.1 text_killer.1 --replace-fail @VERSION@ ${version srcs.text_killer}
      installManPage text_killer.1
      install -Dm644 packaging/text_killer.desktop $out/share/applications/text_killer.desktop
      install -Dm644 packaging/icons/text_killer.svg $out/share/icons/hicolor/scalable/apps/text_killer.svg
      install -Dm644 -t $out/share/doc/text_killer MANUAL.txt THIRD-PARTY-LICENSES.txt
    '';
    meta = {
      description = "Terminal text editor with an IRC-style interface, page view, notes and office document support";
      license = lib.licenses.mit;
    };
  };

  top_killer = mk "top_killer" srcs.top_killer {
    nativeBuildInputs = [ makeWrapper ];
    # NVML is opened at run time from the driver's folder; GPU names come
    # from hwdata's pci.ids.
    postInstall = ''
      install -Dm644 assets/top_killer.desktop $out/share/applications/top_killer.desktop
      install -Dm644 assets/top_killer.svg $out/share/icons/hicolor/scalable/apps/top_killer.svg
      install -Dm644 README.md $out/share/doc/top_killer/README.md
      install -Dm644 -t $out/share/licenses/top_killer \
        LICENSE-MIT LICENSE-APACHE THIRD-PARTY-LICENSES.md packaging/RUST-STD-LICENSES.html
      wrapProgram $out/bin/top_killer \
        --suffix LD_LIBRARY_PATH : /run/opengl-driver/lib \
        --set-default TOP_KILLER_PCI_IDS ${hwdata}/share/hwdata/pci.ids
    '';
    meta = {
      description = "Terminal system monitor: CPU, memory, disks, network, GPUs, sensors, processes";
      license = with lib.licenses; [
        mit
        asl20
      ];
    };
  };

  # video_killer runs VLC as a separate program, found on PATH.
  video_killer = mk "video_killer" srcs.video_killer {
    nativeBuildInputs = [ makeWrapper ];
    postInstall = ''
      wrapProgram $out/bin/video_killer --prefix PATH : ${lib.makeBinPath [ vlc ]}
      install -Dm644 -t $out/share/applications packaging/linux/video_killer.desktop
      mkdir -p $out/share/icons
      cp -r assets/icons/hicolor $out/share/icons/
    '';
    meta = {
      description = "Terminal media browser with an audio player and visualizer";
      license = with lib.licenses; [
        mit
        asl20
      ];
    };
  };
}
