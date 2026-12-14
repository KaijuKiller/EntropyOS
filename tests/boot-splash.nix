# The boot splash: starts Plymouth with the Entropy theme on a booted VM's
# console and screenshots each stage (drawing in, the name, the progress
# line, a password prompt, the split outro, and the shutdown screen).
#
#   nix build .#checks.x86_64-linux.boot-splash -L
#   (screenshots land in ./result/)
#
# Plymouth runs by hand here rather than during the VM's own boot, so the
# screenshots can be timed.
{ pkgs, entropyModule }:

pkgs.testers.runNixOSTest {
  name = "entropy-boot-splash";

  nodes.machine =
    { config, ... }:
    {
      imports = [ entropyModule ];
      # The splash alone, without the desktop.
      entropy.boot.splash = true;
      environment.systemPackages = [ config.boot.plymouth.package ];
      # Test VMs log to a serial console, which makes Plymouth fall back to
      # text; real machines rarely have one.
      boot.kernelParams = [ "plymouth.ignore-serial-consoles" ];
      virtualisation.resolution = {
        x = 1280;
        y = 800;
      };
    };

  testScript = ''
    import time

    machine.wait_for_unit("multi-user.target")
    # The outro hook ran when the boot-time splash quit.
    machine.succeed("systemctl show plymouth-quit -p ExecStartPre | grep -q entropy-outro")
    machine.succeed("systemctl stop getty@tty1 || true")
    # Load the display driver and let the console setup it triggers finish
    # first, or that redraws the console over the splash.
    machine.succeed("modprobe bochs && udevadm settle")
    machine.wait_until_succeeds("test -e /dev/dri/card0")
    machine.wait_until_fails("systemctl is-active systemd-vconsole-setup.service | grep -qx activating")
    time.sleep(3)

    def start(mode):
        machine.succeed(f"plymouthd --mode={mode} --tty=/dev/tty1 --pid-file=/run/plymouth/test.pid > /dev/null 2>&1")
        machine.succeed("plymouth show-splash")

    with subtest("the boot splash plays"):
        start("boot")
        time.sleep(1.0)
        machine.screenshot("splash-1-drawing")
        time.sleep(4.0)
        machine.screenshot("splash-2-name")
        time.sleep(6.0)
        machine.screenshot("splash-3-progress")

    with subtest("it asks for a disk password"):
        machine.execute("plymouth ask-for-password --prompt='DISK PASSWORD' > /tmp/answer &")
        time.sleep(2)
        machine.send_chars("hunter2")
        time.sleep(2)
        machine.screenshot("splash-4-password")
        machine.send_key("ret")
        machine.wait_until_succeeds("grep -qx hunter2 /tmp/answer", timeout=30)

    with subtest("it splits on the way out"):
        time.sleep(1)
        machine.succeed("plymouth update --status=entropy-outro")
        time.sleep(0.1)
        machine.screenshot("splash-5-split")
        time.sleep(1.0)
        machine.screenshot("splash-6-split-settled")
        machine.succeed("plymouth quit")
        machine.wait_until_fails("pgrep -x plymouthd")

    with subtest("shutdown shows the still lockup"):
        start("shutdown")
        time.sleep(3)
        machine.screenshot("splash-7-shutdown")
        machine.succeed("plymouth quit")
  '';
}
