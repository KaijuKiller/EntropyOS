#!/usr/bin/env python3
"""Makes the style guide's animated GIFs, in docs/style-guide/media.

    nix shell nixpkgs#resvg --impure --expr \\
      'with import (builtins.getFlake "nixpkgs") {}; python3.withPackages (p: [p.pillow])' \\
      -c python3 docs/make-style-guide-gifs.py [boot] [cursors] [wallpapers]

  boot.gif                  the boot splash, played the way entropy.script plays
                            it (50 ticks a second), ending in the split outro
  cursor-wait.gif           the busy cursor, frame for frame with its delays
  cursor-progress.gif
  live-spiral.gif           the live wallpapers, drawn by entropy-desktop's own
  live-vortex.gif           renderer (a test in apps/shell/desktop/src/live.rs),
  live-descent.gif          sped up where a loop takes too long for a GIF
  live-signal.gif

Needs resvg, Pillow and IBM Plex (IBM_PLEX=<share/fonts/truetype>, found in
the Nix store if unset); the wallpapers also need cargo. Commit the GIFs,
then run build-style-guide.py.
"""
import glob
import os
import re
import shutil
import subprocess
import sys
import tempfile

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HERE = os.path.join(ROOT, 'docs', 'style-guide', 'media')
BG = (8, 4, 4)


def plex_dir():
    d = os.environ.get('IBM_PLEX')
    if d:
        return d
    hits = sorted(glob.glob('/nix/store/*-ibm-plex-*/share/fonts/truetype'))
    if not hits:
        sys.exit('set IBM_PLEX to a folder holding IBM Plex .ttf files')
    return hits[-1]


def render(svg, png, w=None, h=None):
    cmd = ['resvg', '--skip-system-fonts', '--use-fonts-dir', plex_dir()]
    if w:
        cmd += ['-w', str(w)]
    if h:
        cmd += ['-h', str(h)]
    subprocess.run(cmd + [svg, png], check=True)
    return Image.open(png).convert('RGBA')


