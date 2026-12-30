#!/bin/bash
# Installs iceoff on a real Mac, updates it while it runs, has an update fail, and throws it away again: with the mouse and the keys, as a
# person would. mac.sh ONE TWO, two folders with one build each. Pictures go into the log, for .github/look/see.py to take out.
one=$(realpath "$1") two=$(realpath "$2")
work=$(mktemp -d) failed=0
place=/Applications/iceoff.app
papers=$HOME/Documents/iceoff
log="$HOME/Library/Application Support/iceoff/install.log"
launchctl setenv ICEOFF_LANG zh-TW
export ICEOFF_LANG=zh-TW

cat > "$work/press.swift" <<'EOF'
import CoreGraphics
import Foundation
let a = CommandLine.arguments
let at = CGPoint(x: Double(a[1])!, y: Double(a[2])!)
for kind in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
  CGEvent(mouseEventSource: nil, mouseType: kind, mouseCursorPosition: at, mouseButton: .left)!.post(tap: .cghidEventTap)
  usleep(90_000)
}
EOF
swiftc -O -o "$work/press" "$work/press.swift"

check() { if eval "$2"; then echo "ok      $1"; else echo "FAILED  $1"; failed=$((failed + 1)); fi; }
picture() {
  screencapture -x "$work/$1.png"
  sips -s format jpeg -s formatOptions 82 "$work/$1.png" --out "$work/$1.jpg" > /dev/null
  echo "PICTURE $1"; base64 -b 3000 -i "$work/$1.jpg"; echo "END"
}
all() { pgrep -x iceoff; }
many() { all | wc -l | tr -d ' '; }
# The window of an iceoff that runs from there, once it is there: left, top, width, height.
window() {
  for _ in $(seq 60); do
    pid=$(pgrep -f "^$1/Contents/MacOS/iceoff" | tail -1)
    if [ -n "$pid" ]; then
      frame=$(osascript -e "tell application \"System Events\" to tell (first process whose unix id is $pid) to get {position, size} of window 1" 2> /dev/null | tr -d ' ')
      if [ -n "$frame" ]; then sleep 2; echo "$frame" | tr ',' ' '; return; fi
    fi
    sleep .5
  done
  echo "0 0 0 0"; echo "No window of $1" >&2
}
# Counted from the right where x is less than nothing, and from the bottom where y is.
press() {
  local l t w h x y
  read -r l t w h <<< "$1"
  x=$2 y=$3
  [ "$x" -lt 0 ] && x=$((w + x)); [ "$y" -lt 0 ] && y=$((h + y))
  "$work/press" $((l + x)) $((t + y))
}
type() { osascript -e "tell application \"System Events\" to keystroke \"$1\""; }
key() { osascript -e "tell application \"System Events\" to key code $1"; }
build() { plutil -extract CFBundleVersion raw -o - "$place/Contents/Info.plist" 2> /dev/null; }
leave() { all | xargs kill 2> /dev/null; sleep 1.5; }
mkdir -p "$papers"
cp .github/look/contract.iceoff "$papers/contract.iceoff"
first=$(python3 -c "import json,sys; print(json.load(open(sys.argv[1]))['build'])" "$one/latest.json")
second=$(python3 -c "import json,sys; print(json.load(open(sys.argv[1]))['build'])" "$two/latest.json")

echo "--- What was downloaded is opened"
hdiutil attach -nobrowse "$one/iceoff-mac.dmg"
open /Volumes/iceoff
sleep 3
picture disk
open /Volumes/iceoff/iceoff.app
w=$(window /Volumes/iceoff/iceoff.app); echo "window: $w"
picture install
check "nothing is installed before anybody says so" '[ ! -e $place ]'
press "$w" 220 -88
sleep 6
picture installed
check "it is in Applications" '[ "$(build)" = "$first" ]'
check "it is whole" 'codesign --verify --deep --strict $place'
press "$w" 220 -88
w=$(window $place); echo "window: $w"
picture opened
check "only the one in its place runs" '[ "$(many)" = 1 ]'
hdiutil detach /Volumes/iceoff || hdiutil detach -force /Volumes/iceoff

