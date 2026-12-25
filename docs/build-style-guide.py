#!/usr/bin/env python3
"""Builds docs/style-guide/, the Entropy_OS books as a website: the style
guide (index.html), the technical manual (manual.html, from docs/manual.md)
and Hardware & firmware (hardware.html, empty for now).

    python3 docs/build-style-guide.py [--out DIR] [--fragment FILE]

The Markdown (docs/style-guide.md) stays the source; this turns it into a
page set in the Entropy look and drops specimens in after some sections: the
palette and themes (read from theme/palette.toml and the shell's
palette.rs), the marks and lockups, the boot splash, the wallpapers and the
cursors (drawn by their own generate.py scripts).

The folder is self-contained: index.html, the wallpapers (copied from
theme/wallpapers), IBM Plex (fonts/, under its OFL licence) and the GIFs
(media/, made by make-style-guide-gifs.py). Open index.html or serve the
folder as it is. --fragment also writes just the page body, for hosts that
wrap it themselves. Run it again after changing the guide or any of the art.
"""
import argparse
import html
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def path(*p):
    return os.path.join(ROOT, *p)


def read(*p):
    with open(path(*p), encoding='utf-8') as f:
        return f.read()


# --- Markdown, the subset the guide uses ---------------------------------------

def slug(text):
    m = re.match(r'(F|OS|A|T)(\d+)\.', text)
    if m:
        return (m.group(1) + m.group(2)).lower()
    m = re.match(r'Part (\d+)', text)
    if m:
        return 'part-' + m.group(1)
    return re.sub(r'[^a-z0-9]+', '-', text.lower()).strip('-')


def inline(t):
    out, parts = [], re.split(r'(`[^`]+`)', t)
    for p in parts:
        if p.startswith('`') and p.endswith('`') and len(p) > 1:
            out.append(f'<code>{html.escape(p[1:-1])}</code>')
            continue
        p = html.escape(p, quote=False)
        p = re.sub(r'\*\*(.+?)\*\*', r'<strong>\1</strong>', p)
        p = re.sub(r'(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?!\w)', r'<em>\1</em>', p)
        p = re.sub(r'~~(.+?)~~', r'<s>\1</s>', p)

        p = re.sub(r'\[([^\]]+)\]\(([^)]+)\)', r'<a href="\2">\1</a>', p)
        out.append(p)
    return ''.join(out)


def markdown(text, after_heading):
    """Returns (html, toc). `after_heading(id)` gives extra HTML to put
    after that section's heading and first paragraph block."""
    lines = text.split('\n')
    out, toc = [], []
    i, n = 0, len(lines)
    pending = None  # a specimen waiting for the end of the section's intro

    def flush_pending():
        nonlocal pending
        if pending:
            out.append(pending)
            pending = None

    while i < n:
        line = lines[i]
        if line.startswith('```'):
            j = i + 1
            while j < n and not lines[j].startswith('```'):
                j += 1
            code = '\n'.join(lines[i + 1:j])
            out.append(f'<div class="scroll"><pre>{html.escape(code)}</pre></div>')
            i = j + 1
            continue
        m = re.match(r'(#{1,3}) (.*)', line)
        if m:
            flush_pending()
            level, title = len(m.group(1)), m.group(2).strip()
            hid = slug(title)
            if level == 1 and title.startswith('Part'):
                num, _, name = title.partition(':')
                out.append(f'<h1 class="part" id="{hid}"><span class="num">{html.escape(num)}</span>'
                           f'<span>{inline(name.strip())}</span></h1>')
                toc.append((1, hid, name.strip()))
            elif level == 1:
                out.append(f'<h1 class="doc-title" id="{hid}">{inline(title)}</h1>')
            elif level == 2:
                rm = re.match(r'((?:F|OS|A|T)\d+)\. (.*)', title)
                if rm:
                    out.append(f'<h2 id="{hid}"><span class="rid">{rm.group(1)}</span>{inline(rm.group(2))}</h2>')
                    toc.append((2, hid, title))
                else:
                    out.append(f'<h2 id="{hid}">{inline(title)}</h2>')
                    toc.append((2, hid, title))
                pending = after_heading(hid)
            else:
                out.append(f'<h3 id="{hid}">{inline(title)}</h3>')
            i += 1
            continue
        if line.strip() == '---':
            flush_pending()
            out.append('<hr>')
            i += 1
            continue
        if line.startswith('|'):
            rows = []
            while i < n and lines[i].startswith('|'):
                rows.append([c.strip() for c in lines[i].strip().strip('|').split('|')])
                i += 1
            head, body = rows[0], [r for r in rows[1:] if not all(re.fullmatch(r':?-+:?', c) for c in r)]
            t = '<div class="scroll"><table><thead><tr>' + ''.join(f'<th>{inline(c)}</th>' for c in head) + '</tr></thead><tbody>'
            for r in body:
                t += '<tr>' + ''.join(f'<td>{inline(c)}</td>' for c in r) + '</tr>'
            out.append(t + '</tbody></table></div>')
            flush_pending()
            continue
        if re.match(r'\s*(- |\d+\. )', line):
            ordered = bool(re.match(r'\s*\d+\. ', line))
            items = []
            while i < n and (re.match(r'(- |\d+\. )', lines[i]) or (lines[i].startswith('  ') and items)):
                if re.match(r'(- |\d+\. )', lines[i]):
                    items.append(re.sub(r'^(- |\d+\. )', '', lines[i]))
                else:
                    items[-1] += ' ' + lines[i].strip()
                i += 1
            tag = 'ol' if ordered else 'ul'
            li = []
            for it in items:
                cm = re.match(r'\[( |x)\] (.*)', it)
                if cm:
                    box = '<span class="box on"></span>' if cm.group(1) == 'x' else '<span class="box"></span>'
                    li.append(f'<li class="check">{box}<span>{inline(cm.group(2))}</span></li>')
                else:
                    li.append(f'<li>{inline(it)}</li>')
            out.append(f'<{tag}>' + ''.join(li) + f'</{tag}>')
            flush_pending()
            continue
        if not line.strip():
            i += 1
            continue
        para = [line]
        i += 1
        while i < n and lines[i].strip() and not re.match(r'(#|\||- |\d+\. |```|---)', lines[i]):
            para.append(lines[i])
            i += 1
        text = " ".join(para)
        # A paragraph of only images is the GIFs shown on GitHub; the page
        # has its own specimens there.
        if re.fullmatch(r'(\s*!\[[^\]]*\]\([^)]+\))+\s*', text):
            continue
        out.append(f'<p>{inline(text)}</p>')
    flush_pending()
    return '\n'.join(out), toc


