param(
    [Parameter(Mandatory = $true)][string]$Name,
    [Parameter(Mandatory = $true)][string]$Pipeline,
    [Parameter(Mandatory = $true)][string[]]$Sets,
    [Parameter(Mandatory = $true)][int]$Generation,
    [string]$OutOfScope = "",
    [switch]$NoRelevance,
    [string]$Lumen = "target/release/lumen.exe",
    [string]$DataDir = ".lumen",
    [string]$Notes = "",
    [string[]]$Indexes = @(),
    [int]$Port = 7700,
    [string[]]$Extra = @()
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "../..")).Path
$lumen = (Resolve-Path -LiteralPath $Lumen).Path
$data = (Resolve-Path -LiteralPath $DataDir).Path
$out = Join-Path $root "python/runs/trust/$Name"
New-Item -ItemType Directory -Force $out | Out-Null
$env:LUMEN_RATE_PER_MINUTE = "100000"
$env:LUMEN_PIPELINE = $Pipeline
$env:LUMEN_LLM_PROVIDER = "mock"

$mock = Start-Process -FilePath $lumen -ArgumentList @("mock-llm", "--port", "7701", "--delay-ms", "0") -NoNewWindow -PassThru -RedirectStandardError (Join-Path $out "mock.stderr.txt")
$serve = Start-Process -FilePath $lumen -ArgumentList @("serve", "--port", "$Port", "--data-dir", $data) -WorkingDirectory $root -NoNewWindow -PassThru -RedirectStandardError (Join-Path $out "serve.stderr.txt")
$null = $serve.Handle
try {
    $ready = $false
    foreach ($i in 1..120) {
        try { Invoke-RestMethod http://127.0.0.1:$Port/health -TimeoutSec 2 | Out-Null; $ready = $true; break } catch { Start-Sleep -Seconds 1 }
    }
    if (-not $ready) { throw "server did not answer /health" }
    foreach ($pair in $Indexes) {
        $collection, $pipeline = $pair -split "=", 2
        $built = Invoke-RestMethod "http://127.0.0.1:$Port/v1/collections/$collection/indexes"
        $index = $built | Where-Object { $_.pipeline -eq $pipeline -and $_.status -eq "ready" } | Select-Object -First 1
        if (-not $index) { throw "no ready $pipeline index in $collection" }
        $collections = Invoke-RestMethod "http://127.0.0.1:$Port/v1/collections"
        $id = ($collections | Where-Object { $_.name -eq $collection }).id
        Invoke-RestMethod -Method Patch "http://127.0.0.1:$Port/v1/collections/$id" -ContentType "application/json" -Body (@{ default_index_id = $index.id } | ConvertTo-Json) | Out-Null
    }
    $arguments = @("run", "lumen-lab", "--url", "http://127.0.0.1:$Port", "trust", "--name", $Name, "--sets") + $Sets + @("--generation", "$Generation", "--notes", "`"$Notes`"")
    if ($OutOfScope) { $arguments += @("--out-of-scope", (Join-Path $root $OutOfScope)) }
    if ($NoRelevance) { $arguments += "--no-relevance" }
    $arguments += $Extra
    $probe = Start-Process -FilePath "uv" -ArgumentList $arguments -WorkingDirectory (Join-Path $root "python") -NoNewWindow -PassThru
    $null = $probe.Handle
    $peak = 0
    while (-not $probe.HasExited) {
        try { $serve.Refresh(); if ($serve.PeakWorkingSet64 -gt $peak) { $peak = $serve.PeakWorkingSet64 } } catch {}
        Start-Sleep -Milliseconds 200
    }
    $probe.WaitForExit()
    $serve.Refresh()
    if ($serve.PeakWorkingSet64 -gt $peak) { $peak = $serve.PeakWorkingSet64 }
    if ($probe.ExitCode -ne 0) { throw "trust probe failed with exit code $($probe.ExitCode)" }
    $errors = (Get-ChildItem $out -Filter *.jsonl | Get-Content | Where-Object { $_ -match '"reason": "error"' }).Count
    if ($errors -gt 0) { throw "$errors questions ended in an error; see $out" }
    @{ name = $Name; pipeline = $Pipeline; server_peak_working_set_mb = [math]::Round($peak / 1MB, 1) } |
        ConvertTo-Json | Set-Content -Encoding utf8 (Join-Path $out "resources.json")
    Write-Output "server peak working set: $([math]::Round($peak / 1MB, 1)) MB"
}
finally {
    Stop-Process -Id $serve.Id -Force -ErrorAction SilentlyContinue
    Stop-Process -Id $mock.Id -Force -ErrorAction SilentlyContinue
}
