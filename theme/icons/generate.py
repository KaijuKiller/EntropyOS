#!/usr/bin/env python3
"""Draws the Entropy icon theme as SVG, once per desktop theme.

    python3 generate.py OUT_DIR

writes OUT_DIR/Entropy (red) and OUT_DIR/Entropy-Cobalt, -Emerald, -Amber,
-Amethyst and -Mono, each with an index.theme and
scalable/<context>/<name>.svg, plus symlinks for the other names each icon
answers to. nix/packages/icon-theme.nix installs them in share/icons;
anything not drawn here falls back to Papirus-Dark, then Adwaita and hicolor.

Icons are art, so they use each theme's Bright colours whether or not
Bright is on. Every app asks for "Entropy"; Settings links the user's
~/.local/share/icons/Entropy to the copy for the chosen theme
(apps/shell/common/src/icons.rs).

The style (docs/style-guide.md, OS10) follows the Entropy app icons
(app_killer, play_killer, chat_killer) in the OS palette:
  - a square base-black tile, edge to edge, square corners;
  - one outline in accent red, 14 units wide on a 256 grid, miter joins,
    filled base black. Its shape says what the thing is: a screen, a folder,
    a page, a bin, a speech bubble;
  - inside, one glyph in bright red, made of solid blocks and thick strokes;
  - at most one or two small details in the primary text colour.
"""
import os
import sys

# The icons are drawn in these (Entropy Bright: bg.base, red.primary,
# red.bright, fg.primary) and recoloured for the other themes.
BASE = '#080404'
RED = '#e11622'
BRIGHT = '#ff4e4e'
LIGHT = '#ece2e2'
EDGE = 14

# Each theme's Bright base, accent, bright and text colours, as in
# apps/shell/common/src/palette.rs (a test there checks they agree).
THEMES = {
    'Entropy': (BASE, RED, BRIGHT, LIGHT),
    'Entropy-Cobalt': ('#04060a', '#2f6fe0', '#5aa0ff', '#e2e6ec'),
    'Entropy-Emerald': ('#040804', '#16b85a', '#4ee08a', '#e2ece4'),
    'Entropy-Amber': ('#080604', '#e8891a', '#ffb04e', '#ece6e2'),
    'Entropy-Amethyst': ('#060408', '#9a3ee6', '#c07cff', '#e8e2ec'),
    'Entropy-Mono': ('#050505', '#c8c8c8', '#ffffff', '#e6e6e6'),
}


def recolour(svg, theme):
    """An icon drawn in Entropy's colours, in another theme's."""
    for old, new in zip(THEMES['Entropy'], THEMES[theme]):
        svg = svg.replace(old, '\0' + new)
    return svg.replace('\0', '')

# Outlines (stroke centre lines).
SCREEN = 'M31 57h194v142h-194z'
FOLDER = 'M31 62h76v18h118v124h-194z'
PAGE = 'M55 31h104l42 42v152h-146z'
BUBBLE = 'M31 44h194v134h-118l-42 38v-38h-34z'
BIN = 'M58 84h140l-12 130h-116z'
HOUSE = 'M128 36L224 122h-22v92h-148v-92h-22z'


def red_line(d, w=EDGE):
    return f'<path d="{d}" stroke="{RED}" stroke-width="{w}" fill="none" stroke-linejoin="miter"/>'


def stroke(d, colour=BRIGHT, w=16):
    return f'<path d="{d}" stroke="{colour}" stroke-width="{w}" fill="none" stroke-linejoin="miter"/>'


def fill(d, colour=BRIGHT):
    return f'<path d="{d}" fill="{colour}"/>'


def box(x, y, w, h, colour=BRIGHT):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{colour}"/>'


def icon(outline, *parts):
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">'
            f'<rect width="256" height="256" fill="{BASE}"/>'
            f'<path d="{outline}" fill="{BASE}" stroke="{RED}" stroke-width="{EDGE}" stroke-linejoin="miter"/>'
            + ''.join(parts) + '</svg>\n')


# Small glyphs that go inside folders and pages, centred on (cx, cy).
def g_arrow(cx, cy):
    return (stroke(f'M{cx} {cy - 30}v40') + stroke(f'M{cx - 22} {cy - 4}l22 22l22-22')
            + box(cx - 26, cy + 24, 52, 8, LIGHT))


def g_doc(cx, cy):
    return (fill(f'M{cx - 18} {cy - 28}h26l10 10v46h-36z')
            + fill(f'M{cx + 8} {cy - 28}v10h10z', BASE)
            + box(cx - 10, cy - 6, 20, 6, BASE) + box(cx - 10, cy + 6, 20, 6, BASE))


