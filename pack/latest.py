"""Writes the list by which an iceoff that runs learns of a new one: pack/latest.py BUILD FOLDER [NOTES]

It names the files in the folder, how large they are and their checksums. NOTES is a JSON file with what is new, for people:
{"en": ["…"], "zh-TW": ["…"]}."""

import hashlib
import json
import pathlib
import re
import sys

FILES = {
    "windows-x64": "iceoff-windows-x64.exe",
    "windows-arm64": "iceoff-windows-arm64.exe",
    "mac": "iceoff-mac.dmg",
    "linux-x64": "iceoff-linux-x64.tar.gz",
    "linux-x64-deb": "iceoff-linux-x64.deb",
    "linux-arm64": "iceoff-linux-arm64.tar.gz",
    "linux-arm64-deb": "iceoff-linux-arm64.deb",
}

build, folder = int(sys.argv[1]), pathlib.Path(sys.argv[2])
notes = json.loads(pathlib.Path(sys.argv[3]).read_text("utf-8")) if len(sys.argv) > 3 else {}
version = re.search(r'\[workspace\.package\]\s+version = "(.+?)"', (pathlib.Path(__file__).parent.parent / "Cargo.toml").read_text("utf-8")).group(1)
files = {}
for kind, name in FILES.items():
    file = folder / name
    if file.exists():
        all = file.read_bytes()
        files[kind] = {"name": name, "size": len(all), "sha256": hashlib.sha256(all).hexdigest()}
assert files, f"nothing in {folder}"
made = {"build": build, "version": "" if version == "0.0.0" else version, "notes": notes, "files": files}
(folder / "latest.json").write_text(json.dumps(made, ensure_ascii=False, indent=1) + "\n", "utf-8")
print("\n".join(f"{f['name']}  {f['size'] / 1e6:.1f} MB" for f in files.values()))
