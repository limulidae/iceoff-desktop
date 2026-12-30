"""Takes the pictures out of a check's log: see.py LOG FOLDER"""

import base64
import pathlib
import re
import sys

log = re.sub(r"(?m)^\S+Z ", "", pathlib.Path(sys.argv[1]).read_text(encoding="utf-8-sig"))
folder = pathlib.Path(sys.argv[2])
folder.mkdir(parents=True, exist_ok=True)
for name, picture in re.findall(r"^PICTURE ([\w ]+)\r?\n([\w+/=\s]+?)^END", log, re.M):
    (folder / f"{name}.jpg").write_bytes(base64.b64decode(picture))
    print(folder / f"{name}.jpg")
