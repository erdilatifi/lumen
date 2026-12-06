param(
    [Parameter(Mandatory = $true)][string]$Label,
    [string]$Backend = "nli-deberta-v3-xsmall",
    [string]$Assurance = "standard",
    [string]$Requests = "python/runs/cascade/primary.requests.jsonl",
    [string]$OutDir = "python/runs/cascade",
    [string]$Lumen = "target/release/lumen.exe"
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $OutDir | Out-Null
$out = (Resolve-Path -LiteralPath $OutDir).Path
$reports = Join-Path $out "$Label.reports.jsonl"
$log = Join-Path $out "$Label.stderr.txt"
$data = Join-Path ([System.IO.Path]::GetTempPath()) ("lumen-cascade-" + [guid]::NewGuid())
New-Item -ItemType Directory -Force $data | Out-Null
$env:LUMEN_DATA_DIR = $data

$started = Get-Date
$arguments = @("verify", $Requests, "--backend", $Backend, "--assurance", $Assurance, "--out", $reports)
$p = Start-Process -FilePath $Lumen -ArgumentList $arguments -NoNewWindow -PassThru -RedirectStandardError $log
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
$loaded = Select-String -Path $log -Pattern "verify: loaded (\S+) in ([\d.]+) ms" | Select-Object -Last 1
$timing = [ordered]@{
    label                  = $Label
    backend                = $Backend
    assurance              = $Assurance
    requests               = [int]$m[1].Value
    sentences              = [int]$m[2].Value
    seconds                = [double]$m[3].Value
    wall_seconds           = $wall
    sentences_per_s        = [double]$m[4].Value
    p50_ms                 = [double]$m[5].Value
    p95_ms                 = [double]$m[6].Value
    escalation_load_ms     = $(if ($loaded) { [double]$loaded.Matches[0].Groups[2].Value } else { $null })
    peak_working_set_bytes = $peak
    exit_code              = $p.ExitCode
    label_type             = "measured"
}
[System.IO.File]::WriteAllText((Join-Path $out "$Label.timing.json"), ($timing | ConvertTo-Json), (New-Object System.Text.UTF8Encoding $false))
$timing | ConvertTo-Json
