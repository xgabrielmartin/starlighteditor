# Warm glow for a sky: find the gold/amber parts of the photo, saturate them,
# and add a soft amber bloom around them so the glow reads like the
# wallpaper even after the sky is darkened for text. Used for Galaxy8 (gold).
#   python3 tools/sky_glow.py src/skies/galaxy8.bin [strength]
import colorsys, sys
W, H = 168, 112
path = sys.argv[1]
strength = float(sys.argv[2]) if len(sys.argv) > 2 else 1.0
b = bytearray(open(path, "rb").read())
px = [(b[i*3], b[i*3+1], b[i*3+2]) for i in range(W*H)]
warm = [0.0] * (W*H)
for i, (r, g, bl) in enumerate(px):
    h, s, v = colorsys.rgb_to_hsv(r/255, g/255, bl/255)
    hue = h * 360
    if 10 <= hue <= 65 and s > 0.15:
        warm[i] = v * min(1.0, (s - 0.15) / 0.35)
# Soft bloom: a few box blurs of the warm mask.
def blur(a, r):
    out = a[:]
    for _ in range(3):
        tmp = [0.0]*(W*H)
        for y in range(H):
            acc = 0.0; row = y*W
            win = [out[row + min(W-1, max(0, x))] for x in range(-r, r+1)]
            acc = sum(win)
            for x in range(W):
                tmp[row+x] = acc / (2*r+1)
                acc += out[row + min(W-1, x+r+1)] - out[row + max(0, x-r)]
        out2 = [0.0]*(W*H)
        for x in range(W):
            acc = sum(tmp[min(H-1, max(0, y))*W + x] for y in range(-r, r+1))
            for y in range(H):
                out2[y*W+x] = acc / (2*r+1)
                acc += tmp[min(H-1, y+r+1)*W + x] - tmp[max(0, y-r)*W + x]
        out = out2
    return out
glow = blur(warm, 5)
peak = max(glow) or 1.0
AMBER = (255, 168, 56)
for i, (r, g, bl) in enumerate(px):
    h, s, v = colorsys.rgb_to_hsv(r/255, g/255, bl/255)
    if warm[i] > 0:
        s = min(1.0, s * 1.35)
        v = min(1.0, v * (1.0 + 0.6 * warm[i] * strength))
    r2, g2, b2 = colorsys.hsv_to_rgb(h, s, v)
    k = 0.55 * strength * (max(0.0, glow[i]) / peak) ** 0.8
    out = [r2*255 + AMBER[0]*k, g2*255 + AMBER[1]*k, b2*255 + AMBER[2]*k*0.6]
    for c in range(3):
        b[i*3+c] = max(0, min(255, round(out[c])))
open(path, "wb").write(b)
print(path, "warm cells", sum(1 for w in warm if w > 0.1), "glow peak", round(peak, 3))
