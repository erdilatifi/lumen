param([string]$Lumen = "target/release/lumen.exe", [string]$DataDir = ".lumen", [string[]]$Only = @())

$ErrorActionPreference = "Stop"
$run = Join-Path $PSScriptRoot "run.ps1"
$oos = "benchmarks/labels/out-of-scope-45.jsonl"
$note = "M49 dev split, mock LLM with no token delay, real relevance gate."
$arms = @(
    @{ Suffix = "default"; Pipeline = "default"; Rust = "default-context"; Rmcp = "default" },
    @{ Suffix = "commercial"; Pipeline = "commercial"; Rust = "commercial"; Rmcp = "commercial" }
)
foreach ($arm in $arms) {
    if ($Only -and $arm.Suffix -notin $Only) { continue }
    $common = @{ Pipeline = $arm.Pipeline; Lumen = $Lumen; DataDir = $DataDir; Notes = "$note Pipeline $($arm.Pipeline) on its own index." }
    & $run -Name "o1-$($arm.Suffix)-rust" -Sets @("rust:rust-learner-60", "rust:rust-synth-300") -Generation 1 -OutOfScope $oos -Indexes @("rust=$($arm.Rust)") @common
    & $run -Name "o1-$($arm.Suffix)-rmcp" -Sets @("rmcp:rmcp-synth-300") -Generation 3 -Indexes @("rmcp=$($arm.Rmcp)") @common
}
