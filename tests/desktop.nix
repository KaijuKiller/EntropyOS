# End-to-end test: boot a VM with Entropy_OS, log in through greetd, and check
# the Pinnacle session, its config and the shared services come up. Takes
# screenshots of the desktop, the step menu and the on-screen keyboard.
#
#   nix build .#checks.x86_64-linux.desktop -L
#   (screenshots land in ./result/)
#
# Much faster with KVM; without it QEMU emulates the CPU and this takes a while.
#
# The test VM's virtual GPU has no 3D acceleration, so it has no DRM render
# node, which Pinnacle needs to drive a display directly. So the login session
# starts a software-rendered sway first and runs the real Entropy session inside
# it: Pinnacle then uses its nested (winit) backend. Everything from greetd and
# entropy-session onwards is the same as on real hardware, except that Pinnacle
# runs without --session (which would ignore the outer display), so the test
# shares Pinnacle's display with the user services itself.
{ pkgs, entropyModule }:
let
  # The keyboard's test driver (apps/keyboard/examples/vpointer.rs): a virtual
  # pointer on the outer display, so clicks reach Pinnacle like a real mouse's.
  vpointer = pkgs.entropy.keyboard.overrideAttrs (old: {
    pname = "entropy-keyboard-vpointer";
    cargoBuildFlags = [ "--example" "vpointer" ];
    doCheck = false;
    installPhase = ''
      runHook preInstall
      install -Dm755 "$(find . -path '*/release/examples/vpointer' -type f | head -n1)" $out/bin/vpointer
      runHook postInstall
    '';
  });
  # Shift h i Shift 1 Space o k Enter, at 1280x800 with the keyboard 312 px tall
  # (key centres from the keyboard's own layout).
  typeHiOk = pkgs.writeText "kb-taps" (
    pkgs.lib.concatMapStrings (xy: "tap ${xy}\nsleep 300\n") [
      "101 702" "620 644" "767 586" "101 702" "136 528" "563 760" "851 586" "790 644" "1179 644"
    ]
  );
  outerDisplay = pkgs.writeText "outer-sway.conf" ''
    output * bg #202020 solid_color
    default_border none
    exec /run/current-system/sw/bin/entropy-session
  '';
in

