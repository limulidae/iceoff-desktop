#!/bin/bash
# Opens iceoff on a real Mac desktop and puts pictures of it into the log, for .github/look/see.py to take out.
mkdir -p look/paper
# A printer that keeps what it is sent. The Mac has all it takes for one.
if command -v ippeveprinter > /dev/null; then
  ippeveprinter -r off -p 8631 -k -d look/paper -f application/pdf,image/urf,image/pwg-raster -s 10 "Office" > look/printer.txt 2>&1 &
  printer=$!
  sleep 2
  sudo lpadmin -p Office -D "Office, 2nd floor" -E -v ipp://localhost:8631/ipp/print -m everywhere || echo "No printer could be made."
else
  echo "This Mac has no printer to try."
fi
ICEOFF_LANG=zh-TW target/debug/iceoff .github/look/contract.iceoff 2> look/errors.txt &
app=$!
picture() {
  screencapture -x "look/$1.png"
  sips -s format jpeg -s formatOptions 82 "look/$1.png" --out "look/$1.jpg" > /dev/null
  echo "PICTURE $1"; base64 -b 3000 -i "look/$1.jpg"; echo "END"
}
sleep 12
picture opened
osascript -e 'tell application "System Events" to keystroke "Typed on a Mac. "' || echo "Typing is not allowed on this machine."
sleep 2
picture typed
osascript -e 'tell application "System Events" to keystroke "j" using command down'
sleep 1
picture asking
osascript -e 'tell application "System Events" to keystroke "shorter" & return'
sleep 2
picture asked
osascript -e 'tell application "System Events" to key code 53' -e 'tell application "System Events" to keystroke "p" using command down'
sleep 3
picture print
osascript -e 'tell application "System Events" to key code 36'
sleep 8
ls -l look/paper; lpstat -o -p
for paper in look/paper/*.pdf; do
  [ -f "$paper" ] || continue
  sips -s format jpeg "$paper" --out look/printed.jpg > /dev/null
  echo "PICTURE printed"; base64 -b 3000 -i look/printed.jpg; echo "END"
  break
done
cat look/errors.txt
if ! kill -0 $app 2> /dev/null; then echo "iceoff closed by itself"; exit 1; fi
ps -o rss= -p $app | awk '{ print "Memory: " int($1 / 1024) " MB" }'
{ kill $app; wait $app; } 2> /dev/null
# The same for a workbook, with its pages before they are printed.
ICEOFF_LANG=zh-TW target/debug/iceoff .github/look/orders.xlsx 2> look/errors2.txt &
app=$!
sleep 8
picture book
osascript -e 'tell application "System Events" to keystroke "p" using command down'
sleep 3
picture "book print"
rm -f look/paper/*.pdf
osascript -e 'tell application "System Events" to key code 36'
sleep 8
for paper in look/paper/*.pdf; do
  [ -f "$paper" ] || continue
  sips -s format jpeg "$paper" --out "look/book printed.jpg" > /dev/null
  echo "PICTURE book printed"; base64 -b 3000 -i "look/book printed.jpg"; echo "END"
  break
done
cat look/errors2.txt
if ! kill -0 $app 2> /dev/null; then echo "iceoff closed by itself"; exit 1; fi
{ kill $app; wait $app; } 2> /dev/null
# And a presentation, while it is shown.
ICEOFF_LANG=zh-TW target/debug/iceoff .github/look/talk.pptx 2> look/errors3.txt &
app=$!
sleep 8
picture deck
osascript -e 'tell application "System Events" to key code 96'
sleep 3
osascript -e 'tell application "System Events" to key code 124'
sleep 1
osascript -e 'tell application "System Events" to key code 124'
sleep 1
picture "deck shown"
osascript -e 'tell application "System Events" to keystroke "s"'
sleep 3
picture "deck speaker"
osascript -e 'tell application "System Events" to key code 53'
sleep 2
picture "deck after"
cat look/errors3.txt
if ! kill -0 $app 2> /dev/null; then echo "iceoff closed by itself"; exit 1; fi
{ kill $app; wait $app; } 2> /dev/null
[ -z "$printer" ] || kill $printer
