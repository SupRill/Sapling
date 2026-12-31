param([string]$Exe, [string]$Out, [string[]]$Themes = @('dark','light'))
# Every launcher page in each theme, over a colourful backdrop. Uses a copy of the settings; clicks are posted to our window only.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type 'using System;using System.Runtime.InteropServices;public struct R{public int L,T,Rt,B;}public class D{[DllImport("user32.dll")]public static extern bool SetProcessDPIAware();[DllImport("user32.dll")]public static extern IntPtr FindWindow(string c,string t);[DllImport("user32.dll")]public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);[DllImport("user32.dll")]public static extern IntPtr GetForegroundWindow();[DllImport("user32.dll")]public static extern uint GetDpiForWindow(IntPtr h);}'
[void][D]::SetProcessDPIAware()
New-Item -ItemType Directory -Force "$Out\appdata\Sapling" | Out-Null
if ([D]::FindWindow('SaplingLauncher',[NullString]::Value) -ne [IntPtr]::Zero) { 'A launcher is already open; close it first.'; exit 1 }
$f = New-Object Windows.Forms.Form -Property @{ Text='Test backdrop'; WindowState='Maximized'; BackColor='SteelBlue' }
$f.add_Paint({ param($s,$e) $w=$f.ClientSize.Width/6; $i=0
  foreach($c in 'Tomato','Gold','White','SteelBlue','Black','MediumOrchid'){ $b=New-Object Drawing.SolidBrush ([Drawing.Color]::FromName($c)); $e.Graphics.FillRectangle($b,[single]($i*$w),[single]0,[single]$w,[single]$f.ClientSize.Height); $b.Dispose(); $i++ } })
$f.Show(); $f.Activate()
function Wait-Ms($ms) { $e=[Environment]::TickCount+$ms; while([Environment]::TickCount -lt $e){ [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 20 } }
$real=$env:APPDATA; $cfg=[IO.File]::ReadAllText("$real\Sapling\config.json")
try {
  foreach ($t in $Themes) {
    [IO.File]::WriteAllText("$Out\appdata\Sapling\config.json", ($cfg -replace '"theme": "\w+"',"`"theme`": `"$t`""))
    $env:APPDATA="$Out\appdata"; $p=Start-Process $Exe -ArgumentList '--launcher' -PassThru; $env:APPDATA=$real
    Wait-Ms 1500
    $h=[D]::FindWindow('SaplingLauncher',[NullString]::Value); $r=New-Object R; [void][D]::GetWindowRect($h,[ref]$r); $k=[D]::GetDpiForWindow($h)/96
    function Send-Mouse($m,$x,$y,$w=0) { [void][D]::PostMessage($h,$m,[IntPtr]$w,[IntPtr](([int]($y*$k) -shl 16) -bor [int]($x*$k))) }
    function Save-Shot($n) {
      if ([D]::GetForegroundWindow() -notin $h,$f.Handle) { "$n skipped: another window is in front"; return }
      $m=New-Object Drawing.Bitmap ($r.Rt-$r.L+40),($r.B-$r.T+40); $g=[Drawing.Graphics]::FromImage($m)
      $g.CopyFromScreen($r.L-20,$r.T-20,0,0,$m.Size); $m.Save("$Out\$t-$n.png"); $g.Dispose(); $m.Dispose() }
    $i=0
    foreach ($n in 'general','dock','menubar','notch','shortcuts','system') {
      $x=165+90*$i; $i++; foreach($m in 0x200,0x201,0x202){ Send-Mouse $m $x 525 }
      Send-Mouse 0x200 390 80; Wait-Ms 700; Save-Shot $n
      if ($n -in 'dock','menubar','notch') { 1..4 | % { [void][D]::PostMessage($h,0x20A,[IntPtr](-120 -shl 16),[IntPtr]::Zero) }; Wait-Ms 600; Save-Shot "$n-scrolled" }
    }
    Stop-Process -Id $p.Id -Force; $p=$null; Wait-Ms 200
  }
} finally { $env:APPDATA=$real; if($p){ Stop-Process -Id $p.Id -Force -ea 0 }; $f.Close() }
'done'