pkgs.testers.runNixOSTest {
  name = "entropy-desktop";

  nodes.machine =
    { pkgs, ... }:
    {
      imports = [ entropyModule ];
      entropy.enable = true;

      users.users.alice = {
        isNormalUser = true;
        password = "entropy";
        uid = 1000;
      };
      # Log straight in, as the live ISO does (but inside the outer display, above).
      services.greetd.settings.initial_session = {
        user = "alice";
        command = "env WLR_RENDERER=pixman LIBGL_ALWAYS_SOFTWARE=1 ${pkgs.sway}/bin/sway -c ${outerDisplay}";
      };

      systemd.user.services.pinnacle.serviceConfig = {
        ExecStart = [
          ""
          "${pkgs.entropy.pinnacle}/bin/pinnacle"
        ];
        # What --session would do: point the session's services at Pinnacle's
        # display (the newest wayland-N socket; the outer sway has wayland-1).
        ExecStartPost = pkgs.writeShellScript "share-pinnacle-display" ''
          sock=$(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$' | sort -V | tail -n1)
          systemctl --user set-environment WAYLAND_DISPLAY="$sock"
        '';
      };

      environment.systemPackages = [
        pkgs.foot
        pkgs.wayland-utils # wayland-info
        vpointer
        # Records what the keyboard test types.
        (pkgs.writeShellScriptBin "kb-sink" "stty -echo; exec cat > /tmp/kb-typed.txt")
        # What the test windows show.
        (pkgs.writeShellScriptBin "demo-hello" "echo Entropy_OS; echo; ls --color=always /etc/entropy; sleep 600")
        (pkgs.writeShellScriptBin "demo-colors" ''
          printf '\033[31mred \033[32mgreen \033[33myellow \033[34mblue \033[35mmagenta \033[36mcyan\033[0m\n'
          sleep 600
        '')
      ];
      virtualisation = {
        memorySize = 4096;
        cores = 4;
        resolution = {
          x = 1600;
          y = 900;
        };
        qemu.options = [
          "-vga none"
          "-device virtio-gpu-pci"
        ];
      };
    };

  testScript = ''
    def as_alice(cmd):
        return f"su - alice -c 'XDG_RUNTIME_DIR=/run/user/1000 {cmd}'"

    def dump_logs():
        # Shown when something fails: what greetd, the session and Pinnacle said.
        print(machine.execute("journalctl -b --no-pager -o cat _SYSTEMD_UNIT=greetd.service + _UID=1000 | tail -n 150")[1])
        print(machine.execute("ls -la /run/user/1000 /dev/dri; loginctl list-sessions")[1])

    def spawn(cmd):
        # Run inside the session: systemd's user environment has WAYLAND_DISPLAY.
        machine.succeed(as_alice(f"systemd-run --user --collect {cmd}"))

    start_all()
    machine.wait_for_unit("greetd.service")

    with subtest("Pinnacle starts with the Entropy config"):
        try:
            machine.wait_until_succeeds("pgrep -u alice -x .pinnacle-wrapp", timeout=300)
            machine.wait_until_succeeds("pgrep -u alice -f entropy-pinnacle-config", timeout=300)
        except Exception:
            dump_logs()
            raise

    with subtest("shared session services run"):
        for unit in ["entropy-wallpaper", "entropy-notifications", "entropy-idle", "entropy-polkit"]:
            machine.wait_until_succeeds(as_alice(f"systemctl --user is-active {unit}"), timeout=120)
        machine.succeed(as_alice("systemctl --user is-active entropy-user-defaults"))

    with subtest("per-user theme defaults were seeded"):
        machine.succeed("test -f /home/alice/.config/qt6ct/qt6ct.conf")
        machine.succeed("grep -q /etc/entropy/theme /home/alice/.config/gtk-4.0/gtk.css")

    with subtest("system theme files are in place"):
        machine.succeed("test -f /etc/entropy/theme/palette.toml")
        machine.succeed("test -f /etc/entropy/pinnacle/pinnacle.toml")
        machine.succeed("niri validate --config /etc/entropy/niri/config.kdl")

    with subtest("windows open in the session"):
        spawn("alacritty -e demo-hello")
        machine.sleep(10)
        spawn("alacritty -e demo-colors")
        machine.sleep(10)
        spawn("foot demo-hello")
        machine.wait_until_succeeds("pgrep -u alice -x foot", timeout=60)
        machine.sleep(15)
        machine.screenshot("desktop")

    with subtest("step menu opens"):
        spawn("entropy-menu")
        machine.wait_until_succeeds("pgrep -u alice -x fuzzel", timeout=60)
        machine.sleep(10)
        machine.screenshot("step-menu")
        machine.succeed("pkill -u alice -x fuzzel || true")

    with subtest("on-screen keyboard types through Pinnacle"):
        spawn("foot kb-sink")
        machine.wait_until_succeeds("pgrep -u alice -f 'cat'", timeout=60)
        machine.sleep(10)
        spawn("entropy-keyboard")
        machine.wait_until_succeeds("ls /run/user/1000/entropy-keyboard-*.pid", timeout=60)
        machine.sleep(10)
        machine.screenshot("keyboard")
        # Our Pinnacle patch adds the protocol the keyboard types through.
        globals = machine.succeed(as_alice("systemd-run --user --wait --pipe --quiet wayland-info"))
        assert "zwp_virtual_keyboard_manager_v1" in globals, "Pinnacle lacks zwp_virtual_keyboard_manager_v1"
        # Click keys with a pointer on the outer display; they should reach foot.
        machine.succeed(as_alice(f"WAYLAND_DISPLAY=wayland-1 vpointer < ${typeHiOk}"))
        try:
            machine.wait_until_succeeds("grep -qx 'Hi! ok' /tmp/kb-typed.txt", timeout=60)
        except Exception:
            machine.screenshot("keyboard-typing-failed")
            print(machine.execute("od -c /tmp/kb-typed.txt; journalctl -b --no-pager -o cat _UID=1000 | grep -iv egl | tail -n 60")[1])
            raise
        spawn("entropy-keyboard --toggle")
        machine.sleep(5)
        machine.screenshot("keyboard-hidden")
  '';
}
