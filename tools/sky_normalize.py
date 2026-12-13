# Darken each sky like Galaxy's own photo (median brightness ~28 of 255),
# with a gamma curve so stars and highlights survive.
import math, sys
TARGET = 28.0
for p in sys.argv[1:]:
    b = bytearray(open(p, "rb").read()); n = len(b) // 3
    lum = [0.2126*b[i*3] + 0.7152*b[i*3+1] + 0.0722*b[i*3+2] for i in range(n)]
    med = sorted(lum)[n // 2]
    g = 1.0 if med <= TARGET else math.log(TARGET/255) / math.log(med/255)
    for i in range(n):
        l = lum[i]
        if l <= 0: continue
        f = (255 * (l/255) ** g) / l
        for c in range(3):
            b[i*3+c] = max(0, min(255, round(b[i*3+c] * f)))
    open(p, "wb").write(b)
    print(p, "median", round(med,1), "gamma", round(g,2))
