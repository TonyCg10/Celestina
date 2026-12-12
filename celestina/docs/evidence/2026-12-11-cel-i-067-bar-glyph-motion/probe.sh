#!/bin/sh
cd /tmp/claude-1000/s/328441798166/scratchpad/ev
tries=0
until [ -s addr ] && niri msg --json layers 2>/dev/null | grep -q 'celestina-panel'; do
  tries=$((tries+1)); [ "$tries" -lt 150 ] || { echo "no panel"; niri msg --json layers; exit 1; }; sleep 0.1
done
sleep 3
ADDR=$(cat addr)
bt() { busctl --address="$ADDR" set-property org.bluez /org/bluez/hci0 org.bluez.Adapter1 Powered b "$1"; }
shot() { niri msg action screenshot-screen --write-to-disk true --show-pointer false --path "/tmp/claude-1000/s/328441798166/scratchpad/ev/shots/$1.png"; }
now() { date +%s.%N; }
echo "t=$(now) rest-on"; shot rest-on
for phase in off on; do
  if [ "$phase" = off ]; then v=false; else v=true; fi
  echo "t=$(now) set $v"
  bt $v
  echo "t=$(now) set-done"
  for i in $(seq 1 30); do
    echo "t=$(now) shot $phase-$i"
    shot $phase-$i; sleep 0.04
  done
  echo "t=$(now) end $phase"
  sleep 3
  shot $phase-final
done
echo done
