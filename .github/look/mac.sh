#!/bin/bash
# Opens iceoff on a real Mac desktop and takes pictures of it.
mkdir -p look
ICEOFF_LANG=zh-TW target/debug/iceoff 2> look/errors.txt &
app=$!
sleep 12
screencapture -x look/1-opened.png
osascript -e 'tell application "System Events" to keystroke " Typed on a Mac."' || echo "Typing is not allowed on this machine."
sleep 2
screencapture -x look/2-typed.png
if ! kill -0 $app 2> /dev/null; then cat look/errors.txt; echo "iceoff closed by itself"; exit 1; fi
ps -o rss= -p $app | awk '{ print "Memory: " int($1 / 1024) " MB" }'
kill $app
