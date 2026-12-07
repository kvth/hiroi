#!/usr/bin/env python3
"""Draws the page of manga for Hiroi's tests (core/src/test/resources/mokuro/snow/001.png): panels,
simple figures, speech bubbles with vertical text (one with its columns a character apart, as some
scans have them), a narration box, a sound effect and a sign with horizontal text. The drawing and
the text were made for the tests; the font is Noto Sans CJK JP (SIL Open Font License). Needs
Pillow with raqm, for vertical text.

Then mokuro (https://github.com/kha-white/mokuro) reads it into snow.mokuro beside it:
  mokuro core/src/test/resources/mokuro/snow --disable_confirmation=true --disable_html=true

Usage: scripts/make-test-manga.py
"""
import math
import random
from PIL import Image, ImageDraw, ImageFont

W, H = 1240, 1754
BOLD = "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc"
REGULAR = "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"
JP = 0  # Noto Sans CJK JP is the first face in the collection

img = Image.new("L", (W, H), 255)
d = ImageDraw.Draw(img)
random.seed(7)


def font(size, bold=True):
    return ImageFont.truetype(BOLD if bold else REGULAR, size, index=JP)


def columns(right, top, lines, size, pitch=1.45, bold=True):
    """Vertical text, columns from [right] leftwards, each starting at [top]. Returns the box."""
    f = font(size, bold)
    x = right - size
    bottom = top
    for line in lines:
        d.text((x, top), line, font=f, fill=0, direction="ttb", features=["vert"])
        box = d.textbbox((x, top), line, font=f, direction="ttb", features=["vert"])
        bottom = max(bottom, box[3])
        x -= int(size * pitch)
    return (x + int(size * pitch), top, right, bottom)


def column_size(lines, size, pitch=1.45, bold=True):
    f = font(size, bold)
    height = max(d.textbbox((0, 0), line, font=f, direction="ttb", features=["vert"])[3] for line in lines)
    width = size + int(size * pitch) * (len(lines) - 1)
    return width, height


def bubble(cx, cy, lines, size, tail=None, pitch=1.45, pad=(46, 52)):
    """An oval speech bubble around vertical text centred on (cx, cy), with a tail towards [tail]."""
    w, h = column_size(lines, size, pitch)
    rx = w / 2 + pad[0]
    ry = h / 2 + pad[1]
    if tail:
        a = math.atan2(tail[1] - cy, tail[0] - cx)
        p1 = (cx + rx * 0.8 * math.cos(a - 0.25), cy + ry * 0.8 * math.sin(a - 0.25))
        p2 = (cx + rx * 0.8 * math.cos(a + 0.25), cy + ry * 0.8 * math.sin(a + 0.25))
        d.polygon([p1, tail, p2], fill=255, outline=0, width=4)
    d.ellipse((cx - rx, cy - ry, cx + rx, cy + ry), fill=255, outline=0, width=4)
    if tail:
        # The tail's base inside the bubble
        d.polygon([(cx + rx * 0.75 * math.cos(a - 0.22), cy + ry * 0.75 * math.sin(a - 0.22)), tail,
                   (cx + rx * 0.75 * math.cos(a + 0.22), cy + ry * 0.75 * math.sin(a + 0.22))], fill=255)
        d.line([p1, tail, p2], fill=0, width=4)
    columns(int(cx + w / 2), int(cy - h / 2), lines, size, pitch)


def panel(box):
    d.rectangle(box, fill=255, outline=0, width=6)


