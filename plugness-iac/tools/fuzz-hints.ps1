param([int]$Seconds = 60)
$ErrorActionPreference = 'Stop'
if ($Seconds -lt 1) { throw 'Seconds must be positive' }
$workspace = Split-Path $PSScriptRoot
$logs = Join-Path $workspace 'evidence'
New-Item -ItemType Directory -Force $logs | Out-Null
$exe = Join-Path $workspace 'target/debug/examples/hints_fuzz.exe'
$process = Start-Process -FilePath $exe -ArgumentList $Seconds -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $logs 'hints-fuzz-windows.stdout.log') -RedirectStandardError (Join-Path $logs 'hints-fuzz-windows.stderr.log')
$timer = [Diagnostics.Stopwatch]::StartNew()
$peak = 0L
try {
    while (-not $process.HasExited) {
        $process.Refresh()
        $peak = [Math]::Max($peak, $process.PeakWorkingSet64)
        if ($peak -gt 256MB) { throw 'Hints fuzz exceeded 256 MiB working set' }
        if ($timer.Elapsed.TotalSeconds -gt $Seconds + 15) { throw 'Hints fuzz campaign timeout' }
        Start-Sleep -Milliseconds 100
    }
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { throw "Hints fuzz failed: exit $($process.ExitCode)" }
    "PASS duration_seconds=$Seconds peak_working_set_bytes=$peak memory_sampling_ms=100" | Tee-Object -FilePath (Join-Path $logs 'hints-fuzz-supervisor.log')
    Get-Content (Join-Path $logs 'hints-fuzz-windows.stdout.log')
} finally {
    if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
    $process.Dispose()
}






