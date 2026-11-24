param(
    [Parameter(Mandatory = $true)][string]$Backend,
    [string]$Requests = "python/runs/bakeoff/sample.requests.jsonl",
    [string]$OutDir = "python/runs/bakeoff",
    [string]$Lumen = "target/release/lumen.exe",
    [string]$Weights = "int8",
    [int]$Limit = 0
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $OutDir | Out-Null
$source = $Requests
if ($Limit -gt 0) {
    $source = Join-Path $OutDir "$Backend.first$Limit.requests.jsonl"
    [System.IO.File]::WriteAllLines((Resolve-Path -LiteralPath $OutDir).Path + "\$Backend.first$Limit.requests.jsonl", [string[]](Get-Content -Encoding UTF8 $Requests -TotalCount $Limit), (New-Object System.Text.UTF8Encoding $false))
}
$suffix = if ($Limit -gt 0) { ".first$Limit" } else { "" }
$reports = Join-Path $OutDir "$Backend$suffix.reports.jsonl"
$log = Join-Path $OutDir "$Backend$suffix.stderr.txt"
$data = Join-Path ([System.IO.Path]::GetTempPath()) ("lumen-bakeoff-" + [guid]::NewGuid())
New-Item -ItemType Directory -Force $data | Out-Null
$env:LUMEN_DATA_DIR = $data

$started = Get-Date
$p = Start-Process -FilePath $Lumen -ArgumentList @("verify", $source, "--backend", $Backend, "--out", $reports) `
    -NoNewWindow -PassThru -RedirectStandardError $log
$null = $p.Handle
$peak = 0
while (-not $p.HasExited) {
    try { $p.Refresh(); if ($p.PeakWorkingSet64 -gt $peak) { $peak = $p.PeakWorkingSet64 } } catch {}
    Start-Sleep -Milliseconds 100
}
$p.WaitForExit()
$wall = ((Get-Date) - $started).TotalSeconds
Remove-Item -Recurse -Force $data

$summary = Select-String -Path $log -Pattern "verify: (\d+) requests, (\d+) sentences, ([\d.]+) s, ([\d.]+) sentences/s, p50 ([\d.]+) ms, p95 ([\d.]+) ms" |
    Select-Object -Last 1
if (-not $summary) { throw "no verify summary in $log (exit $($p.ExitCode))" }
$m = $summary.Matches[0].Groups
$models = Join-Path $HOME ".cache/lumen/models/$Backend"
$disk = if (Test-Path $models) { (Get-ChildItem -Recurse -File $models | Measure-Object Length -Sum).Sum } else { 0 }
$timing = [ordered]@{
    backend                = $Backend
    requests               = [int]$m[1].Value
    sentences              = [int]$m[2].Value
    seconds                = [double]$m[3].Value
    wall_seconds           = $wall
    sentences_per_s        = [double]$m[4].Value
    p50_ms                 = [double]$m[5].Value
    p95_ms                 = [double]$m[6].Value
    peak_working_set_bytes = $peak
    disk_bytes             = $disk
    weights                = $(if ($disk -eq 0) { "none" } else { $Weights })
    exit_code              = $p.ExitCode
    label_type             = "measured"
}
[System.IO.File]::WriteAllText((Resolve-Path -LiteralPath $OutDir).Path + "\$Backend$suffix.timing.json", ($timing | ConvertTo-Json), (New-Object System.Text.UTF8Encoding $false))
$timing | ConvertTo-Json