# --- Specimens -----------------------------------------------------------------

def svg_inner(text):
    return re.sub(r'<\?xml[^>]*>', '', text).strip()


def palette_specimen():
    pal = tomllib.loads(read('theme', 'palette.toml'))
    roles = [('void', 'bg', 'void'), ('bg', 'bg', 'base'), ('surface', 'bg', 'surface'), ('raised', 'bg', 'raised'),
             ('border', 'bg', 'line'), ('fg', 'fg', 'primary'), ('dim', 'fg', 'secondary'), ('muted', 'fg', 'muted'),
             ('bright', 'red', 'bright'), ('accent', 'red', 'primary'), ('mid', 'red', 'mid'), ('bar', 'red', 'dim'),
             ('select', 'red', 'deep'), ('ok', 'status', 'ok'), ('warn', 'status', 'warn'), ('info', 'status', 'info')]
    cells = []
    for role, grp, key in roles:
        hexv = pal[grp][key]
        cells.append(f'<div class="sw"><span class="chip" style="background:{hexv}"></span>'
                     f'<b>{role}</b><code>{hexv}</code></div>')
    return '<div class="specimen palette">' + ''.join(cells) + '</div>'


def themes_specimen():
    """Each theme twice: calm (the default) and Bright, as palette.rs has them."""
    src = read('apps', 'shell', 'common', 'src', 'palette.rs')
    hexes = lambda t: [c.strip().replace('0x', '#') for c in t.split(',')]
    out = []
    pat = (r'id: "(\w+)",\s*name: "([^"]+)",\s*blurb: "([^"]+)",\s*calm: calm\(([^)]+)\),'
           r'\s*bright: pal\(\s*\[([^\]]+)\],\s*\[[^\]]+\],\s*\[([^\]]+)\]')
    for m in re.finditer(pat, src):
        accent, bright, bar, mid = hexes(m.group(4))
        bgs, reds = hexes(m.group(5)), hexes(m.group(6))
        name, blurb = html.escape(m.group(2)), html.escape(m.group(3))
        calm_stripe = ''.join(f'<span style="background:{c}"></span>' for c in (bright, accent, mid, bar))
        bright_stripe = ''.join(f'<span style="background:{c}"></span>' for c in reds)
        out.append(f'<div class="theme" style="background:#110e0f;border-color:{mid}">'
                   f'<div class="stripe">{calm_stripe}</div><b style="color:{accent}">{name}</b>'
                   f'<small>{blurb}</small></div>'
                   f'<div class="theme" style="background:{bgs[2]};border-color:{reds[1]}">'
                   f'<div class="stripe">{bright_stripe}</div><b style="color:{reds[0]}">{name} Bright</b>'
                   f'<small>louder: badges, heavy focus</small></div>')
    assert len(out) == 6, 'themes_specimen: palette.rs no longer matches'
    return '<div class="specimen themes">' + ''.join(out) + '</div>'


