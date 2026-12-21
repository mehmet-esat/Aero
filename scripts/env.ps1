# Dot-source before building:  . .\scripts\env.ps1
$root = Split-Path -Parent $PSScriptRoot
$env:PATH = "$root\tools\ninja;$root\tools\cmake\bin;$env:PATH"
