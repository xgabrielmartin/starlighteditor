How the Starlight 2-7 skies were made (macOS; needs `sips`). Each line of
skies.txt names a sky file in src/skies/ and the photo in images/ it comes from (the
photos aren't in this repo, so put your own in images/ to rerun these):

    python3 tools/sky_convert.py images/<photo> src/skies/<sky>.bin /tmp/<sky>.png
    python3 tools/sky_normalize.py src/skies/<sky>.bin
    # then the extra steps listed for it in skies.txt (scripts in tools/)

sky_convert.py centre-crops each photo to 3:2 and shrinks it to 168x112 raw RGB
(the galaxy's sky size); sky_normalize.py darkens it to the original galaxy's
level (median brightness about 28/255) with a gamma curve so stars and glow
survive. sky_glow.py adds an amber bloom, sky_fill.py fills dark dust lanes,
sky_smooth.py softens blotches, sky_reflect.py replaces a dark foreground with
a reflection of the sky.

History: these were first called Galaxy2-Galaxy10; 2, 3 and 4 were dropped and
the rest renamed Starlight 2-7 (1 Dec 2026). Saved settings with the old names
(galaxy, galaxy5..galaxy10, and the dropped ones) still load.
