# Fill dark lanes: wherever a patch is darker than the glow around it (the
# Milky Way's dust lanes, for example), lift it towards that surrounding
# colour so the band reads as one smooth glow.
#   python3 tools/sky_fill.py src/skies/galaxy7.bin [radius] [amount]
import sys
sys.path.insert(0, __import__("os").path.dirname(__file__))
W, H = 168, 112
path = sys.argv[1]
radius = int(sys.argv[2]) if len(sys.argv) > 2 else 8
amount = float(sys.argv[3]) if len(sys.argv) > 3 else 0.9
b = bytearray(open(path, "rb").read())
def blur(ch, r):
    a = ch[:]
    for _ in range(3):
        t = [0.0] * (W * H)
        for y in range(H):
            row = y * W
            acc = sum(a[row + min(W - 1, max(0, x))] for x in range(-r, r + 1))
            for x in range(W):
                t[row + x] = acc / (2 * r + 1)
                acc += a[row + min(W - 1, x + r + 1)] - a[row + max(0, x - r)]
        o = [0.0] * (W * H)
        for x in range(W):
            acc = sum(t[min(H - 1, max(0, y)) * W + x] for y in range(-r, r + 1))
            for y in range(H):
                o[y * W + x] = acc / (2 * r + 1)
                acc += t[min(H - 1, y + r + 1) * W + x] - t[max(0, y - r) * W + x]
        a = o
    return a
chans = [[float(b[i * 3 + c]) for i in range(W * H)] for c in range(3)]
around = [blur(ch, radius) for ch in chans]
lum = lambda r, g, bb: 0.2126 * r + 0.7152 * g + 0.0722 * bb
for i in range(W * H):
    l = lum(chans[0][i], chans[1][i], chans[2][i])
    la = lum(around[0][i], around[1][i], around[2][i])
    if la > 1 and l < la:
        k = amount * min(1.0, (la - l) / la * 1.5)
        for c in range(3):
            chans[c][i] = chans[c][i] * (1 - k) + around[c][i] * k
for i in range(W * H):
    for c in range(3):
        b[i * 3 + c] = max(0, min(255, round(chans[c][i])))
open(path, "wb").write(b)
print(path, "dark lanes filled, radius", radius, "amount", amount)