MARKS = ['origin', 'keystone', 'descent', 'decay', 'vortex', 'prompt', 'split', 'facet', 'pixel', 'hourglass',
         'brackets', 'fold', 'orbit', 'ring']


def marks_specimen():
    origin = svg_inner(read('theme', 'brand', 'origin.svg'))
    lockups = (
        '<div class="specimen lockups">'
        f'<div class="lockup above"><div class="m">{origin}</div><div class="word">ENTROPY_OS</div><small>mark above: boot, About</small></div>'
        f'<div class="lockup beside"><div class="m">{origin}</div><div class="word">ENTROPY_OS</div><small>mark beside: installer, login</small></div>'
        '<div class="lockup term"><pre>E N T R O P Y _ O S</pre><small>in a terminal</small></div>'
        '</div>')
    grid = []
    for m in MARKS:
        svg = svg_inner(read('theme', 'brand', 'marks', f'{m}.svg'))
        tag = '<i>official</i>' if m == 'origin' else ''
        grid.append(f'<figure class="mk{" off" if m == "origin" else ""}">{svg}<figcaption>{m.title()} {tag}</figcaption></figure>')
    return lockups + '<div class="specimen marks">' + ''.join(grid) + '</div>'


def boot_specimen():
    with tempfile.TemporaryDirectory() as d:
        subprocess.run([sys.executable, path('theme', 'boot', 'generate.py'), d], check=True)
        fr = lambda name: svg_inner(open(os.path.join(d, name + '.svg')).read())
        steps = [(f'mark-{k}', t) for k, t in [(8, '0.3 s'), (17, '0.7 s'), (26, '1.0 s'), (35, '1.4 s'), (49, '1.9 s')]]
        cells = ''.join(f'<figure><div class="f">{fr(n)}</div><figcaption>{t}</figcaption></figure>' for n, t in steps)
        word = fr('word-10')
        # The outro: the finished mark cut along the scanline, halves slipped apart.
        done = fr('mark-49')
        split = (f'<figure class="split"><div class="f"><div class="top">{done}</div>'
                 f'<div class="bot">{done}</div></div><figcaption>outro</figcaption></figure>')
    return (f'<div class="specimen boot"><img class="bootgif" src="media/boot.gif" width="640" height="400" '
            f'alt="The boot splash playing: the mark draws in, the name types out, the line fills, then the lockup splits">'
            f'<div class="frames">{cells}{split}</div>'
            f'<div class="bootword">{word}</div></div>')


def wallpapers_specimen(prefix):
    items = [('ascii-spiral', 'Spiral', 'spiral'), ('ascii-vortex', 'Vortex', 'spiral'), ('descent', 'Descent', 'descent'),
             ('signal', 'Signal', 'signal'), ('entropy-field', 'Field', ''), ('glow-grid', 'Glow grid', ''),
             ('lattice', 'Lattice', '')]
    out = []
    for f, name, motion in items:
        # Live ones show a GIF drawn by entropy-desktop's own renderer.
        src = f'media/live-{name.lower()}.gif' if motion else f'{prefix}{f}.svg'
        live = f'<i>live: {motion}</i>' if motion else ''
        out.append(f'<figure class="wp"><div class="v"><img src="{src}" alt="{name} wallpaper" '
                   f'loading="lazy"></div><figcaption>{name} {live}</figcaption></figure>')
    return ('<div class="specimen wallpapers">' + ''.join(out) + '</div><p class="note">The live ones play as GIFs '
            "from the desktop's own renderer. Spiral and Vortex are sped up (a real turn takes two minutes); "
            'Descent and Signal run at their real speed.</p>')


