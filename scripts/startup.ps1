# Times how long Aero takes from start to the first drawn window: startup.ps1 -ProfileDir <dir> [-Runs 5] [-Exe path]
# -ExtraArgs '--test-window','x,y' opens it there and never takes the focus.
# The first run after a restart of Windows is the cold one; later runs find the files in memory.
param([Parameter(Mandatory)][string]$ProfileDir, [int]$Runs = 5, [string[]]$ExtraArgs = @(), [string]$Exe = "$PSScriptRoot\..\target\release\aero.exe")
. "$PSScriptRoot\aero-window.ps1"
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Text; using System.Drawing; using System.Diagnostics; using System.Runtime.InteropServices;
public class Startup {
  delegate bool E(IntPtr h, IntPtr l);
  struct R { public int l, t, r, b; }
  [DllImport("user32.dll")] static extern bool EnumWindows(E f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr d, uint f);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
  static IntPtr Find(int id) {
    var found = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); var s = new StringBuilder(64); GetWindowText(h, s, 64);
      if (p == id && s.ToString() == "Aero" && IsWindowVisible(h)) { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
  }
  // Bright pixels below the title bar mean the new-tab page is there.
  static bool Drawn(IntPtr h) {
    R r; GetWindowRect(h, out r); int w = r.r - r.l, t = r.b - r.t; if (w < 300 || t < 300) return false;
    using (var b = new Bitmap(w, t)) { using (var g = Graphics.FromImage(b)) { var d = g.GetHdc(); PrintWindow(h, d, 2); g.ReleaseHdc(d); }
      int n = 0; for (int y = t / 4; y < t * 3 / 4; y += 4) for (int x = w / 4; x < w * 3 / 4; x += 4) { var c = b.GetPixel(x, y); if (c.R > 200 && c.G > 150) n++; }
      return n > 20; }
  }
  public static string Run(Process p, DateTime start) {
    var h = IntPtr.Zero; double shown = 0;
    while ((DateTime.Now - start).TotalSeconds < 15) {
      if (h == IntPtr.Zero) { h = Find(p.Id); if (h != IntPtr.Zero) { shown = (DateTime.Now - start).TotalMilliseconds; SetWindowPos(h, (IntPtr)1, 0, 0, 0, 0, 0x13); } }
      if (h != IntPtr.Zero && Drawn(h)) return string.Format("window {0:N0} ms, drawn {1:N0} ms", shown, (DateTime.Now - start).TotalMilliseconds);
      System.Threading.Thread.Sleep(5);
    }
    return "nothing drawn in 15 s";
  }
}
'@
for ($i = 1; $i -le $Runs; $i++) {
  $t = Get-Date
  $p = Start-Process $Exe -ArgumentList (@('--profile', $ProfileDir) + $ExtraArgs) -PassThru -RedirectStandardError "$ProfileDir.log"
  "run ${i}: " + [Startup]::Run($p, $t)
  Start-Sleep -Milliseconds 700
  [AeroWindow]::Close($p.Id) | Out-Null
  if (-not $p.WaitForExit(6000)) { "did not close, pid $($p.Id)"; break }
}
