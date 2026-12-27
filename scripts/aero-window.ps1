# Dot-source: [AeroWindow]::Find(pid) and ::Close(pid) act on Aero's own window.
# Not Process.CloseMainWindow(): it can pick winit's hidden "Winit Thread Event Target" window,
# and closing that one leaves Aero open but deaf.
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public class AeroWindow {
  delegate bool E(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(E f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  static IntPtr Search(int id, Func<string, string, bool> ok) {
    var found = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p != id || !IsWindowVisible(h)) return true;
      var t = new StringBuilder(64); GetWindowText(h, t, 64); var c = new StringBuilder(64); GetClassName(h, c, 64);
      if (ok(t.ToString(), c.ToString())) { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
  }
  public static IntPtr Find(int id) { return Search(id, (t, c) => t == "Aero" || t.StartsWith("Aero (")); }
  public static bool Close(int id) { var h = Find(id); return h != IntPtr.Zero && PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero); }
  public static IntPtr EventTarget(int id) { return Search(id, (t, c) => c.StartsWith("Winit Thread")); }
  public static bool CloseEventTarget(int id) { var h = EventTarget(id); return h != IntPtr.Zero && PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero); }
}
'@
