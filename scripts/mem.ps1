# Sums Task Manager "Memory" (private working set) over every aero.exe process.
$total = 0
Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $_.Name -like 'aero*' } | ForEach-Object {
  $mb = [math]::Round($_.WorkingSetPrivate / 1MB, 1); $total += $_.WorkingSetPrivate
  "{0,-10} {1,8} MB" -f $_.IDProcess, $mb
}
"TOTAL {0} MB" -f [math]::Round($total / 1MB, 1)
