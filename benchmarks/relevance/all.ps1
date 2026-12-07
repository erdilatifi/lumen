param([string]$Lumen = "target/release/lumen.exe", [string]$DataDir = ".lumen")

$ErrorActionPreference = "Stop"
$run = Join-Path $PSScriptRoot "run.ps1"
$oos = "benchmarks/labels/out-of-scope-45.jsonl"
$note = "M49 dev split, mock LLM with no token delay."
$arms = @(
    @{ Suffix = "base"; Pipeline = "default"; NoRelevance = $true; Note = "Relevance gate off." },
    @{ Suffix = "ms-marco"; Pipeline = "probe-relevance-ms-marco"; NoRelevance = $false; Note = "relevance_min 1.01: every supported claim scored, best score logged." },
    @{ Suffix = "granite"; Pipeline = "probe-relevance-granite"; NoRelevance = $false; Note = "relevance_min 1.01: every supported claim scored, best score logged." },
    @{ Suffix = "mxbai"; Pipeline = "probe-relevance-mxbai"; NoRelevance = $false; Note = "relevance_min 1.01: every supported claim scored, best score logged." },
    @{ Suffix = "jina"; Pipeline = "probe-relevance-jina"; NoRelevance = $false; Note = "relevance_min 1.01: every supported claim scored, best score logged." }
)
foreach ($arm in $arms) {
    $common = @{ Pipeline = $arm.Pipeline; Lumen = $Lumen; DataDir = $DataDir; NoRelevance = $arm.NoRelevance; Notes = "$note $($arm.Note)" }
    & $run -Name "o1-$($arm.Suffix)-rust" -Sets @("rust:rust-learner-60", "rust:rust-synth-300") -Generation 1 -OutOfScope $oos @common
    & $run -Name "o1-$($arm.Suffix)-rmcp" -Sets @("rmcp:rmcp-synth-300") -Generation 3 @common
}
