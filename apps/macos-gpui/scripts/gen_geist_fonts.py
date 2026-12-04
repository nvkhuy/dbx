#!/usr/bin/env python3
"""Build static Geist TTFs (400/500/600/700, latin+latin-ext) from V1 apps/desktop/public/fonts woff2.
Needs fontTools + brotli. Usage: gen_geist_fonts.py <v1-fonts-dir> <out-dir>"""
import sys
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools.merge import Merger
src, out = sys.argv[1], sys.argv[2]
names = {400: "Regular", 430: "Book", 480: "Text", 500: "Medium", 600: "SemiBold", 700: "Bold"}
for w, style in names.items():
    parts = []
    for sub in ["latin", "latin-ext"]:
        f = TTFont(f"{src}/geist-{sub}-wght-normal.woff2")
        inst = instantiateVariableFont(f, {"wght": w}, updateFontNames=False)
        inst.flavor = None
        p = f"{out}/_{sub}-{w}.ttf"; inst.save(p); parts.append(p)
    try:
        merged = Merger().merge(parts)
    except Exception as e:
        print("merge failed, using latin only:", e); merged = TTFont(parts[0])
    nm = merged["name"]
    for rec in list(nm.names):
        if rec.nameID in (1, 2, 4, 6, 16, 17):
            nm.removeNames(nameID=rec.nameID)
    fam = "Geist"
    nm.setName(fam, 1, 3, 1, 0x409); nm.setName(fam, 16, 3, 1, 0x409)
    nm.setName(style, 2, 3, 1, 0x409); nm.setName(style, 17, 3, 1, 0x409)
    nm.setName(f"{fam} {style}", 4, 3, 1, 0x409); nm.setName(f"{fam}-{style}", 6, 3, 1, 0x409)
    merged["OS/2"].usWeightClass = w
    if "fvar" in merged: del merged["fvar"]
    merged.save(f"{out}/Geist-{style}.ttf")
    print("wrote", style, len(merged.getGlyphOrder()), "glyphs")
