# Starts Aero the way a user does (no debugging port), with and without a
# page, and checks that pages get a process and that the window closes, also right after start.
# check-start.ps1 -ProfileDir <new dir> [-Exe path] [-Url https://example.com]
param([Parameter(Mandatory)][string]$ProfileDir, [string]$Exe = "$PSScriptRoot\..\target\release\aero.exe",
  [string]$Url = 'https://example.com', [int[]]$Waits = @(0, 200, 1000, 2500), [string[]]$ExtraArgs = @())
. "$PSScriptRoot\aero-window.ps1"
$bad = 0
foreach ($page in '', $Url) { foreach ($w in $Waits) {
  $list = @('--profile', $ProfileDir) + $ExtraArgs; if ($page) { $list += $page }
  $p = Start-Process $Exe -ArgumentList $list -PassThru -WindowStyle Minimized -RedirectStandardError "$ProfileDir.log"
  $null = $p.Handle
  for ($i = 0; $i -lt 500 -and -not $p.HasExited -and [AeroWindow]::Find($p.Id) -eq 0; $i++) { Start-Sleep -Milliseconds 10 }
  Start-Sleep -Milliseconds $w
  $pages = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)" | Where-Object CommandLine -match '--type=renderer').Count
  if (-not $p.HasExited) { [AeroWindow]::Close($p.Id) | Out-Null }
  $t = Get-Date; $closed = $p.WaitForExit(6000)
  $ok = $closed -and $p.ExitCode -eq 0 -and (-not $page -or $w -lt 1000 -or $pages -gt 0)
  if (-not $ok) { $bad++ }
  '{0,-5} page: {1,-3} closed after {2,4} ms: {3} in {4:N0} ms, {5} renderers' -f $(if ($ok) { 'ok' } else { 'BAD' }), $(if ($page) { 'yes' } else { 'no' }), $w, $closed, ((Get-Date) - $t).TotalMilliseconds, $pages
  if (-not $closed) { "still running: pid $($p.Id)"; exit 1 }
} }
exit $bad
