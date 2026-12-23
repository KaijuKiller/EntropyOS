{
  description = "Entropy_OS: a red-and-black NixOS desktop built on the Pinnacle compositor";

  inputs = {
    # The NixOS release channel. Its tarball is served from NixOS's own CDN
    # and pins to an immutable URL in flake.lock.
    nixpkgs.url = "https://channels.nixos.org/nixos-26.11/nixexprs.tar.xz";

    # Pinnacle, pinned to the reviewed commit (v0.2.4). Bump this together with
    # the two `rev`s in config/pinnacle/Cargo.toml; see README "Updating Pinnacle".
    pinnacle = {
      url = "git+https://github.com/pinnacle-comp/pinnacle?rev=c41cae17df9f2d7acb3f51d6309952ad45687cd1&shallow=1";
      flake = false;
    };

    # The killer apps, each at its latest release tag. `nix flake update`
    # (Settings > Update now) keeps the tag; bump the tag here for a new release.
    app_killer = { url = "https://github.com/KaijuKiller/app_killer/archive/refs/tags/v0.7.1.tar.gz"; flake = false; };
    chat_killer = { url = "https://github.com/KaijuKiller/chat_killer/archive/refs/tags/v0.7.2.tar.gz"; flake = false; };
    file_killer = { url = "https://github.com/KaijuKiller/file_killer/archive/refs/tags/v0.3.1.tar.gz"; flake = false; };
    play_killer = { url = "https://github.com/KaijuKiller/play_killer/archive/refs/tags/v1.1.0.tar.gz"; flake = false; };
    text_killer = { url = "https://github.com/KaijuKiller/text_killer/archive/refs/tags/v1.4.2.tar.gz"; flake = false; };
    top_killer = { url = "https://github.com/KaijuKiller/top_killer/archive/refs/tags/v0.1.3.tar.gz"; flake = false; };
    video_killer = { url = "https://github.com/KaijuKiller/video_killer/archive/refs/tags/v0.4.0.tar.gz"; flake = false; };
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
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ self.overlays.default ];
      };

      # One NixOS system per edition, each with the live-ISO settings on top.
      liveSystem =
        modules:
        lib.nixosSystem {
          modules = [
            self.nixosModules.default
            ./nix/iso/live.nix
            { nixpkgs.hostPlatform = system; }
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
          ladybird = self'.callPackage ./nix/packages/ladybird.nix { inherit (final) ladybird; };
          # The killer apps, at the release tags pinned in inputs.
          killer = self'.callPackage ./nix/packages/killer.nix {
            srcs = {
              inherit (inputs)
                app_killer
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
        nixpkgs.overlays = [ self.overlays.default ];
      };

      # An installed system's /etc/nixos:  nix flake init -t <this flake>#system
      templates.system = {
        path = ./templates/system;
        description = "An installed Entropy_OS system, with entropy.json for the choices made in Settings";
      };
      templates.default = self.templates.system;

      nixosConfigurations = {
        live = liveSystem [ ];
        live-gaming = liveSystem [ { entropy.profiles.gaming.enable = true; } ];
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

      checks.${system} = {
        inherit (pkgs.entropy) theme session keyboard;
        # The full desktop must evaluate and build as a NixOS system.
        system = self.nixosConfigurations.live.config.system.build.toplevel;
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
        # Boots to the login screen and logs in with the on-screen keyboard.
        greeter = import ./tests/greeter.nix {
          inherit pkgs;
          entropyModule = ./nix/modules;
        };
      };

      formatter.${system} = pkgs.nixfmt;
    };
}
