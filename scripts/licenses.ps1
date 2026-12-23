# Writes the licences of all that is built into aero.dll to one page, which the installer
# puts beside Aero (installer\Lisanslar.html is the frame). Called by package.ps1.
# Stops if a package has no licence text, so that a new one cannot be forgotten.
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
. "$PSScriptRoot\env.ps1"
# -match would compare as the language of Windows does: in Turkish, LICENSE is not "license".
function Test-LicenseName([string]$Name) { [regex]::IsMatch($Name, '^(licen[sc]e|copying|notice|unlicense|copyright)', 'IgnoreCase, CultureInvariant') }
function Protect-Html([string]$Text) { [Net.WebUtility]::HtmlEncode($Text) }

$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$sources = (Get-ChildItem "$cargo\registry\src" -Directory).FullName
$tree = cargo tree --manifest-path "$root\Cargo.toml" --locked -p aero-app -e normal --target x86_64-pc-windows-msvc --prefix none --format '{p}|{l}'
if ($LASTEXITCODE) { throw 'cargo tree failed' }

$packages = foreach ($line in $tree -replace ' \(\*\)$' | Sort-Object -Unique) {
  $what, $license = $line -split '\|'
  $name, $version = ($what -split ' ')[0, 1]
  $version = $version.TrimStart('v')
  if ($name -like 'aero-*') { continue }
  $folder = if ($what -match '\((\w:\\.+)\)$') { $Matches[1] } else { $sources | ForEach-Object { "$_\$name-$version" } | Where-Object { Test-Path $_ } | Select-Object -First 1 }
  if (-not $folder) { throw "$name $version is not in Cargo's folder" }
  $files = Get-ChildItem $folder -File | Where-Object { Test-LicenseName $_.Name } | Sort-Object Name
  # The parts of iced come without the text; it is that of our copy of its renderer.
  if (-not $files -and $name -like 'iced*') { $files = Get-Item "$root\vendor\iced_tiny_skia\LICENSE" }
  [pscustomobject]@{ Name = $name; Version = $version; License = $license; Texts = @($files | ForEach-Object { [IO.File]::ReadAllText($_.FullName).Replace("`r", '').Trim() }) }
}

# For those that only name their licence: the text as others bring it along.
$all = $packages.Texts
$standard = [ordered]@{
  'Apache-2.0' = $all | Where-Object { $_ -cmatch '^\s*Apache License\s+Version 2\.0' -and $_ -cmatch 'APPENDIX' } | Select-Object -First 1
  'MPL-2.0'    = $all | Where-Object { $_ -cmatch '^\s*Mozilla Public License,? Version 2\.0' } | Select-Object -First 1
  'BSL-1.0'    = $all | Where-Object { $_ -cmatch '^\s*Boost Software License' } | Select-Object -First 1
}
$mit = $all | Where-Object { $_ -cmatch 'Permission is hereby granted, free of charge' -and $_ -cmatch 'THE SOFTWARE IS PROVIDED' } | Select-Object -First 1
$mit = $mit.Substring($mit.IndexOf('Permission is hereby granted'))
foreach ($p in $packages | Where-Object { -not $_.Texts }) {
  $known = $standard.Keys | Where-Object { $p.License -cmatch [regex]::Escape($_) } | Select-Object -First 1
  $p.Texts = if ($known) { @($standard[$known]) } elseif ($p.License -cmatch 'MIT') { @("Copyright (c) the authors of $($p.Name)`n`n$mit") }
  if (-not ($p.Texts | Where-Object { $_ })) { throw "$($p.Name) $($p.Version) ($($p.License)) has no licence text" }
}

# Many share one text, which then stands once.
$html = New-Object Text.StringBuilder
foreach ($group in $packages | Group-Object { $_.Texts -join "`n`n----------`n`n" } | Sort-Object { $_.Group[0].Name }) {
  $names = $group.Group | ForEach-Object { '<a href="https://crates.io/crates/{0}/{1}">{0} {1}</a> ({2})' -f $_.Name, $_.Version, (Protect-Html $_.License) }
  [void]$html.AppendLine("<details><summary>$($names -join ', ')</summary><pre>$(Protect-Html $group.Name)</pre></details>")
}
$photos = [IO.File]::ReadAllLines("$root\crates\aero-app\assets\PHOTOS.md") | Where-Object { $_ -match '^\| `' } | ForEach-Object {
  $by, $url = ($_.Trim('| ') -split '\s*\|\s*')[1, 2]
  '<tr><td>{0}</td><td><a href="{1}">{1}</a></td></tr>' -f (Protect-Html $by), (Protect-Html $url)
}
$page = [IO.File]::ReadAllText("$root\installer\Lisanslar.html")
$page = $page.Replace('{{AERO}}', (Protect-Html ([IO.File]::ReadAllText("$root\LICENSE")).Trim())).Replace('{{PHOTOS}}', ($photos -join "`n")).Replace('{{PACKAGES}}', $html.ToString())
if ($page.IndexOf("Users\$env:USERNAME", [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw 'The page holds a path of this computer' }
[IO.File]::WriteAllText($Out, $page)
'{0} packages, {1} photos, {2:N0} KB' -f @($packages).Count, @($photos).Count, ((Get-Item $Out).Length / 1KB)