echo "--- A document is opened from its folder while iceoff runs"
cp .github/look/report.iceoff "$papers/報告.iceoff"
open "$papers/報告.iceoff"
sleep 5
picture second-document
check "still one iceoff" '[ "$(many)" = 1 ]'
leave
open "$papers/報告.iceoff"
sleep 6
picture opened-by-document
check "a document starts it" '[ "$(many)" = 1 ]'
leave

echo "--- There is a new one"
mkdir -p give/broken give/cut
cp "$two/iceoff-mac.dmg" give/cut/ && python3 pack/latest.py $((second + 5)) give/cut && truncate -s 9000000 give/cut/iceoff-mac.dmg
# The same, but the program in it ends at once.
mkdir -p "$work/bad" && hdiutil attach -nobrowse -mountpoint "$work/bad" "$two/iceoff-mac.dmg" > /dev/null
mkdir "$work/badly" && ditto "$work/bad/iceoff.app" "$work/badly/iceoff.app" && hdiutil detach "$work/bad" > /dev/null
printf 'int main(void) { return 3; }' > "$work/three.c" && cc -o "$work/badly/iceoff.app/Contents/MacOS/iceoff" "$work/three.c"
codesign --force --sign - "$work/badly/iceoff.app"
hdiutil create -volname iceoff -srcfolder "$work/badly" -fs HFS+ -format UDZO -ov give/broken/iceoff-mac.dmg > /dev/null
python3 pack/latest.py $((second + 5)) give/broken
cp -R "$two" give/new
python3 pack/try/serve.py give 8123 2> /dev/null &
serve=$!
with() {
  launchctl setenv ICEOFF_FROM "http://127.0.0.1:8123/$1/"
  open -a $place "$papers/contract.iceoff"
  w=$(window $place)
  sleep 6
}
echo "--- One that is not whole"
with cut
picture there-is-a-new-one
press "$w" -205 24; sleep 1
picture what-is-new
press "$w" -158 135; sleep 6
picture not-whole
check "it stays as it was" '[ "$(build)" = "$first" ] && [ "$(many)" = 1 ]'
leave

echo "--- One that does not start"
with broken
press "$w" 400 400; key 119; type " kept-1"
press "$w" -205 24; sleep 1
press "$w" -158 135; sleep 60
picture does-not-start
check "the old one is back" '[ "$(build)" = "$first" ]'
check "what was typed is there" 'grep -q kept-1 "$papers/contract.iceoff"'
leave

echo "--- A good one"
with new
press "$w" 400 400; key 119; type " kept-3"
before=$(all)
press "$w" -205 24; sleep 1
press "$w" -158 190; sleep 2
picture changing
sleep 12
picture changed
check "the new one runs, and only that" '[ "$(many)" = 1 ] && [ "$(all)" != "$before" ]'
check "it is the new one" '[ "$(build)" = "$second" ]'
check "what was typed is there" 'grep -q kept-3 "$papers/contract.iceoff"'
sleep 6
check "nothing is left lying about" '[ -z "$(ls -A /Applications | grep "^\.iceoff")" ] && [ ! -e "$(dirname "$log")/new" ]'
leave
launchctl unsetenv ICEOFF_FROM

echo "--- The old download is opened again"
hdiutil attach -nobrowse "$one/iceoff-mac.dmg" > /dev/null
open /Volumes/iceoff/iceoff.app
w=$(window /Volumes/iceoff/iceoff.app)
picture opened-again
press "$w" 220 -88; sleep 5
check "the new one stays" '[ "$(build)" = "$second" ]'
leave
hdiutil detach -force /Volumes/iceoff > /dev/null

echo "--- What iceoff wrote down"
cat "$log"
kill $serve
if [ $failed != 0 ]; then echo "$failed FAILED"; exit 1; fi
echo "All of it works."
