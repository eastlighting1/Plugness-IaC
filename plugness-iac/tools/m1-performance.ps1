param([int]$MaxMiB = 256, [string]$Executable = '')
$ErrorActionPreference = 'Stop'
$workspace = Split-Path $PSScriptRoot
$logs = Join-Path $workspace 'evidence'
New-Item -ItemType Directory -Force $logs | Out-Null
$exe = if ($Executable) { (Resolve-Path -LiteralPath $Executable).Path } else { Join-Path $workspace 'target/debug/examples/m1_performance.exe' }
$process = Start-Process -FilePath $exe -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $logs 'm1-performance-windows.jsonl') -RedirectStandardError (Join-Path $logs 'm1-performance-windows.stderr.log')
$timer = [Diagnostics.Stopwatch]::StartNew()
$peak = 0L
try {
    while (-not $process.HasExited) {
        $process.Refresh()
        $peak = [Math]::Max($peak, $process.PeakWorkingSet64)
        if ($MaxMiB -gt 0 -and $peak -gt $MaxMiB * 1MB) { throw "Performance harness exceeded $MaxMiB MiB" }
        if ($timer.Elapsed.TotalSeconds -gt 180) { throw 'Performance harness total timeout' }
        Start-Sleep -Milliseconds 100
    }
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { throw "Performance harness failed: exit $($process.ExitCode)" }
    "PASS peak_working_set_bytes=$peak memory_sampling_ms=100" | Tee-Object -FilePath (Join-Path $logs 'm1-performance-supervisor.log')
    Get-Content (Join-Path $logs 'm1-performance-windows.jsonl')
} finally {
    if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
    $process.Dispose()
}
