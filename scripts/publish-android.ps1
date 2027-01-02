# Publishes the packages made by gradlew assembleRelease in the public repository Aero-Releases.
# publish-android.ps1 -Notes <markdown file> [-WhatIf]
param([Parameter(Mandatory)][string]$Notes, [switch]$WhatIf)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$repo = 'https://github.com/mehmet-esat/Aero-Releases.git'
$Notes = (Resolve-Path $Notes).Path
$out = "$root\android\app\build\outputs\apk\release"
$version = (Get-Content "$out\output-metadata.json" -Raw | ConvertFrom-Json).elements[0].versionName
if (-not (Select-String -Path "$root\android\app\build.gradle.kts" -SimpleMatch "val release = `"$version`"" -Quiet)) { throw 'These packages are of another version: run assembleRelease again' }

# A phone takes an update only with the key of the copy that it has.
$cert = 'f8b81d06fe8e78bd34444ac76825f4bcae8716c441daafba70d6e93e3f3ed96e'
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { "$env:LOCALAPPDATA\Android\Sdk" }
if (-not $env:JAVA_HOME) { $env:JAVA_HOME = "$env:ProgramFiles\Android\Android Studio\jbr" }
$signer = Get-ChildItem "$sdk\build-tools\*\apksigner.bat" | Sort-Object FullName | Select-Object -Last 1
$files = [ordered]@{}
foreach ($abi in 'arm64-v8a', 'armeabi-v7a') {
  $apk = "$out\app-$abi-release.apk"
  if (-not ((& $signer verify --print-certs $apk) -match "SHA-256 digest: $cert")) { throw "$apk is not signed with Aero's key" }
  $files[$abi] = [ordered]@{
    url = "https://github.com/mehmet-esat/Aero-Releases/releases/download/android-v$version/Aero-$version-$abi.apk"
    sha256 = (Get-FileHash $apk).Hash.ToLower()
  }
}

function Invoke-Git { $ErrorActionPreference = 'Continue'; & git @args 2>&1 | ForEach-Object { "$_" }; if ($LASTEXITCODE) { throw "git $($args[0]) failed" } }
$work = "$root\target\releases-android"
if (Test-Path $work) { Remove-Item $work -Recurse -Force }
New-Item -ItemType Directory $work | Out-Null
Push-Location $work
try {
  Invoke-Git init -q -b main
  Invoke-Git config user.name 'mehmet-esat'
  Invoke-Git config user.email '205949535+mehmet-esat@users.noreply.github.com'
  Invoke-Git config core.autocrlf false
  Invoke-Git remote add origin $repo
  Invoke-Git fetch -q --depth 1 origin main
  Invoke-Git reset -q --hard FETCH_HEAD
  Copy-Item "$root\releases\*" $work -Recurse -Force
  Invoke-Git add -A
  if (git status --porcelain) { Invoke-Git commit -q -m "docs: files for Aero for Android $version" }

  $branch = "upload/android-v$version"
  Invoke-Git checkout -q -b $branch
  foreach ($abi in $files.Keys) {
    New-Item -ItemType Directory "parts\$abi" | Out-Null
    $in = [IO.File]::OpenRead("$out\app-$abi-release.apk")
    try {
      $buffer = New-Object byte[] (45MB)
      for ($i = 0; ($n = $in.Read($buffer, 0, $buffer.Length)) -gt 0; $i++) {
        $part = [IO.File]::Create("$work\parts\$abi\{0:d2}" -f $i); $part.Write($buffer, 0, $n); $part.Close()
      }
    } finally { $in.Close() }
  }
  # Without the byte order mark that Windows PowerShell writes; jq does not take it.
  [IO.File]::WriteAllText("$work\android.json", ([ordered]@{ version = $version; files = $files } | ConvertTo-Json -Depth 4))
  Copy-Item $Notes "$work\notes.md"
  Invoke-Git add -A
  Invoke-Git commit -q -m "Aero for Android $version"
  Invoke-Git log --format='%h %an %s' --stat
  if (-not $WhatIf) { Invoke-Git push -q origin main; Invoke-Git push -q origin $branch }
} finally { Pop-Location }
