"""Entropy_OS built-in wallpapers.

Writes the SVGs in this folder. Characters (the ASCII spirals, the name on
Signal) are Terminus glyph outlines, each defined once and placed with
<use>, so the files need no fonts to draw and stay small:

    TERMINUS=$(nix build --print-out-paths nixpkgs#terminus_font_ttf)/share/fonts/truetype \
    nix shell nixpkgs#python3Packages.fonttools -c python3 theme/wallpapers/generate.py

Colours are the Entropy palette (theme/palette.toml).
"""
import math, os, random, sys

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.ttLib import TTFont
W,H=1280,800
CX,CY=W/2,H/2
P=dict(void='#000000',base='#080404',surface='#0e0002',raised='#241214',line='#5a141e',text='#ece2e2',
       muted='#877070',bright='#ff4e4e',accent='#e11622',mid='#a8101b',dim='#7d0c12',deep='#3a0006')
def hexrgb(h): return tuple(int(h[i:i+2],16) for i in (1,3,5))
def mix(a,b,t):
    a,b=hexrgb(a),hexrgb(b); return '#%02x%02x%02x'%tuple(round(a[i]+(b[i]-a[i])*t) for i in range(3))
def svg(body, bg=P['void'], defs='', motion=''):
    # data-entropy-motion names the animation entropy-desktop plays on it
    # (spiral, descent or signal) when motion is on in Settings.
    live=f' data-entropy-motion="{motion}"' if motion else ''
    return (f'<svg xmlns="http://www.w3.org/2000/svg"{live} width="{W}" height="{H}" viewBox="0 0 {W} {H}" preserveAspectRatio="xMidYMid slice">'
            f'{"<defs>"+defs+"</defs>" if defs else ""}<rect width="{W}" height="{H}" fill="{bg}"/>{body}</svg>')
f=lambda v: f'{v:.1f}'.rstrip('0').rstrip('.')


class Glyphs:
    """Terminus outlines: each character used goes into <defs> once."""

    def __init__(self, path):
        self.font = TTFont(path)
        self.set = self.font.getGlyphSet()
        self.cmap = self.font.getBestCmap()
        self.upm = self.font['head'].unitsPerEm
        os2 = self.font['OS/2']
        self.cap = getattr(os2, 'sCapHeight', 0) or int(self.font['hhea'].ascent * 0.7)
        self.used = {}

    def advance(self, ch):
        return self.font['hmtx'][self.cmap[ord(ch)]][0]

    def use(self, ch, x, y, size, attrs='', rot=0.0, anchor='middle'):
        """`ch` at (x, y), `size` px tall, centred on y; `anchor` middle or start."""
        name = self.cmap.get(ord(ch))
        if name is None:
            return ''
        gid = self.used.setdefault(name, f'g{len(self.used)}')
        s = size / self.upm
        dx = -self.advance(ch) / 2 if anchor == 'middle' else 0
        rot_t = f' rotate({f(rot)})' if rot else ''
        return (f'<use href="#{gid}" {attrs} transform="translate({f(x)} {f(y)}){rot_t} scale({s:.4f} {-s:.4f}) '
                f'translate({f(dx)} {f(-self.cap / 2)})"/>')

    def line(self, text, cx, y, size, spacing, attrs=''):
        """A centred line of text with extra letter spacing (px)."""
        s = size / self.upm
        width = sum(self.advance(c) * s for c in text) + spacing * (len(text) - 1)
        x = cx - width / 2
        out = []
        for c in text:
            out.append(self.use(c, x, y, size, attrs, anchor='start'))
            x += self.advance(c) * s + spacing
        return ''.join(out)

    def defs(self):
        out = []
        for name, gid in self.used.items():
            pen = SVGPathPen(self.set)
            self.set[name].draw(pen)
            out.append(f'<path id="{gid}" d="{pen.getCommands()}"/>')
        self.used = {}
        return ''.join(out)

