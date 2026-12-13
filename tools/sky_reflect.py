# Replace a dark foreground (land, a black lake) with the sky reflected
# below the horizon, a little dimmer and softer, like still water, so the
# bottom matches the rest of the sky.
#   python3 tools/sky_reflect.py src/skies/galaxy5.bin HORIZON_ROW [dim]
import sys
W, H = 168, 112
path, horizon = sys.argv[1], int(sys.argv[2])
dim = float(sys.argv[3]) if len(sys.argv) > 3 else 0.75
b = bytearray(open(path, "rb").read())
src = bytes(b)
SEAM = 3
for y in range(horizon - SEAM, H):
    mirror = 2 * horizon - y - 1
    mirror = max(0, min(H - 1, mirror))
    for x in range(W):
        # the reflection wobbles a little sideways, like a water surface
        mx = max(0, min(W - 1, x + ((y * 7) % 3) - 1))
        for c in range(3):
            refl = src[(mirror * W + mx) * 3 + c] * dim
            if y < horizon:
                # blend the seam so there is no hard line at the horizon
                k = (y - (horizon - SEAM) + 1) / (SEAM + 1) * 0.5
                b[(y * W + x) * 3 + c] = round(src[(y * W + x) * 3 + c] * (1 - k) + refl * k)
            else:
                b[(y * W + x) * 3 + c] = max(0, min(255, round(refl)))
open(path, "wb").write(b)
print(path, "reflected below row", horizon)
