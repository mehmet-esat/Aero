# Makes dist\Aero-Setup-<version>.exe. Needs NSIS 3 (makensis.exe).
# -NoBuild packs what the last build left behind. Signs everything if AERO_SIGN is set, see sign.ps1.
# -Try makes one to look at, dist\Aero-Setup-<version>-try.exe, and touches nothing else.
param([switch]$NoBuild, [switch]$Try)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $NoBuild) { & "$PSScriptRoot\build.ps1"; if ($LASTEXITCODE) { exit $LASTEXITCODE } }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$root\target" }
$from = "$target\release"
$version = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
$makensis = @((Get-Command makensis -ErrorAction SilentlyContinue).Source, "${env:ProgramFiles(x86)}\NSIS\makensis.exe") +
  @(Get-ChildItem "$env:LOCALAPPDATA\tauri\NSIS*\makensis.exe" -ErrorAction SilentlyContinue | ForEach-Object FullName) |
  Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $makensis) { throw 'makensis.exe not found: install NSIS 3 (https://nsis.sourceforge.io)' }

# Outside dist: there the installer is the only thing to start.
$stage = "$target\package\$(if ($Try) { 'try' } else { 'Aero' })"
$out = "$root\dist\Aero-Setup-$version$(if ($Try) { '-try' }).exe"
if (-not $Try -and (git -C $root tag --list "v$version")) { throw "$version is published already: raise the version in Cargo.toml, or use -Try" }
# Before anything is deleted: somebody may be using the copy from the last time.
if (Get-Process aero -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$stage\*" }) { throw "An Aero from $stage is running: close it first" }
if (Test-Path $out) { Remove-Item $out }  # fails while another run still writes it
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory "$stage\locales", "$root\dist" -Force | Out-Null
$files = 'aero.exe', 'aero.dll', 'libcef.dll', 'chrome_elf.dll', 'd3dcompiler_47.dll', 'dxcompiler.dll', 'vk_swiftshader.dll',
  'vk_swiftshader_icd.json', 'vulkan-1.dll', 'icudtl.dat', 'v8_context_snapshot.bin', 'resources.pak', 'chrome_100_percent.pak', 'chrome_200_percent.pak'
foreach ($f in $files) { Copy-Item "$from\$f" $stage }
# Chromium's own dialogs, for the languages in crates\aero-core\src\lang.
$languages = Get-ChildItem "$root\crates\aero-core\src\lang\*.rs" -Exclude mod.rs | ForEach-Object { [regex]::Match((Get-Content $_ -Raw), 'chromium: "([^"]+)"').Groups[1].Value }
foreach ($l in $languages) { Copy-Item "$from\locales\$l.pak", "$from\locales\${l}_*.pak" "$stage\locales" }
Copy-Item "$from\CREDITS.html" "$stage\Chromium-CREDITS.html"
Copy-Item "$root\LICENSE" "$stage\LICENSE.txt"
Copy-Item "$root\installer\Gizlilik.html", "$root\installer\Privacy.html" $stage
& "$PSScriptRoot\licenses.ps1" -Out "$stage\Lisanslar.html"

# All that nobody has signed yet: Aero does not start if only some of its files are signed.
$sign = @()
if ($env:AERO_SIGN) {
  & "$PSScriptRoot\sign.ps1" (Get-ChildItem $stage -Recurse -Include *.exe, *.dll | Where-Object { (Get-AuthenticodeSignature $_.FullName).Status -eq 'NotSigned' } | ForEach-Object FullName)
  $sign = "/DSIGN=$PSScriptRoot\sign.ps1"
}

# The uninstaller removes exactly these files.
$rel = Get-ChildItem $stage -Recurse -File | ForEach-Object { $_.FullName.Substring($stage.Length + 1) }
(@($rel | ForEach-Object { "Delete `"`$INSTDIR\$_`"" }) + 'RMDir "$INSTDIR\locales"') | Set-Content "$stage.remove.nsh" -Encoding utf8
& $makensis /V2 /INPUTCHARSET UTF8 @sign "/DVERSION=$version" "/DSTAGE=$stage" "/DOUT=$out" "/DICON=$root\crates\aero-app\assets\logo\aero.ico" "$root\installer\aero.nsi"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
if ($env:AERO_SIGN) { & "$PSScriptRoot\sign.ps1" $out }
# What Aero reads to find a newer version, see update.rs. Published beside the installer.
$hash = (Get-FileHash $out).Hash.ToLower()
if ($Try) { '{0}  {1:N0} MB' -f $out, ((Get-Item $out).Length / 1MB); return }
$latest = @{ version = $version; file = (Split-Path $out -Leaf); sha256 = $hash }
if (Get-ChildItem Cert:\CurrentUser\My | Where-Object Subject -eq 'CN=Aero update key') { $latest.signature = & "$PSScriptRoot\update-key.ps1" sign $version $latest.file $hash }
else { Write-Warning 'No update key on this computer (scripts\update-key.ps1): this installer can be tried, not published.' }
[IO.File]::WriteAllText("$root\dist\latest.json", ($latest | ConvertTo-Json))
'{0}  {1:N0} MB  sha256 {2}' -f $out, ((Get-Item $out).Length / 1MB), $hash
