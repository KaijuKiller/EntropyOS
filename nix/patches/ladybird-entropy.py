#!/usr/bin/env python3
"""Makes nix/patches/ladybird-entropy.patch: Ladybird's own UI (tabs,
toolbar, address bar, menus) in the Entropy palette with square corners,
and the system frame (Pinnacle's titlebar) in place of its own.

    python3 nix/patches/ladybird-entropy.py LADYBIRD_SOURCE > nix/patches/ladybird-entropy.patch

LADYBIRD_SOURCE is the unpacked source nixpkgs builds, e.g.
`nix build --print-out-paths .#nixosConfigurations.live.pkgs.ladybird.src`.
Run it again when nixpkgs updates Ladybird and the patch stops applying.
Web pages are not touched; only UI/Qt and one settings default.

What it changes:
  - Settings.cpp: ui.window.use_client_side_decorations defaults to off,
    so Ladybird asks for the compositor's frame instead of drawing its own
    titlebar and window buttons. A user can still turn it back on.
  - Theme.cpp: always dark; the dark chrome and panel colours, accent,
    primary, selected row and brand are the Entropy palette (red on black).
  - Every corner radius in UI/Qt is 0: named *RADIUS constants, style
    sheet border-radius values, and the radius arguments of
    drawRoundedRect/addRoundedRect. Round things that are not corners (the
    loading ring, the attention dot) stay round.
"""
import difflib
import os
import re
import sys

# Entropy (calm) palette, theme/palette.toml.
VOID, BASE, SURFACE, RAISED = 0x000000, 0x0b0a0a, 0x110e0f, 0x1c1819
TEXT, TEXT2, MUTED, FAINT = 0xd8d0d0, 0xaa9fa1, 0x857b7d, 0x4a3436
BRIGHT, ACCENT, MID, DEEP = 0xff3d4f, 0xd41f2f, 0x8a1420, 0x3b0a10
WARN, WARN_INK, WARN_FILL = 0xd9a441, 0xf5c56b, 0x3b2a0a

KEEP_ROUND = ('LOADING_RING_RADIUS', 'ATTENTION_DOT_RADIUS')


def rgb(v):
    return f'rgb(0x{v:06x})'


def struct(name, fields):
    body = ''.join(f'    .{k} = {v},\n' for k, v in fields)
    return f'static {name} {{\n{body}}};'


CHROME = [
    ('strip', rgb(VOID)), ('toolbar', rgb(SURFACE)), ('sidebar', rgb(SURFACE)),
    ('field', rgb(VOID)), ('field_focused', rgb(BASE)),
    ('text', rgb(TEXT)), ('muted', rgb(MUTED)), ('tab_title', rgb(TEXT2)),
    ('icon', rgb(TEXT)), ('disabled', rgb(FAINT)), ('hover', rgb(RAISED)),
    ('row_title', rgb(TEXT2)), ('separator', rgb(DEEP)), ('divider', rgb(DEEP)),
    ('warning', rgb(WARN)), ('warning_fill', rgb(WARN_FILL)), ('warning_ink', rgb(WARN_INK)),
    ('frame', rgb(MID)), ('field_edge', rgb(DEEP)), ('active_tab_edge', 'Qt::transparent'),
]
PANEL = [
    ('surface', rgb(SURFACE)), ('text', rgb(TEXT)), ('body', rgb(TEXT)),
    ('muted', rgb(MUTED)), ('shortcut', rgb(MUTED)), ('separator', rgb(DEEP)),
    ('separator_soft', rgb(RAISED)), ('control', rgb(RAISED)), ('pressed', rgb(DEEP)),
    ('page', rgb(BASE)), ('edge', rgb(MID)), ('link', rgb(BRIGHT)),
    ('warning', rgb(WARN)), ('badge_background', rgb(DEEP)), ('badge_text', rgb(BRIGHT)),
    ('information', 'rgba(212, 31, 47, 0.22)'),
]


def sub1(pattern, repl, text, what, flags=re.S):
    out, n = re.subn(pattern, repl, text, count=1, flags=flags)
    if n != 1:
        sys.exit(f'ladybird-entropy: {what} not found; the source moved, update this script')
    return out


