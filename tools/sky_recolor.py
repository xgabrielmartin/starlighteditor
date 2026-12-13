# Make a sky from another sky's shapes in a single colour family: mirror it
# (optional) and paint it by brightness along a green ramp, from near-black
# through sea green to bright mint, with the highlights lifted so the band
# really glows. Used for Starlight 6 (from Starlight 4, mirrored).
#   python3 tools/sky_recolor.py SRC.bin DST.bin [--mirror]
import colorsys, sys
W, H = 168, 112
src, dst = sys.argv[1], sys.argv[2]
mirror = "--mirror" in sys.argv
b = open(src, "rb").read()
out = bytearray(len(b))
lum = lambda i: 0.2126 * b[i*3] + 0.7152 * b[i*3+1] + 0.0722 * b[i*3+2]
vals = sorted(lum(i) for i in range(W * H))
lo, hi = vals[len(vals) // 50], vals[-len(vals) // 200]
for y in range(H):
    for x in range(W):
        sx = W - 1 - x if mirror else x
        l = (lum(y * W + sx) - lo) / max(1.0, hi - lo)
        l = min(1.0, max(0.0, l)) ** 0.85            # lift the mids a little
        hue = (158 - 14 * l) / 360                   # sea green -> greener when bright
        sat = 0.78 - 0.45 * max(0.0, l - 0.6) / 0.4   # bright parts turn minty
        val = 0.03 + 0.97 * l ** 1.6
        r, g, bb = colorsys.hsv_to_rgb(hue, max(0.2, sat), val)
        i = (y * W + x) * 3
        out[i:i+3] = bytes([round(r * 255), round(g * 255), round(bb * 255)])
open(dst, "wb").write(out)
print(dst, "recoloured green", "(mirrored)" if mirror else "")