def save_gif(frames, durations, name):
    """frames: RGB images; durations in ms. One palette for the whole GIF."""
    # One palette from frames across the whole animation, so colours that
    # appear late (the boot splash's red) are in it.
    picks = frames[:: max(1, len(frames) // 16)]
    sheet = Image.new('RGB', (frames[0].width, frames[0].height * len(picks)))
    for i, f in enumerate(picks):
        sheet.paste(f, (0, i * f.height))
    palette = sheet.quantize(colors=160, method=Image.Quantize.MEDIANCUT)
    pal = [f.quantize(palette=palette, dither=Image.Dither.NONE) for f in frames]
    out = os.path.join(HERE, name)
    pal[0].save(out, save_all=True, append_images=pal[1:], duration=durations, loop=0, optimize=True, disposal=1)
    print(f'{name}: {len(frames)} frames, {os.path.getsize(out) // 1024} KB')


# --- Boot splash -------------------------------------------------------------

def boot(tmp):
    """A port of entropy.script's layout and refresh_callback."""
    W, H = 640, 400
    k = max(0.4, min(1, H / 1600))
    svgdir = os.path.join(tmp, 'boot')
    subprocess.run([sys.executable, os.path.join(ROOT, 'theme', 'boot', 'generate.py'), svgdir], check=True)

    def load(name):
        svg = os.path.join(svgdir, name + '.svg')
        w, h = map(float, re.search(r'width="([\d.]+)" height="([\d.]+)"', open(svg).read()).groups())
        return render(svg, os.path.join(svgdir, name + '.png'), int(w * k), int(h * k))

    marks = [load(f'mark-{i}') for i in range(50)]
    words = [load(f'word-{i}') for i in range(11)]
    mtop, mbot, wtop, wbot = (load(n) for n in ('mark-top', 'mark-bot', 'word-top', 'word-bot'))
    px = lambda n: render(os.path.join(svgdir, n + '.svg'), os.path.join(svgdir, n + '.png')).getpixel((0, 0))
    track_c, fill_c = px('track'), px('fill')
    scan_c = px('scan')

    bar_w, bar_h = int(400 * k), max(2, int(4 * k))
    block_h = marks[0].height + int(44 * k) + words[0].height + int(76 * k) + bar_h
    mark_x, mark_y = W // 2 - marks[0].width // 2, H // 2 - block_h // 2
    word_x = int(W / 2 - words[0].width / 2 + 9 * k)
    word_y = mark_y + marks[0].height + int(44 * k)
    bar_x, bar_y = W // 2 - bar_w // 2, word_y + words[0].height + int(76 * k)
    scan_y = mark_y + int(110 * k) - max(1, int(2 * k))

    def split_offset(t, top):
        for limit, a, b in ((4, -20, 24), (8, -2, 4), (12, -14, 18), (16, -6, 8)):
            if t < limit:
                return a if top else b
        return -8 if top else 12

    def blend(img, rect_c, box, alpha):
        if alpha <= 0:
            return
        layer = Image.new('RGBA', img.size, (0, 0, 0, 0))
        c = rect_c[:3] + (int(255 * alpha * rect_c[3] / 255),)
        layer.paste(c, box)
        img.alpha_composite(layer)

    # Boot progress as a machine might report it, then the outro.
    OUTRO, END = 420, 460
    frames, durations = [], []
    shown, target, outro = 0.0, 0.0, -1
    for tick in range(1, END + 1):
        target = max(target, min(0.85, (tick - 150) / 300)) if tick > 150 else target
        if tick == OUTRO:
            target, outro = 1.0, tick
        if tick >= 175 or outro >= 0:
            shown += (target - shown) * 0.08
        if tick % 2:
            continue
        img = Image.new('RGBA', (W, H), (0, 0, 0, 255))
        if outro < 0:
            img.alpha_composite(marks[min(49, tick // 2)], (mark_x, mark_y))
            n = min(10, (tick - 100) // 7 + 1) if tick >= 100 else 0
            img.alpha_composite(words[n], (word_x, word_y))
            track_a = min(1, (tick - 170) / 15) if tick >= 170 else 0
        else:
            t = tick - outro
            top, bot = int(split_offset(t, True) * k), int(split_offset(t, False) * k)
            img.alpha_composite(mtop, (mark_x + top, mark_y))
            img.alpha_composite(mbot, (mark_x + bot, mark_y))
            img.alpha_composite(wtop, (word_x + top, word_y))
            img.alpha_composite(wbot, (word_x + bot, word_y))
            track_a = 1
        blend(img, track_c, (bar_x, bar_y, bar_x + bar_w, bar_y + bar_h), track_a)
        fw = int(bar_w * shown)
        if fw > 0:
            blend(img, fill_c, (bar_x, bar_y, bar_x + fw, bar_y + bar_h), 1)
        if outro >= 0:
            t = tick - outro
            a = 1 if t < 3 else max(0, 1 - (t - 3) / 14)
            blend(img, scan_c, (0, scan_y, W, scan_y + max(2, int(4 * k))), a)
        frames.append(img.convert('RGB'))
        durations.append(40)
    # Plymouth quits 0.8 s after the outro starts: the screen goes black, then
    # the GIF holds a moment before playing again.
    frames.append(Image.new('RGB', (W, H), (0, 0, 0)))
    durations.append(1200)
    save_gif(frames, durations, 'boot.gif')


# --- Cursors -----------------------------------------------------------------

def cursors(tmp):
    d = os.path.join(tmp, 'cursors')
    subprocess.run([sys.executable, os.path.join(ROOT, 'theme', 'cursors', 'generate.py'), d], check=True)
    for name in ('wait', 'progress'):
        delays = [int(x) for x in re.search(r'delays (.*)', open(os.path.join(d, name + '.cursor')).read()).group(1).split()]
        frames = []
        for i in range(len(delays)):
            cur = render(os.path.join(d, f'{name}-{i}.svg'), os.path.join(d, f'{name}-{i}.png'), 96, 96)
            tile = Image.new('RGBA', (112, 112), BG + (255,))
            tile.alpha_composite(cur, (8, 8))
            frames.append(tile.convert('RGB'))
        save_gif(frames, delays, f'cursor-{name}.gif')


# --- Live wallpapers ------------------------------------------------------------

# file, gif name, seconds, fps, speed. Spiral has six arms and Vortex nine, so
# a 60° or 40° turn loops seamlessly; Descent loops every 5 s; Signal's rings
# repeat every 2.4 s (its 7 s scan jumps by 0.2 s at the loop).
LIVE = [
    ('ascii-spiral', 'live-spiral', 4.0, 15, 5.0),
    ('ascii-vortex', 'live-vortex', 4.0, 15, 40 / 360 * 120 / 4.0),
    ('descent', 'live-descent', 5.0, 15, 1.0),
    ('signal', 'live-signal', 7.2, 12, 1.0),
]


def wallpapers(tmp):
    shell = os.path.join(ROOT, 'apps', 'shell')
    for svg, name, secs, fps, speed in LIVE:
        out = os.path.join(tmp, name)
        spec = f'{ROOT}/theme/wallpapers/{svg}.svg {out} 400 250 {fps} {secs} {speed}'
        subprocess.run(['cargo', 'test', '--release', '-q', '-p', 'entropy-desktop', '--', '--ignored', 'sequence'],
                       cwd=shell, env=dict(os.environ, ENTROPY_LIVE_SEQ=spec), check=True, stdout=subprocess.DEVNULL)
        frames = [Image.open(p).convert('RGB') for p in sorted(glob.glob(os.path.join(out, '*.png')))]
        save_gif(frames, [round(1000 / fps)] * len(frames), f'{name}.gif')


def main():
    if not shutil.which('resvg'):
        sys.exit('resvg not found (see the top of this file)')
    want = set(sys.argv[1:]) or {'boot', 'cursors', 'wallpapers'}
    with tempfile.TemporaryDirectory() as tmp:
        if 'boot' in want:
            boot(tmp)
        if 'cursors' in want:
            cursors(tmp)
        if 'wallpapers' in want:
            wallpapers(tmp)


if __name__ == '__main__':
    main()
