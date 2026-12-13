# Paint over a spot in a sky (a stray bright blob) with the colours around
# it: every pixel inside the circle becomes a distance-weighted blend of the
# pixels on its rim, so the spot melts into its surroundings.
#   python3 tools/sky_patch.py src/galaxy_bg.bin CX CY RADIUS
import math, sys
W, H = 168, 112
path, cx, cy, r = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), float(sys.argv[4])
b = bytearray(open(path, "rb").read())
src = bytes(b)
rim = []
for y in range(H):
    for x in range(W):
        d = math.hypot(x - cx, y - cy)
        if r < d <= r + 1.5:
            rim.append((x, y))
for y in range(H):
    for x in range(W):
        d = math.hypot(x - cx, y - cy)
        if d > r:
            continue
        acc = [0.0, 0.0, 0.0]
        wsum = 0.0
        for (rx, ry) in rim:
            w = 1.0 / (math.hypot(x - rx, y - ry) ** 2 + 0.5)
            wsum += w
            for c in range(3):
                acc[c] += src[(ry * W + rx) * 3 + c] * w
        fill = [a / wsum for a in acc]
        # feather the outer edge into the original
        k = 1.0 if d < r - 1.5 else (r - d) / 1.5
        for c in range(3):
            b[(y * W + x) * 3 + c] = round(fill[c] * k + src[(y * W + x) * 3 + c] * (1 - k))
open(path, "wb").write(b)
print(path, f"patched a {r}-pixel spot at {cx},{cy}")
