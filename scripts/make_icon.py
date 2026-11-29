"""Generate the AnyHDR app icon (macOS iconset + Windows .ico) with Pillow.

Design: a rounded square on a deep night-blue gradient with a sun split down
the middle. The left half is dull (SDR), the right half glows (HDR), echoing
the before/after split. Run: python3 scripts/make_icon.py
"""
import math
import os
from PIL import Image, ImageDraw, ImageFilter, ImageChops

S = 1024 * 2  # supersample
OUT = os.path.join(os.path.dirname(__file__), "..", "assets", "icon")


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(len(a)))


def rounded_mask(size, inset, radius):
    m = Image.new("L", (size, size), 0)
    ImageDraw.Draw(m).rounded_rectangle([inset, inset, size - inset, size - inset], radius, fill=255)
    return m


def icon():
    inset = int(S * 0.098)  # macOS grid: 824/1024 body
    body = S - 2 * inset
    # Background gradient (top-left night blue to bottom-right violet).
    bg = Image.new("RGB", (S, S))
    px = bg.load()
    c0, c1 = (12, 18, 46), (58, 28, 104)
    for y in range(S):
        for x in range(0, S, 4):
            t = min(max((x + y) / (2 * S), 0), 1)
            col = lerp(c0, c1, t)
            for k in range(4):
                if x + k < S:
                    px[x + k, y] = col
    img = bg.convert("RGBA")

    cx, cy, r = S // 2, int(S * 0.5), int(body * 0.26)

    # Glow on the HDR half.
    glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse([cx - r * 1.9, cy - r * 1.9, cx + r * 1.9, cy + r * 1.9], fill=(255, 170, 60, 150))
    glow = glow.filter(ImageFilter.GaussianBlur(S * 0.06))
    half = Image.new("L", (S, S), 0)
    ImageDraw.Draw(half).rectangle([cx, 0, S, S], fill=255)
    glow.putalpha(ImageChops.multiply(glow.getchannel("A"), half))
    img = Image.alpha_composite(img, glow)

    # Rays.
    rays = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    rd = ImageDraw.Draw(rays)
    for i in range(12):
        a = math.pi * 2 * i / 12 + math.pi / 12
        r0, r1 = r * 1.28, r * 1.62
        w = int(S * 0.018)
        p0 = (cx + math.cos(a) * r0, cy + math.sin(a) * r0)
        p1 = (cx + math.cos(a) * r1, cy + math.sin(a) * r1)
        right = math.cos(a) > 0
        col = (255, 214, 120, 255) if right else (120, 132, 160, 255)
        rd.line([p0, p1], fill=col, width=w)
        for p in (p0, p1):
            rd.ellipse([p[0] - w / 2, p[1] - w / 2, p[0] + w / 2, p[1] + w / 2], fill=col)
    img = Image.alpha_composite(img, rays)

    # Sun disc: left dull, right bright with a vertical gradient.
    disc = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    dd = ImageDraw.Draw(disc)
    for y in range(cy - r, cy + r + 1):
        dy = y - cy
        hw = int(math.sqrt(max(r * r - dy * dy, 0)))
        t = (y - (cy - r)) / (2 * r)
        bright = lerp((255, 244, 190), (255, 150, 40), t)
        dull = lerp((150, 160, 182), (96, 104, 128), t)
        dd.line([(cx - hw, y), (cx - 1, y)], fill=dull + (255,))
        dd.line([(cx, y), (cx + hw, y)], fill=bright + (255,))
    img = Image.alpha_composite(img, disc)

    # Divider line (the A/B split).
    line = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    lw = int(S * 0.012)
    ImageDraw.Draw(line).rounded_rectangle(
        [cx - lw // 2, cy - r * 1.75, cx + lw // 2, cy + r * 1.75], lw // 2, fill=(255, 255, 255, 235)
    )
    img = Image.alpha_composite(img, line)

    # Mask to the rounded square and add a subtle drop shadow (macOS style).
    mask = rounded_mask(S, inset, int(body * 0.225))
    body_img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    body_img.paste(img, (0, 0), mask)
    shadow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    shadow.putalpha(mask.filter(ImageFilter.GaussianBlur(S * 0.012)).point(lambda v: int(v * 0.45)))
    shadow = ImageChops.offset(shadow, 0, int(S * 0.008))
    out = Image.alpha_composite(shadow, body_img)
    return out.resize((1024, 1024), Image.LANCZOS)


def main():
    os.makedirs(OUT, exist_ok=True)
    master = icon()
    master.save(os.path.join(OUT, "AnyHDR-1024.png"))
    iconset = os.path.join(OUT, "AppIcon.iconset")
    os.makedirs(iconset, exist_ok=True)
    for base in (16, 32, 128, 256, 512):
        master.resize((base, base), Image.LANCZOS).save(os.path.join(iconset, f"icon_{base}x{base}.png"))
        master.resize((base * 2, base * 2), Image.LANCZOS).save(os.path.join(iconset, f"icon_{base}x{base}@2x.png"))
    master.save(os.path.join(OUT, "AnyHDR.ico"), sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
    print("icon written to", os.path.abspath(OUT))


if __name__ == "__main__":
    main()
