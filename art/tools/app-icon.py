#!/usr/bin/env python3
"""Builds the Android launcher icon and the site's maskable app icon from art/logo.png.

The drawing by BuffyHunter21 (CC BY 4.0) is kept as it is: it is scaled into the Android safe
zone, a plate in the same black outline is drawn under it, and a cream background goes behind.
Usage: python3 art/tools/app-icon.py art/logo.png <output folder>
"""
import sys
from PIL import Image, ImageDraw
src = Image.open(sys.argv[1]).convert('RGBA')
logo = src.crop(src.getchannel('A').getbbox())  # 1203 x 910
S = 4  # supersampling
size = 432 * S  # foreground canvas, 108 dp at 4x
BG = (255, 231, 194, 255)   # warm cream behind the syrnyk
PLATE = (250, 248, 243, 255)
INK = (0, 0, 0, 255)
# Safe zone: a 66 dp circle in the middle of 108 dp. The drawing stays inside ~62 dp.
safe = size * 62 / 108
w = safe * 0.92
scale = w / logo.width
lw, lh = int(logo.width * scale), int(logo.height * scale)
logo_s = logo.resize((lw, lh), Image.LANCZOS)
stroke = max(1, round(30 * scale))  # the logo's own line is about 30 px at its full size

def foreground():
    fg = Image.new('RGBA', (size, size), (0, 0, 0, 0))
    d = ImageDraw.Draw(fg)
    cx = size / 2
    # The plate: an ellipse in the logo's own black outline, under the syrnyk's bottom edge.
    total_h = lh * 1.06
    top = (size - total_h) / 2
    pw, ph = w * 1.02, lh * 0.42
    py = top + total_h - ph
    d.ellipse([cx - pw / 2, py, cx + pw / 2, py + ph], fill=PLATE, outline=INK, width=stroke)
    # An inner rim, a thinner line, as plates have.
    inset = pw * 0.12
    d.ellipse([cx - pw / 2 + inset, py + ph * 0.18, cx + pw / 2 - inset, py + ph * 0.82], outline=(214, 208, 196, 255), width=max(1, stroke // 2))
    fg.alpha_composite(logo_s, (int(cx - lw / 2), int(top)))
    return fg

fg = foreground()
out = sys.argv[2]
for name, px in [('mdpi', 108), ('hdpi', 162), ('xhdpi', 216), ('xxhdpi', 324), ('xxxhdpi', 432)]:
    fg.resize((px, px), Image.LANCZOS).save(f'{out}/fg-{name}.png', optimize=True)
    # Monochrome (themed icons, Android 13): the same shapes in one colour.
    mono = Image.new('RGBA', fg.size, (255, 255, 255, 0))
    mono.putalpha(fg.getchannel('A'))
    mono.resize((px, px), Image.LANCZOS).save(f'{out}/mono-{name}.png', optimize=True)
# Older Android: a full square icon with rounded corners and the same picture.
for name, px in [('mdpi', 48), ('hdpi', 72), ('xhdpi', 96), ('xxhdpi', 144), ('xxxhdpi', 192)]:
    big = Image.new('RGBA', (size, size), (0, 0, 0, 0))
    mask = Image.new('L', (size, size), 0)
    inset = size * 9 / 108  # the legacy icon is the visible 90 dp of the 108
    ImageDraw.Draw(mask).rounded_rectangle([inset, inset, size - inset, size - inset], radius=size * 0.16, fill=255)
    plate = Image.new('RGBA', (size, size), BG)
    big.paste(plate, (0, 0), mask)
    big.alpha_composite(fg)
    big = big.crop((int(inset), int(inset), int(size - inset), int(size - inset)))
    big.resize((px, px), Image.LANCZOS).save(f'{out}/legacy-{name}.png', optimize=True)
preview = Image.new('RGBA', (size, size), BG)
preview.alpha_composite(fg)
m = Image.new('L', (size, size), 0)
ImageDraw.Draw(m).ellipse([size * 21 / 108, size * 21 / 108, size * 87 / 108, size * 87 / 108], fill=255)
circle = Image.new('RGBA', (size, size), (40, 40, 40, 255)); circle.paste(preview, (0, 0), m)
circle.resize((432, 432), Image.LANCZOS).save(f'{out}/preview-circle.png')
preview.resize((432, 432), Image.LANCZOS).save(f'{out}/preview-full.png')
# The site as an installed app (PWA): a full square for «maskable», the same picture and margins.
for px in (192, 512):
    full = Image.new('RGBA', (size, size), BG)
    full.alpha_composite(fg)
    full.convert('RGB').resize((px, px), Image.LANCZOS).save(f'{out}/maskable-{px}.png', optimize=True)