def icons_specimen():
    with tempfile.TemporaryDirectory() as d:
        subprocess.run([sys.executable, path('theme', 'icons', 'generate.py'), d], check=True)
        sys.path.insert(0, path('theme', 'icons'))
        sys.dont_write_bytecode = True
        import generate as icons
        sys.path.pop(0)
        groups = {'apps': 'Apps', 'places': 'Places', 'mimetypes': 'File types'}
        out = []
        for ctx, label in groups.items():
            cells = []
            for (c, name), (_, aliases) in icons.ICONS.items():
                if c != ctx:
                    continue
                svg = open(os.path.join(d, 'Entropy', 'scalable', c, name + '.svg')).read()
                sized = lambda px, extra: svg.strip().replace(
                    'width="256" height="256"', f'width="{px}" height="{px}" {extra}', 1)
                big = sized(96, f'role="img" aria-label="{name}"')
                small = ''.join(sized(px, 'aria-hidden="true"') for px in (48, 24, 16))
                title = html.escape(', '.join(aliases[:4]) or name)
                cells.append(f'<figure class="ico" title="also: {title}">{big}<div class="sizes">{small}</div>'
                             f'<figcaption>{html.escape(name)}</figcaption></figure>')
            out.append(f'<p class="ico-group">{label}</p><div class="specimen icons">{"".join(cells)}</div>')
        cells = []
        for theme in icons.THEMES:
            pair = ''.join(open(os.path.join(d, theme, 'scalable', c, name + '.svg')).read().strip().replace(
                'width="256" height="256"', 'width="64" height="64" aria-hidden="true"', 1)
                for c, name in (('places', 'folder'), ('apps', 'utilities-terminal')))
            cells.append(f'<figure class="ico">{pair}<figcaption>{html.escape(theme)}</figcaption></figure>')
        out.append(f'<p class="ico-group">Following the theme</p><div class="specimen icons">{"".join(cells)}</div>')
    return ''.join(out)


def cursors_specimen():
    with tempfile.TemporaryDirectory() as d:
        subprocess.run([sys.executable, path('theme', 'cursors', 'generate.py'), d], check=True)
        names = ['default', 'pointer', 'text', 'crosshair', 'move', 'grab', 'grabbing', 'not-allowed', 'help', 'copy',
                 'alias', 'context-menu', 'ew-resize', 'ns-resize', 'nwse-resize', 'nesw-resize', 'progress', 'wait']
        cells, data = [], {}
        for nm in names:
            desc = open(os.path.join(d, nm + '.cursor')).read()
            delays = [int(x) for x in re.search(r'delays (.*)', desc).group(1).split()]
            frames = [svg_inner(open(os.path.join(d, f'{nm}-{k}.svg')).read()) for k in range(len(delays))]
            if len(frames) > 1:
                # Animated ones play as GIFs (make-style-guide-gifs.py).
                cells.append(f'<figure class="cur"><img src="media/cursor-{nm}.gif" width="48" height="48" '
                             f'alt="The {nm} cursor, animated"><figcaption>{nm}</figcaption></figure>')
            else:
                cells.append(f'<figure class="cur">{frames[0]}<figcaption>{nm}</figcaption></figure>')
            data[nm] = frames[0]
    return '<div class="specimen cursors">' + ''.join(cells) + '</div>', data


# --- Page ------------------------------------------------------------------------

