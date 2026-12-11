# Dev loop: stop the game, deploy the fresh DLL, start it through Mod Engine 2 out of the user's way.
$g = "C:\Program Files (x86)\Steam\steamapps\common\ELDEN RING\Game"
Add-Type -Name U -Namespace W -MemberDefinition '[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();'
$prev = [W.U]::GetForegroundWindow()
Get-Process eldenring -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 4
Copy-Item "$PSScriptRoot\..\target\release\erqol.dll" "$g\erqol\" -Force
if (Test-Path "$PSScriptRoot\mapx\erqol_map.pak") { Copy-Item "$PSScriptRoot\mapx\erqol_map.pak" "$g\erqol\" -Force }  # rebuilt map pack, if any
Remove-Item "$g\erqol\dev_out.txt","$g\erqol\dev_cmd.txt" -ErrorAction SilentlyContinue
Start-Process -FilePath "$g\modengine2_launcher.exe" -ArgumentList '-t','er','-c','.\config_eldenring.toml' -WorkingDirectory $g -WindowStyle Minimized
python "$PSScriptRoot\stealth.py" $prev.ToInt64()
Get-Content "$g\erqol\erqol.log"