def theme(text):
    text = sub1(r'bool is_dark\(\)\n\{.*?\n\}', 'bool is_dark()\n{\n    // Entropy_OS is dark only.\n    return true;\n}', text, 'is_dark()')
    text = sub1(r'static ChromeColors const dark_chrome \{.*?\n\};', struct('ChromeColors const dark_chrome', CHROME), text, 'dark_chrome')
    text = sub1(r'static PanelColors const dark_panel \{.*?\n\};', struct('PanelColors const dark_panel', PANEL), text, 'dark_panel')
    text = sub1(r'QColor accent\(\)\n\{.*?\n\}', f'QColor accent()\n{{\n    return {rgb(ACCENT)};\n}}', text, 'accent()')
    text = sub1(r'QColor primary\(\)\n\{.*?\n\}', f'QColor primary()\n{{\n    return {rgb(ACCENT)};\n}}', text, 'primary()')
    text = sub1(r'QColor selected_row\(\)\n\{.*?\n\}', f'QColor selected_row()\n{{\n    return {rgb(MID)};\n}}', text, 'selected_row()')
    text = sub1(r'QColor brand\(\)\n\{.*?\n\}', f'QColor brand()\n{{\n    return {rgb(ACCENT)};\n}}', text, 'brand()')
    return text


def split_args(s):
    """Top-level comma-separated arguments of s (the text inside a call)."""
    args, depth, cur = [], 0, ''
    for ch in s:
        if ch in '([{':
            depth += 1
        elif ch in ')]}':
            depth -= 1
        if ch == ',' and depth == 0:
            args.append(cur)
            cur = ''
        else:
            cur += ch
    args.append(cur)
    return args


def square_calls(text):
    """drawRoundedRect(r, x, y) / addRoundedRect(r, x, y) -> radii 0."""
    out, i = '', 0
    for m in re.finditer(r'(?:drawRoundedRect|addRoundedRect)\(', text):
        if m.start() < i:
            continue
        start = m.end()
        depth, j = 1, start
        while depth:
            depth += {'(': 1, ')': -1}.get(text[j], 0)
            j += 1
        args = split_args(text[start:j - 1])
        if len(args) >= 3:
            args[1], args[2] = ' 0', ' 0'
            out += text[i:start] + ','.join(args) + ')'
            i = j
    return out + text[i:]


def corners(text):
    def const(m):
        return m.group(0) if m.group(1).endswith(KEEP_ROUND) else f'{m.group(1)} = 0;'
    text = re.sub(r'(constexpr(?: inline)? (?:qreal|int|float|double) \w*RADIUS) = [0-9.]+;', const, text)
    text = re.sub(r'border-radius: [0-9.]+px;', 'border-radius: 0;', text)
    # A formatted radius keeps its placeholder (the argument count is
    # checked at compile time) inside a style sheet comment.
    text = re.sub(r'border-radius: (\{[0-9]*\})px;', r'border-radius: 0; /* \1 */', text)
    return square_calls(text)


def main(src):
    changes = {}

    def change(rel, fn):
        path = os.path.join(src, rel)
        with open(path) as f:
            old = f.read()
        new = fn(old)
        if new != old:
            changes[rel] = (old, new)

    change('Libraries/LibWebView/Settings.cpp', lambda t: sub1(
        r'(\.name = "ui\.window\.use_client_side_decorations"sv,.*?\.default_value = )true',
        r'\1false', t, 'use_client_side_decorations'))
    change('UI/Qt/Theme.cpp', theme)
    qt = os.path.join(src, 'UI/Qt')
    for name in sorted(os.listdir(qt)):
        if name.endswith(('.cpp', '.h')):
            rel = f'UI/Qt/{name}'
            if rel in changes:
                old, new = changes[rel]
                changes[rel] = (old, corners(new))
            else:
                change(rel, corners)
    for rel in sorted(changes):
        old, new = changes[rel]
        sys.stdout.writelines(difflib.unified_diff(
            old.splitlines(True), new.splitlines(True), f'a/{rel}', f'b/{rel}'))


if __name__ == '__main__':
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
