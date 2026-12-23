# Publishes dist\Aero-Setup-<version>.exe and dist\latest.json (made by package.ps1) in the
# public repository Aero-Releases, where installed copies of Aero look for updates.
# publish.ps1 -Notes <markdown file> [-WhatIf]
param([Parameter(Mandatory)][string]$Notes, [switch]$WhatIf)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$repo = 'https://github.com/mehmet-esat/Aero-Releases.git'
$Notes = (Resolve-Path $Notes).Path
$latest = Get-Content "$root\dist\latest.json" -Raw | ConvertFrom-Json
$setup = "$root\dist\$($latest.file)"
if ((Get-FileHash $setup).Hash -ne $latest.sha256) { throw 'latest.json does not belong to this installer: run package.ps1 again' }
if (-not $latest.signature) { throw 'latest.json is not signed: make or restore the key with update-key.ps1 and run package.ps1 again' }
& "$PSScriptRoot\update-key.ps1" check $latest.version $latest.file $latest.sha256 $latest.signature

# What goes out is public: no name of the Windows account may be in it.
$keys = Get-Content "$root\crates\aero-app\assets\update-key.txt" | Where-Object { $_ }
foreach ($f in 'aero.dll', 'aero.exe') {
  $bytes = [IO.File]::ReadAllBytes("$root\target\package\Aero\$f")
  $text = [Text.Encoding]::GetEncoding(28591).GetString($bytes)
  # One that does not know the keys would never take an update again.
  if ($f -eq 'aero.dll' -and ($keys | Where-Object { $text.IndexOf($_, [StringComparison]::Ordinal) -lt 0 })) { throw 'aero.dll was built before update-key.txt: run package.ps1 without -NoBuild' }
  foreach ($t in $text, $text.Replace("`0", '')) {
    if ($t.IndexOf("Users\$env:USERNAME", [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "$f holds paths of this computer: build it with scripts\build.ps1" }
  }
}

function Invoke-Git { $ErrorActionPreference = 'Continue'; & git @args 2>&1 | ForEach-Object { "$_" }; if ($LASTEXITCODE) { throw "git $($args[0]) failed" } }
$work = "$root\target\releases"
if (Test-Path $work) { Remove-Item $work -Recurse -Force }
New-Item -ItemType Directory $work | Out-Null
Push-Location $work
try {
  Invoke-Git init -q -b main
  Invoke-Git config user.name 'mehmet-esat'
  # GitHub's address for the account; the real one would be public.
  Invoke-Git config user.email '205949535+mehmet-esat@users.noreply.github.com'
  Invoke-Git config core.autocrlf false
  Invoke-Git remote add origin $repo
  if (git ls-remote --heads origin main) { Invoke-Git fetch -q --depth 1 origin main; Invoke-Git reset -q --hard FETCH_HEAD }
  Copy-Item "$root\releases\*" $work -Recurse -Force
  Invoke-Git add -A
  if (git status --porcelain) { Invoke-Git commit -q -m "docs: files for Aero $($latest.version)" }

  Invoke-Git checkout -q -b "upload/v$($latest.version)"
  New-Item -ItemType Directory parts | Out-Null
  $in = [IO.File]::OpenRead($setup)
  try {
    $buffer = New-Object byte[] (45MB)
    for ($i = 0; ($n = $in.Read($buffer, 0, $buffer.Length)) -gt 0; $i++) {
      $out = [IO.File]::Create("$work\parts\{0:d2}" -f $i); $out.Write($buffer, 0, $n); $out.Close()
    }
  } finally { $in.Close() }
  Copy-Item "$root\dist\latest.json" $work
  Copy-Item $Notes "$work\notes.md"
  Invoke-Git add -A
  Invoke-Git commit -q -m "Aero $($latest.version)"
  Invoke-Git log --format='%h %an <%ae> %s' --stat
  if (-not $WhatIf) { Invoke-Git push -q origin main; Invoke-Git push -q origin "upload/v$($latest.version)" }
} finally { Pop-Location }
