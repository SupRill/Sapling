param([string]$Exe, [string]$Out)
# Dock, song menu and settings pages. Clicks are posted to our own windows only; the test track is silent.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, System.Runtime.WindowsRuntime
Add-Type 'using System;using System.Runtime.InteropServices;public class D{[DllImport("user32.dll")]public static extern bool SetProcessDPIAware();[DllImport("user32.dll")]public static extern IntPtr FindWindow(string c,string t);[DllImport("user32.dll")]public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);[DllImport("user32.dll")]public static extern IntPtr GetForegroundWindow();[DllImport("user32.dll")]public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);}'
[void][D]::SetProcessDPIAware()
New-Item -ItemType Directory -Force $Out | Out-Null
$f = New-Object Windows.Forms.Form -Property @{ Text='Test backdrop'; BackColor='SteelBlue'; WindowState='Maximized' }
$f.Show(); $f.Activate()
function Wait-Ms($ms) { $e=[Environment]::TickCount+$ms; while([Environment]::TickCount -lt $e){ [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 30 } }
function Save-Shot($n) {
  $o=0; [void][D]::GetWindowThreadProcessId([D]::GetForegroundWindow(),[ref]$o); $name=(Get-Process -Id $o).Name
  if ($name -notin 'powershell','sapling') { "$n skipped: $name is in front"; return }
  $b=[Windows.Forms.Screen]::PrimaryScreen.Bounds; $m=New-Object Drawing.Bitmap $b.Width,$b.Height; $g=[Drawing.Graphics]::FromImage($m)
  $g.CopyFromScreen($b.Location,[Drawing.Point]::Empty,$b.Size); $m.Save("$Out\$n.png"); $g.Dispose(); $m.Dispose(); "$n saved" }
function Click-Our($class,$x,$y) { $h=[D]::FindWindow($class,[NullString]::Value); $l=[IntPtr](($y -shl 16) -bor $x); foreach($m in 0x200,0x201,0x202){[void][D]::PostMessage($h,$m,[IntPtr]::Zero,$l)} }
# silent track
$wav="$Out\silence.wav"; $n=8000*90; $ms=New-Object IO.MemoryStream; $w=New-Object IO.BinaryWriter $ms
$w.Write([Text.Encoding]::ASCII.GetBytes('RIFF'));$w.Write([int](36+$n));$w.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt '));$w.Write(16);$w.Write([int16]1);$w.Write([int16]1);$w.Write(8000);$w.Write(8000);$w.Write([int16]1);$w.Write([int16]8);$w.Write([Text.Encoding]::ASCII.GetBytes('data'));$w.Write([int]$n)
$q=New-Object byte[] $n; for($i=0;$i -lt $n;$i++){$q[$i]=128}; $w.Write($q); [IO.File]::WriteAllBytes($wav,$ms.ToArray())
[void][Windows.Media.Playback.MediaPlayer,Windows.Media.Playback,ContentType=WindowsRuntime]
[void][Windows.Media.Core.MediaSource,Windows.Media.Core,ContentType=WindowsRuntime]
[void][Windows.Media.Playback.MediaPlaybackItem,Windows.Media.Playback,ContentType=WindowsRuntime]
$pl=New-Object Windows.Media.Playback.MediaPlayer
$it=New-Object Windows.Media.Playback.MediaPlaybackItem ([Windows.Media.Core.MediaSource]::CreateFromUri([Uri]$wav))
$dp=$it.GetDisplayProperties(); $dp.Type='Music'; $dp.MusicProperties.Title='Test Song With A Long Name'; $dp.MusicProperties.Artist='Test Artist'; $it.ApplyDisplayProperties($dp)
$pl.Source=$it; $pl.Volume=0; $pl.Play()
$cfg="$env:APPDATA\Sapling\config.json"; $orig=[IO.File]::ReadAllText($cfg)
$p=$null; $l=$null
try {
  # lyrics off so the fake title is not looked up; dock pinned open for the picture
  [IO.File]::WriteAllText($cfg, ($orig -replace '"autoHide": true','"autoHide": false' -replace '"showLyrics": true','"showLyrics": false'))
  $p=Start-Process $Exe -ArgumentList '--shell' -PassThru
  Wait-Ms 7000; Save-Shot 'dock'
  Click-Our 'SaplingMenuBar' 1440 12
  Wait-Ms 1500; Save-Shot 'song'
  $s=(Get-Process -Id $p.Id); "memory MB: $([int]($s.PrivateMemorySize64/1MB))"
  $pl.Pause(); Stop-Process -Id $p.Id -Force; $p=$null; Wait-Ms 1200; $f.Activate()
  $l=Start-Process $Exe -ArgumentList '--launcher' -PassThru; Wait-Ms 2500
  Click-Our 'SaplingLauncher' 769 656; Wait-Ms 900; Save-Shot 'settings-system'
  Click-Our 'SaplingLauncher' 431 656; Wait-Ms 900
  Save-Shot 'settings-menubar'
} finally {
  foreach($x in $p,$l){ if($x){ Stop-Process -Id $x.Id -Force -ea 0 } }
  Start-Sleep -Milliseconds 500; [IO.File]::WriteAllText($cfg,$orig); $pl.Dispose(); $f.Close()
}
