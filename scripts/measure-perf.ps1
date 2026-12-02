<#
.SYNOPSIS
  Measures Fennec's startup time and idle memory (spec: < 1 s, < 150 MB).

.DESCRIPTION
  Starts Fennec, waits for its window, lets it idle, then sums the private
  working set ("Memory" in Task Manager) of the WHOLE process tree, including
  the WebView2 child processes. Prints a Markdown row for docs/performance.md
  and, with -Json, writes the numbers to a file.

  With -FuzzyList, measures instead the memory of the fuzzy file list
  (spec phase 2, "Memory use": < 20 MB above idle). A 300,000-file project
  is generated once in the temp folder (250,000 empty .uasset under
  Content/, 30,000 .h/.cpp under Source/, 20,000 files under Intermediate/),
  then the `fuzzy_memory` example of fennec-files walks it with the
  watcher running and reports how much its own memory grew.

.EXAMPLE
  ./scripts/measure-perf.ps1 -Exe target/release/fennec.exe
  ./scripts/measure-perf.ps1 -Exe target/release/fennec.exe -Open C:\Projects\Game
  ./scripts/measure-perf.ps1 -FuzzyList
  ./scripts/measure-perf.ps1 -FuzzyList -FuzzyProject C:\Projects\Powerz
#>
param(
  [string]$Exe = "target/release/fennec.exe",
  [int]$IdleSeconds = 10,
  [string]$Open = "",
  [string]$Json = "",
  [int]$Runs = 3,
  [switch]$FuzzyList,
  # Project to walk with -FuzzyList; default: the generated one.
  [string]$FuzzyProject = ""
)

$ErrorActionPreference = "Stop"

function New-GeneratedProject {
  $root = Join-Path ([System.IO.Path]::GetTempPath()) "fennec-perf-300k"
  $marker = Join-Path $root ".generated-300000"
  if (Test-Path $marker) { return $root }
  if (Test-Path $root) { Remove-Item $root -Recurse -Force }
  Write-Host "Generating 300,000 files in $root (once)..."
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  $new = { param($dir, $names) [void][System.IO.Directory]::CreateDirectory($dir); foreach ($n in $names) { [System.IO.File]::Create([System.IO.Path]::Combine($dir, $n)).Dispose() } }
  [void][System.IO.Directory]::CreateDirectory($root)
  [System.IO.File]::WriteAllText((Join-Path $root "Game.uproject"), "{}")
  $assets = 0..99 | ForEach-Object { "Asset$_.uasset" }
  for ($p = 0; $p -lt 50; $p++) {
    for ($s = 0; $s -lt 50; $s++) { & $new (Join-Path $root "Content\Pack$p\Sub$s") $assets }
  }
  $headers = 0..14 | ForEach-Object { "File$_.h" }
  $sources = 0..14 | ForEach-Object { "File$_.cpp" }
  for ($m = 0; $m -lt 100; $m++) {
    for ($s = 0; $s -lt 10; $s++) {
      & $new (Join-Path $root "Source\Module$m\Public\Sub$s") $headers
      & $new (Join-Path $root "Source\Module$m\Private\Sub$s") $sources
    }
  }
  $objs = 0..99 | ForEach-Object { "f$_.obj" }
  for ($o = 0; $o -lt 200; $o++) { & $new (Join-Path $root "Intermediate\Build\Win64\Obj$o") $objs }
  [System.IO.File]::WriteAllText($marker, "")
  Write-Host "Generated in $([int]$sw.Elapsed.TotalSeconds) s"
  return $root
}

if ($FuzzyList) {
  $project = if ($FuzzyProject) { (Resolve-Path $FuzzyProject).Path } else { New-GeneratedProject }
  cargo build --release -q -p fennec-files --example fuzzy_memory
  if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
  $results = @()
  for ($run = 1; $run -le $Runs; $run++) {
    $results += (& "target/release/examples/fuzzy_memory.exe" $project | ConvertFrom-Json)
  }
  $r = $results | Sort-Object { $_.private_after - $_.private_before } | Select-Object -Index ([math]::Floor($results.Count / 2))
  $privMb = [math]::Round(($r.private_after - $r.private_before) / 1MB, 1)
  $wsMb = [math]::Round(($r.ws_after - $r.ws_before) / 1MB, 1)
  Write-Host "Project: $project"
  Write-Host "Files kept in the fuzzy list: $($r.files)"
  Write-Host "Walk: $($r.walk_ms) ms (median run by memory, $Runs runs)"
  Write-Host "Memory above idle: $privMb MB private bytes, $wsMb MB working set"
  $pickerMb = [math]::Round(($r.private_picker - $r.private_after) / 1MB, 1)
  $closedMb = [math]::Round(($r.private_closed - $r.private_after) / 1MB, 1)
  Write-Host "Ctrl+P picker: built in $($r.picker_open_ms) ms, slowest query $($r.picker_query_ms) ms, +$pickerMb MB while open, $closedMb MB after close"
  Write-Host ""
  Write-Host "| $(Get-Date -Format yyyy-MM-dd) | $($r.files) | $($r.walk_ms) ms | $privMb MB | $wsMb MB |"
  Write-Host "| $(Get-Date -Format yyyy-MM-dd) | $($r.files) | $($r.picker_open_ms) ms | $($r.picker_query_ms) ms | $pickerMb MB | $closedMb MB |"
  if ($Json) {
    @{ files = $r.files; walk_ms = $r.walk_ms; private_mb = $privMb; working_set_mb = $wsMb;
       picker_open_ms = $r.picker_open_ms; picker_query_ms = $r.picker_query_ms; picker_mb = $pickerMb; picker_closed_mb = $closedMb } |
      ConvertTo-Json | Set-Content -Encoding utf8 $Json
  }
  return
}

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
