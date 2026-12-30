"""Gives Inter a name of its own, so that iceoff never draws with another version of it that a computer has: name.py FOLDER_WITH_INTER"""

import pathlib
import sys

from fontTools.ttLib import TTFont

here = pathlib.Path(__file__).parent
for style in ("Regular", "Italic", "Medium", "SemiBold", "SemiBoldItalic"):
    font = TTFont(pathlib.Path(sys.argv[1]) / f"Inter-{style}.ttf")
    names = font["name"]
    for n in list(names.names):
        if n.nameID in (1, 3, 4, 6, 16, 21, 25):
            names.setName(str(n).replace("Inter", "IceoffText" if n.nameID in (3, 6) else "Iceoff Text"), n.nameID, n.platformID, n.platEncID, n.langID)
        elif n.nameID == 7:
            names.removeNames(nameID=7)
    names.setName(f"{names.getDebugName(5)}; made from Inter", 5, 3, 1, 0x409)
    font.save(here / f"IceoffText-{style}.ttf")