CSS = r'''
/* VOICE work: a reference people and tools read daily
   IDEA the OS's own chrome: a NeXT-style manual set in Entropy's red and black
   PICTURE the Origin lockup over a strip of the palette, then live specimens
   COLOUR void black ground, surface panels, accent red rules, bright red marks
   TYPE IBM Plex Mono SemiBold tracked for the name and rule ids, IBM Plex Sans for text
   LAYOUT laptop: sticky step-menu-like index left, content right; phone: index folds under the header */
:root{color-scheme:dark;--void:#000;--bg:#0b0a0a;--surface:#110e0f;--raised:#1c1819;--line:#8a1420;--fg:#d8d0d0;--dim:#aa9fa1;--muted:#857b7d;--bright:#ff3d4f;--accent:#d41f2f;--mid:#8a1420;--bar:#3b0a10;--deep:#3b0a10}
*{box-sizing:border-box;min-width:0;border-radius:0}
html{scroll-padding-top:16px}
@font-face{font-family:"IBM Plex Sans";font-weight:400;src:url(fonts/IBMPlexSans-Regular.ttf) format("truetype");font-display:swap}
@font-face{font-family:"IBM Plex Sans";font-weight:600;src:url(fonts/IBMPlexSans-SemiBold.ttf) format("truetype");font-display:swap}
@font-face{font-family:"IBM Plex Mono";font-weight:400;src:url(fonts/IBMPlexMono-Regular.ttf) format("truetype");font-display:swap}
@font-face{font-family:"IBM Plex Mono";font-weight:600;src:url(fonts/IBMPlexMono-SemiBold.ttf) format("truetype");font-display:swap}
body{margin:0;background:var(--bg);color:var(--fg);font:16px/1.6 "IBM Plex Sans",system-ui,sans-serif;overflow-x:clip;CURSOR_DEFAULT}
a{color:var(--bright);text-decoration:none;border-bottom:1px solid var(--line);CURSOR_POINTER}
a:hover{border-color:var(--bright)}
code,pre{font-family:"IBM Plex Mono",ui-monospace,monospace;font-size:.86em}
code{background:var(--surface);border:1px solid var(--line);padding:0 .3em;color:var(--fg);overflow-wrap:anywhere}
pre{background:var(--surface);border:1px solid var(--line);padding:14px 16px;line-height:1.35;margin:0}
.scroll{overflow-x:auto;margin:16px 0}
header.top{background:var(--void);border-bottom:2px solid var(--accent);padding:clamp(28px,5vw,64px) max(5vw,16px) 0}
.top .in{max-width:1240px;margin:0 auto;display:grid;grid-template-columns:minmax(0,auto) minmax(0,1fr);gap:clamp(24px,5vw,72px);align-items:center}
.top .mark svg{width:clamp(120px,18vw,220px);height:auto;display:block}
.top .word{font:600 clamp(22px,3.4vw,40px)/1 "IBM Plex Mono",monospace;letter-spacing:.5em;color:var(--dim);margin:14px 0 0;white-space:nowrap}
.top h1{font:600 clamp(32px,4.6vw,52px)/1.05 "IBM Plex Mono",monospace;letter-spacing:-.02em;margin:0 0 12px}
.top p{color:var(--dim);max-width:60ch;margin:0 0 18px}
.parts{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:8px;max-width:640px}
.parts a{display:block;border:2px solid var(--accent);background:var(--deep);color:var(--fg);padding:10px 12px;font:600 14px/1.3 "IBM Plex Mono",monospace}
.parts a span{display:block;color:var(--bright);font-size:12px;letter-spacing:.08em}
.parts a:hover{background:var(--accent);color:#fff}
.parts a:hover span{color:#fff}
.parts a.on{background:var(--accent);color:#fff}
.parts a.on span{color:#fff}
.empty{color:var(--muted);font:15px "IBM Plex Mono",monospace;padding:48px 0 96px}
.strip{display:grid;grid-template-columns:repeat(13,1fr);height:22px;margin-top:clamp(28px,4vw,48px);max-width:1240px;margin-inline:auto}
.layout{max-width:1240px;margin:0 auto;display:grid;grid-template-columns:240px minmax(0,1fr);gap:48px;padding:40px max(5vw,16px) 80px}
nav.toc{position:sticky;top:16px;align-self:start;max-height:calc(100vh - 32px);overflow:auto;background:var(--surface);border:2px solid var(--accent);font:14px/1.2 "IBM Plex Mono",monospace}
nav.toc .h{background:var(--accent);color:#fff;padding:6px 10px;font-weight:600}
nav.toc a{display:flex;gap:8px;border:0;color:var(--fg);padding:5px 10px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
nav.toc a.p{color:var(--muted);text-transform:uppercase;font-size:12px;padding-top:12px;border-top:1px solid var(--line)}
nav.toc a.p:first-of-type{border-top:0}
nav.toc a .id{color:var(--mid);width:2.6em;flex:none}
nav.toc a:hover,nav.toc a.on{background:var(--deep);color:var(--fg)}
nav.toc a.on .id{color:var(--bright)}
main{max-width:860px}
main>p:first-of-type{font-size:18px}
h1.doc-title{display:none}
h1.part{display:flex;align-items:baseline;gap:16px;font:600 clamp(26px,3.4vw,38px)/1.1 "IBM Plex Mono",monospace;letter-spacing:-.02em;margin:64px 0 8px;padding-bottom:14px;border-bottom:2px solid var(--accent)}
h1.part .num{color:var(--bright);font-size:.5em;letter-spacing:.1em;text-transform:uppercase}
h2{display:flex;align-items:center;gap:12px;font:600 22px/1.25 "IBM Plex Mono",monospace;margin:48px 0 12px}
h2 .rid{background:var(--accent);color:#fff;font-size:14px;padding:3px 8px;flex:none}
h3{font:600 17px/1.3 "IBM Plex Mono",monospace;color:var(--bright);margin:28px 0 8px}
hr{border:0;border-top:1px solid var(--line);margin:56px 0 0}
ul,ol{padding-left:1.2em}
li{margin:4px 0}
li::marker{color:var(--accent)}
li.check{list-style:none;display:flex;gap:10px;margin-left:-1.2em}
.box{flex:none;width:14px;height:14px;border:2px solid var(--line);margin-top:5px}
.box.on{background:var(--accent);border-color:var(--accent)}
table{border-collapse:collapse;width:100%;font-size:14px}
td code{white-space:nowrap}
th{text-align:left;font:600 13px/1.3 "IBM Plex Mono",monospace;color:var(--bright);border-bottom:2px solid var(--accent);padding:8px 10px}
td{border-bottom:1px solid var(--line);padding:8px 10px;vertical-align:top}
tbody tr:hover{background:var(--surface)}
.specimen{margin:20px 0 24px}
.note{color:var(--muted);font-size:14px}
.palette{display:grid;grid-template-columns:repeat(auto-fill,minmax(150px,1fr));gap:8px}
.sw{display:grid;grid-template-columns:36px 1fr;grid-template-rows:auto auto;column-gap:10px;background:var(--surface);border:1px solid var(--line);padding:8px;font-size:13px}
.sw .chip{grid-row:span 2;width:36px;height:36px;border:1px solid var(--line)}
.sw b{font:600 13px "IBM Plex Mono",monospace}
.sw code{border:0;background:none;padding:0;color:var(--dim)}
.themes{display:grid;grid-template-columns:repeat(auto-fill,minmax(130px,1fr));gap:8px}
.theme{border:2px solid;padding:10px}
.theme .stripe{display:grid;grid-template-columns:repeat(5,1fr);height:14px;margin-bottom:8px}
.theme b{display:block;font:600 15px "IBM Plex Mono",monospace}
.theme small{color:var(--dim);font-size:12px}
.lockups{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:8px}
.lockup{background:var(--void);border:1px solid var(--line);padding:24px 12px 12px;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:10px}
.lockup .m svg{width:72px;height:72px;display:block}
.lockup .word{font:600 16px/1 "IBM Plex Mono",monospace;letter-spacing:8px;color:var(--dim);margin-right:-8px}
.lockup.beside{flex-direction:row;flex-wrap:wrap}
.lockup.beside .m svg{width:34px;height:34px}
.lockup small{flex-basis:100%;text-align:center;color:var(--muted);font-size:12px;margin-top:8px}
.lockup pre{background:none;border:0;color:var(--dim);font-size:14px;padding:0}
.marks{display:grid;grid-template-columns:repeat(auto-fill,minmax(104px,1fr));gap:8px}
.mk{margin:0;background:var(--void);border:1px solid var(--line);padding:12px 8px 8px;text-align:center}
.mk svg{width:64px;height:64px;display:block;margin:0 auto 6px}
.mk.off{border:2px solid var(--accent)}
figcaption{font:13px "IBM Plex Mono",monospace;color:var(--dim)}
figcaption i{display:block;font-style:normal;color:var(--bright);font-size:11px}
.boot{background:var(--void);border:1px solid var(--line);padding:16px}
.bootgif{display:block;width:100%;max-width:640px;height:auto;margin:0 auto 16px;border:1px solid var(--line)}
.boot .frames{display:grid;grid-template-columns:repeat(6,minmax(0,1fr));gap:8px}
.boot figure{margin:0;text-align:center}
.boot .f{position:relative;aspect-ratio:1}
.boot .f svg{width:100%;height:100%;display:block}
.boot .split .top,.boot .split .bot{position:absolute;inset:0}
.boot .split .top{clip-path:inset(0 0 60% 0);transform:translateX(-7%)}
.boot .split .bot{clip-path:inset(43.3% 0 0 0);transform:translateX(5%)}
.boot .split .f::after{content:"";position:absolute;left:0;right:0;top:calc(41.7% - 1px);height:2px;background:var(--bright);opacity:.8}
.bootword{display:flex;justify-content:center;margin-top:12px}
.bootword svg{width:min(380px,100%);height:auto}
.wallpapers{display:grid;grid-template-columns:repeat(auto-fill,minmax(150px,1fr));gap:10px}
.wp{margin:0}
.wp .v{position:relative;aspect-ratio:16/10;overflow:hidden;border:1px solid var(--line);background:var(--void)}
.wp img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;display:block}
.wp figcaption{margin-top:6px}
.icons{display:grid;grid-template-columns:repeat(auto-fill,minmax(132px,1fr));gap:8px;margin-bottom:16px}
.ico{margin:0;background:var(--void);border:1px solid var(--line);padding:10px 6px 6px;text-align:center}
.ico>svg{display:block;margin:0 auto 6px}
.ico .sizes{display:flex;justify-content:center;align-items:flex-end;gap:6px;margin-bottom:4px}
.ico .sizes svg{display:block}
.ico figcaption{font:12px/1.3 "IBM Plex Mono",monospace;color:var(--dim);overflow-wrap:anywhere}
.ico-group{font:600 13px "IBM Plex Mono",monospace;letter-spacing:.12em;text-transform:uppercase;color:var(--muted);margin:16px 0 8px}
.cursors{display:grid;grid-template-columns:repeat(auto-fill,minmax(96px,1fr));gap:8px}
.cur{margin:0;background:var(--void);border:1px solid var(--line);padding:10px 6px 6px;text-align:center;position:relative}
.cur svg,.cur img{width:48px;height:48px;display:block;margin:0 auto 4px}
.cur:nth-child(3n+2){background:var(--fg)}
.cur:nth-child(3n+2) figcaption{color:var(--bg)}
.cur:nth-child(3n){background:var(--accent)}
.cur:nth-child(3n) figcaption{color:#fff}
footer{border-top:2px solid var(--accent);background:var(--void);color:var(--muted);font:13px "IBM Plex Mono",monospace;padding:20px max(5vw,16px)}
@media(max-width:900px){.layout{grid-template-columns:minmax(0,1fr);gap:24px}nav.toc{position:static;max-height:none}nav.toc .list{display:grid;grid-template-columns:repeat(auto-fill,minmax(180px,1fr))}nav.toc a.p{grid-column:1/-1}}
@media(max-width:640px){.top .in{grid-template-columns:minmax(0,1fr)}.top .mark svg{width:96px}.top .word{letter-spacing:.35em}.parts{grid-template-columns:minmax(0,1fr)}.lockups{grid-template-columns:minmax(0,1fr)}.boot .frames{grid-template-columns:repeat(3,minmax(0,1fr))}table{font-size:13px}th,td{padding:6px 5px}}
'''

