#!/usr/bin/env python3
"""Draws the Entropy cursor theme as SVG frames.

    python3 generate.py OUT_DIR

For each cursor this writes OUT_DIR/<name>-<frame>.svg on a 32-unit grid and
OUT_DIR/<name>.cursor, a small description the build turns into xcursorgen
input: the hotspot (in grid units), the frame delays in ms, and the other
names the cursor answers to. nix/packages/cursors.nix renders every frame at
each size with resvg and packs them with xcursorgen.

The style: black fill, a red outline, square corners (miter joins). Black
reads on light windows, the red edge on dark ones, and both on red. The
loading cursor is the Hourglass mark: sand runs from the top bulb into the
bottom one, then the glass flips over and starts again.
"""
import math
import os
import sys

RED = '#e11622'
BLACK = '#080404'
LIGHT = '#ece2e2'
EDGE = 1.5  # outline width in grid units

ARROW = [(4, 2), (4, 25), (9.5, 20), (13.5, 28.5), (17.5, 26.8), (13.6, 18.6), (21, 18.6)]


def poly(points, fill=BLACK, stroke=RED, width=EDGE):
    d = 'M' + ' L'.join(f'{x:g} {y:g}' for x, y in points) + ' Z'
    return (f'<path d="{d}" fill="{fill}" stroke="{stroke}" stroke-width="{width}" '
            f'stroke-linejoin="miter" stroke-miterlimit="8"/>')


def rect(x, y, w, h, fill=BLACK, stroke=RED, width=EDGE):
    return poly([(x, y), (x + w, y), (x + w, y + h), (x, y + h)], fill, stroke, width)


def svg(body):
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32">'
            f'{body}</svg>\n')


def arrow():
    return poly(ARROW)


def double_arrow(angle):
    """A two-headed arrow through the centre, turned by `angle` degrees
    (0 = left-right)."""
    pts = [(3, 16), (9, 10), (9, 14), (23, 14), (23, 10), (29, 16), (23, 22), (23, 18), (9, 18), (9, 22)]
    return f'<g transform="rotate({angle} 16 16)">{poly(pts)}</g>'


def four_way():
    a = 2.2  # half the shaft width
    pts = [(16, 2), (21, 7), (16 + a, 7), (16 + a, 16 - a), (25, 16 - a), (25, 11), (30, 16), (25, 21),
           (25, 16 + a), (16 + a, 16 + a), (16 + a, 25), (21, 25), (16, 30), (11, 25), (16 - a, 25),
           (16 - a, 16 + a), (7, 16 + a), (7, 21), (2, 16), (7, 11), (7, 16 - a), (16 - a, 16 - a),
           (16 - a, 7), (11, 7)]
    return poly(pts)


def hand(fingers_up):
    """A blocky hand. One finger up: the link pointer. Four: an open hand
    (grab). None: a fist (grabbing)."""
    if fingers_up == 1:
        pts = [(11, 2), (15, 2), (15, 11), (18, 11), (18, 12.5), (21, 12.5), (21, 14), (24, 14), (24, 25),
               (21, 29), (11, 29), (6, 21), (6, 17), (8, 16), (11, 18.5)]
    elif fingers_up == 4:
        pts = [(9, 5), (12, 5), (12, 13), (13, 13), (13, 3), (16, 3), (16, 13), (17, 13), (17, 4), (20, 4),
               (20, 14), (21, 14), (21, 7), (24, 7), (24, 25), (21, 29), (11, 29), (5, 21), (5, 17), (7, 16),
               (9, 18)]
    else:
        pts = [(8, 11), (24, 11), (24, 25), (21, 29), (11, 29), (8, 25)]
    body = poly(pts)
    if fingers_up == 0:  # knuckles
        body += ''.join(f'<path d="M{x} 11 V15" stroke="{RED}" stroke-width="1"/>' for x in (12, 16, 20))
    return body


def ibeam():
    return poly([(10, 4), (22, 4), (22, 7), (17.5, 7), (17.5, 25), (22, 25), (22, 28), (10, 28), (10, 25),
                 (14.5, 25), (14.5, 7), (10, 7)])


def crosshair():
    a = 1.2
    arm = [(16 - a, 2), (16 + a, 2), (16 + a, 12), (16 - a, 12)]
    out = ''
    for r in (0, 90, 180, 270):
        out += f'<g transform="rotate({r} 16 16)">{poly(arm)}</g>'
    return out + f'<rect x="15" y="15" width="2" height="2" fill="{RED}"/>'


