#!/bin/sh
# visual.sh PLAN EXIT_AFTER_WORLD_S SHOT_EVERY SHOT_COUNT: each row of PLAN alone, with full-size screenshots into runs/<label>/shots
plan=$1; exitw=$2; every=$3; count=$4
while IFS= read -r row; do
  [ -z "$row" ] && continue
  label=${row%%|*}
  one=/d/Dev/leila-out/one-$label.txt
  printf '%s\n' "$row" > "$one"
  powershell -NoProfile -ExecutionPolicy Bypass -File 'D:\Dev\leila-out\shots_full.ps1' -Dir "D:\\Dev\\leila-bench\\runs\\$label\\shots" -Every "$every" -Count "$count" &
  shots=$!
  powershell -NoProfile -ExecutionPolicy Bypass -File 'D:\Dev\leila-out\series_guarded.ps1' -Plan "D:\\Dev\\leila-out\\one-$label.txt" -ExitAfterWorldS "$exitw" > "/d/Dev/leila-out/one-$label.out" 2>&1
  wait $shots
  echo "$label done: $(ls /d/Dev/leila-bench/runs/$label/shots 2>/dev/null | wc -l) shots"
done < "$plan"
