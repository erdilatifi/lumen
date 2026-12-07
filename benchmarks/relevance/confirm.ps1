param([string]$Lumen = "target/release/lumen.exe", [string]$DataDir = ".lumen", [int]$Port = 7710, [string[]]$Only = @("rust", "rmcp"), [string]$Tier = "confirm", [string]$Prefix = "m56-confirm")

$ErrorActionPreference = "Stop"
$run = Join-Path $PSScriptRoot "run.ps1"
$note = "M56 $Tier tier, mock LLM, real relevance gate, default.yaml on its own index."
$splits = @{ rust = 1; rmcp = 4 }
foreach ($collection in $Only) {
    $extra = @("--tiers", $Tier, "--retrieval", "default", "--candidate", "m49-granite-default", "--milestone", "M56")
    & $run -Name "$Prefix-$collection" -Sets @("${collection}:${collection}-synth-300") -Generation $splits[$collection] -Pipeline "default" -Indexes @("$collection=default") -Lumen $Lumen -DataDir $DataDir -Port $Port -Extra $extra -Notes $note
}
