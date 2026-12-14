# End-to-end test: boot a VM with Entropy_OS, log in through greetd, and check
# the Pinnacle session, its config and the shared services come up. Takes
# screenshots of the desktop, the dock, Settings, the step menu and the
# on-screen keyboard.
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
  testLib = import ./lib.nix { inherit pkgs; };
  openKeyboard = testLib.taps "open-keyboard" [ "Open" ];
  # Point at the step menu's second step, then at the step it opens.
  hoverMenu = pkgs.writeText "hover-menu" "move 60 118\nsleep 800\nmove 290 118\nsleep 800\n";
  # The dock's corner block, bottom-left (56 px blocks, 6 px margin).
  dockCorner = pkgs.writeText "dock-corner" "tap 34 766\nsleep 500\n";
  # Empty desktop, away from the dock: a right-click there opens the menu.
  desktopRightClick = pkgs.writeText "desktop-right-click" "move 600 300\nsleep 300\nrtap 600 300\nsleep 500\n";
  # A small SVG, tiled: shows the desktop reading [desktop] from shell.toml.
  testWallpaper = pkgs.writeText "diamond.svg" ''
    <svg xmlns="http://www.w3.org/2000/svg" width="120" height="120" viewBox="0 0 120 120">
    <rect width="120" height="120" fill="#120606"/>
    <path d="M60 20 L100 60 L60 100 L20 60 Z" fill="none" stroke="#e11622" stroke-width="3"/>
    <circle cx="60" cy="60" r="6" fill="#e11622"/></svg>
  '';
  setWallpaper = pkgs.writeShellScript "set-wallpaper" ''
    mkdir -p ~/.config/entropy
    printf '\n[desktop]\nwallpaper = "%s"\nfit = "tile"\n' ${testWallpaper} >> ~/.config/entropy/shell.toml
  '';
  typeHiOk = testLib.taps "type-hi-ok" [ "Shift" "h" "i" "Shift" "1" "Space" "o" "k" "Enter" ];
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
        testLib.vpointer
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
        for unit in ["entropy-desktop", "entropy-notifications", "entropy-idle", "entropy-polkit", "entropy-dock"]:
            machine.wait_until_succeeds(as_alice(f"systemctl --user is-active {unit}"), timeout=120)
        machine.succeed(as_alice("systemctl --user is-active entropy-user-defaults"))

    with subtest("per-user theme defaults were seeded"):
        machine.succeed("test -f /home/alice/.config/qt6ct/qt6ct.conf")
        machine.succeed("grep -q /etc/entropy/theme /home/alice/.config/gtk-4.0/gtk.css")

    with subtest("system theme files are in place"):
        machine.succeed("test -f /etc/entropy/theme/palette.toml")
        machine.succeed("test -f /etc/entropy/pinnacle/pinnacle.toml")
        machine.succeed("niri validate --config /etc/entropy/niri/config.kdl")

    with subtest("the dock is on the empty desktop"):
        globals = machine.succeed(as_alice("systemd-run --user --wait --pipe --quiet wayland-info"))
        for proto in ["zwlr_foreign_toplevel_manager_v1", "ext_workspace_manager_v1"]:
            if proto not in globals:
                print(f"note: Pinnacle has no {proto}; the dock works without it")
        machine.sleep(10)
        machine.screenshot("dock")

    with subtest("Settings opens in a terminal"):
        spawn("alacritty -e entropy-settings --page dock")
        machine.wait_until_succeeds("pgrep -u alice -x entropy-setting", timeout=60)
        machine.sleep(10)
        machine.screenshot("settings")
        machine.succeed("pkill -u alice -x entropy-setting")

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
        machine.wait_until_succeeds("pgrep -u alice -x entropy-stepmen", timeout=60)
        machine.sleep(10)
        machine.screenshot("step-menu")
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${hoverMenu}"))
        machine.sleep(5)
        machine.screenshot("step-menu-submenu")
        # Running it again closes it.
        spawn("entropy-menu")
        machine.wait_until_fails("pgrep -u alice -x entropy-stepmen", timeout=60)

    with subtest("the dock's corner block opens the step menu"):
        # Windows cover the dock (it is under them), so tap where the corner
        # block is only if nothing is there: close the test windows first.
        machine.succeed("pkill -u alice -x alacritty || true; pkill -u alice -x foot || true")
        machine.sleep(5)
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${dockCorner}"))
        machine.wait_until_succeeds("pgrep -u alice -x entropy-stepmen", timeout=60)
        machine.sleep(8)
        machine.screenshot("dock-menu")
        spawn("entropy-menu")
        machine.wait_until_fails("pgrep -u alice -x entropy-stepmen", timeout=60)

    with subtest("right-click on the empty desktop opens the step menu"):
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${desktopRightClick}"))
        machine.wait_until_succeeds("pgrep -u alice -x entropy-stepmen", timeout=60)
        machine.sleep(8)
        machine.screenshot("desktop-menu")
        print(machine.succeed("journalctl -b --no-pager -o cat _UID=1000 | grep -E 'right-click at|background [0-9]' || true"))
        print(machine.succeed("pgrep -a -u alice -x entropy-stepmen || true"))
        spawn("entropy-menu")
        machine.wait_until_fails("pgrep -u alice -x entropy-stepmen", timeout=60)

    with subtest("on-screen keyboard types through Pinnacle"):
        spawn("foot kb-sink")
        machine.wait_until_succeeds("pgrep -u alice -f 'cat'", timeout=60)
        machine.sleep(10)
        spawn("entropy-keyboard")
        machine.wait_until_succeeds("ls /run/user/1000/entropy-keyboard-*.pid", timeout=60)
        machine.sleep(10)
        machine.screenshot("keyboard-button")
        # It starts as a button in the corner; tap it to open the keyboard.
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${openKeyboard}"))
        machine.sleep(10)
        machine.screenshot("keyboard")
        # Our Pinnacle patch adds the protocol the keyboard types through.
        globals = machine.succeed(as_alice("systemd-run --user --wait --pipe --quiet wayland-info"))
        assert "zwp_virtual_keyboard_manager_v1" in globals, "Pinnacle lacks zwp_virtual_keyboard_manager_v1"
        # Click keys with a pointer on the outer display; they should reach foot.
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${typeHiOk}"))
        try:
            machine.wait_until_succeeds("grep -qx 'Hi! ok' /tmp/kb-typed.txt", timeout=60)
        except Exception:
            machine.screenshot("keyboard-typing-failed")
            print(machine.execute("od -c /tmp/kb-typed.txt; journalctl -b --no-pager -o cat _UID=1000 | grep -iv egl | tail -n 60")[1])
            raise
        spawn("entropy-keyboard --toggle")
        machine.sleep(5)
        machine.screenshot("keyboard-hidden")

    with subtest("the desktop shows a wallpaper"):
        machine.succeed("pkill -u alice -x foot || true")
        machine.succeed(as_alice("${setWallpaper}"))
        # The desktop checks shell.toml every two seconds.
        machine.wait_until_succeeds("journalctl -b --no-pager -o cat _UID=1000 | grep -q 'wallpaper ${testWallpaper}'", timeout=60)
        machine.sleep(5)
        machine.screenshot("wallpaper")
  '';
}