def forbidden():
    """The Origin diamond with a bar across it, like a no-entry sign."""
    d = [(16, 3), (29, 16), (16, 29), (3, 16)]
    return (poly(d, fill='none', stroke=BLACK, width=5.5)
            + poly(d, fill='none', stroke=RED, width=2.5)
            + rect(8.5, 14, 15, 4))


def badge(kind):
    """A small square badge for the bottom right of the arrow."""
    box = rect(18, 18, 12, 12)
    if kind == 'plus':
        mark = f'<path d="M24 20.5 V27.5 M20.5 24 H27.5" stroke="{LIGHT}" stroke-width="2"/>'
    elif kind == 'link':
        mark = f'<path d="M21 27 L27 21 M23 21 H27 V25" fill="none" stroke="{LIGHT}" stroke-width="1.8"/>'
    elif kind == 'menu':
        mark = ''.join(f'<path d="M20.5 {y} H27.5" stroke="{LIGHT}" stroke-width="1.5"/>' for y in (21.5, 24, 26.5))
    else:  # help
        mark = (f'<path d="M21.5 22 V20.5 H26.5 V24 H24 V26" fill="none" stroke="{LIGHT}" stroke-width="1.8"/>'
                f'<rect x="23.1" y="27" width="1.8" height="1.6" fill="{LIGHT}"/>')
    return box + mark


def hourglass(fill, turn, scale=1.0, cx=16, cy=16):
    """The Hourglass mark: `fill` (0-1) is how much sand has run into the
    bottom bulb; `turn` is the flip, in degrees."""
    # Mark units (a 120 box, as in the logo) to cursor units.
    k = 0.27 * scale
    top_level = 1 - fill   # sand left in the top bulb
    body = (f'<path d="M60 16 L104 60 L60 104 L16 60 Z" fill="{BLACK}" stroke="{BLACK}" stroke-width="16"/>'
            f'<path d="M60 16 L104 60 L60 104 L16 60 Z" fill="{BLACK}" stroke="{RED}" stroke-width="7"/>'
            f'<path d="M44 34 L76 34 L60 56 Z" fill="none" stroke="{RED}" stroke-width="4"/>'
            f'<path d="M60 64 L76 86 L44 86 Z" fill="none" stroke="{RED}" stroke-width="4"/>')
    # Sand in the top bulb: a smaller triangle at the neck, shrinking.
    if top_level > 0.02:
        h = 22 * math.sqrt(top_level)
        w = 16 * math.sqrt(top_level)
        body += f'<path d="M{60 - w} {56 - h} L{60 + w} {56 - h} L60 56 Z" fill="{RED}"/>'
    # Sand in the bottom bulb: a band from the base, growing.
    if fill > 0.02:
        h = 22 * (1 - math.sqrt(1 - fill))
        w_top = 16 * (1 - h / 22)
        body += (f'<path d="M44 86 L76 86 L{60 + w_top} {86 - h} L{60 - w_top} {86 - h} Z" fill="{RED}"/>')
    # The falling stream while it runs.
    if 0.02 < fill < 0.98:
        body += f'<rect x="58.5" y="56" width="3" height="{max(2, 30 - 22 * fill):.1f}" fill="{RED}"/>'
    return (f'<g transform="translate({cx} {cy}) rotate({turn}) scale({k}) translate(-60 -60)">'
            f'{body}</g>')


def ease(t):
    return 0.5 - math.cos(math.pi * t) / 2


def wait_frames(small=False):
    """Run for ~1 s in 8 steps, then flip in 6 quick ones. After the flip
    the full bulb is on top again, so the loop is seamless."""
    frames = []
    for i in range(8):
        frames.append((i / 7, 0, 120))
    for i in range(1, 7):
        frames.append((1, 180 * ease(i / 6), 35))
    out = []
    for fill, turn, delay in frames:
        if turn >= 180:
            fill, turn = 0, 0
        if small:
            body = arrow() + hourglass(fill, turn, scale=0.6, cx=24.5, cy=24.5)
        else:
            body = hourglass(fill, turn)
        out.append((svg(body), delay))
    return out


