param([string]$Lumen = "target/release/lumen.exe", [string]$DataDir = ".lumen")

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "../..")).Path
$lumen = (Resolve-Path -LiteralPath $Lumen).Path
$data = (Resolve-Path -LiteralPath $DataDir).Path
$env:LUMEN_RATE_PER_MINUTE = "100000"
$serve = Start-Process -FilePath $lumen -ArgumentList @("serve", "--port", "7700", "--data-dir", $data) -WorkingDirectory $root -NoNewWindow -PassThru
try {
    foreach ($i in 1..120) {
        try { Invoke-RestMethod http://127.0.0.1:7700/health -TimeoutSec 2 | Out-Null; break } catch { Start-Sleep -Seconds 1 }
    }
    $note = "M49 dev split: bge-small-en-v1.5 against granite-embedding-small-english-r2, same chunker and context."
    $runs = @(
        @{ Collection = "rust"; Set = "rust-synth-300"; Indexes = @("default-context", "commercial") },
        @{ Collection = "rmcp"; Set = "rmcp-synth-300"; Indexes = @("default", "commercial") }
    )
    foreach ($r in $runs) {
        $arguments = @("run", "lumen-lab", "stage1", "--collection", $r.Collection, "--eval-set", $r.Set, "--name", "m49-embedder-$($r.Set)", "--modes", "hybrid", "dense", "--indexes") + $r.Indexes + @("--splits", "dev", "--notes", "`"$note`"")
        $stage = Start-Process -FilePath "uv" -ArgumentList $arguments -WorkingDirectory (Join-Path $root "python") -NoNewWindow -PassThru -Wait
        if ($stage.ExitCode -ne 0) { throw "stage1 failed on $($r.Set)" }
    }
}
finally {
    Stop-Process -Id $serve.Id -Force -ErrorAction SilentlyContinue
}
