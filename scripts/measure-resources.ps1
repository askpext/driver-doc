param(
    [Parameter(Mandatory)][int]$AppProcessId,
    [ValidateRange(2, 60)][int]$Seconds = 15,
    [string]$OutputFile = 'artifacts/resources-idle.json'
)
$ErrorActionPreference = 'Stop'
$logicalCores = [Environment]::ProcessorCount
$samples = [System.Collections.Generic.List[object]]::new()
$appProcess = Get-Process -Id $AppProcessId
$clock = [Diagnostics.Stopwatch]::StartNew()
$previousTime = $clock.Elapsed.TotalSeconds
$previousCpu = $appProcess.TotalProcessorTime.TotalSeconds
for ($index = 0; $index -lt $Seconds; $index++) {
    Start-Sleep -Milliseconds 1000
    $appProcess.Refresh()
    if ($appProcess.HasExited) { throw 'The app exited during measurement.' }
    $now = $clock.Elapsed.TotalSeconds
    $cpu = $appProcess.TotalProcessorTime.TotalSeconds
    $samples.Add([pscustomobject]@{
        second = [math]::Round($now, 3)
        cpu_percent_of_machine = [math]::Round(100 * ($cpu - $previousCpu) / (($now - $previousTime) * $logicalCores), 4)
        resident_bytes = $appProcess.WorkingSet64
        private_committed_bytes = $appProcess.PrivateMemorySize64
        threads = $appProcess.Threads.Count
        handles = $appProcess.HandleCount
    })
    $previousTime = $now
    $previousCpu = $cpu
}
$gpu = $null
$gpuFailure = $null
try {
    $pattern = '(^|_)pid_' + $AppProcessId + '(_|$)'
    $gpuMemory = @(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory | Where-Object Name -Match $pattern)
    $gpuEngine = @(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine | Where-Object Name -Match $pattern)
    if ($gpuMemory.Count -gt 0) {
        $gpu = [pscustomobject]@{
            dedicated_bytes = ($gpuMemory | Measure-Object DedicatedUsage -Sum).Sum
            shared_bytes = ($gpuMemory | Measure-Object SharedUsage -Sum).Sum
            committed_bytes = ($gpuMemory | Measure-Object TotalCommitted -Sum).Sum
            busiest_engine_percent_at_read = ($gpuEngine | Measure-Object UtilizationPercentage -Maximum).Maximum
        }
    }
} catch { $gpuFailure = $_.Exception.Message }
$io = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$AppProcessId" |
    Select-Object IOReadBytesPersec, IOWriteBytesPersec, IODataBytesPersec
$network = $null
try {
    $tcp = @(Get-NetTCPConnection -OwningProcess $AppProcessId -ErrorAction SilentlyContinue)
    $udp = @(Get-NetUDPEndpoint -OwningProcess $AppProcessId -ErrorAction SilentlyContinue)
    $network = [pscustomobject]@{ tcp_connections_at_read = $tcp.Count; udp_endpoints_at_read = $udp.Count }
} catch { }
$projectRoot = Split-Path -Parent $PSScriptRoot
function Get-DirectoryBytes([string]$directory) {
    if (-not (Test-Path -LiteralPath $directory)) { return 0 }
    return (Get-ChildItem -LiteralPath $directory -File -Recurse -Force | Measure-Object Length -Sum).Sum
}
$report = [pscustomobject]@{
    captured_at = [DateTimeOffset]::Now.ToString('o')
    process_id = $AppProcessId
    executable = $appProcess.Path
    build = 'Current development build, not an optimized release'
    measurement = 'Idle app, one-second samples; CPU normalized across all logical processors. GPU, I/O and sockets are end-of-run snapshots. Child processes are excluded.'
    sample_duration_seconds = $samples[$samples.Count - 1].second
    logical_processors = $logicalCores
    cpu_average_percent = ($samples | Measure-Object cpu_percent_of_machine -Average).Average
    cpu_max_sample_percent = ($samples | Measure-Object cpu_percent_of_machine -Maximum).Maximum
    resident_average_bytes = ($samples | Measure-Object resident_bytes -Average).Average
    resident_min_bytes = ($samples | Measure-Object resident_bytes -Minimum).Minimum
    resident_max_bytes = ($samples | Measure-Object resident_bytes -Maximum).Maximum
    private_committed_average_bytes = ($samples | Measure-Object private_committed_bytes -Average).Average
    peak_resident_bytes_since_launch = $appProcess.PeakWorkingSet64
    threads = $appProcess.Threads.Count
    handles = $appProcess.HandleCount
    gpu = $gpu
    gpu_counter_error = $gpuFailure
    io_end_snapshot = $io
    network_end_snapshot = $network
    disk = [pscustomobject]@{
        executable_bytes = (Get-Item -LiteralPath $appProcess.Path).Length
        app_data_bytes = Get-DirectoryBytes (Join-Path $env:LOCALAPPDATA 'DriverDoc')
        build_artifacts_bytes = Get-DirectoryBytes (Join-Path $projectRoot 'target')
        checked_out_dependencies_bytes = Get-DirectoryBytes (Join-Path $projectRoot '.deps')
        entire_development_workspace_bytes = Get-DirectoryBytes $projectRoot
    }
    samples = $samples
}
$report | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $OutputFile -Encoding utf8
$report | Select-Object -ExcludeProperty samples | ConvertTo-Json -Depth 5
