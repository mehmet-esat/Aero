# Prints window and client size (physical pixels) of a process's main window and its children (read-only).
param([int]$ProcessId)
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Z {
  public delegate bool E(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct R { public int l, t, r, b; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, E f, IntPtr l);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  public static string D(IntPtr h) { R w, c; GetWindowRect(h, out w); GetClientRect(h, out c); var s = new StringBuilder(99); GetClassName(h, s, 99);
    return s + " win=" + w.l + "," + w.t + " " + (w.r-w.l) + "x" + (w.b-w.t) + " client=" + c.r + "x" + c.b + " iconic=" + IsIconic(h) + " vis=" + IsWindowVisible(h) + " dpi=" + GetDpiForWindow(h); }
  public static List<string> Kids(IntPtr p) { var l = new List<string>(); EnumChildWindows(p, (h, x) => { l.Add("  " + D(h)); return true; }, IntPtr.Zero); return l; }
}
"@
[Z]::SetProcessDPIAware() | Out-Null
$h = (Get-Process -Id $ProcessId).MainWindowHandle
if ($h -eq 0) { 'no window'; return }  # a null handle would list the whole desktop
[Z]::D($h); [Z]::Kids($h)