# 1. ASCII spiral: characters ride seven log-spiral arms down into a bright core.
def spiral(arms=6, b=0.36, seed=7):
    random.seed(seed)
    chars='#*+=-:;~01/\\|<>{}[]()%&$@?!^'
    out=[]
    rmax=math.hypot(W,H)/2+40
    # Faint scattered background characters. They (and the arms) fill the
    # whole circle the screen sweeps when the live wallpaper turns, not just
    # the frame, so no bare corners come round.
    n=0
    while n<500:
        x,y=random.uniform(CX-rmax,CX+rmax),random.uniform(CY-rmax,CY+rmax)
        if math.hypot(x-CX,y-CY)>rmax: continue
        n+=1
        out.append(G.use(random.choice(chars), x, y, random.choice([9,10,11,12]), f'fill="{P["deep"]}"'))
    for a in range(arms):
        off=a*2*math.pi/arms
        r=rmax
        while r>7:
            th=math.log(r/6)/b+off
            x,y=CX+r*math.cos(th),CY+r*math.sin(th)
            size=max(5,r*0.055)
            t=1-min(1,r/rmax)            # 0 outside, 1 at the core
            col=mix(P["dim"],P["bright"],t**1.2)
            op=0.6+0.4*t
            # tangent direction, so characters follow the arm
            ang=math.degrees(th)+90+math.degrees(math.atan(1/b))-90
            out.append(G.use(random.choice(chars), x, y, size, f'fill="{col}" fill-opacity="{op:.2f}"', rot=ang))
            # step inward by about one character's width along the arm
            ds=size*0.95
            dth=ds/(r*math.sqrt(1+b*b))
            r=r*math.exp(-b*dth)
    defs=G.defs()+(f'<radialGradient id="core" cx="50%" cy="50%" r="50%"><stop offset="0" stop-color="{P["bright"]}" stop-opacity="0.9"/>'
          f'<stop offset="0.25" stop-color="{P["accent"]}" stop-opacity="0.35"/><stop offset="1" stop-color="{P["accent"]}" stop-opacity="0"/></radialGradient>')
    body=(''.join(out)+f'<circle cx="{CX}" cy="{CY}" r="70" fill="url(#core)"/><circle cx="{CX}" cy="{CY}" r="3" fill="{P["text"]}"/>')
    return svg(body, defs=defs, motion='spiral')

# 2. Descent: concentric diamonds, each turned a little more, into a tunnel.
def descent():
    out=[]; s=1150.0; k=0
    while s>6:
        t=1-s/1150
        col=mix(P['deep'],P['bright'],t**1.6)
        sw=max(0.8,2.6*(1-t)+0.8)
        out.append(f'<rect x="{f(CX-s/2)}" y="{f(CY-s/2)}" width="{f(s)}" height="{f(s)}" fill="none" stroke="{col}" stroke-width="{f(sw)}" '
                   f'transform="rotate({f(45+k*4)} {CX} {CY})"/>')
        s*=0.88; k+=1
    out.append(f'<circle cx="{CX}" cy="{CY}" r="4" fill="{P["bright"]}"/>')
    return svg(''.join(out), bg=P['base'], motion='descent')

# 3. Entropy field: an ordered grid on the left that comes apart to the right.
def field():
    random.seed(3); out=[]
    step=32
    for gy in range(0,H+step,step):
        for gx in range(0,W+step,step):
            t=gx/W
            if random.random()<t**2*0.55: continue
            j=t**2.2*22
            x=gx+random.uniform(-j,j); y=gy+random.uniform(-j,j)
            s=6+random.uniform(-2,4)*t
            rot=random.uniform(-90,90)*t**1.5
            hot=random.random()<t**3*0.18
            col=P['accent'] if hot else mix(P['line'],P['dim'],t)
            op=1 if hot else 0.55+0.3*(1-t)
            out.append(f'<rect x="{f(x-s/2)}" y="{f(y-s/2)}" width="{f(s)}" height="{f(s)}" fill="{col}" fill-opacity="{op:.2f}" '
                       f'transform="rotate({f(rot)} {f(x)} {f(y)})"/>')
    return svg(''.join(out), bg=P['base'])

