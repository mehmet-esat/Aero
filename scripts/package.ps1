# Makes dist\Aero-Setup-<version>.exe. Needs NSIS 3 (makensis.exe).
# -NoBuild packs what the last build left behind.
param([switch]$NoBuild)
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
$stage = "$target\package\Aero"
$out = "$root\dist\Aero-Setup-$version.exe"
if (Test-Path $out) { Remove-Item $out }  # fails while another run still writes it
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory "$stage\locales", "$root\dist" -Force | Out-Null
$files = 'aero.exe', 'aero.dll', 'libcef.dll', 'chrome_elf.dll', 'd3dcompiler_47.dll', 'dxcompiler.dll', 'vk_swiftshader.dll',
  'vk_swiftshader_icd.json', 'vulkan-1.dll', 'icudtl.dat', 'v8_context_snapshot.bin', 'resources.pak', 'chrome_100_percent.pak', 'chrome_200_percent.pak'
foreach ($f in $files) { Copy-Item "$from\$f" $stage }
Copy-Item "$from\locales\en-US*.pak", "$from\locales\tr*.pak" "$stage\locales"
Copy-Item "$from\CREDITS.html" "$stage\Chromium-CREDITS.html"
Copy-Item "$root\LICENSE" "$stage\LICENSE.txt"

# The uninstaller removes exactly these files.
$rel = Get-ChildItem $stage -Recurse -File | ForEach-Object { $_.FullName.Substring($stage.Length + 1) }
(@($rel | ForEach-Object { "Delete `"`$INSTDIR\$_`"" }) + 'RMDir "$INSTDIR\locales"') | Set-Content "$stage.remove.nsh" -Encoding utf8
& $makensis /V2 /INPUTCHARSET UTF8 "/DVERSION=$version" "/DSTAGE=$stage" "/DOUT=$out" "/DICON=$root\crates\aero-app\assets\logo\aero.ico" "$root\installer\aero.nsi"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
# What Aero reads to find a newer version, see update.rs. Published beside the installer.
$hash = (Get-FileHash $out).Hash.ToLower()
[IO.File]::WriteAllText("$root\dist\latest.json", (@{ version = $version; file = (Split-Path $out -Leaf); sha256 = $hash } | ConvertTo-Json))
'{0}  {1:N0} MB  sha256 {2}' -f $out, ((Get-Item $out).Length / 1MB), $hash
