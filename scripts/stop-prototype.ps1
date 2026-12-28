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
# The workbench owns its listener. Node development adapters have a separate lifetime.
Write-Host 'Desktop shutdown requested. Development servers are managed separately.'