# 4. Glow grid: the first test wallpaper, cleaned up.
def glow():
    defs=(f'<radialGradient id="g" cx="0.36" cy="0.62" r="0.6"><stop offset="0" stop-color="{P["accent"]}" stop-opacity="0.85"/>'
          f'<stop offset="0.45" stop-color="{P["dim"]}" stop-opacity="0.45"/><stop offset="1" stop-color="{P["base"]}" stop-opacity="0"/></radialGradient>')
    lines=''.join(f'<line x1="{x}" y1="0" x2="{x}" y2="{H}"/>' for x in range(0,W+1,64))+''.join(f'<line x1="0" y1="{y}" x2="{W}" y2="{y}"/>' for y in range(0,H+1,64))
    return svg(f'<rect width="{W}" height="{H}" fill="url(#g)"/><g stroke="{P["accent"]}" stroke-opacity="0.18" stroke-width="1">{lines}</g>', bg=P['base'], defs=defs)

# 5. Lattice: the diamond mark, tiled small and quiet.
def lattice():
    out=[]; s=96
    for yi,y in enumerate(range(-s, H+s, s//2)):
        for x in range(-s, W+s, s):
            x2=x+(s//2 if yi%2 else 0)
            out.append(f'<path d="M{x2} {y-18} L{x2+18} {y} L{x2} {y+18} L{x2-18} {y} Z"/>')
    dots=[]
    for yi,y in enumerate(range(-s, H+s, s//2)):
        for x in range(-s, W+s, s):
            x2=x+(s//2 if yi%2 else 0)
            dots.append(f'<circle cx="{x2}" cy="{y}" r="2"/>')
    return svg(f'<g fill="none" stroke="{P["line"]}" stroke-width="1.5" stroke-opacity="0.8">{"".join(out)}</g><g fill="{P["dim"]}">{"".join(dots)}</g>', bg=P['base'])

# 6. Signal: one large mark, scanlines, and the name.
def signal():
    scan=''.join(f'<rect y="{y}" width="{W}" height="1"/>' for y in range(0,H,4))
    d=170
    mark=(f'<path d="M{CX} {CY-d-20} L{CX+d} {CY-20} L{CX} {CY+d-20} L{CX-d} {CY-20} Z" fill="none" stroke="{P["accent"]}" stroke-width="3"/>'
          f'<path d="M{CX} {CY-d+26} L{CX+d-46} {CY-20} L{CX} {CY+d-66} L{CX-d+46} {CY-20} Z" fill="none" stroke="{P["dim"]}" stroke-width="1.5"/>'
          f'<circle cx="{CX}" cy="{CY-20}" r="9" fill="{P["accent"]}"/>')
    name=G.line('ENTROPY_OS', CX, CY+d+50, 20, 8, f'fill="{P["muted"]}"')
    return svg(f'{mark}{name}<g fill="{P["surface"]}" fill-opacity="0.55">{scan}</g>', bg=P['base'], defs=G.defs(), motion='signal')

HERE=os.path.dirname(os.path.abspath(__file__))
TERMINUS=os.environ.get('TERMINUS')
if not TERMINUS:
    sys.exit('set TERMINUS to the folder holding TerminusTTF-Bold.ttf (see the top of this file)')
G=Glyphs(os.path.join(TERMINUS,'TerminusTTF-Bold.ttf'))
for name,fn in [('ascii-spiral',spiral),('ascii-vortex',lambda: spiral(arms=9, b=0.2, seed=11)),('descent',descent),
                ('entropy-field',field),('glow-grid',glow),('lattice',lattice),('signal',signal)]:
    out=os.path.join(HERE,name+'.svg')
    open(out,'w').write(fn())
    print(name, os.path.getsize(out)//1024,'KB')
