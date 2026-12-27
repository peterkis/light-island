param([switch]$Legacy)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$folder = Join-Path $root 'dist\desktop'
# Only close this checkout's desktop programs. The island owns its helper.
# The island can also own a foreground reader, so don't use MainWindowHandle for it.
if (-not ('Samewave.DesktopExit' -as [type])) {
  Add-Type -Namespace Samewave -Name DesktopExit -MemberDefinition @'
    [System.Runtime.InteropServices.DllImport("user32.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
    private static extern System.IntPtr FindWindow(string name, string title);
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(System.IntPtr hwnd, out uint pid);
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern bool PostMessage(System.IntPtr hwnd, uint msg, System.IntPtr w, System.IntPtr l);
    public static bool CloseIsland(uint expected) {
      System.IntPtr hwnd = FindWindow("Samewave.NativeIsland", "Samewave Island");
      uint owner;
      return hwnd != System.IntPtr.Zero && GetWindowThreadProcessId(hwnd, out owner) != 0 &&
        owner == expected && PostMessage(hwnd, 0x10, System.IntPtr.Zero, System.IntPtr.Zero);
    }
'@
}
$island = if ($Legacy) { 'samewave-island-legacy' } else { 'samewave-island' }
foreach ($name in $island,'samewave-workbench') {
  $expectedPath = Join-Path $folder "$name.exe"
  foreach ($app in Get-Process -Name $name -ErrorAction SilentlyContinue) {
    if ($app.Path -ne $expectedPath -or $app.SessionId -ne (Get-Process -Id $PID).SessionId) { continue }
    $requested = if ($name -eq 'samewave-island') {
      [Samewave.DesktopExit]::CloseIsland($app.Id)
    } else { $app.CloseMainWindow() }
    if (-not $app.HasExited -and (-not $requested -or -not $app.WaitForExit(5000))) {
      throw "Could not close $expectedPath normally. No process was forced to stop."
    }
  }
}
$pidName = if ($Legacy) { 'demo-server.pid' } else { 'clinical-demo-server.pid' }
$pidFile = Join-Path $root ('evidence\' + $pidName)
if (Test-Path $pidFile) {
  $serverId = [int](Get-Content $pidFile -Raw).Trim()
  $server = Get-CimInstance Win32_Process -Filter "ProcessId=$serverId" -ErrorAction SilentlyContinue
  $expected = Join-Path $root 'server\demo-server.mjs'
  if ($server -and $server.Name -eq 'node.exe' -and $server.CommandLine -and $server.CommandLine.Contains($expected)) {
    Stop-Process -Id $serverId
    Remove-Item -LiteralPath $pidFile
  } elseif (-not $server) { Remove-Item -LiteralPath $pidFile }
  else { Write-Warning 'The recorded process could not be verified; it was not stopped.' }
}
Write-Host 'Prototype stop requested. Unrelated processes were not stopped.'
