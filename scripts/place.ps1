# Restores a process's main window, moves it to x,y (physical pixels) and brings it to the front.
param([int]$ProcessId, [int]$X = 200, [int]$Y = 120, [int]$Width = 1296, [int]$Height = 859)
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class P {
  delegate bool E(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(E f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  // Process.MainWindowHandle picks winit's hidden event window while ours is minimized.
  public static IntPtr Find(uint pid) { IntPtr r = IntPtr.Zero; EnumWindows((h, x) => { uint p; GetWindowThreadProcessId(h, out p); var s = new StringBuilder(99); GetWindowText(h, s, 99);
    if (p == pid && s.ToString() == "Aero") { r = h; return false; } return true; }, IntPtr.Zero); return r; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
}
"@
[P]::SetProcessDPIAware() | Out-Null
$wnd = [P]::Find($ProcessId)
[P]::ShowWindow($wnd, 9) | Out-Null
[P]::SetWindowPos($wnd, [IntPtr](-1), $X, $Y, $Width, $Height, 0) | Out-Null
[P]::SetForegroundWindow($wnd)
