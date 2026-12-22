# Prints the foreground window and the window holding keyboard focus (read-only).
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class F {
  [StructLayout(LayoutKind.Sequential)] public struct G { public int cb, fl; public IntPtr a, fo, c, m, s, ca; public int l, t, r, b; }
  [DllImport("user32.dll")] public static extern bool GetGUIThreadInfo(uint t, ref G g);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  public static string D(IntPtr h) { uint p; uint t = GetWindowThreadProcessId(h, out p); var s = new StringBuilder(200); GetClassName(h, s, 200); return h + " " + s + " pid=" + p + " tid=" + t + " vis=" + IsWindowVisible(h); }
}
"@
$g = New-Object F+G; $g.cb = [Runtime.InteropServices.Marshal]::SizeOf($g)
[F]::GetGUIThreadInfo(0, [ref]$g) | Out-Null
"foreground: " + [F]::D([F]::GetForegroundWindow())
"focus:      " + [F]::D($g.fo)
