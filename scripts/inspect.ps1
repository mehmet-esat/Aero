# Lists child windows of a process's main window, then captures the screen area
# of the window after making it topmost (real pixels, including GPU children).
param([int]$ProcessId, [string]$Out)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices; using System.Collections.Generic;
public static class W {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetParent(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  public static List<string> Kids(IntPtr p) {
    var l = new List<string>();
    EnumChildWindows(p, (h, x) => { var s = new StringBuilder(256); GetClassName(h, s, 256); RECT r; GetWindowRect(h, out r);
      l.Add(String.Format("{0} vis={1} parent={2} rect={3},{4} {5}x{6}", s, IsWindowVisible(h), GetParent(h), r.L, r.T, r.R-r.L, r.B-r.T)); return true; }, IntPtr.Zero);
    return l;
  }
}
"@
$h = (Get-Process -Id $ProcessId).MainWindowHandle
"main=$h"
[W]::Kids($h) | Select-Object -First 12
$r = New-Object W+RECT; [W]::GetWindowRect($h, [ref]$r) | Out-Null
[W]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x0003) | Out-Null   # HWND_TOPMOST, NOMOVE|NOSIZE
Start-Sleep -Milliseconds 700
$bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
[W]::SetWindowPos($h, [IntPtr](-2), 0, 0, 0, 0, 0x0003) | Out-Null   # HWND_NOTOPMOST
$bmp.Save($Out)
