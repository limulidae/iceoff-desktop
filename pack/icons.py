"""Makes the icons Windows and the Mac want from assets/logo/iceoff.svg: pack/icons.py (needs rsvg-convert and Pillow)."""

import io
import pathlib
import subprocess

from PIL import Image

logo = pathlib.Path(__file__).parent.parent / "assets/logo"


def drawn(size):
    svg = (logo / "iceoff.svg").read_text()
    if size <= 32:
        # Where there are few dots, the mark needs more of them.
        svg = svg.replace("translate(5 5) scale(0.6875)", "translate(1.6 1.6) scale(0.9)")
    png = subprocess.run(["rsvg-convert", "-w", str(size), "-h", str(size)], input=svg.encode(), check=True, capture_output=True).stdout
    return Image.open(io.BytesIO(png)).convert("RGBA")


sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
drawn(256).save(logo / "iceoff.ico", sizes=[(s, s) for s in sizes], append_images=[drawn(s) for s in sizes[:-1]])

# A Mac's icons leave room around themselves for their shadow.
def on_a_mac(size):
    all = Image.new("RGBA", (size, size))
    own = round(size * 824 / 1024)
    all.paste(drawn(own), ((size - own) // 2,) * 2)
    return all


kinds = {"icp4": 16, "icp5": 32, "ic07": 128, "ic08": 256, "ic09": 512, "ic10": 1024, "ic11": 32, "ic12": 64, "ic13": 256, "ic14": 512}
parts = b""
for kind, size in kinds.items():
    png = io.BytesIO()
    on_a_mac(size).save(png, "PNG", optimize=True)
    parts += kind.encode() + (len(png.getvalue()) + 8).to_bytes(4, "big") + png.getvalue()
(logo / "iceoff.icns").write_bytes(b"icns" + (len(parts) + 8).to_bytes(4, "big") + parts)
