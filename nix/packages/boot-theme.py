"""Recolour NixOS's USB boot menu for Entropy_OS: colours only.

The layout, the NixOS logo and its placement stay as NixOS made them; the
light blue background turns black, the menu dark, the selection red, and the
logo's wordmark light (as on NixOS's own dark-background logo).

usage: boot-theme.py GRUB_THEME BIOS_SPLASH EFI_SPLASH OUT
"""

import os
import re
import shutil
import sys

from PIL import Image

VOID = (0x00, 0x00, 0x00)
BASE = (0x0B, 0x0A, 0x0A)
SURFACE = (0x11, 0x0E, 0x0F)
PATTERN = (0x1C, 0x12, 0x14)  # the splash's faint snowflakes
TEXT = (0xD8, 0xD0, 0xD0)
LABEL = (0xAA, 0x9F, 0xA1)
RED = (0xD4, 0x1F, 0x2F)
MID = (0x8A, 0x14, 0x20)
DEEP = (0x3B, 0x0A, 0x10)

hexc = lambda c: "#%02x%02x%02x" % c


def lerp(a, b, t):
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def lighten_dark(im):
    """Near-black, unsaturated pixels (the wordmark, icon strokes) turn light;
    light fills turn dark; colours (the blue snowflake) stay."""
    im = im.convert("RGBA")
    px = im.load()
    for y in range(im.size[1]):
        for x in range(im.size[0]):
            r, g, b, a = px[x, y]
            if not a or max(r, g, b) - min(r, g, b) > 40:
                continue
            l = (r + g + b) / 3 / 255  # 0 black … 1 white
            c = lerp(TEXT, BASE, l)
            px[x, y] = (*c, a)
    return im


def splash(src, dst):
    """The splash: the light background (with its faint snowflakes) turns
    black; the logo is re-drawn light on top, in place."""
    im = Image.open(src).convert("RGB")
    px = im.load()
    W, H = im.size
    bg = px[0, 0]
    bgl = sum(bg) / 3
    out = Image.new("RGB", im.size)
    op = out.load()
    for y in range(H):
        for x in range(W):
            r, g, b = px[x, y]
            sat = max(r, g, b) - min(r, g, b)
            l = (r + g + b) / 3
            if l > bgl - 30 and sat < 50:
                # background or pattern: how far it is from the background
                t = min(1.0, (bgl - l) / 12) if l < bgl else 0.0
                op[x, y] = lerp(VOID, PATTERN, max(0.0, t))
            elif sat < 40:
                # the wordmark, blended into the background at its edges
                t = max(0.0, min(1.0, (bgl - l) / bgl))
                op[x, y] = lerp(VOID, TEXT, t)
            else:
                # the snowflake: keep its colour, take the light blend out
                t = max(0.0, min(1.0, (bgl - l) / (bgl - 100)))
                op[x, y] = lerp(VOID, (r, g, b), min(1.0, 0.35 + t))
    out.save(dst)


def solid(path, colour):
    im = Image.open(path).convert("RGBA")
    Image.new("RGBA", im.size, (*colour, 255)).save(path)


def frame(path):
    """boot_menu_*: a 2px black edge round a white menu → red edge, dark menu."""
    im = Image.open(path).convert("RGBA")
    px = im.load()
    for y in range(im.size[1]):
        for x in range(im.size[0]):
            r, g, b, a = px[x, y]
            px[x, y] = (*(MID if r < 128 else BASE), a)
    im.save(path)


def main():
    theme, bios, efi, out = sys.argv[1:5]
    grub = os.path.join(out, "grub-theme")
    shutil.copytree(theme, grub)
    for root, _, files in os.walk(grub):
        os.chmod(root, 0o755)
        for f in files:
            os.chmod(os.path.join(root, f), 0o644)

    solid(os.path.join(grub, "background.png"), VOID)
    for f in os.listdir(grub):
        if f.startswith("boot_menu_"):
            frame(os.path.join(grub, f))
    solid(os.path.join(grub, "select_c.png"), DEEP)
    # A red bar on the left of the selected entry.
    Image.new("RGBA", (3, 36), (*RED, 255)).save(os.path.join(grub, "select_w.png"))
    solid(os.path.join(grub, "progress_bar_c.png"), SURFACE)
    solid(os.path.join(grub, "progress_highlight_c.png"), MID)
    lighten_dark(Image.open(os.path.join(grub, "logo.png"))).save(os.path.join(grub, "logo.png"))
    icons = os.path.join(grub, "icons")
    for f in os.listdir(icons):
        if f.endswith(".png"):
            p = os.path.join(icons, f)
            lighten_dark(Image.open(p)).save(p)

    txt = os.path.join(grub, "theme.txt")
    s = open(txt).read()
    for key, colour in [
        ("title-color", TEXT),
        ("message-color", TEXT),
        ("item_color", LABEL),
        ("selected_item_color", (0xFF, 0xFF, 0xFF)),
    ]:
        s, n = re.subn(r'(%s\s*=?\s*:?\s*)"#[0-9A-Fa-f]{6}"' % key, r'\1"%s"' % hexc(colour), s)
        assert n, key
    for key, colour in [("border_color", MID), ("bg_color", SURFACE), ("fg_color", MID)]:
        s, n = re.subn(r"(%s = )#[0-9A-Fa-f]{6}" % key, r"\g<1>%s" % hexc(colour), s)
        assert n, key
    s = s.replace("\tshow_text = true", '\tshow_text = true\n\ttext_color = "%s"' % hexc(TEXT))
    open(txt, "w").write(s)

    splash(bios, os.path.join(out, "bios-boot.png"))
    splash(efi, os.path.join(out, "efi-background.png"))


if __name__ == "__main__":
    main()
