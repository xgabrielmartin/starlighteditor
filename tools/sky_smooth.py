# Soften a sky: blur away the blotches so colours and brightness change in
# smooth sweeps (and so star density, which follows brightness, does too).
#   python3 tools/sky_smooth.py src/skies/galaxy10.bin [radius] [mix]
import sys
W, H = 168, 112
path = sys.argv[1]
radius = int(sys.argv[2]) if len(sys.argv) > 2 else 4
amount = float(sys.argv[3]) if len(sys.argv) > 3 else 0.85
b = bytearray(open(path, "rb").read())
def blur(ch, r):
    a = ch[:]
    for _ in range(3):  # three box passes ~ a gaussian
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
for c in range(3):
    ch = [float(b[i * 3 + c]) for i in range(W * H)]
    sm = blur(ch, radius)
    for i in range(W * H):
        b[i * 3 + c] = max(0, min(255, round(ch[i] * (1 - amount) + sm[i] * amount)))
open(path, "wb").write(b)
print(path, "smoothed, radius", radius, "mix", amount)
