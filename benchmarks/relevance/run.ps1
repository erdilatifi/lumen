param(
    [Parameter(Mandatory = $true)][string]$Name,
    [Parameter(Mandatory = $true)][string]$Pipeline,
    [Parameter(Mandatory = $true)][string[]]$Sets,
    [Parameter(Mandatory = $true)][int]$Generation,
    [string]$OutOfScope = "",
    [switch]$NoRelevance,
    [string]$Lumen = "target/release/lumen.exe",
    [string]$DataDir = ".lumen",
    [string]$Notes = ""
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "../..")).Path
$lumen = (Resolve-Path -LiteralPath $Lumen).Path
$data = (Resolve-Path -LiteralPath $DataDir).Path
$out = Join-Path $root "python/runs/trust/$Name"
New-Item -ItemType Directory -Force $out | Out-Null
$env:LUMEN_RATE_PER_MINUTE = "100000"

$mock = Start-Process -FilePath $lumen -ArgumentList @("mock-llm", "--port", "7701", "--delay-ms", "0") -NoNewWindow -PassThru -RedirectStandardError (Join-Path $out "mock.stderr.txt")
$serve = Start-Process -FilePath $lumen -ArgumentList @("serve", "--port", "7700", "--pipeline", $Pipeline, "--data-dir", $data) -WorkingDirectory $root -NoNewWindow -PassThru -RedirectStandardError (Join-Path $out "serve.stderr.txt")
$null = $serve.Handle
try {
    $ready = $false
    foreach ($i in 1..120) {
        try { Invoke-RestMethod http://127.0.0.1:7700/health | Out-Null; $ready = $true; break } catch { Start-Sleep -Seconds 1 }
    }
    if (-not $ready) { throw "server did not answer /health" }
    $arguments = @("run", "lumen-lab", "trust", "--name", $Name, "--sets") + $Sets + @("--generation", "$Generation", "--notes", $Notes)
    if ($OutOfScope) { $arguments += @("--out-of-scope", (Join-Path $root $OutOfScope)) }
    if ($NoRelevance) { $arguments += "--no-relevance" }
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
    @{ name = $Name; pipeline = $Pipeline; server_peak_working_set_mb = [math]::Round($peak / 1MB, 1) } |
        ConvertTo-Json | Set-Content -Encoding utf8 (Join-Path $out "resources.json")
    Write-Output "server peak working set: $([math]::Round($peak / 1MB, 1)) MB"
}
finally {
    Stop-Process -Id $serve.Id -Force -ErrorAction SilentlyContinue
    Stop-Process -Id $mock.Id -Force -ErrorAction SilentlyContinue
}