# name: (frames, hotspot, aliases). Frames are (svg, delay) pairs.
def cursors():
    one = lambda body: [(svg(body), 0)]
    return {
        'default': (one(arrow()), (4, 2), ['left_ptr', 'arrow', 'top_left_arrow', 'left_arrow']),
        'pointer': (one(hand(1)), (13, 2), ['hand', 'hand1', 'hand2', 'pointing_hand', 'e29285e634086352946a0e7090d73106']),
        'text': (one(ibeam()), (16, 16), ['xterm', 'ibeam', 'vertical-text']),
        'crosshair': (one(crosshair()), (16, 16), ['cross', 'tcross', 'cell', 'cross_reverse', 'diamond_cross']),
        'move': (one(four_way()), (16, 16), ['fleur', 'all-scroll', 'size_all', 'dnd-move',
                                              '4498f0e0c1937ffe01fd06f973665830', '9081237383d90e509aa00f00170e968f']),
        'grab': (one(hand(4)), (14, 14), ['openhand', 'fd_double_arrow-open', '5aca4d189052212118709018842178c0']),
        'grabbing': (one(hand(0)), (16, 16), ['closedhand', 'dnd-none', '208530c400c041818281048008011002']),
        'not-allowed': (one(forbidden()), (16, 16), ['no-drop', 'crossed_circle', 'forbidden', 'circle',
                                                      'dnd-no-drop', '03b6e0fcb3499374a867c041f52298f0']),
        'help': (one(arrow() + badge('help')), (4, 2), ['question_arrow', 'whats_this', 'left_ptr_help',
                                                         'd9ce0ab605698f320427677b458ad60b', '5c6cd98b3f3ebcb1f9c7f1c204630408']),
        'copy': (one(arrow() + badge('plus')), (4, 2), ['dnd-copy', '1081e37283d90000800003c07f3ef6bf',
                                                        '6407b0e94181790501fd1e167b474872']),
        'alias': (one(arrow() + badge('link')), (4, 2), ['link', 'dnd-link', '3085a0e285430894940527032f8b26df',
                                                         '640fb0e74195791501fd1ed57b41487f']),
        'context-menu': (one(arrow() + badge('menu')), (4, 2), []),
        'ew-resize': (one(double_arrow(0)), (16, 16), ['col-resize', 'e-resize', 'w-resize', 'left_side', 'right_side',
                                                       'size_hor', 'sb_h_double_arrow', 'h_double_arrow',
                                                       '028006030e0e7ebffc7f7070c0600140', '14fef782d02440884392942c11205230']),
        'ns-resize': (one(double_arrow(90)), (16, 16), ['row-resize', 'n-resize', 's-resize', 'top_side', 'bottom_side',
                                                        'size_ver', 'sb_v_double_arrow', 'v_double_arrow',
                                                        '00008160000006810000408080010102', '2870a09082c103050810ffdffffe0204']),
        'nwse-resize': (one(double_arrow(45)), (16, 16), ['nw-resize', 'se-resize', 'top_left_corner',
                                                          'bottom_right_corner', 'size_fdiag', 'bd_double_arrow',
                                                          'c7088f0f3e6c8088236ef8e1e3e70000']),
        'nesw-resize': (one(double_arrow(-45)), (16, 16), ['ne-resize', 'sw-resize', 'top_right_corner',
                                                           'bottom_left_corner', 'size_bdiag', 'fd_double_arrow',
                                                           'fcf1c3c7cd4491d801f1e1c78f100000']),
        'wait': (wait_frames(), (16, 16), ['watch', 'clock']),
        'progress': (wait_frames(small=True), (4, 2), ['left_ptr_watch', 'half-busy', 'working',
                                                       '00000000000000020006000e7e9ffc3f', '08e8e1c95fe2fc01f976f1e063a24ccd',
                                                       '3ecb610c1bf2410f44200f48c40d3599']),
    }


def main(out):
    os.makedirs(out, exist_ok=True)
    table = cursors()
    names = list(table) + [a for _, _, aliases in table.values() for a in aliases]
    assert len(names) == len(set(names)), 'a cursor name is used twice'
    for name, (frames, (hx, hy), aliases) in table.items():
        delays = []
        for i, (text, delay) in enumerate(frames):
            with open(os.path.join(out, f'{name}-{i}.svg'), 'w') as f:
                f.write(text)
            delays.append(str(delay))
        with open(os.path.join(out, f'{name}.cursor'), 'w') as f:
            f.write(f'hotspot {hx} {hy}\ndelays {" ".join(delays)}\naliases {" ".join(aliases)}\n')


if __name__ == '__main__':
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
