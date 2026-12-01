<#
.SYNOPSIS
  Measures Fennec's startup time and idle memory (spec: < 1 s, < 150 MB).

.DESCRIPTION
  Starts Fennec, waits for its window, lets it idle, then sums the private
  working set ("Memory" in Task Manager) of the WHOLE process tree, including
  the WebView2 child processes. Prints a Markdown row for docs/performance.md
  and, with -Json, writes the numbers to a file.

.EXAMPLE
  ./scripts/measure-perf.ps1 -Exe target/release/fennec.exe
  ./scripts/measure-perf.ps1 -Exe target/release/fennec.exe -Open C:\Projects\Game
#>
param(
  [string]$Exe = "target/release/fennec.exe",
  [int]$IdleSeconds = 10,
  [string]$Open = "",
  [string]$Json = "",
  [int]$Runs = 3
)

$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path

function Get-ProcessTree([int]$RootId) {
  $all = Get-CimInstance Win32_Process
  $ids = [System.Collections.Generic.List[int]]::new()
  $ids.Add($RootId)
  $i = 0
  while ($i -lt $ids.Count) {
    $parent = $ids[$i]
    foreach ($p in $all | Where-Object { $_.ParentProcessId -eq $parent }) { $ids.Add([int]$p.ProcessId) }
    $i++
  }
  return $ids
}

function Get-PrivateWorkingSet([int[]]$Ids) {
  $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process
  $sum = 0
  foreach ($p in $perf) { if ($Ids -contains [int]$p.IDProcess) { $sum += [int64]$p.WorkingSetPrivate } }
  return $sum
}

$startups = @()
$memories = @()
$processes = 0
for ($run = 1; $run -le $Runs; $run++) {
  $marker = Join-Path ([System.IO.Path]::GetTempPath()) "fennec-startup-$PID.txt"
  Remove-Item $marker -ErrorAction SilentlyContinue
  $env:FENNEC_STARTUP_FILE = $marker
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  $argList = @()
  if ($Open) { $argList = @("`"$Open`"") }
  $proc = if ($argList.Count) { Start-Process $Exe -ArgumentList $argList -PassThru } else { Start-Process $Exe -PassThru }
  while ($proc.MainWindowHandle -eq 0 -and $sw.Elapsed.TotalSeconds -lt 30) {
    Start-Sleep -Milliseconds 10
    $proc.Refresh()
  }
  # Time until the UI is loaded (written by Fennec), else window creation.
  while (-not (Test-Path $marker) -and $sw.Elapsed.TotalSeconds -lt 30) { Start-Sleep -Milliseconds 10 }
  $startups += if (Test-Path $marker) { [int](Get-Content $marker) } else { $sw.ElapsedMilliseconds }
  Start-Sleep -Seconds $IdleSeconds
  $tree = Get-ProcessTree $proc.Id
  $processes = $tree.Count
  $memories += (Get-PrivateWorkingSet $tree)
  # Close the whole tree before the next run.
  foreach ($id in $tree) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 2
}

$startupMs = [int](($startups | Sort-Object)[[math]::Floor($startups.Count / 2)])
$memMb = [math]::Round((($memories | Sort-Object)[[math]::Floor($memories.Count / 2)]) / 1MB, 1)
$size = [math]::Round((Get-Item $Exe).Length / 1MB, 1)
$version = (Get-Item $Exe).VersionInfo.ProductVersion

Write-Host "Startup (UI loaded, median of $Runs): $startupMs ms"
Write-Host "Idle memory after $IdleSeconds s (private working set, $processes processes): $memMb MB"
Write-Host "Binary size: $size MB"
Write-Host ""
Write-Host "| $version | $(Get-Date -Format yyyy-MM-dd) | $startupMs ms | $memMb MB | $processes | $size MB |"

if ($Json) {
  @{ version = $version; startup_ms = $startupMs; idle_mb = $memMb; processes = $processes; binary_mb = $size } |
    ConvertTo-Json | Set-Content -Encoding utf8 $Json
}
