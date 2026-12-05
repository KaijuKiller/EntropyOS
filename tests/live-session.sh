#!/bin/bash
# Smoke test: install the built packages in a fresh Arch container, start a
# headless sway, run Pinnacle nested in it with the Entropy config, open some
# windows, and take screenshots.
#
#   scripts/in-arch.sh "bash /repo/tests/live-session.sh"
#
# Needs every package built into out/packages first. Screenshots and logs go to
# out/test/. The gray background is expected: the wallpaper service needs systemd.
set +e
pacman -Syu --noconfirm >/dev/null 2>&1
pacman -U --noconfirm /repo/out/packages/*.pkg.tar.zst >/dev/null 2>&1 || { echo INSTALL-FAIL; exit 1; }
pacman -S --noconfirm --needed sway foot >/dev/null 2>&1
# sway ships with cap_sys_nice, which this container may not allow; not needed here.
setcap -r /usr/bin/sway 2>/dev/null

echo "== user unit syntax"
export XDG_RUNTIME_DIR=/tmp/xdg; mkdir -p $XDG_RUNTIME_DIR; chmod 700 $XDG_RUNTIME_DIR
for u in /usr/lib/systemd/user/entropy-*.service; do
  systemd-analyze verify --user "$u" 2>&1 | grep -v -E "graphical-session|RuntimeDirectory|initialize manager" | sed "s|^|  $(basename $u): |"
done
echo "(no lines = clean)"

echo "== live session"
out=/repo/out/test; mkdir -p $out
cat > /tmp/sway.conf <<'CONF'
output HEADLESS-1 resolution 1600x900 bg #202020 solid_color
CONF
WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 sway -c /tmp/sway.conf > $out/sway.log 2>&1 &
for i in $(seq 1 50); do [ -S $XDG_RUNTIME_DIR/wayland-1 ] && break; sleep 0.2; done
ls $XDG_RUNTIME_DIR
export WAYLAND_DISPLAY=wayland-1
before="$(ls $XDG_RUNTIME_DIR)"

PINNACLE_CONFIG_DIR=/usr/share/entropy/pinnacle LIBGL_ALWAYS_SOFTWARE=1 \
  pinnacle > $out/pinnacle.log 2>&1 &
pin=""
for i in $(seq 1 100); do
  pin="$(ls $XDG_RUNTIME_DIR | grep -E '^wayland-[0-9]+$' | grep -v '^wayland-1$' | head -n1)"
  [ -n "$pin" ] && break; sleep 0.2
done
echo "pinnacle socket: ${pin:-none}"
sleep 6   # let the config client connect and apply

if [ -n "$pin" ]; then
  WAYLAND_DISPLAY=$pin LIBGL_ALWAYS_SOFTWARE=1 alacritty -e sh -c 'echo "Entropy_OS"; echo; ls --color=always /usr/share/entropy; sleep 60' > $out/alacritty1.log 2>&1 &
  sleep 3
  WAYLAND_DISPLAY=$pin LIBGL_ALWAYS_SOFTWARE=1 alacritty -e sh -c 'printf "\033[31mred \033[32mgreen \033[33myellow \033[34mblue \033[35mmagenta \033[36mcyan\033[0m\n"; sleep 60' > $out/alacritty2.log 2>&1 &
  sleep 3
  WAYLAND_DISPLAY=$pin LIBGL_ALWAYS_SOFTWARE=1 foot sh -c 'echo third window; sleep 60' > $out/foot.log 2>&1 &
  sleep 5
fi
grim $out/entropy-pinnacle.png && echo "screenshot ok"

if [ -n "$pin" ]; then
  # Step menu stand-in, opened on top of the windows.
  WAYLAND_DISPLAY=$pin XDG_CONFIG_DIRS=/etc/xdg/entropy:/etc/xdg entropy-menu > $out/menu.log 2>&1 &
  sleep 4
  grim $out/entropy-menu.png && echo "menu screenshot ok"
fi
echo "== pinnacle log (warnings/errors)"
grep -iE "warn|error|panic" $out/pinnacle.log | grep -v -i "xwayland" | sed 's/\x1b\[[0-9;]*m//g' | cut -c1-220 | head -20