def g_picture(cx, cy):
    return (fill(f'M{cx - 44} {cy + 28}l28-40l20 22l16-18l30 36z')
            + box(cx + 14, cy - 34, 16, 16, LIGHT))


def g_music(cx, cy):
    return (box(cx + 4, cy - 30, 12, 50) + box(cx + 4, cy - 30, 30, 12)
            + box(cx - 22, cy + 8, 38, 24))


def g_play(cx, cy):
    return fill(f'M{cx - 18} {cy - 26}v52l42-26z')


def g_screen(cx, cy):
    return (stroke(f'M{cx - 28} {cy - 24}h56v38h-56z', BRIGHT, 10)
            + box(cx - 12, cy + 22, 24, 8, LIGHT))


def g_chevron(cx, cy):
    return (stroke(f'M{cx - 26} {cy - 22}l24 22l-24 22', BRIGHT, 14)
            + box(cx + 6, cy + 14, 28, 10, LIGHT))


def g_question(cx, cy):
    x, y = cx - 22, cy - 36
    return (fill(f'M{x} {y}h44v42h-16v16h-14v-28h16v-16h-16v10h-14z')
            + box(x + 14, y + 64, 14, 14, LIGHT))


def g_lines(cx, cy):
    return ''.join(stroke(f'M{cx - 46} {y}h92', LIGHT, 10) for y in (cy - 28, cy - 2, cy + 24))


FLAP = stroke('M38 108h180', BRIGHT, 10)


def folder(glyph=None):
    return icon(FOLDER, FLAP, glyph(128, 158) if glyph else '')


def page(glyph):
    return icon(PAGE, red_line('M159 31v42h42'), glyph(128, 142))


def trash(full=False):
    body = fill('M70 96h116l-10 106h-96z') if full else ''
    slats = ''.join(box(x, 106, 12, 84, BASE if full else BRIGHT) for x in (94, 122, 150))
    return icon(BIN, box(34, 56, 188, 16, RED), red_line('M100 60v-20h56v20'), body, slats)


