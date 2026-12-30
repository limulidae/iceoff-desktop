#!/bin/bash
# Installs iceoff on a Linux, updates it while it runs, has an update fail, and removes it again: with the mouse and the keys, as a person
# would. linux.sh ONE TWO, two folders with one build each. Needs Xvfb, xfwm4, xdotool, ffmpeg and a polkit that lets it install.
one=$(realpath "$1") two=$(realpath "$2")
work=$(mktemp -d) failed=0
export DISPLAY=:77 ICEOFF_LANG=zh-TW
Xvfb :77 -screen 0 1400x900x24 > /dev/null 2>&1 &
sleep 1
dbus-launch --exit-with-x11 xfwm4 --compositor=on --vblank=off > /dev/null 2>&1 &
sleep 2
papers=$(xdg-user-dir DOCUMENTS 2> /dev/null || echo "$HOME/Documents")/iceoff
data=$HOME/.local/share
place=$data/iceoff/program/iceoff

check() { if eval "$2"; then echo "ok      $1"; else echo "FAILED  $1"; failed=$((failed + 1)); fi; }
picture() { ffmpeg -loglevel error -y -f x11grab -video_size 1400x900 -i :77 -frames:v 1 "$work/$1.jpg" < /dev/null; echo "PICTURE $1"; base64 -w 3000 "$work/$1.jpg"; echo "END"; }
many() { pgrep -x iceoff | wc -l; }
# The newest window, once it is there: left, top, width, height.
window() {
  for _ in $(seq 60); do
    id=$(xdotool search --onlyvisible --name iceoff 2> /dev/null | tail -1)
    if [ -n "$id" ]; then sleep 3; eval "$(xdotool getwindowgeometry --shell "$id")"; echo "$X $Y $WIDTH $HEIGHT"; return; fi
    sleep .5
  done
  echo "0 0 0 0"; echo "There is no window." >&2
}
press() {
  local l t w h x y
  read -r l t w h <<< "$1"
  x=$2 y=$3
  [ "$x" -lt 0 ] && x=$((w + x)); [ "$y" -lt 0 ] && y=$((h + y))
  xdotool mousemove $((l + x)) $((t + y)) sleep .15 click 1
}
leave() { pkill -x iceoff; sleep 1; }
mkdir -p "$papers"
cp .github/look/contract.iceoff "$papers/contract.iceoff"
number() { python3 -c "import json,sys; print(json.load(open(sys.argv[1]))['build'])" "$1/latest.json"; }
first=$(number "$one") second=$(number "$two")
mkdir -p give/broken/iceoff give/cut "$work/load"
cp "$two"/iceoff-linux-x64.* give/cut/ && python3 pack/latest.py $((second + 5)) give/cut > /dev/null && truncate -s 9000000 give/cut/iceoff-linux-x64.*
printf '#!/bin/sh\nexit 3\n' > give/broken/iceoff/iceoff && chmod +x give/broken/iceoff/iceoff
tar -C give/broken -czf give/broken/iceoff-linux-x64.tar.gz iceoff && python3 pack/latest.py $((second + 5)) give/broken > /dev/null
cp -r "$two" give/new
python3 pack/try/serve.py give 8123 2> /dev/null &
serve=$!
from() { export ICEOFF_FROM=http://127.0.0.1:8123/$1/; }

echo "--- What was downloaded is opened"
tar -xzf "$one/iceoff-linux-x64.tar.gz" -C "$work/load"
from none
"$work/load/iceoff/iceoff" & w=$(window)
picture install
press "$w" 220 -98; sleep 4
picture installed
check "it is in its place" '[ "$(cat "$data/iceoff/program/build")" = "$first" ]'
check "it is among the applications" 'desktop-file-validate "$data/applications/ai.iceoff.iceoff.desktop"'
check "its documents are known" 'gio info -a standard::content-type "$papers/contract.iceoff" | grep -q application/x-iceoff'
press "$w" 220 -98; sleep 6
picture opened
check "only the one in its place runs" '[ "$(many)" = 1 ]'
gtk-launch ai.iceoff.iceoff "$papers/contract.iceoff"; sleep 3
check "still one iceoff" '[ "$(many)" = 1 ]'
leave

echo "--- One that is not whole"
from cut; "$place" "$papers/contract.iceoff" & w=$(window); sleep 5
press "$w" -346 35; sleep 1
picture what-is-new
press "$w" -220 146; sleep 5
picture not-whole
check "it stays as it was" '[ "$(cat "$data/iceoff/program/build")" = "$first" ] && [ "$(many)" = 1 ]'
leave

echo "--- One that does not start"
from broken; "$place" "$papers/contract.iceoff" & w=$(window); sleep 5
press "$w" 500 400; xdotool key End; xdotool type " kept-1"
press "$w" -346 35; sleep 1; press "$w" -220 146; sleep 5
picture does-not-start
check "the old one is back" 'cmp -s "$place" "$work/load/iceoff/iceoff"'
check "what was typed is there" 'grep -q kept-1 "$papers/contract.iceoff"'
leave

echo "--- A good one"
from new; "$place" "$papers/contract.iceoff" & w=$(window); sleep 5
press "$w" 500 400; xdotool key End; xdotool type " kept-3"
press "$w" -346 35; sleep 1; picture notes; press "$w" -220 201; sleep 12
picture changed
check "the new one runs, and only that" '[ "$(many)" = 1 ]'
check "it is the new one" '[ "$(cat "$data/iceoff/program/build")" = "$second" ] && ! cmp -s "$place" "$work/load/iceoff/iceoff"'
check "what was typed is there" 'grep -q kept-3 "$papers/contract.iceoff"'
check "nothing is left lying about" '[ "$(ls "$data/iceoff/program" | wc -l)" = 2 ] && [ ! -e "$data/iceoff/new" ]'
leave

echo "--- It is removed"
from none; "$place" --remove & w=$(window)
picture remove
press "$w" 220 -98; sleep 3; press "$w" 220 -98; sleep 2
check "it is gone" '[ ! -e "$data/iceoff/program" ] && [ ! -e "$data/applications/ai.iceoff.iceoff.desktop" ]'
check "the documents are there" '[ -e "$papers/contract.iceoff" ]'

echo "--- As a package"
sudo apt-get install -y "$one/iceoff-linux-x64.deb" > /dev/null
check "it is installed" 'command -v iceoff'
from new; iceoff "$papers/contract.iceoff" & w=$(window); sleep 5
press "$w" 500 400; xdotool key End; xdotool type " kept-5"
press "$w" -346 35; sleep 1; press "$w" -220 201; sleep 40
picture package-changed
check "the new package is there" 'dpkg-query -W iceoff | grep -q "+$second$"'
check "the new one runs, and only that" '[ "$(many)" = 1 ] && cmp -s "/proc/$(pgrep -x iceoff)/exe" "$(readlink -f "$(command -v iceoff)")"'
check "what was typed is there" 'grep -q kept-5 "$papers/contract.iceoff"'
leave
sudo apt-get remove -y iceoff > /dev/null
check "it is gone" '! command -v iceoff'

echo "--- What iceoff wrote down"
cat "$data/iceoff/install.log"
kill $serve
if [ $failed != 0 ]; then echo "$failed FAILED"; exit 1; fi
echo "All of it works."