JS = r'''
{
  // Mark the index entry for the section in view.
  const links = new Map([...document.querySelectorAll('nav.toc a[href^="#"]')].map(a => [a.getAttribute('href').slice(1), a]));
  const seen = new IntersectionObserver(es => {
    for (const e of es) if (e.isIntersecting) {
      for (const a of links.values()) a.classList.remove('on');
      links.get(e.target.id)?.classList.add('on');
    }
  }, { rootMargin: '0px 0px -70% 0px' });
  for (const id of links.keys()) { const h = document.getElementById(id); if (h) seen.observe(h); }
}
'''


def cursor_css(svg, hx, hy):
    data = svg.replace('#', '%23').replace('"', "'").replace('\n', '')
    data = data.replace('<svg ', '<svg width=\'32\' height=\'32\' ', 1) if "width='32'" not in data else data
    return f'cursor:url("data:image/svg+xml,{data}") {hx} {hy},auto'


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--out', default=path('docs', 'style-guide'), help='the site folder')
    ap.add_argument('--fragment', metavar='FILE',
                    help='also write the page without its doctype and <head> wrapper, for hosts that add their own')
    args = ap.parse_args()
    for gif in ('boot', 'cursor-wait', 'cursor-progress', 'live-spiral', 'live-vortex', 'live-descent', 'live-signal'):
        if not os.path.exists(path('docs', 'style-guide', 'media', gif + '.gif')):
            sys.exit(f'media/{gif}.gif is missing: run docs/make-style-guide-gifs.py first')

    cursors, cur_svgs = cursors_specimen()
    specimens = {
        'f1': palette_specimen(),
        'f2': themes_specimen(),
        'f6': marks_specimen(),
        'os1': boot_specimen(),
        'os4': wallpapers_specimen('wallpapers/'),
        'os9': cursors,
        'os10': icons_specimen(),
    }
    pal = tomllib.loads(read('theme', 'palette.toml'))
    strip = ''.join(f'<span style="background:{c}"></span>' for c in
                    [pal['bg'][k] for k in ('void', 'base', 'surface', 'raised', 'line')] +
                    [pal['red'][k] for k in ('deep', 'dim', 'mid', 'primary', 'bright')] +
                    [pal['fg'][k] for k in ('muted', 'secondary', 'primary')])
    css = CSS.replace('CURSOR_DEFAULT', cursor_css(cur_svgs['default'], 4, 2)).replace(
        'CURSOR_POINTER', cursor_css(cur_svgs['pointer'], 13, 2))
    origin = svg_inner(read('theme', 'brand', 'origin.svg'))

    def book(source, extra=lambda hid: None):
        """A book's (body, side index) from its Markdown, without the intro."""
        body, toc = markdown(read('docs', source), extra)
        body = body[body.index('<h1 class="part"'):]
        nav = []
        for level, hid, title in toc:
            if level == 1:
                nav.append(f'<a class="p" href="#{hid}">{html.escape(title)}</a>')
            else:
                m = re.match(r'((?:F|OS|A|T)\d+)\. (.*)', title)
                idt, name = (m.group(1), m.group(2)) if m else ('·', title)
                nav.append(f'<a href="#{hid}"><span class="id">{idt}</span>{html.escape(name)}</a>')
        return body, ''.join(nav)

    # The three books, one page each; the header's buttons go between them.
    books = [
        ('index.html', 'Style guide', 'style guide',
         'How Entropy_OS and its apps look and behave, for the people and the tools that build them. '
         'Every rule has an id to cite and the exact value where there is one.',
         'The Entropy_OS style guide: the colours, themes, shapes, type, marks and motion shared by the OS and its apps, then the rules for the boot splash, login, desktop, wallpapers, dock, step menu, cursors and terminal apps. Set in the OS\'s own red-and-black look with square corners, with live specimens of the palette, marks, wallpapers and cursors. A brand book and design-system reference.',
         book('style-guide.md', lambda hid: specimens.get(hid)),
         'Generated from docs/style-guide.md by docs/build-style-guide.py. Edit the Markdown, then run the script. IBM Plex is under the SIL Open Font License (fonts/LICENSE.txt).'),
        ('manual.html', 'Technical manual', 'technical manual',
         'How Entropy_OS is built, installed, changed, updated and repaired, what hardware it supports, '
         'and how to get the firmware and drivers it can\'t ship. Every section has an id to cite.',
         'The Entropy_OS technical manual: the NixOS flake and module, sessions and shell, the installer and disk layout, /etc/nixos and entropy.json, the entropy-system helper, updates and rollback, virtual memory and the Games folder, supported hardware, non-free firmware and drivers and how to get them, building the ISO and the tests.',
         book('manual.md'),
         'Generated from docs/manual.md by docs/build-style-guide.py. Edit the Markdown, then run the script.'),
        ('hardware.html', 'Hardware &amp; firmware', 'hardware &amp; firmware',
         'Empty for now. Supported hardware, firmware and drivers are in the technical manual, Part 3.',
         'Entropy_OS hardware and firmware: an empty book for now; the technical manual covers hardware, firmware and drivers.',
         ('<p class="empty">This book is empty for now. See the <a href="manual.html#part-3">technical manual, Part 3</a>.</p>', ''),
         'Generated by docs/build-style-guide.py.'),
    ]
    os.makedirs(args.out, exist_ok=True)
    for n, (fname, title, short, intro, search, (body, nav), foot) in enumerate(books):
        cur = ' class="on" aria-current="page"'
        buttons = ''.join(
            f'<a{cur if b[0] == fname else ""} href="{b[0]}"><span>BOOK {i + 1}</span>{b[1]}</a>'
            for i, b in enumerate(books))
        side = (f'<nav class="toc" aria-label="Sections"><div class="h">entropy · {short}</div><div class="list">{nav}</div></nav>'
                if nav else '<div></div>')
        page = f'''<title>Entropy_OS {title.replace("&amp;", "&").lower() if n else "style guide"}</title>
<meta name="claude:search" content="{html.escape(search)}">
<meta name="claude:viewport-fit-sides" content="cover">
<style>{css}</style>
<header class="top"><div class="in">
<div><div class="mark">{origin}</div><div class="word">ENTROPY_OS</div></div>
<div><h1>{title}</h1>
<p>{intro}</p>
<div class="parts">{buttons}</div>
</div></div>
<div class="strip">{strip}</div>
</header>
<div class="layout">
{side}
<main>{body}</main>
</div>
<footer>{foot}</footer>
<script>{JS}</script>
'''
        if args.fragment and fname == 'index.html':
            with open(args.fragment, 'w', encoding='utf-8') as f:
                f.write(page)
        page = ('<!doctype html>\n<html lang="en">\n<meta charset="utf-8">\n'
                '<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">\n' + page)
        with open(os.path.join(args.out, fname), 'w', encoding='utf-8') as f:
            f.write(page)
        print(f'{args.out}/{fname}: {len(page) // 1024} KB')
    # The wallpapers it shows; the fonts and GIFs already live in the folder.
    walls = os.path.join(args.out, 'wallpapers')
    os.makedirs(walls, exist_ok=True)
    for svg in os.listdir(path('theme', 'wallpapers')):
        if svg.endswith('.svg'):
            shutil.copyfile(path('theme', 'wallpapers', svg), os.path.join(walls, svg))


if __name__ == '__main__':
    main()
