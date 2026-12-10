# Relaunch with the fresh DLL and load the save using real key presses (overnight test mode).
G="/c/Program Files (x86)/Steam/steamapps/common/ELDEN RING/Game/erqol"
powershell -NoProfile -ExecutionPolicy Bypass -File "$(dirname "$0")/relaunch.ps1" > /dev/null
for i in $(seq 1 30); do sleep 2; grep -q "no_fall_damage applied" "$G/erqol.log" && break; done
sleep 6
python "$(dirname "$0")/keys.py" focus key enter
for i in $(seq 1 12); do sleep 4; grep -q "\[probe\]" "$G/erqol.log" && break; python "$(dirname "$0")/keys.py" focus key e; done
for i in $(seq 1 40); do sleep 2; grep -q "\[quests\]" "$G/erqol.log" && { sleep 6; echo LOADED; exit 0; }; done
echo "NOT LOADED"
