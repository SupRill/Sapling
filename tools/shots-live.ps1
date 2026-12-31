param([string]$Exe, [string]$Out, [int]$IdleSec = 20)
# Dock bounce, switcher hover, app menu and panel switching, on a copy of the settings.
# Posts messages to our own windows and copies only those windows: no backdrop, keystrokes or cursor moves.
# Waits for the user to be idle, since opening a menu or panel can take the focus.
Add-Type -AssemblyName System.Drawing
Add-Type 'using System;using System.Text;using System.Runtime.InteropServices;public class L{
public struct R{public int l,t,r,b;} public struct I{public uint s,t;} public delegate bool E(IntPtr h,IntPtr p);
[DllImport("user32.dll")]public static extern bool SetProcessDPIAware();[DllImport("user32.dll")]public static extern bool GetLastInputInfo(ref I i);
[DllImport("user32.dll")]public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);[DllImport("user32.dll")]public static extern bool PrintWindow(IntPtr h,IntPtr dc,uint f);
[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);[DllImport("user32.dll")]public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")]public static extern bool EnumWindows(E e,IntPtr p);[DllImport("user32.dll")]public static extern int GetClassName(IntPtr h,StringBuilder s,int n);[DllImport("user32.dll")]public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
public static IntPtr Find(string c,uint pid){IntPtr f=IntPtr.Zero;EnumWindows((h,p)=>{uint o;GetWindowThreadProcessId(h,out o);var s=new StringBuilder(99);GetClassName(h,s,99);if(o==pid&&s.ToString()==c){f=h;return false;}return true;},IntPtr.Zero);return f;}
public static double Idle(){var i=new I();i.s=8;GetLastInputInfo(ref i);return ((uint)Environment.TickCount-i.t)/1000.0;}}'
[void][L]::SetProcessDPIAware()
New-Item -ItemType Directory -Force "$Out\appdata\Sapling" | Out-Null
$cfg = Get-Content "$env:APPDATA\Sapling\config.json" -Raw | ConvertFrom-Json
$cfg.dock.autoHide = $false
$cfg.dock.pinned = @('C:\Windows\System32\rundll32.exe', 'C:\Windows\explorer.exe')  # rundll32 alone opens nothing
[IO.File]::WriteAllText("$Out\appdata\Sapling\config.json", ($cfg | ConvertTo-Json -Depth 9))
function Save-Win($class, $name) {
  $h=[L]::Find($class,$script:p.Id); if ($h -eq [IntPtr]::Zero -or -not [L]::IsWindowVisible($h)) { "$name MISSING"; return }
  $r=New-Object L+R; [void][L]::GetWindowRect($h,[ref]$r); $b=New-Object Drawing.Bitmap ($r.r-$r.l),($r.b-$r.t); $g=[Drawing.Graphics]::FromImage($b); $dc=$g.GetHdc()
  [void][L]::PrintWindow($h,$dc,2); $g.ReleaseHdc($dc); $b.Save("$Out\$name.png"); $g.Dispose(); $b.Dispose(); "$name $($r.r-$r.l)x$($r.b-$r.t)"
}
function Send-Mouse($class, $msgs, $x, $y) { $h=[L]::Find($class,$script:p.Id); foreach($m in $msgs){ [void][L]::PostMessage($h,$m,[IntPtr]::Zero,[IntPtr](([int]$y -shl 16) -bor [int]$x)) } }
$deadline=(Get-Date).AddSeconds(45)
while ([L]::Idle() -lt $IdleSec) { if ((Get-Date) -gt $deadline) { 'NOT RUN: the user is active'; exit 2 }; Start-Sleep -Milliseconds 500 }
$mine = Get-CimInstance Win32_Process -Filter "Name='sapling.exe'" | Where-Object CommandLine -match '--shell' | Select-Object -First 1
if ($mine) { $h=[L]::Find('SaplingCoreWindow',$mine.ProcessId); [void][L]::PostMessage($h,0x8012,[IntPtr]::Zero,[IntPtr]::Zero); Wait-Process -Id $mine.ProcessId -Timeout 8 -ErrorAction SilentlyContinue }
$old=$env:APPDATA
try {
  $env:APPDATA="$Out\appdata"; $p=Start-Process $Exe -ArgumentList '--demo','switcher' -PassThru; $env:APPDATA=$old
  for ($i=0; $i -lt 80; $i++) { $s=[L]::Find('SaplingSwitcher',$p.Id); if ($s -ne [IntPtr]::Zero -and [L]::IsWindowVisible($s)) { break }; Start-Sleep -Milliseconds 100 }
  Save-Win 'SaplingSwitcher' 'switcher'
  Send-Mouse 'SaplingSwitcher' @(0x200) 70 60; Start-Sleep -Milliseconds 200; Save-Win 'SaplingSwitcher' 'switcher-hover-first'
  $r=New-Object L+R; $d=[L]::Find('SaplingDock',$p.Id); [void][L]::GetWindowRect($d,[ref]$r); $sc=[Drawing.Graphics]::FromHwnd([IntPtr]::Zero).DpiX/96
  Save-Win 'SaplingDock' 'dock'
  # rundll32 is the first pin: 18 dip in from where the glass starts
  $y=($r.b-$r.t)-50*$sc; $x=0; $b=New-Object Drawing.Bitmap "$Out\dock.png"; while ($x -lt $b.Width-1 -and $b.GetPixel($x,[int]$y).R -lt 20) { $x++ }; $b.Dispose(); $x+=46*$sc
  Send-Mouse 'SaplingDock' @(0x201,0x202) $x $y
  1..6 | ForEach-Object { Start-Sleep -Milliseconds 90; Save-Win 'SaplingDock' "bounce$_" }
  $w=[L]::Find('SaplingMenuBar',$p.Id); [void][L]::GetWindowRect($w,[ref]$r); $bw=$r.r-$r.l
  Save-Win 'SaplingMenuBar' 'bar'
  Send-Mouse 'SaplingMenuBar' @(0x202) (55*$sc) (12*$sc); Start-Sleep -Milliseconds 500
  Save-Win '#32768' 'app-menu'; Save-Win 'SaplingMenuBar' 'bar-app-menu-open'
  [void][L]::PostMessage($w,0x1F,[IntPtr]::Zero,[IntPtr]::Zero); Start-Sleep -Milliseconds 300
  Send-Mouse 'SaplingMenuBar' @(0x202) ($bw-177*$sc) (12*$sc); Start-Sleep -Milliseconds 500; Save-Win 'SaplingFlyout' 'panel1'; Save-Win 'SaplingMenuBar' 'bar-panel1'
  Send-Mouse 'SaplingMenuBar' @(0x200) ($bw-60*$sc) (12*$sc); Start-Sleep -Milliseconds 400; Save-Win 'SaplingFlyout' 'panel2-after-hover'; Save-Win 'SaplingMenuBar' 'bar-panel2'
  "alive: $(-not $p.HasExited)"
} finally {
  $env:APPDATA=$old
  if ($p -and -not $p.HasExited) { $h=[L]::Find('SaplingCoreWindow',$p.Id); [void][L]::PostMessage($h,0x8012,[IntPtr]::Zero,[IntPtr]::Zero); if (-not $p.WaitForExit(5000)) { Stop-Process -Id $p.Id -Force } }
  if ($mine) { Start-Process (Join-Path (Split-Path $PSScriptRoot) 'Sapling.exe') -ArgumentList '--shell' }
}
