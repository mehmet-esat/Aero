# Builds Aero into target\release (or target\debug with -Dev; another target folder with
# CARGO_TARGET_DIR, for when the usual one is running).
# aero.exe is CEF's bootstrap.exe with our icon, version and manifest; it holds the
# sandbox and loads aero.dll, which is the browser itself.
param([switch]$Dev)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
. "$PSScriptRoot\env.ps1"
$flags = @('build', '-p', 'aero-app', '--manifest-path', "$root\Cargo.toml"); if (-not $Dev) { $flags += '--release' }
# A release is given to others: without this, panic messages carry the name of the Windows account.
$before = $env:CARGO_ENCODED_RUSTFLAGS
if (-not $Dev) { $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$root=aero", "--remap-path-prefix=$env:USERPROFILE=~" -join [char]0x1f }
# Cargo reports on stderr; that is not an error.
$ErrorActionPreference = 'Continue'; cargo @flags; $ErrorActionPreference = 'Stop'
$env:CARGO_ENCODED_RUSTFLAGS = $before
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$root\target" }
$out = "$target\$(if ($Dev) { 'debug' } else { 'release' })"

Add-Type -TypeDefinition @'
using System; using System.IO; using System.Runtime.InteropServices; using System.Text;
public static class AeroResources {
  [DllImport("kernel32", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr BeginUpdateResource(string f, bool del);
  [DllImport("kernel32", SetLastError=true)] static extern bool UpdateResource(IntPtr h, IntPtr type, IntPtr name, ushort lang, byte[] d, int n);
  [DllImport("kernel32", SetLastError=true)] static extern bool EndUpdateResource(IntPtr h, bool discard);
  static void Put(IntPtr h, int type, int name, byte[] d) {
    if (!UpdateResource(h, (IntPtr)type, (IntPtr)name, 1033, d, d.Length)) throw new System.ComponentModel.Win32Exception(); }
  // A version resource is a tree of blocks: length, value length, type, key, value, children.
  static byte[] Block(string key, bool text, byte[] value, params byte[][] kids) {
    var m = new MemoryStream(); var w = new BinaryWriter(m, Encoding.Unicode);
    w.Write((ushort)0); w.Write((ushort)(text ? value.Length / 2 : value.Length)); w.Write((ushort)(text ? 1 : 0));
    w.Write(Encoding.Unicode.GetBytes(key + "\0")); while (m.Length % 4 != 0) w.Write((byte)0);
    w.Write(value);
    foreach (var k in kids) { while (m.Length % 4 != 0) w.Write((byte)0); w.Write(k); }
    var b = m.ToArray(); BitConverter.GetBytes((ushort)b.Length).CopyTo(b, 0); return b; }
  static byte[] Str(string k, string v) { return Block(k, true, Encoding.Unicode.GetBytes(v + "\0")); }
  static byte[] Version(string v) {
    var p = v.Split('.'); int hi = int.Parse(p[0]) << 16 | int.Parse(p[1]), lo = int.Parse(p[2]) << 16;
    var m = new MemoryStream(); var w = new BinaryWriter(m);
    foreach (int x in new[] { unchecked((int)0xFEEF04BD), 0x10000, hi, lo, hi, lo, 0x3f, 0, 0x40004, 1, 0, 0, 0 }) w.Write(x);
    return Block("VS_VERSION_INFO", false, m.ToArray(),
      Block("StringFileInfo", true, new byte[0], Block("040904b0", true, new byte[0], Str("CompanyName", "Aero"), Str("FileDescription", "Aero"),
        Str("FileVersion", v), Str("InternalName", "aero"), Str("OriginalFilename", "aero.exe"), Str("ProductName", "Aero"), Str("ProductVersion", v))),
      Block("VarFileInfo", true, new byte[0], Block("Translation", false, new byte[] { 9, 4, 0xb0, 4 }))); }
  public static void Apply(string exe, string ico, string manifest, string version, int groupId) {
    var f = File.ReadAllBytes(ico); int n = BitConverter.ToUInt16(f, 4);
    var h = BeginUpdateResource(exe, false); if (h == IntPtr.Zero) throw new System.ComponentModel.Win32Exception();
    var g = new MemoryStream(); g.Write(f, 0, 6);
    for (int i = 0; i < n; i++) {
      int e = 6 + 16 * i, size = BitConverter.ToInt32(f, e + 8), at = BitConverter.ToInt32(f, e + 12);
      var d = new byte[size]; Array.Copy(f, at, d, 0, size); Put(h, 3, 100 + i, d);
      g.Write(f, e, 12); g.Write(BitConverter.GetBytes((ushort)(100 + i)), 0, 2); }
    Put(h, 14, groupId, g.ToArray()); Put(h, 24, 1, Encoding.UTF8.GetBytes(manifest)); Put(h, 16, 1, Version(version));
    if (!EndUpdateResource(h, false)) throw new System.ComponentModel.Win32Exception(); } }
'@
$version = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
Copy-Item "$out\bootstrap.exe" "$out\aero.new.exe" -Force
[AeroResources]::Apply("$out\aero.new.exe", "$root\crates\aero-app\assets\logo\aero.ico", (Get-Content "$root\scripts\aero.manifest" -Raw), $version, 32512)
Move-Item "$out\aero.new.exe" "$out\aero.exe" -Force
"$out\aero.exe"
