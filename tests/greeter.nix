# The login screen.
#
#   nix build .#checks.x86_64-linux.greeter -L
#   (screenshots land in ./result/)
#
# The real greeter runs in niri, and niri won't render with a software
# renderer, which is all the test VM's GPU offers. So the test uses two VMs:
#
#   kiosk     runs the login screen itself (Ghostty with tuigreet, and the
#             on-screen keyboard) under a software-rendered sway instead of
#             niri. The user name is typed on the on-screen keyboard and the
#             password on the physical one, and the session must start.
#   fallback  runs the real configuration. niri finds no screen it can use,
#             so entropy-greeter must fall back to tuigreet on the text
#             console, and logging in there must work.
{ pkgs, entropyModule }:
let
  testLib = import ./lib.nix { inherit pkgs; };
  openKeyboard = testLib.taps "open-keyboard" [ "Open" ];
  typeAlice = testLib.taps "type-alice" [ "a" "l" "i" "c" "e" "Enter" ];
  palette = pkgs.lib.importTOML ../theme/palette.toml;

  common = {
    imports = [ entropyModule ];
    entropy.enable = true;
    entropy.boot.splash = false; # TEMP-COMPARE
    users.users.alice = {
      isNormalUser = true;
      password = "entropy";
      uid = 1000;
    };
    virtualisation.qemu.options = [
      "-vga none"
      "-device virtio-gpu-pci"
    ];
  };
in

pkgs.testers.runNixOSTest {
  name = "entropy-greeter";

  nodes.kiosk =
    { config, pkgs, ... }:
    let
      swayConfig = pkgs.writeText "greeter-sway.conf" ''
        output * bg ${palette.login.background} solid_color
        default_border none
        exec ${pkgs.lib.getExe pkgs.entropy.keyboard}
        exec ${config.entropy.greeter.kiosk}
      '';
    in
    {
      imports = [ common ];
      services.greetd.settings.default_session.command = pkgs.lib.mkForce (
        toString (
          pkgs.writeShellScript "test-greeter" ''
            export ENTROPY_GREETER_FLAG=$XDG_RUNTIME_DIR/greeter-flag
            export ENTROPY_GREETER_QUIT="${pkgs.sway}/bin/swaymsg exit"
            export WLR_RENDERER=pixman LIBGL_ALWAYS_SOFTWARE=1
            exec ${pkgs.systemd}/bin/systemd-cat -t entropy-greeter ${pkgs.sway}/bin/sway -c ${swayConfig}
          ''
        )
      );
      environment.systemPackages = [
        testLib.vpointer
        pkgs.sway # swaymsg
      ];
      virtualisation = {
        memorySize = 3072;
        cores = 4;
      };
    };

  nodes.fallback = {
    imports = [ common ];
    virtualisation = {
      memorySize = 2048;
      cores = 2;
    };
  };

  testScript = ''
    def as_greeter(cmd):
        # Inside the greeter's compositor.
        return (
            "su greeter -s /bin/sh -c '"
            "export XDG_RUNTIME_DIR=/run/user/$(id -u); "
            "export WAYLAND_DISPLAY=$(cd $XDG_RUNTIME_DIR && ls wayland-? | head -n1); "
            f"{cmd}'"
        )

    def dump_logs(m):
        print(m.execute("journalctl -b --no-pager -o cat _SYSTEMD_UNIT=greetd.service | tail -n 60")[1])
        print(m.execute("journalctl -b --no-pager -o cat -t entropy-greeter | tail -n 100")[1])

    def log_in(m, name):
        m.send_chars("entropy\n")
        try:
            m.wait_until_succeeds(
                "journalctl -b -o cat | grep -q 'session opened for user alice'", timeout=180
            )
        except Exception:
            m.screenshot(f"{name}-login-failed")
            dump_logs(m)
            raise

    start_all()

    with subtest("kiosk: the login screen appears, with the keyboard button"):
        kiosk.wait_for_unit("greetd.service")
        try:
            kiosk.wait_until_succeeds("pgrep -u greeter -x tuigreet", timeout=300)
            kiosk.wait_until_succeeds(as_greeter("ls $XDG_RUNTIME_DIR/entropy-keyboard-*.pid"), timeout=60)
        except Exception:
            kiosk.screenshot("greeter-failed")
            dump_logs(kiosk)
            raise
        # Ghostty is slow to draw with software rendering.
        kiosk.wait_until_succeeds(
            as_greeter("SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock | head -n1) swaymsg -t get_tree | grep -q ghostty"),
            timeout=120,
        )
        kiosk.sleep(30)
        kiosk.screenshot("greeter")

    with subtest("kiosk: the button opens the keyboard"):
        kiosk.succeed(as_greeter("vpointer < ${openKeyboard}"))
        kiosk.sleep(20)
        kiosk.screenshot("greeter-keyboard")

    with subtest("kiosk: user name on the on-screen keyboard"):
        kiosk.succeed(as_greeter("vpointer < ${typeAlice}"))
        kiosk.sleep(20)
        kiosk.screenshot("greeter-password")

    with subtest("kiosk: password, and the session starts"):
        log_in(kiosk, "greeter")
        kiosk.wait_until_fails("pgrep -u greeter -x sway", timeout=60)

    with subtest("fallback: no usable screen, so the text login appears"):
        fallback.wait_for_unit("greetd.service")
        try:
            fallback.wait_until_succeeds(
                "journalctl -b -o cat -t entropy-greeter | grep -q 'niri has no screen'", timeout=300
            )
            fallback.wait_until_fails("pgrep -u greeter -x niri", timeout=60)
            fallback.wait_until_succeeds("pgrep -u greeter -x tuigreet", timeout=60)
        except Exception:
            fallback.screenshot("fallback-failed")
            dump_logs(fallback)
            raise
        fallback.sleep(5)
        fallback.screenshot("fallback")

    with subtest("fallback: logging in on the console works"):
        fallback.send_chars("alice\n")
        fallback.sleep(3)
        log_in(fallback, "fallback")
  '';
}
