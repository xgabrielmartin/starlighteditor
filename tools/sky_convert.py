import subprocess, struct, sys, os
src, out, png = sys.argv[1], sys.argv[2], sys.argv[3]
tmp = out + ".tmp.bmp"
def dims(p):
    o = subprocess.run(["sips","-g","pixelWidth","-g","pixelHeight",p],capture_output=True,text=True).stdout
    w = int(o.split("pixelWidth:")[1].split()[0]); h = int(o.split("pixelHeight:")[1].split()[0]); return w,h
w,h = dims(src)
# centre-crop to 3:2, the shape of Galaxy's sky (168 x 112)
if w*2 > h*3: cw, ch = h*3//2, h
else: cw, ch = w, w*2//3
subprocess.run(["sips","-s","format","bmp","--cropToHeightWidth",str(ch),str(cw),src,"--out",tmp],capture_output=True,check=True)
subprocess.run(["sips","-z","112","168",tmp],capture_output=True,check=True)
subprocess.run(["sips","-s","format","png",tmp,"--out",png],capture_output=True,check=True)
b = open(tmp,"rb").read(); os.remove(tmp)
off = struct.unpack_from("<I",b,10)[0]; W = struct.unpack_from("<i",b,18)[0]; H = struct.unpack_from("<i",b,22)[0]; bpp = struct.unpack_from("<H",b,28)[0]
assert (W,abs(H))==(168,112), (W,H)
bytespp = bpp//8; stride = (W*bytespp+3)//4*4
rows = []
for y in range(abs(H)):
    yy = (abs(H)-1-y) if H>0 else y
    r = b[off+yy*stride: off+yy*stride+W*bytespp]
    px = bytearray()
    for x in range(W):
        bb,g,rr = r[x*bytespp], r[x*bytespp+1], r[x*bytespp+2]
        px += bytes([rr,g,bb])
    rows.append(px)
open(out,"wb").write(b"".join(rows))
print(src, f"{w}x{h}", "bpp", bpp, "->", os.path.getsize(out))
