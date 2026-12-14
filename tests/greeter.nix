# The login screen: boot to greetd, type the user name on the on-screen
# keyboard and the password on the physical one, and check the session starts.
#
#   nix build .#checks.x86_64-linux.greeter -L
#   (screenshots land in ./result/)
#
# If the VM can't run the graphical greeter (it needs a GPU niri can render
# with), entropy-greeter falls back to tuigreet on the console; the test then
# logs in there instead and says so.
{ pkgs, entropyModule }:
let
  testLib = import ./lib.nix { inherit pkgs; };
  typeAlice = testLib.taps "type-alice" [ "a" "l" "i" "c" "e" "Enter" ];
in

pkgs.testers.runNixOSTest {
  name = "entropy-greeter";

  nodes.machine = {
    imports = [ entropyModule ];
    entropy.enable = true;

    users.users.alice = {
      isNormalUser = true;
      password = "entropy";
      uid = 1000;
    };

    environment.systemPackages = [ testLib.vpointer ];
    virtualisation = {
      memorySize = 4096;
      cores = 4;
      qemu.options = [
        "-vga none"
        "-device virtio-gpu-pci"
      ];
    };
  };

  testScript = ''
    def as_greeter(cmd):
        # Inside the greeter's niri session.
        return (
            "su greeter -s /bin/sh -c '"
            "export XDG_RUNTIME_DIR=/run/user/$(id -u); "
            "export WAYLAND_DISPLAY=$(cd $XDG_RUNTIME_DIR && ls wayland-? | head -n1); "
            "export NIRI_SOCKET=$(ls $XDG_RUNTIME_DIR/niri.*.sock | head -n1); "
            f"{cmd}'"
        )

    def dump_logs():
        print(machine.execute("journalctl -b --no-pager -o cat _SYSTEMD_UNIT=greetd.service | tail -n 120")[1])

    start_all()
    machine.wait_for_unit("greetd.service")

    with subtest("the login screen appears"):
        try:
            machine.wait_until_succeeds("pgrep -u greeter -x tuigreet", timeout=300)
        except Exception:
            dump_logs()
            raise
        graphical = machine.execute("pgrep -u greeter -x niri")[0] == 0
        print(f"graphical greeter: {graphical}")
        if graphical:
            print(machine.execute(as_greeter("niri msg outputs; niri msg windows; niri msg layers"))[1])
        print(machine.execute("ls -la /dev/dri; loginctl list-sessions; journalctl -b --no-pager -o cat -t entropy-greeter | tail -n 80")[1])
        machine.sleep(15)
        machine.screenshot("greeter")

    with subtest("user name"):
        if graphical:
            # On the on-screen keyboard, through niri's virtual-keyboard support.
            machine.wait_until_succeeds(as_greeter("ls $XDG_RUNTIME_DIR/entropy-keyboard-*.pid"), timeout=60)
            machine.succeed(as_greeter("vpointer < ${typeAlice}"))
        else:
            machine.send_chars("alice\n")
        machine.sleep(5)
        machine.screenshot("greeter-password")

    with subtest("password, and the session starts"):
        machine.send_chars("entropy\n")
        try:
            machine.wait_until_succeeds(
                "journalctl -b -o cat | grep -q 'session opened for user alice'", timeout=120
            )
        except Exception:
            machine.screenshot("greeter-login-failed")
            dump_logs()
            raise
        if graphical:
            machine.wait_until_fails("pgrep -u greeter -x niri", timeout=60)
  '';
}
