#!/usr/bin/env python3
"""Draws the Entropy_OS boot splash frames as SVG.

    python3 generate.py OUT_DIR

The Plymouth theme (entropy.script) plays them back. Nix renders them to PNG
with resvg (nix/packages/plymouth-theme.nix); the wordmark needs IBM Plex
Mono SemiBold, which the build points resvg at.

Everything is drawn at twice the size it appears on a 1600 px tall screen;
the script scales it down to fit smaller screens.

  mark-0 .. mark-49   the Origin mark drawing in, 25 frames a second:
                      outline 0-1.4 s, then the dot pops in (1.2-1.9 s)
  mark-top, mark-bot  the finished mark cut along the split line, for the
                      outro (the Split mark: top slips left, bottom right)
  word-0 .. word-10   ENTROPY_OS typed one letter at a time
  word-top, word-bot  the full name cut in half the same way
  bullet              a password bullet
  track, fill, scan   1 px colours the script scales into the progress bar
                      and the outro's scanline
"""
import math
import os
import sys

RED = '#e11622'
MUTED = '#c0acac'
SCALE = 2.2                      # mark viewBox 120 -> 264 px
MARK = round(120 * SCALE)
FONT = "'IBM Plex Mono'"
NAME = 'ENTROPY_OS'
WORD_SIZE, WORD_TRACK = 36, 18   # px; tracking is half the size
WORD_W, WORD_H, BASELINE = 380, 48, 36
SPLIT_TOP, SPLIT_BOT = 48, 52    # mark units: the gap the split opens


def svg(w, h, body, defs=''):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">'
            f'<defs>{defs}</defs>{body}</svg>\n')


def ease(t):
    t = min(1.0, max(0.0, t))
    return 4 * t * t * t if t < 0.5 else 1 - (-2 * t + 2) ** 3 / 2


def mark_body(drawn, dot):
    """The Origin mark in mark units (a 120 box): outline `drawn` of the way
    round, clockwise from the top, and the dot scaled by `dot`."""
    per = 4 * 40 * math.sqrt(2)
    out = ''
    if drawn > 0:
        dash = '' if drawn >= 1 else f' stroke-dasharray="{per * drawn:.2f} {per:.2f}"'
        out += (f'<path d="M60 20 L100 60 L60 100 L20 60 Z" fill="none" stroke="{RED}" '
                f'stroke-width="4" stroke-linejoin="miter"{dash}/>')
    if dot > 0:
        out += f'<circle cx="60" cy="60" r="{7 * dot:.2f}" fill="{RED}"/>'
    return f'<g transform="scale({SCALE})">{out}</g>'


def dot_scale(t):
    if t < 1.2:
        return 0.0
    if t < 1.5:
        return 1.35 * (t - 1.2) / 0.3
    if t < 1.9:
        return 1.35 - 0.35 * (t - 1.5) / 0.4
    return 1.0


def clipped(w, h, body, y0, y1):
    clip = f'<clipPath id="c"><rect x="0" y="{y0}" width="{w}" height="{y1 - y0}"/></clipPath>'
    return svg(w, h, f'<g clip-path="url(#c)">{body}</g>', clip)


def word_body(text):
    return (f'<text x="0" y="{BASELINE}" font-family="{FONT}" font-weight="600" font-size="{WORD_SIZE}" '
            f'letter-spacing="{WORD_TRACK}" fill="{MUTED}">{text}</text>')


def main(out):
    os.makedirs(out, exist_ok=True)

    def write(name, text):
        with open(os.path.join(out, name + '.svg'), 'w') as f:
            f.write(text)

    for i in range(50):
        t = i / 25
        write(f'mark-{i}', svg(MARK, MARK, mark_body(ease(t / 1.4), dot_scale(t))))
    full = mark_body(1, 1)
    write('mark-top', clipped(MARK, MARK, full, 0, SPLIT_TOP * SCALE))
    write('mark-bot', clipped(MARK, MARK, full, SPLIT_BOT * SCALE, MARK))

    for n in range(len(NAME) + 1):
        # An empty frame still needs content for resvg; a clear rect does.
        body = word_body(NAME[:n]) if n else '<rect width="1" height="1" fill-opacity="0"/>'
        write(f'word-{n}', svg(WORD_W, WORD_H, body))
    mid = BASELINE - WORD_SIZE * 0.36   # half the cap height
    write('word-top', clipped(WORD_W, WORD_H, word_body(NAME), 0, mid))
    write('word-bot', clipped(WORD_W, WORD_H, word_body(NAME), mid + 1.5, WORD_H))

    write('bullet', svg(14, 14, f'<rect width="14" height="14" fill="{RED}"/>'))
    for name, colour in [('track', '#241214'), ('fill', RED), ('scan', '#ff4e4e')]:
        write(name, svg(1, 1, f'<rect width="1" height="1" fill="{colour}"/>'))


if __name__ == '__main__':
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
