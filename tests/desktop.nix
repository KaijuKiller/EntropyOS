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
  # (Two status lines, and each step has a 20 px tear-off strip above its rows.)
  # Steps open on click by default (Settings › Step menu): click Favorites,
  # then point into the step it opened.
  hoverMenu = pkgs.writeText "hover-menu" "move 60 124\nsleep 800\ntap 60 124\nsleep 800\nmove 290 124\nsleep 800\n";
  # The pin at the right of the main column's strip (the column is 210 px
  # wide at 8,8): tears it off where it is.
  tapPin = pkgs.writeText "tap-pin" "tap 206 20\nsleep 500\n";
  # Drag the panel by its strip, 500 right and 280 down, to 508,288.
  dragPanel = pkgs.writeText "drag-panel" "move 100 18\nsleep 300\npress\nsleep 200\nmove 300 150\nsleep 200\nmove 600 298\nsleep 500\nrelease\nsleep 500\n";
  # Its × then.
  closePanel = pkgs.writeText "close-panel" "tap 705 300\nsleep 500\n";
  # The dock's corner block, bottom-left (56 px blocks, 6 px margin).
  dockCorner = pkgs.writeText "dock-corner" "tap 34 766\nsleep 500\n";
  # Cells 1 and 2 of the dock's workspace grid (the block above the corner).
  dockWs1 = pkgs.writeText "dock-ws1" "tap 24 687\nsleep 500\n";
  dockWs2 = pkgs.writeText "dock-ws2" "tap 34 687\nsleep 500\n";
  tapEnter = testLib.taps "tap-enter" [ "Enter" ];
  # Down to the last row of Appearance (the mark), past the themes and apps.
  downToMark = testLib.taps "down-to-mark" (pkgs.lib.replicate 30 "j");
  # One mark on (l is →).
  nextMark = testLib.taps "next-mark" [ "l" ];
  # Empty desktop, away from the dock: a right-click there opens the menu.
  desktopRightClick = pkgs.writeText "desktop-right-click" "move 600 300\nsleep 300\nrtap 600 300\nsleep 500\n";
  # A built-in wallpaper: checks the package is installed where Settings looks,
  # and that its glyph outlines draw without fonts.
  builtinWallpaper = "/run/current-system/sw/share/backgrounds/entropy/signal.svg";
  setWallpaper = pkgs.writeShellScript "set-wallpaper" ''
    mkdir -p ~/.config/entropy
    printf '\n[desktop]\nwallpaper = "%s"\nfit = "fill"\n' ${builtinWallpaper} >> ~/.config/entropy/shell.toml
  '';
  # Workspace 2 gets its own wallpaper; the rest keep the desktop's.
  setWsWallpaper = pkgs.writeShellScript "set-ws-wallpaper" ''
    mkdir -p ~/.config/entropy
    printf '[workspaces]\nwallpapers = ["", "%s"]\n' ${builtinWallpaper} > ~/.config/entropy/shell.toml
  '';
  # The titlebar turned off, then back on with the Accent bar colours, as
  # Settings writes them (apps/shell/common/src/config.rs).
  titlebarOff = pkgs.writeShellScript "titlebar-off" ''
    mkdir -p ~/.config/entropy
    printf 'confirm_session=0\ntitlebar=off\n' > ~/.config/entropy/compositor
  '';
  titlebarRed = pkgs.writeShellScript "titlebar-red" ''
    printf 'confirm_session=0\ntitlebar=bar\ntitlebar_focused_bar=#d41f2f\ntitlebar_unfocused_bar=#8a1420\ntitlebar_close=#8a1420\n' > ~/.config/entropy/compositor
  '';
  typeHiOk = testLib.taps "type-hi-ok" [ "Shift" "h" "i" "Shift" "1" "Space" "o" "k" "Enter" ];
  outerDisplay = pkgs.writeText "outer-sway.conf" ''
    output * bg #202020 solid_color
    default_border none
    exec /run/current-system/sw/bin/entropy-session
  '';
  # Stands in for the installer's root helper: two disks, no installing.
  # play_killer's memory limit: a user scope with MemoryMax gets the ceiling
  # (the memory controller is delegated to the user's systemd).
  # A small FAT card with a game folder on it, plugged in during the test.
  sdCard = pkgs.runCommand "sd-card.img" { nativeBuildInputs = [ pkgs.dosfstools pkgs.mtools ]; } ''
    mkfs.vfat -C -n SDCARD $out 16384
    echo hello > game.txt
    mmd -i $out ::/Games
    mcopy -i $out game.txt ::/Games/game.txt
  '';
  scopeLimit = pkgs.writeShellScript "scope-limit" ''
    systemd-run --user --scope --quiet --collect -p MemoryMax=64M -- \
      sh -c 'cat "/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)/memory.max"'
  '';
  # The adjust screen on the test's one output (its name has a space).
  edgesWindow = pkgs.writeShellScript "edges-window" "exec entropy-edges 'Pinnacle Window'";
  # Wi-Fi as NetworkManager would list it, for the installer's Network page.
  fakeNmcli = pkgs.writeShellScriptBin "nmcli" ''
    case "$*" in
      *"WIFI-HW,WIFI radio"*) echo "enabled:enabled" ;;
      *"TYPE,STATE device"*) echo "wifi:disconnected" ;;
      *"TYPE,STATE,CONNECTION device"*) echo "wifi:disconnected:" ;;
      *"wifi list"*) printf ':Home-5G:82:WPA2\n:Home-2.4:64:WPA2\n:Cafe Guest:40:\n:DIRECT-6F:20:WPA2\n' ;;
      *) exit 1 ;;
    esac
  '';
  fakeInstallRun = pkgs.writeShellScript "fake-install-run" ''
    echo '[{"path":"/dev/nvme0n1","size":512110190592,"model":"Samsung 980","tran":"nvme","removable":false,"boot_medium":false,"gpt":true,"parts":4,"os":"Windows","free":128849018880},{"path":"/dev/sda","size":30752000000,"model":"SanDisk Ultra","tran":"usb","removable":true,"boot_medium":true,"gpt":false,"parts":2,"os":"other","free":0}]'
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

      # Settings' system changes: a stand-in for the installed /etc/nixos flake,
      # no real rebuild, and alice may run the helper without a password
      # (there is no one to type it).
      environment.etc."nixos/flake.nix".text = "# test system: reads ./entropy.json\n";
      entropy.system.rebuildCommand = "echo 'rebuild skipped in the test'";
      security.polkit.extraConfig = ''
        polkit.addRule(function (action, subject) {
          if (action.id == "org.entropyos.system" && subject.user == "alice") {
            return polkit.Result.YES;
          }
        });
      '';

      environment.systemPackages = [
        pkgs.foot
        pkgs.wayland-utils # wayland-info
        testLib.vpointer
        # Records what the keyboard test types.
        (pkgs.writeShellScriptBin "kb-sink" "stty -echo; exec cat > /tmp/kb-typed.txt")
        # What the test windows show.
        (pkgs.writeShellScriptBin "demo-hello" "echo Entropy_OS; echo; ls --color=always /etc/entropy; sleep 600")
        # A terminal app with a desktop entry, to check it opens as itself.
        (pkgs.makeDesktopItem {
          name = "demo-hello";
          desktopName = "Demo Hello";
          exec = "demo-hello";
          terminal = true;
        })
        pkgs.lswt # lists windows with their app ids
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
          # A sound card, so the volume keys have something to change.
          "-audiodev none,id=snd0"
          "-device intel-hda"
          "-device hda-output,audiodev=snd0"
          # A USB controller to plug the test's SD card into.
          "-device qemu-xhci,id=xhci"
        ];
      };
    };

  testScript = ''
    import time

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
        for unit in ["entropy-desktop", "entropy-notifications", "entropy-idle", "entropy-polkit", "entropy-dock", "entropy-pad", "entropy-automount"]:
            machine.wait_until_succeeds(as_alice(f"systemctl --user is-active {unit}"), timeout=120)
        machine.succeed(as_alice("systemctl --user is-active entropy-user-defaults"))

    with subtest("per-user theme defaults were seeded"):
        machine.succeed("test -f /home/alice/.config/qt6ct/qt6ct.conf")
        machine.succeed("grep -q /etc/entropy/theme /home/alice/.config/gtk-4.0/gtk.css")

    with subtest("/Games (Z:\\Games in Wine and Proton) is open to every user"):
        machine.succeed("su alice -c 'mkdir /Games/Test && touch /Games/Test/game.exe'")
        # Made by alice, still writable by every user (the default ACL).
        machine.succeed("getfacl -p /Games/Test/game.exe | grep -q '^group:users:rwx'")
        machine.succeed("getfacl -p /Games/Test/game.exe | grep -q '^mask::rw'")
        machine.succeed("getfacl -p /Games/Test | grep -qx 'default:group:users:rwx'")
        machine.succeed("rm -r /Games/Test")

    with subtest("a USB drive or SD card mounts by itself, writable, and ejects"):
        import os, shutil
        card = os.path.join(machine.state_dir, "sd-card.img")
        shutil.copyfile("${sdCard}", card)
        os.chmod(card, 0o644)
        machine.send_monitor_command(f"drive_add 0 if=none,id=card,format=raw,file={card}")
        machine.send_monitor_command("device_add usb-storage,bus=xhci.0,drive=card,id=cardreader")
        machine.wait_until_succeeds("findmnt /run/media/alice/SDCARD", timeout=60)
        machine.succeed("grep -qx hello /run/media/alice/SDCARD/Games/game.txt")
        machine.succeed("su alice -c 'touch /run/media/alice/SDCARD/Games/save.dat'")
        # Unmount and power off, as an Eject button would, without a password.
        machine.succeed(as_alice("udisksctl unmount -b $(findmnt -no SOURCE /run/media/alice/SDCARD)"))
        machine.fail("findmnt /run/media/alice/SDCARD")
        machine.send_monitor_command("device_del cardreader")

    with subtest("a game's memory limit (play_killer) takes effect"):
        assert machine.succeed(as_alice("${scopeLimit}")).strip() == str(64 * 1024 * 1024)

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

    with subtest("Settings' system pages"):
        for page in ["sound", "network", "power", "memory", "controller", "display", "users", "updates"]:
            spawn(f"foot entropy-settings --page {page}")
            machine.wait_until_succeeds("pgrep -u alice -x entropy-setting", timeout=60)
            # The first read starts PipeWire, upower and so on, slowly here.
            machine.sleep(15)
            machine.screenshot(f"settings-{page}")
            machine.succeed("pkill -u alice -x entropy-setting")
            machine.sleep(2)

    with subtest("the helper refuses what it shouldn't do"):
        import shlex
        def alice_sh(cmd):
            return "su - alice -c " + shlex.quote(cmd)
        helper = "$(readlink -f /run/current-system/sw/bin/entropy-system)"
        machine.fail(alice_sh(f"/run/wrappers/bin/pkexec {helper} set notakey true"))
        machine.fail(alice_sh(f"/run/wrappers/bin/pkexec {helper} set lid '\"rm -rf\"'"))
        machine.fail(alice_sh(f"/run/wrappers/bin/pkexec {helper} userdel alice"))
        machine.succeed(alice_sh(f"/run/wrappers/bin/pkexec {helper} set lid '\"lock\"'"))
        machine.succeed("grep -q '\"lid\": \"lock\"' /etc/nixos/entropy.json")
        # Settings › Memory and Settings › Network › Extra firmware.
        machine.fail(alice_sh(f"/run/wrappers/bin/pkexec {helper} set swap 500"))
        machine.fail(alice_sh(f"/run/wrappers/bin/pkexec {helper} set firmware '[\"evil\"]'"))
        machine.succeed(alice_sh(f"/run/wrappers/bin/pkexec {helper} set swap 16"))
        machine.succeed(alice_sh(f"/run/wrappers/bin/pkexec {helper} set firmware '[\"b43\",\"broadcom-bt\"]'"))
        machine.succeed("${pkgs.jq}/bin/jq -e '.swap == 16 and .firmware == [\"b43\", \"broadcom-bt\"]' /etc/nixos/entropy.json")

    with subtest("windows open in the session"):
        spawn("alacritty -e demo-hello")
        machine.sleep(10)
        spawn("alacritty -e demo-colors")
        machine.sleep(10)
        spawn("foot demo-hello")
        machine.wait_until_succeeds("pgrep -u alice -x foot", timeout=60)
        machine.sleep(15)
        machine.screenshot("desktop")

    with subtest("terminal apps open as their own app"):
        # The window's app id is the app's, not the terminal's, so the dock
        # shows it on the app's block.
        # KillMode=process: the app outlives the launcher, as from the menu.
        spawn("-p KillMode=process entropy-stepmenu --launch demo-hello")
        machine.wait_until_succeeds(
            as_alice("systemd-run --user --wait --pipe --quiet lswt") + " | grep -q os.entropy.demo-hello",
            timeout=90,
        )
        print(machine.succeed(as_alice("systemd-run --user --wait --pipe --quiet lswt")))
        machine.succeed("pkill -u alice -x demo-hello || true")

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
        machine.sleep(12)
        machine.screenshot("dock-menu")
        spawn("entropy-menu")
        machine.wait_until_fails("pgrep -u alice -x entropy-stepmen", timeout=60)

    with subtest("right-click on the empty desktop opens the step menu"):
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${desktopRightClick}"))
        machine.wait_until_succeeds("pgrep -u alice -x entropy-stepmen", timeout=60)
        machine.sleep(12)
        machine.screenshot("desktop-menu")
        print(machine.succeed("journalctl -b --no-pager -o cat _UID=1000 | grep -E 'right-click at|background [0-9]' || true"))
        print(machine.succeed("pgrep -a -u alice -x entropy-stepmen || true"))
        spawn("entropy-menu")
        machine.wait_until_fails("pgrep -u alice -x entropy-stepmen", timeout=60)

    with subtest("a step tears off into a panel"):
        cfg = "/home/alice/.config/entropy/shell.toml"
        had_cfg = machine.execute(f"test -e {cfg}")[0] == 0
        # The login restores saved panels (none yet): a oneshot that stays.
        machine.succeed(as_alice("systemctl --user is-active entropy-menu-panels"))
        # ENTROPY_TRACE logs each start-up step; "drawn" means it is on
        # screen (the VM can take seconds), so taps wait for it.
        drawn = "test $(journalctl -b -o cat _UID=1000 | grep -c 'entropy-stepmenu.*: drawn') -ge {}"
        spawn("-E ENTROPY_TRACE=1 entropy-stepmenu")
        machine.wait_until_succeeds(drawn.format(1), timeout=90)
        machine.sleep(2)
        machine.screenshot("menu-strip")
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${tapPin}"))
        machine.wait_until_succeeds("pgrep -u alice -f 'entropy-stepmenu --panel main'", timeout=60)
        # The menu itself is gone; the panel is all that is left.
        machine.wait_until_succeeds("test $(pgrep -u alice -x entropy-stepmen | wc -l) = 1", timeout=30)
        machine.wait_until_succeeds(f"grep -q 'step = \"main\"' {cfg}", timeout=30)
        machine.wait_until_succeeds(drawn.format(2), timeout=90)
        print(machine.succeed("journalctl -b -o cat _UID=1000 | grep 'entropy-stepmenu\\[' || true"))
        machine.sleep(2)
        machine.screenshot("menu-panel")
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${dragPanel}"))
        try:
            machine.wait_until_succeeds(f"grep -qx 'x = 508' {cfg} && grep -qx 'y = 288' {cfg}", timeout=30)
        except Exception:
            machine.screenshot("menu-panel-drag-failed")
            print(machine.succeed(f"grep -A3 menu.panels {cfg}; pgrep -a -u alice -x entropy-stepmen || true"))
            raise
        machine.sleep(5)
        machine.screenshot("menu-panel-moved")
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${closePanel}"))
        machine.wait_until_fails("pgrep -u alice -x entropy-stepmen", timeout=30)
        machine.fail(f"grep -q 'menu.panels' {cfg}")
        if not had_cfg:
            machine.succeed(f"rm -f {cfg}")

    with subtest("the dock fills dots for this workspace, outlines others"):
        cfg = "/home/alice/.config/entropy/shell.toml"
        machine.succeed(f"test ! -e {cfg} || cp {cfg} /tmp/shell.toml.bak")
        # Above windows, so the workspace grid can be tapped with one open.
        machine.succeed(as_alice(f"mkdir -p /home/alice/.config/entropy; printf \"[dock]\\nlayer = \\\"above\\\"\\n\" > {cfg}"))
        machine.sleep(5)
        windows = "/run/user/1000/entropy/windows"
        spawn("ghostty")
        machine.wait_until_succeeds(f"grep -qP '^1\\tcom.mitchellh.ghostty$' {windows}", timeout=90)
        # The dock checks the list four times a second, but Ghostty's first
        # frames (software GL) starve the VM for a while.
        machine.sleep(10)
        machine.screenshot("dock-dot-here")
        print("windows here:", machine.succeed(f"cat {windows}"))
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${dockWs2}"))
        machine.sleep(5)
        machine.screenshot("dock-dot-elsewhere")
        print("windows after tapping workspace 2:", machine.succeed(f"cat {windows}"))
        print(machine.succeed("journalctl -b --no-pager -o cat _UID=1000 | grep -i 'dock\\|workspace' | tail -20 || true"))
        machine.wait_until_succeeds(f"grep -qP '^0\\tcom.mitchellh.ghostty$' {windows}", timeout=30)
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${dockWs1}"))
        machine.wait_until_succeeds(f"grep -qP '^1\\tcom.mitchellh.ghostty$' {windows}", timeout=30)
        machine.succeed("pkill -u alice -f bin/ghostty || true")
        machine.succeed(f"rm -f {cfg}; test ! -e /tmp/shell.toml.bak || {{ cp /tmp/shell.toml.bak {cfg}; chown alice: {cfg}; }}")
        machine.sleep(5)

    with subtest("each monitor publishes its workspaces, and a workspace can have its own wallpaper"):
        cfg = "/home/alice/.config/entropy/shell.toml"
        outputs = "/run/user/1000/entropy/outputs"
        machine.succeed("test -x /run/current-system/sw/bin/entropy-notice")
        # One monitor, focused, on workspace 1, each workspace in its default layout.
        machine.wait_until_succeeds(f"grep -qP '\\t1\\t1\\tmaster-left(,master-left){{8}}$' {outputs}", timeout=30)
        machine.succeed(f"test ! -e {cfg} || cp {cfg} /tmp/shell.toml.bak")
        machine.succeed(as_alice("${setWsWallpaper}"))
        print(machine.succeed(f"cat {cfg}"))
        # The desktop reads shell.toml every two seconds and loads it ahead.
        machine.wait_until_succeeds("journalctl -b --no-pager -o cat _UID=1000 | grep -q '^wallpaper ${builtinWallpaper}'", timeout=60)
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${dockWs2}"))
        machine.wait_until_succeeds(f"grep -qP '\\t1\\t2\\t' {outputs}", timeout=30)
        machine.wait_until_succeeds("journalctl -b --no-pager -o cat _UID=1000 | grep -q 'workspace wallpaper ${builtinWallpaper}'", timeout=30)
        machine.sleep(3)
        machine.screenshot("workspace-wallpaper")
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${dockWs1}"))
        machine.wait_until_succeeds(f"grep -qP '\\t1\\t1\\t' {outputs}", timeout=30)
        machine.wait_until_succeeds("journalctl -b --no-pager -o cat _UID=1000 | grep -q 'workspace wallpaper none'", timeout=30)
        # The controller shortcuts' command: next and previous, wrapping round.
        # Pinnacle's display, not the outer sway's (wayland-1), which has its own.
        ws = lambda cmd: machine.succeed(as_alice(f"WAYLAND_DISPLAY=$(systemctl --user show-environment | sed -n s/^WAYLAND_DISPLAY=//p) entropy-workspace {cmd}"))
        ws("next")
        machine.wait_until_succeeds(f"grep -qP '\\t1\\t2\\t' {outputs}", timeout=30)
        ws("previous")
        machine.wait_until_succeeds(f"grep -qP '\\t1\\t1\\t' {outputs}", timeout=30)
        ws("previous")
        machine.wait_until_succeeds(f"grep -qP '\\t1\\t9\\t' {outputs}", timeout=30)
        ws("next")
        machine.wait_until_succeeds(f"grep -qP '\\t1\\t1\\t' {outputs}", timeout=30)
        machine.succeed(f"rm -f {cfg}; test ! -e /tmp/shell.toml.bak || {{ cp /tmp/shell.toml.bak {cfg}; chown alice: {cfg}; }}")
        machine.sleep(3)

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
        # Under emulation a tap's release can arrive after foot's key-repeat
        # delay, so a letter may repeat; that still proves the keys arrive.
        try:
            machine.wait_until_succeeds("grep -qxE 'H+i+!+ +o+k+' /tmp/kb-typed.txt", timeout=60)
        except Exception:
            machine.screenshot("keyboard-typing-failed")
            print(machine.execute("od -c /tmp/kb-typed.txt; journalctl -b --no-pager -o cat _UID=1000 | grep -iv egl | tail -n 60")[1])
            raise
        spawn("entropy-keyboard --toggle")
        machine.sleep(5)
        machine.screenshot("keyboard-hidden")

    with subtest("Bluetooth is left out, and Settings installs it"):
        machine.fail("test -e /run/current-system/sw/bin/bluetoothctl")
        spawn("foot entropy-settings --page bluetooth")
        machine.wait_until_succeeds("pgrep -u alice -x entropy-setting", timeout=60)
        machine.sleep(8)
        machine.screenshot("settings-bluetooth")
        # Enter on "Install Bluetooth…", then on the Install button, typed on
        # the on-screen keyboard. (Keys from QEMU don't reach Pinnacle's
        # windows in this nested setup, and wtype's own keymap isn't used, so
        # its Return arrives as Escape.)
        spawn("entropy-keyboard --toggle")
        machine.sleep(5)
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${tapEnter}"))
        machine.sleep(3)
        machine.screenshot("settings-bluetooth-confirm")
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${tapEnter}"))
        machine.wait_until_succeeds("grep -q '\"bluetooth\": true' /etc/nixos/entropy.json", timeout=120)
        machine.sleep(4)
        machine.screenshot("settings-bluetooth-installed")
        machine.succeed("pkill -u alice -x entropy-setting")
        spawn("entropy-keyboard --toggle")
        machine.sleep(3)

    with subtest("Ghostty opens quickly and Settings draws the marks in it"):
        # Only Ghostty on screen (the keyboard test leaves a foot open).
        machine.succeed("pkill -u alice -x foot || true")
        machine.sleep(2)
        spawn("ghostty -e entropy-settings --page appearance")
        # 30-55 s before the icon-theme caches; about 20 s now (software GL).
        machine.wait_until_succeeds("pgrep -u alice -x entropy-setting", timeout=45)
        machine.sleep(10)
        spawn("entropy-keyboard --toggle")
        machine.sleep(5)
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${downToMark}"))
        machine.succeed(as_alice("WAYLAND_DISPLAY=wayland-1 vpointer < ${nextMark}"))
        # Ghostty draws with software GL here, which holds up its event loop
        # for seconds at a time: the keys all arrive, late. Give it time.
        machine.sleep(45)
        machine.screenshot("settings-marks-ghostty")
        machine.succeed("pkill -u alice -x entropy-setting")
        spawn("entropy-keyboard --toggle")
        machine.sleep(3)

    with subtest("the desktop shows a wallpaper"):
        machine.succeed("pkill -u alice -x foot || true")
        machine.succeed(as_alice("${setWallpaper}"))
        # The desktop checks shell.toml every two seconds. (The workspace
        # subtest loaded this file once already, and dropped it after.)
        machine.wait_until_succeeds("test $(journalctl -b --no-pager -o cat _UID=1000 | grep -c '^wallpaper ${builtinWallpaper}') -ge 2", timeout=60)
        machine.sleep(5)
        machine.screenshot("wallpaper")

    with subtest("Ladybird opens in the Entropy style, in our frame"):
        spawn("Ladybird about:blank")
        machine.wait_until_succeeds(f"grep -qP '^1\\torg.ladybird.Ladybird$' {windows}", timeout=180)
        machine.sleep(20)
        machine.screenshot("ladybird")

    with subtest("the titlebar can be turned off and recoloured"):
        machine.succeed(as_alice("${titlebarOff}"))
        machine.sleep(5)
        machine.screenshot("titlebar-off")
        machine.succeed(as_alice("${titlebarRed}"))
        machine.sleep(5)
        machine.screenshot("titlebar-red")
        machine.succeed("pkill -u alice -f Ladybird || true")

    with subtest("the volume keys change the volume and show the Trinitron overlay"):
        machine.wait_until_succeeds(as_alice("wpctl get-volume @DEFAULT_AUDIO_SINK@"), timeout=60)
        machine.succeed(as_alice("wpctl set-volume @DEFAULT_AUDIO_SINK@ 0.45"))
        machine.send_key("volumeup")
        machine.wait_until_succeeds("pgrep -u alice -x entropy-osd", timeout=10)
        machine.wait_until_succeeds(as_alice("wpctl get-volume @DEFAULT_AUDIO_SINK@ | grep 0.50"), timeout=10)
        # Gone after two seconds (plus the VM's slow wpctl calls before it shows).
        machine.wait_until_fails("pgrep -u alice -x entropy-osd", timeout=20)
        machine.send_key("audiomute")
        machine.wait_until_succeeds(as_alice("wpctl get-volume @DEFAULT_AUDIO_SINK@ | grep MUTED"), timeout=10)
        machine.wait_until_fails("pgrep -u alice -x entropy-osd", timeout=20)
        # Screenshots: kept up longer, as the VM is too slow to catch two seconds.
        machine.succeed(as_alice("wpctl set-mute @DEFAULT_AUDIO_SINK@ 0"))
        spawn("env ENTROPY_OSD_SHOW_MS=15000 entropy-osd show volume")
        machine.sleep(8)
        machine.screenshot("volume")
        machine.wait_until_fails("pgrep -u alice -x entropy-osd", timeout=20)
        machine.succeed(as_alice("wpctl set-mute @DEFAULT_AUDIO_SINK@ 1"))
        spawn("env ENTROPY_OSD_SHOW_MS=15000 entropy-osd show volume")
        machine.sleep(8)
        machine.screenshot("volume-mute")
        machine.succeed(as_alice("wpctl set-mute @DEFAULT_AUDIO_SINK@ 0"))

    with subtest("a waiting update marks the dock's clock"):
        machine.succeed("echo 0123456789abcdef0123456789abcdef01234567 > /var/lib/entropy/update-available")
        # The clock redraws each minute.
        machine.sleep(65)
        machine.screenshot("dock-update")
        machine.succeed("rm /var/lib/entropy/update-available")

    with subtest("screen edges shrink the whole picture"):
        edges = "/home/alice/.config/entropy/screen-edges"
        spawn("${edgesWindow}")
        machine.wait_until_succeeds("pgrep -u alice -x entropy-edges", timeout=30)
        machine.sleep(3)
        machine.screenshot("screen-edges-adjust")
        # Each ←/↑ takes 0.5% off. Keys reach the nested Pinnacle late, and
        # some can be lost, so send them slowly and top up what didn't land.
        def edge_sizes():
            line = machine.execute(f"grep '^Pinnacle Window ' {edges}")[1].split()
            return (int(line[-2]), int(line[-1])) if len(line) == 4 else (1000, 1000)
        # Keys can land late, so after each batch wait until the size holds
        # for 4 s before reading it; correct both ways (→/↓ add 0.5%) in
        # case any overshoot. Every wait stays well under the tool's 15 s
        # countdown, which puts the old size back when no key comes.
        def settled():
            last, same = edge_sizes(), 0
            for _ in range(5):
                time.sleep(2)
                now = edge_sizes()
                same = same + 1 if now == last else 0
                last = now
                if same == 2:
                    break
            return last
        w, h = edge_sizes()
        for _ in range(6):
            if (w, h) == (950, 970):
                break
            for key, n in (("left", (w - 950) // 5), ("up", (h - 970) // 5),
                           ("right", (950 - w) // 5), ("down", (970 - h) // 5)):
                for _ in range(max(n, 0)):
                    machine.send_key(key)
                    time.sleep(0.3)
            w, h = settled()
        machine.succeed(f"grep -qx 'Pinnacle Window 950 970' {edges}")
        machine.screenshot("screen-edges-adjusting")
        machine.send_key("ret")
        machine.wait_until_fails("pgrep -u alice -x entropy-edges", timeout=30)
        machine.succeed(f"grep -qx 'Pinnacle Window 950 970' {edges}")
        machine.sleep(3)
        machine.screenshot("screen-edges")
        machine.succeed(f"rm {edges}")
        machine.sleep(3)

    with subtest("the installer's pages"):
        spawn("ghostty -e env PATH=${fakeNmcli}/bin:/run/current-system/sw/bin ENTROPY_INSTALL_RUN=${fakeInstallRun} entropy-install")
        machine.wait_until_succeeds("pgrep -u alice -x entropy-install", timeout=45)
        # Ghostty draws with software GL here: slow to show, keys arrive late.
        machine.sleep(40)
        machine.screenshot("installer-network")
        machine.send_key("tab")
        machine.sleep(40)
        machine.screenshot("installer-disk")
        machine.send_key("tab")
        machine.send_chars("Ada Lovelace")
        machine.sleep(40)
        machine.screenshot("installer-you")
        machine.succeed("pkill -u alice -x entropy-install")

    with subtest("the lock screen wears the theme and opens with the password"):
        # swaylock falls back to /etc/swaylock/config (the flake's overlay),
        # not its store path: unstyled, it is a blank light gray.
        machine.succeed("grep -qa /etc/swaylock/config $(dirname $(readlink -f /run/current-system/sw/bin/swaylock))/.swaylock-wrapped")
        spawn("swaylock")
        machine.wait_until_succeeds("pgrep -u alice swaylock", timeout=30)
        machine.sleep(5)
        machine.screenshot("lock")
        machine.send_chars("entropy\n")
        machine.wait_until_fails("pgrep -u alice swaylock", timeout=60)
  '';
}