ICONS = {
    # --- apps ---------------------------------------------------------------
    ('apps', 'utilities-terminal'): (icon(
        SCREEN, stroke('M68 96l36 32l-36 32'), box(122, 150, 62, 14, LIGHT)),
        ['Alacritty', 'terminal', 'org.gnome.Console', 'org.gnome.Terminal', 'foot', 'kitty']),
    # Ghostty: the terminal screen with a block ghost inside (two eyes cut
    # out, a ragged hem).
    ('apps', 'com.mitchellh.ghostty'): (icon(
        SCREEN,
        fill('M98 84h60v24h12v68h-12v-10h-12v10h-12v-10h-12v10h-12v-10h-12v10h-12v-68h12z'),
        box(110, 108, 12, 16, BASE), box(134, 108, 12, 16, BASE)),
        ['ghostty']),
    ('apps', 'preferences-system'): (icon(
        SCREEN, *[stroke(f'M60 {y}h136', LIGHT, 6) for y in (96, 128, 160)],
        *[box(x, y - 13, 20, 26) for x, y in ((88, 96), (150, 128), (110, 160))]),
        ['preferences-desktop', 'preferences-desktop-theme', 'systemsettings', 'gnome-control-center', 'org.gnome.Settings',
         'entropy-settings', 'settings']),
    ('apps', 'web-browser'): (icon(
        SCREEN, box(24, 50, 208, 34, RED), stroke('M128 100l42 42l-42 42l-42-42z', BRIGHT, 12),
        box(120, 134, 16, 16, LIGHT)),
        ['internet-web-browser', 'browser']),
    ('apps', 'system-file-manager'): (icon(
        FOLDER, FLAP, *[box(x, 136, 28, 28) for x in (70, 114, 158)], box(70, 176, 116, 8, LIGHT)),
        ['file-manager', 'org.gnome.Nautilus', 'thunar', 'org.xfce.thunar', 'pcmanfm', 'file_killer']),
    ('apps', 'accessories-text-editor'): (icon(
        SCREEN, *[stroke(f'M62 {y}h{w}', LIGHT, 10) for y, w in ((92, 120), (118, 96), (144, 120))],
        box(62, 162, 16, 26)),
        ['text-editor', 'org.gnome.TextEditor', 'gedit', 'text_killer']),
    ('apps', 'app_killer'): (icon(
        'M31 77h194v136h-194z', red_line('M89 77v-36h78v36'),
        stroke('M128 98v58'), stroke('M98 128l30 30l30-30'), box(94, 178, 68, 12, LIGHT)),
        ['system-software-install', 'software-store']),
    ('apps', 'play_killer'): (icon(
        SCREEN, stroke('M80 96h96v32h-8v34h-22v-22h-36v22h-22v-34h-8z', BRIGHT, 10),
        fill('M100 104h9v9h9v9h-9v9h-9v-9h-9v-9h9z'), box(148, 106, 9, 9, LIGHT), box(136, 118, 9, 9, LIGHT)),
        ['applications-games']),
    ('apps', 'chat_killer'): (icon(
        BUBBLE, *[box(x, 100, 24, 24) for x in (70, 116, 162)]), []),
    ('apps', 'chat_killer-agent'): (icon(
        BUBBLE, *[box(x, 100, 24, 24) for x in (70, 116, 162)],
        f'<rect x="174" y="166" width="56" height="56" fill="{BASE}" stroke="{RED}" stroke-width="12"/>',
        box(191, 183, 22, 22, LIGHT)), []),
    # --- places -------------------------------------------------------------
    ('places', 'folder'): (folder(), ['inode-directory', 'folder-open', 'folder-remote']),
    ('places', 'folder-download'): (folder(g_arrow), ['folder-downloads']),
    ('places', 'folder-documents'): (folder(g_doc), []),
    ('places', 'folder-pictures'): (folder(g_picture), ['folder-images']),
    ('places', 'folder-music'): (folder(g_music), []),
    ('places', 'folder-videos'): (folder(g_play), ['folder-video']),
    ('places', 'user-desktop'): (folder(g_screen), ['folder-desktop']),
    ('places', 'user-home'): (icon(HOUSE, box(108, 146, 40, 68)), ['folder-home', 'go-home']),
    ('places', 'user-trash'): (trash(), ['trash-empty']),
    ('places', 'user-trash-full'): (trash(full=True), ['trash-full']),
    ('places', 'drive-harddisk'): (icon(
        'M31 96h194v72h-194z', box(176, 124, 18, 18), *[box(x, 126, 12, 14, LIGHT) for x in (58, 78, 98)]),
        ['drive-harddisk-system', 'drive-multidisk']),
    ('places', 'drive-removable-media'): (icon(
        'M45 100h128v64h-128z', red_line('M173 114h38v36h-38'), box(70, 124, 18, 18),
        box(186, 124, 12, 6, LIGHT), box(186, 134, 12, 6, LIGHT)),
        ['drive-removable-media-usb', 'media-removable']),
    # --- mimetypes ----------------------------------------------------------
    ('mimetypes', 'text-x-generic'): (page(g_lines), ['text-plain', 'text-x-readme', 'application-pdf']),
    ('mimetypes', 'application-x-executable'): (page(g_chevron), ['text-x-script', 'application-x-shellscript']),
    ('mimetypes', 'image-x-generic'): (page(g_picture), []),
    ('mimetypes', 'audio-x-generic'): (page(g_music), []),
    ('mimetypes', 'video-x-generic'): (page(g_play), []),
    ('mimetypes', 'package-x-generic'): (icon(
        'M43 80h170v130h-170z', box(36, 66, 184, 30, RED), box(116, 66, 24, 80), box(152, 176, 44, 14, LIGHT)),
        ['application-x-archive', 'application-zip', 'application-x-tar', 'application-x-compressed-tar',
         'application-x-7z-compressed', 'application-x-rar']),
    ('mimetypes', 'unknown'): (page(g_question), ['application-octet-stream', 'application-x-generic']),
}

CONTEXTS = {'apps': 'Applications', 'places': 'Places', 'mimetypes': 'MimeTypes'}

INDEX = '''[Icon Theme]
Name={name}
Comment=Entropy_OS icons{extra}
Inherits={inherits}Papirus-Dark,Adwaita,hicolor
Example=folder
Directories={dirs}
'''


def main(root):
    for theme in THEMES:
        write(os.path.join(root, theme), theme)


def write(out, theme):
    seen = set()
    for (ctx, name), (svg, aliases) in ICONS.items():
        for n in [name, *aliases]:
            assert (ctx, n) not in seen, (ctx, n)
            seen.add((ctx, n))
        d = os.path.join(out, 'scalable', ctx)
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, name + '.svg'), 'w') as f:
            f.write(recolour(svg, theme))
        for a in aliases:
            link = os.path.join(d, a + '.svg')
            if os.path.lexists(link):
                os.remove(link)
            os.symlink(name + '.svg', link)
    dirs = [f'scalable/{c}' for c in CONTEXTS]
    red = theme == 'Entropy'
    text = INDEX.format(name=theme.replace('-', ' '), extra=' and cursors' if red else f' ({theme[8:]})',
                        inherits='', dirs=','.join(dirs))
    for c, label in CONTEXTS.items():
        text += f'\n[scalable/{c}]\nContext={label}\nSize=48\nMinSize=8\nMaxSize=512\nType=Scalable\n'
    with open(os.path.join(out, 'index.theme'), 'w') as f:
        f.write(text)


if __name__ == '__main__':
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
