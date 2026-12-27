# Opens pages in a scratch profile and prints Aero's memory (private working set of the
# whole process tree) while it settles: measure.ps1 -ProfileDir <dir> [-Urls a,b] [-Seconds 120] [-ExtraArgs ...]
# -Exe measures another build. -Keep leaves Aero running. Without -Urls the five-site scenario from the plan is used; -Urls @() measures an empty tab.
param(
  [Parameter(Mandatory)][string]$ProfileDir,
  [string[]]$Urls = @('https://tr.wikipedia.org/wiki/Rust_(programlama_dili)', 'https://github.com/rust-lang/rust',
    'https://news.ycombinator.com', 'https://doc.rust-lang.org/book/', 'https://www.bbc.com/news'),
  [int]$Seconds = 120, [int]$Every = 30, [string[]]$ExtraArgs = @(), [switch]$Keep,
  [string]$Exe = "$PSScriptRoot\..\target\release\aero.exe"
)
. "$PSScriptRoot\aero-window.ps1"
$list = @('--profile', $ProfileDir) + $ExtraArgs
if ($Urls) { $list += '--open-urls'; $list += $Urls }
$p = Start-Process $Exe -ArgumentList $list -PassThru -RedirectStandardError "$ProfileDir.log"
function Get-Tree {
  $all = @(Get-CimInstance Win32_Process -Filter "Name='aero.exe' or Name='msedgewebview2.exe'")
  $procs = @($all | Where-Object { $_.ProcessId -eq $p.Id -or $_.ParentProcessId -eq $p.Id })
  # WebView2's main process is a child of Aero, the others are children of that one.
  $web = @($procs | Where-Object Name -eq 'msedgewebview2.exe' | ForEach-Object ProcessId)
  $procs += @($all | Where-Object { $web -contains $_.ParentProcessId })
  $perf = @{}
  Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $_.Name -like 'aero*' -or $_.Name -like 'msedgewebview2*' } | ForEach-Object { $perf[[int]$_.IDProcess] = $_.WorkingSetPrivate }
  foreach ($x in $procs) {
    $kind = if ($x.CommandLine -match '--type=([\w-]+)') { $Matches[1] } elseif ($x.Name -eq 'aero.exe') { 'browser' } else { 'webview2' }
    [pscustomobject]@{ Kind = $kind; MB = [math]::Round($perf[[int]$x.ProcessId] / 1MB, 1) }
  }
}
for ($t = $Every; $t -le $Seconds; $t += $Every) {
  $wait = $t - ((Get-Date) - $p.StartTime).TotalSeconds
  if ($wait -gt 0) { Start-Sleep -Milliseconds ($wait * 1000) }
  $tree = @(Get-Tree)
  "{0,4} s  {1,6:N1} MB  {2} processes, {3} renderers" -f $t, ($tree | Measure-Object MB -Sum).Sum, $tree.Count, @($tree | Where-Object Kind -eq 'renderer').Count
}
($tree | Sort-Object MB -Descending | ForEach-Object { "$($_.Kind) $($_.MB)" }) -join ' | '
if ($Keep) { "pid $($p.Id)" } else { [AeroWindow]::Close($p.Id) | Out-Null; if (-not $p.WaitForExit(6000)) { 'did not close in 6 s' } }
