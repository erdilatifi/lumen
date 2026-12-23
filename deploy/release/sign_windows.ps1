param(
    [Parameter(Mandatory)] [string] $Path,
    [Parameter(Mandatory)] [string] $Version,
    [Parameter(Mandatory)] [string] $Published
)

$ErrorActionPreference = 'Stop'
$stable = $Published -eq 'true' -and -not $Version.Contains('-')
$kind = if ($stable) { 'stable' } else { 'test' }

function Stop-Signing([string] $Reason) {
    Write-Output "${Path}: $Reason"
    exit 1
}

if (-not $env:WINDOWS_SIGN_PFX) {
    if ($stable) { Stop-Signing "a stable build needs a signing certificate in WINDOWS_SIGN_PFX" }
    Write-Output "${Path}: unsigned test build"
    exit 0
}

try {
    $certificate = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2 `
        -ArgumentList ([Convert]::FromBase64String($env:WINDOWS_SIGN_PFX)), $env:WINDOWS_SIGN_PASSWORD
} catch {
    Stop-Signing "the signing certificate could not be opened: $($_.Exception.Message)"
}

$signing = @{ FilePath = $Path; Certificate = $certificate; HashAlgorithm = 'SHA256' }
$accepted = @('Valid', 'UnknownError')
if ($stable) {
    if (-not $certificate.Verify()) { Stop-Signing "the signing certificate is not trusted by Windows" }
    $signing.TimestampServer = 'http://timestamp.digicert.com'
    $accepted = @('Valid')
}

$null = Set-AuthenticodeSignature @signing
$signature = Get-AuthenticodeSignature -FilePath $Path
if ($signature.SignerCertificate.Thumbprint -ne $certificate.Thumbprint -or $accepted -notcontains "$($signature.Status)") {
    Stop-Signing "signing failed: $($signature.Status) $($signature.StatusMessage)"
}
if ($stable -and -not $signature.TimeStamperCertificate) { Stop-Signing "the signature has no timestamp" }
Write-Output "${Path}: signed $kind build"
