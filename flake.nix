{
  description = "Entropy_OS: a red-and-black NixOS desktop built on the Pinnacle compositor";

  inputs = {
    # The NixOS release channel. Its tarball is served from NixOS's own CDN
    # and pins to an immutable URL in flake.lock.
    nixpkgs.url = "https://channels.nixos.org/nixos-26.11/nixexprs.tar.xz";

    # Pinnacle, pinned to the reviewed commit (v0.2.4). Bump this together with
    # the two `rev`s in config/pinnacle/Cargo.toml; see docs/developing.md, "Updating Pinnacle".
    pinnacle = {
      url = "git+https://github.com/pinnacle-comp/pinnacle?rev=c41cae17df9f2d7acb3f51d6309952ad45687cd1&shallow=1";
      flake = false;
    };

    # The killer apps, each at its latest release tag. `nix flake update`
    # (Settings > Update now) keeps the tag; bump the tag here for a new release.
    app_killer = {
      url = "https://github.com/KaijuKiller/app_killer/archive/refs/tags/v0.8.0.tar.gz";
      flake = false;
    };
    # Raspberry Pi board support: vendor kernel, firmware, boot partition.
    # (git+https URLs: fetched over git, without GitHub's API.)
    nixos-raspberrypi = {
      url = "git+https://github.com/nvmd/nixos-raspberrypi?ref=main&rev=19350acc88792ff1de4d3b0c9e51b4c333f15df6";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.argononed.url = "git+https://github.com/nvmd/argononed?rev=16dbee54d49b66d5654d228d1061246b440ef7cf";
      inputs.flake-compat.url = "git+https://github.com/edolstra/flake-compat?rev=5edf11c44bc78a0d334f6334cdaf7d60d732daab";
      inputs.nixos-images.url = "git+https://github.com/nvmd/nixos-images?ref=sdimage-installer&rev=cbbd6db325775096680b65e2a32fb6187c09bbb4";
    };
    bot_killer = {
      url = "https://github.com/KaijuKiller/bot_killer/archive/refs/tags/v1.1.0.tar.gz";
      flake = false;
    };
    chat_killer = {
      url = "https://github.com/KaijuKiller/chat_killer/archive/refs/tags/v0.7.2.tar.gz";
      flake = false;
    };
    file_killer = {
      url = "https://github.com/KaijuKiller/file_killer/archive/21b9b3d6262ec50c8d4a589204dc65f255937e19.tar.gz";
      flake = false;
    };
    play_killer = {
      url = "https://github.com/KaijuKiller/play_killer/archive/be7fdf3c3d3b25dae98936d2615ad40da11b0de7.tar.gz";
      flake = false;
    };
    text_killer = {
      url = "https://github.com/KaijuKiller/text_killer/archive/refs/tags/v1.4.2.tar.gz";
      flake = false;
    };
    top_killer = {
      url = "https://github.com/KaijuKiller/top_killer/archive/refs/tags/v0.1.3.tar.gz";
      flake = false;
    };
    video_killer = {
      url = "https://github.com/KaijuKiller/video_killer/archive/refs/tags/v0.4.0.tar.gz";
      flake = false;
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      pinnacle,
      ...
    }@inputs:
    let
      system = "x86_64-linux";
      lib = nixpkgs.lib;

      # An installed system's /etc/nixos/flake.lock: Entropy_OS pinned to the
      # commit this was built from, with this flake's own inputs under it.
      # Without it, every rebuild (Settings, updates) would first fetch the
      # branch from GitHub. Only for a clean, committed tree (self.rev).
      flakeLock =
        if self ? rev then
          let
            lock = lib.importJSON ./flake.lock;
            # "follows" paths start at the root, which is now one level up.
            under = v: if builtins.isList v then [ "entropy" ] ++ v else v;
            moved = node: node // lib.optionalAttrs (node ? inputs) { inputs = lib.mapAttrs (_: under) node.inputs; };
            repo = {
              type = "github";
              owner = "KaijuKiller";
              repo = "EntropyOS";
            };
          in
          builtins.toJSON {
            inherit (lock) version;
            root = "root";
            nodes = lib.mapAttrs (_: moved) (removeAttrs lock.nodes [ "root" ]) // {
              entropy = moved lock.nodes.root // {
                locked = repo // {
                  inherit (self) rev narHash lastModified;
                };
                original = repo // {
                  ref = "nixos-port";
                };
              };
              root.inputs.entropy = "entropy";
            };
          }
        else
          null;
      # The sources that lock names, kept on the computer: rebuilding then
      # needs no download of them (the repository is private for now).
      # Inputs' own inputs too (nixos-raspberrypi has some).
      flakeSources =
        let
          all = ins: lib.concatMap (i: [ i.outPath ] ++ all (removeAttrs (i.inputs or { }) [ "self" ])) (lib.attrValues ins);
        in
        lib.unique ([ self.outPath ] ++ all (removeAttrs inputs [ "self" ]));
      # Each edition: its modules, and the same as Nix text for an installed
      # system's configuration.nix.
      editions = {
        default = {
          modules = [ ];
          configuration = "";
        };
        gaming = {
          modules = [ { entropy.profiles.gaming.enable = true; } ];
          configuration = "entropy.profiles.gaming.enable = true;";
        };
      };
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ self.overlays.default ];
      };

      # The system the installer puts on a computer: the same as an installed
      # /etc/nixos (templates/system) builds, so the live USB carries it
      # ready-made and installs it offline without building anything.
      installedSystem =
        modules: encrypted:
        lib.nixosSystem {
          modules = [
            self.nixosModules.default
            ./templates/system/configuration.nix
            {
              nixpkgs.hostPlatform = system;
              networking.hostName = "entropy";
              entropy.enable = true;
              entropy.system.settings = { };
              entropy.disk = {
                enable = true;
                inherit encrypted;
              };
            }
          ]
          ++ modules;
        };

      # One NixOS system per edition, each with the live-ISO settings on top
      # and that edition's installed systems for the installer.
      liveSystem =
        { modules, configuration }:
        lib.nixosSystem {
          modules = [
            self.nixosModules.default
            ./nix/iso/live.nix
            ./nix/iso/installer.nix
            {
              nixpkgs.hostPlatform = system;
              entropy.installer.configuration = configuration;
              entropy.installer.systems = {
                plain = (installedSystem modules false).config.system.build.toplevel;
                encrypted = (installedSystem modules true).config.system.build.toplevel;
              };
            }
          ]
          ++ modules;
        };
    in
    {
      # Everything Entropy builds, available to any nixpkgs as pkgs.entropy.*
      overlays.default = final: _prev: {
        entropy = final.lib.makeScope final.newScope (self': {
          pinnacle = self'.callPackage ./nix/packages/pinnacle.nix { src = pinnacle; };
          theme = self'.callPackage ./nix/packages/theme.nix { };
          pinnacle-config = self'.callPackage ./nix/packages/pinnacle-config.nix { pinnacleSrc = pinnacle; };
          session = self'.callPackage ./nix/packages/session.nix { };
          keyboard = self'.callPackage ./nix/packages/keyboard.nix { };
          shell = self'.callPackage ./nix/packages/shell.nix { };
          wallpapers = self'.callPackage ./nix/packages/wallpapers.nix { };
          plymouth-theme = self'.callPackage ./nix/packages/plymouth-theme.nix { };
          cursor-theme = self'.callPackage ./nix/packages/cursor-theme.nix { };
          icon-theme = self'.callPackage ./nix/packages/icon-theme.nix { };
          # swaylock that falls back to /etc/swaylock/config (our theme), not
          # its own store path, which nothing can write to.
          swaylock = final.swaylock.overrideAttrs (old: {
            postPatch = (old.postPatch or "") + ''
              substituteInPlace main.c \
                --replace-fail 'SYSCONFDIR "/swaylock/config"' '"/etc/swaylock/config"'
            '';
          });
          ladybird = self'.callPackage ./nix/packages/ladybird.nix { inherit (final) ladybird; };
          # The killer apps, at the release tags pinned in inputs.
          killer = self'.callPackage ./nix/packages/killer.nix {
            srcs = {
              inherit (inputs)
                app_killer
                bot_killer
                chat_killer
                file_killer
                play_killer
                text_killer
                top_killer
                video_killer
                ;
            };
          };
        });
      };

      # Add Entropy to any NixOS system:  imports = [ entropy.nixosModules.default ];
      # then set  entropy.enable = true;
      nixosModules.default = {
        imports = [ ./nix/modules ];
        entropy.flakeLock = flakeLock;
        system.extraDependencies = flakeSources;
        nixpkgs.overlays = [ self.overlays.default ];
        # Firmware Entropy_OS may not ship but Settings › Network can download
        # onto the computer (system-settings.nix): only these licences are
        # allowed; everything else stays free.
        nixpkgs.config.allowUnfreePredicate = lib.mkDefault (
          pkg:
          builtins.elem (lib.getName pkg) [
            "broadcom-bt-firmware"
            "b43-firmware"
          ]
        );
        # Which commit this is, so the system knows when there's a newer one.
        entropy.updates.revision = self.rev or "unknown";
      };

      # Entropy_OS on a Raspberry Pi 5, with its board support (nix/rpi/rpi5.nix).
      nixosModules.rpi5 = import ./nix/rpi/rpi5.nix inputs.nixos-raspberrypi;

      # An installed system's /etc/nixos:  nix flake init -t <this flake>#system
      templates.system = {
        path = ./templates/system;
        description = "An installed Entropy_OS system, with entropy.json for the choices made in Settings";
      };
      templates.rpi5 = {
        path = ./templates/rpi5;
        description = "Entropy_OS on a Raspberry Pi 5, as its SD card image sets it up";
      };
      templates.default = self.templates.system;

      nixosConfigurations = {
        # Raspberry Pi 5 (aarch64), as an SD card image: packages.aarch64-linux.rpi5-image.
        rpi5 = lib.nixosSystem {
          modules = [
            self.nixosModules.default
            self.nixosModules.rpi5
            ./templates/rpi5/configuration.nix
            {
              nixpkgs.hostPlatform = "aarch64-linux";
              entropy.system.settings = lib.importJSON ./templates/rpi5/entropy.json;
            }
          ];
        };
        live = liveSystem editions.default;
        live-gaming = liveSystem editions.gaming;
        # What the installer installs (also: what an installed /etc/nixos builds).
        installed = installedSystem [ ] false;
      };

      packages.${system} = {
        inherit (pkgs.entropy)
          pinnacle
          theme
          pinnacle-config
          session
          keyboard
          shell
          wallpapers
          plymouth-theme
          cursor-theme
          icon-theme
          ;
        default = pkgs.entropy.session;
        iso = self.nixosConfigurations.live.config.system.build.isoImage;
        iso-gaming = self.nixosConfigurations.live-gaming.config.system.build.isoImage;
      };

      packages.aarch64-linux.rpi5-image = self.nixosConfigurations.rpi5.config.system.build.sdImage;

      checks.${system} = {
        inherit (pkgs.entropy) theme session keyboard;
        # The full desktop must evaluate and build as a NixOS system.
        system = self.nixosConfigurations.live.config.system.build.toplevel;
        # Settings › Memory's choices become the system's swap (the VM tests
        # can't show this: their VMs replace swapDevices).
        memory-setting =
          let
            with_ = swap: (installedSystem [ { entropy.system.settings.swap = swap; } ] false).config;
            custom = with_ 16;
            none = with_ "none";
            auto = with_ "auto";
            files = cfg: map (d: { inherit (d) device size; }) cfg.swapDevices;
            ok =
              files custom == [
                {
                  device = "/var/lib/swapfile";
                  size = 16384;
                }
              ]
              && custom.zramSwap.enable
              && !none.zramSwap.enable
              && files none == [ ]
              && auto.zramSwap.enable
              && files auto == [ ];
          in
          assert lib.assertMsg ok "Settings › Memory's swap setting didn't become the expected swap";
          pkgs.runCommand "memory-setting" { } "touch $out";
        # Settings › Network › Extra firmware: nothing non-free unless chosen,
        # and each choice adds its firmware (evaluated only: building it
        # downloads from Broadcom's and Microsoft's servers).
        firmware-setting =
          let
            names =
              firmware:
              map lib.getName (
                lib.flatten
                  (installedSystem [ { entropy.system.settings.firmware = firmware; } ] false)
                  .options.hardware.firmware.definitions
              );
            plain = names [ ];
            both = names [
              "broadcom-bt"
              "b43"
            ];
            ok =
              !(builtins.elem "b43-firmware" plain)
              && !(builtins.elem "broadcom-bt-firmware" plain)
              && builtins.elem "b43-firmware" both
              && builtins.elem "broadcom-bt-firmware" both;
          in
          assert lib.assertMsg ok "Settings › Network's firmware setting didn't add the expected firmware";
          pkgs.runCommand "firmware-setting" { } "touch $out";
        # Flatpak is off until asked for; then the service and Flathub are on.
        flatpak-setting =
          let
            sys = on: (installedSystem [ { entropy.system.settings.flatpak = on; } ] false).config;
            off = sys false;
            on = sys true;
            ok =
              !off.services.flatpak.enable
              && !(off.systemd.services ? entropy-flathub)
              && on.services.flatpak.enable
              && on.systemd.services ? entropy-flathub;
          in
          assert lib.assertMsg ok "The flatpak setting didn't turn Flatpak on and off";
          pkgs.runCommand "flatpak-setting" { } "touch $out";
        # Boots a VM into the desktop and takes screenshots (see the file).
        desktop = import ./tests/desktop.nix {
          inherit pkgs;
          # The test reuses `pkgs` (which has the overlay), so import the module alone.
          entropyModule = ./nix/modules;
        };
        # Plays the boot splash on a VM's console and takes screenshots.
        boot-splash = import ./tests/boot-splash.nix {
          inherit pkgs;
          entropyModule = ./nix/modules;
        };
        # Installs on a blank disk three ways and boots each (see the file).
        installer = import ./tests/installer.nix {
          inherit pkgs;
          entropyModule = {
            imports = [ ./nix/modules ];
            entropy.flakeLock = flakeLock;
          };
          installerModule = ./nix/iso/installer.nix;
          # The installed systems plus the test driver's shell.
          installed =
            encrypted:
            (installedSystem [
              (
                { modulesPath, ... }:
                {
                  imports = [
                    "${modulesPath}/testing/test-instrumentation.nix"
                    "${modulesPath}/profiles/qemu-guest.nix"
                  ];
                }
              )
            ] encrypted).config.system.build.toplevel;
        };
        # Boots to the login screen and logs in with the on-screen keyboard.
        greeter = import ./tests/greeter.nix {
          inherit pkgs;
          entropyModule = ./nix/modules;
        };
      };

      formatter.${system} = pkgs.nixfmt;
    };
}