def tone(box, step=9, r=2):
    """Screentone: a grid of dots"""
    for y in range(box[1], box[3], step):
        for x in range(box[0] + (y // step % 2) * step // 2, box[2], step):
            d.ellipse((x - r, y - r, x + r, y + r), fill=150)


def snow(box, n):
    for _ in range(n):
        x = random.randint(box[0] + 10, box[2] - 10)
        y = random.randint(box[1] + 10, box[3] - 10)
        r = random.randint(3, 7)
        d.ellipse((x - r, y - r, x + r, y + r), fill=255, outline=90, width=2)


def person(x, y, s, hair="short", eyes="open"):
    """A simple figure: head at (x, y), [s] its radius"""
    d.ellipse((x - s, y - s, x + s, y + s), fill=255, outline=0, width=5)
    if hair == "long":
        d.chord((x - s - 6, y - s - 8, x + s + 6, y + s * 0.4), 180, 360, fill=40)
        d.rectangle((x - s - 6, y - s * 0.1, x - s + 10, y + s * 1.3), fill=40)
        d.rectangle((x + s - 10, y - s * 0.1, x + s + 6, y + s * 1.3), fill=40)
    else:
        d.chord((x - s - 4, y - s - 6, x + s + 4, y + s * 0.2), 180, 360, fill=40)
    if eyes == "open":
        for ex in (x - s * 0.38, x + s * 0.38):
            d.ellipse((ex - 9, y - 4, ex + 9, y + 22), fill=0)
            d.ellipse((ex - 3, y + 1, ex + 3, y + 8), fill=255)
    else:
        for ex in (x - s * 0.38, x + s * 0.38):
            d.arc((ex - 14, y - 2, ex + 14, y + 18), 200, 340, fill=0, width=4)
    d.arc((x - 14, y + s * 0.45, x + 14, y + s * 0.7), 20, 160, fill=0, width=4)
    d.line((x, y + s, x, y + s * 2.6), fill=0, width=6)
    d.line((x - s, y + s * 1.6, x + s, y + s * 1.6), fill=0, width=6)


# Panels
margin, gutter = 60, 24
p1 = (margin, margin, W - margin, 560)
p2 = (W // 2 + gutter // 2, 560 + gutter, W - margin, 1140)
p3 = (margin, 560 + gutter, W // 2 - gutter // 2, 1140)
p4 = (margin, 1140 + gutter, W - margin, H - margin)
for p in (p1, p2, p3, p4):
    panel(p)

# 1: the town under snow, a narration box and a girl calling
for i in range(7):
    x0 = 120 + i * 150
    h = 150 + (i * 37) % 120
    d.rectangle((x0, 520 - h, x0 + 110, 520), fill=255, outline=0, width=4)
    d.polygon([(x0 - 10, 520 - h), (x0 + 55, 470 - h), (x0 + 120, 520 - h)], fill=200, outline=0)
    for wy in range(540 - h, 500, 46):
        d.rectangle((x0 + 20, wy, x0 + 45, wy + 22), outline=0, width=3)
snow(p1, 70)
nx0, ny0 = W - margin - 150, margin
d.rectangle((nx0, ny0, W - margin, ny0 + 330), fill=255, outline=0, width=4)
columns(W - margin - 22, ny0 + 24, ["その日の朝、", "町は一面の雪だった。"], 32, pitch=1.5, bold=False)
person(250, 230, 55, hair="long")
bubble(480, 250, ["ねえ、起きて！", "外が真っ白だよ！"], 38, tail=(320, 250))

# 2: the boy in bed, sleepy, and the window thrown open
d.rectangle((p2[0] + 40, 900, p2[2] - 40, 1110), fill=230, outline=0, width=4)
person(p2[0] + 150, 860, 50, eyes="closed")
bubble(p2[2] - 150, 760, ["うーん……", "あと五分だけ", "寝かせてくれ……"], 34, tail=(p2[0] + 210, 840))
d.text((p2[0] + 30, p2[1] + 20), "ガラッ", font=font(80), fill=0, direction="ttb", features=["vert"], stroke_width=3, stroke_fill=255)

# 3: the girl insists, screentone behind her
tone((p3[0] + 6, p3[1] + 6, p3[2] - 6, p3[3] - 6))
person(p3[0] + 140, 960, 55, hair="long")
bubble(p3[2] - 170, 790, ["早くしないと", "雪だるまを作る", "時間が", "なくなっちゃう！"], 33, tail=(p3[0] + 160, 900))
bubble(p3[0] + 110, 700, ["もう！"], 30, pad=(30, 36))

# 4: outside, a sign with horizontal text, two bubbles side by side
snow(p4, 60)
sx0, sy0 = margin + 90, 1260
d.rectangle((sx0, sy0, sx0 + 420, sy0 + 150), fill=255, outline=0, width=5)
d.line((sx0 + 60, sy0 + 150, sx0 + 60, H - margin - 40), fill=0, width=8)
d.line((sx0 + 360, sy0 + 150, sx0 + 360, H - margin - 40), fill=0, width=8)
d.text((sx0 + 30, sy0 + 22), "臨時休校のお知らせ", font=font(40), fill=0)
d.text((sx0 + 30, sy0 + 84), "雪のため本日は休みです", font=font(30, bold=False), fill=0)
person(820, 1420, 50)
person(1030, 1430, 55, hair="long")
bubble(710, 1300, ["わかったよ", "行けばいいんだろ"], 32, tail=(800, 1380), pitch=2.0)
bubble(1030, 1270, ["やった！"], 34, pad=(36, 44))

OUT = "core/src/test/resources/mokuro/snow/001.png"
img.save(OUT)
print("saved", OUT, img.size)
