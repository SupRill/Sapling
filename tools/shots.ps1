param([string]$Exe, [string[]]$Demos, [string]$Out, [switch]$Kill)
# Opens each --demo view over a plain backdrop and saves a screenshot.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type 'using System;using System.Runtime.InteropServices;public class D{[DllImport("user32.dll")]public static extern bool SetProcessDPIAware();[DllImport("user32.dll")]public static extern IntPtr GetForegroundWindow();[DllImport("user32.dll")]public static extern IntPtr FindWindow(string c,string t);[DllImport("user32.dll")]public static extern bool IsWindowVisible(IntPtr h);}'
[void][D]::SetProcessDPIAware()
New-Item -ItemType Directory -Force $Out | Out-Null
$f = New-Object Windows.Forms.Form -Property @{ Text='Test backdrop'; BackColor='SteelBlue'; WindowState='Maximized' }
$f.Show(); $f.Activate()
function Wait-Ms($ms) { $e=[Environment]::TickCount+$ms; while([Environment]::TickCount -lt $e){ [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 30 } }
foreach ($d in $Demos) {
  $p = Start-Process $Exe -ArgumentList '--demo',$d -PassThru
  Wait-Ms 5500
  $b=[Windows.Forms.Screen]::PrimaryScreen.Bounds
  # only capture while the backdrop or one of our own windows is in front
  $fg=[D]::GetForegroundWindow(); $procId = (Get-Process | ? { $_.MainWindowHandle -eq $fg }).Id
  if ($fg -ne $f.Handle -and $procId -and $procId -ne $p.Id) { "$d skipped: another window is in front" }
  else { $m=New-Object Drawing.Bitmap $b.Width,$b.Height; $g=[Drawing.Graphics]::FromImage($m); $g.CopyFromScreen($b.Location,[Drawing.Point]::Empty,$b.Size); $m.Save("$Out\$d.png"); $g.Dispose(); $m.Dispose(); "$d saved" }
  Stop-Process -Id $p.Id -Force; Wait-Ms 1200
  "  taskbar back: " + [D]::IsWindowVisible([D]::FindWindow('Shell_TrayWnd',$null))
}
$f.Close()
