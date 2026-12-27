"""Draws res/ambush.ico, res/ambush.png and res/logo.bgra: a cartoon bush. Needs Pillow."""
import os
from PIL import Image, ImageDraw

S, INK = 2048, "#12301f"
# Where a blade stands, where it reaches up to, its tip, its width, colours. Back to front.
BLADES = [
    ((820, 1760), (720, 560), (330, 330), 330, "#2b8a4b", "#339a56"), ((1228, 1760), (1328, 560), (1718, 330), 330, "#2b8a4b", "#339a56"),
    ((1024, 1760), (1010, 700), (1100, 110), 380, "#3fae62", "#52c274"),
    ((720, 1770), (520, 900), (90, 860), 330, "#3fae62", "#52c274"), ((1328, 1770), (1528, 900), (1958, 860), 330, "#3fae62", "#52c274"),
    ((830, 1790), (800, 1000), (560, 700), 360, "#58cc7a", "#7fe39a"), ((1218, 1790), (1248, 1000), (1488, 700), 360, "#58cc7a", "#7fe39a"),
    ((1024, 1810), (1030, 1200), (990, 860), 370, "#74dc90", "#a2f0b4"),
]

def blade(a, b, c, w, n=160):
    left, mid, right = [], [], []
    for i in range(n + 1):
        t = i / n
        x, y = ((1 - t) ** 2 * a[k] + 2 * t * (1 - t) * b[k] + t * t * c[k] for k in (0, 1))
        dx, dy = (2 * (1 - t) * (b[k] - a[k]) + 2 * t * (c[k] - b[k]) for k in (0, 1))
        l = max((dx * dx + dy * dy) ** 0.5, 1)
        h = w / 2 * (0.8 + 1.0 * t) * (1 - t) ** 0.8
        left.append((x + dy / l * h, y - dx / l * h)); mid.append((x, y)); right.append((x - dy / l * h, y + dx / l * h))
    return left, mid, right
def bush(ink):
    im = Image.new("RGBA", (S, S)); d = ImageDraw.Draw(im)
    for a, b, c, w, col, light in BLADES:
        l, m, r = blade(a, b, c, w)
        edge = l + r[::-1]
        for (x, y), (u, v) in zip(edge, edge[1:] + edge[:1]):
            for k in range(8):
                p, q = x + (u - x) * k / 8, y + (v - y) * k / 8
                d.ellipse([p - ink, q - ink, p + ink, q + ink], fill=INK)
        d.polygon(edge, fill=col)
        d.polygon(l + m[::-1], fill=light)
    return im

res = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "res")
big, small = bush(34), bush(46)
big.resize((512, 512), Image.LANCZOS).save(os.path.join(res, "ambush.png"))
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
frames = [(small if s <= 32 else big).resize((s, s), Image.LANCZOS) for s in sizes]
frames[-1].save(os.path.join(res, "ambush.ico"), append_images=frames[:-1], sizes=[(s, s) for s in sizes])
# For the title bar: 96 x 96, blue first, colours multiplied by their opacity.
px = big.resize((96, 96), Image.LANCZOS).convert("RGBA").tobytes()
out = bytearray()
for i in range(0, len(px), 4):
    r, g, b, a = px[i:i + 4]
    out += bytes([b * a // 255, g * a // 255, r * a // 255, a])
open(os.path.join(res, "logo.bgra"), "wb").write(out)
