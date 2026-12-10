# Relaunch out of the way and load the save via the virtual pad; prints the first in-game dump.
G="/c/Program Files (x86)/Steam/steamapps/common/ELDEN RING/Game/erqol"
powershell -NoProfile -ExecutionPolicy Bypass -File "$(dirname "$0")/relaunch.ps1" | grep -E "placed|overlay|FAILED|focus"
printf 'pad 1000 6\nwait 240\npad 1000 6\nwait 240\npad 1000 6\n' > "$G/dev_cmd.txt"
for i in $(seq 1 40); do sleep 3; printf 'dump\n' > "$G/dev_cmd.txt"; sleep 1; if tail -1 "$G/dev_out.txt" 2>/dev/null | grep -q "pos="; then tail -1 "$G/dev_out.txt"; exit 0; fi; done
echo "NOT LOADED"; tasklist //FI "IMAGENAME eq eldenring.exe" | tail -1
