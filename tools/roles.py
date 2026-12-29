"""The five role icons, drawn from scratch: white on nothing, 64 by 64, one below the other. Writes res/roles.bgra."""
from PIL import Image, ImageDraw
import sys

N, K = 64, 8


def draw(parts):
    a = Image.new("L", (N * K, N * K), 0)
    d = ImageDraw.Draw(a)
    for points, strength in parts:
        d.polygon([(x * N * K / 24, y * N * K / 24) for x, y in points], fill=int(255 * strength))
    return a.resize((N, N), Image.LANCZOS)


def turn(points):
    return [(24 - x, 24 - y) for x, y in points]


corner = [(3, 3), (20, 3), (16, 7), (7, 7), (7, 16), (3, 20)]
square = [(9.5, 9.5), (14.5, 9.5), (14.5, 14.5), (9.5, 14.5)]
faint = 0.38
half = lambda pts: [(24 - x, y) for x, y in pts]
blade = [(3, 6), (8, 10), (11, 15), (11, 21), (7, 17), (5.5, 12)]
wing = [(1.5, 7), (8.5, 7), (10.5, 10), (7.5, 13.5), (4.5, 10.5), (6, 10.5)]
icons = [
    [(turn(corner), faint), (square, faint), (corner, 1)],
    [(blade, 1), (half(blade), 1), ([(12, 2), (14.5, 7), (12, 13), (9.5, 7)], 1)],
    [([(3, 3), (13, 3), (9.5, 6.5), (6.5, 6.5), (6.5, 9.5), (3, 13)], faint), (turn([(3, 3), (13, 3), (9.5, 6.5), (6.5, 6.5), (6.5, 9.5), (3, 13)]), faint), ([(17, 3), (21, 3), (21, 7), (7, 21), (3, 21), (3, 17)], 1)],
    [(corner, faint), (square, faint), (turn(corner), 1)],
    [(wing, 1), (half(wing), 1), ([(9, 3), (15, 3), (13.5, 5.5), (10.5, 5.5)], 1), ([(12, 7.5), (13.6, 9), (15, 18), (12, 21.5), (9, 18), (10.4, 9)], 1)],
]
out = bytearray()
sheet = Image.new("RGB", (5 * 150, 150), (24, 28, 32))
for i, parts in enumerate(icons):
    a = draw(parts)
    for v in a.tobytes():
        out += bytes((v, v, v, v))
    white = Image.new("RGB", (N, N), "white")
    sheet.paste(white.resize((128, 128)), (i * 150 + 11, 11), a.resize((128, 128)))
    sheet.paste(white.resize((18, 18)), (i * 150 + 1, 131), a.resize((18, 18), Image.LANCZOS))
open("res/roles.bgra", "wb").write(out)
if len(sys.argv) > 1:
    sheet.save(sys.argv[1])
