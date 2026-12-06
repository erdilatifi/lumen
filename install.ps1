$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$repo = 'erdilatifi/lumen'
$version = if ($env:LUMEN_VERSION) { $env:LUMEN_VERSION } else { 'latest' }
$dir = if ($env:LUMEN_INSTALL_DIR) { $env:LUMEN_INSTALL_DIR } else { Join-Path $HOME '.lumen\bin' }
$base = $env:LUMEN_DOWNLOAD_BASE

if ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
    throw "lumen install: no release archive for Windows $($env:PROCESSOR_ARCHITECTURE); build from source instead"
}
$target = 'x86_64-pc-windows-msvc'

if ($version -eq 'latest') {
    if ($base) { throw 'lumen install: set LUMEN_VERSION when LUMEN_DOWNLOAD_BASE is set' }
    $version = (Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest").tag_name
}
if (-not $base) { $base = "https://github.com/$repo/releases/download/$version" }

$package = "lumen-$version-$target"
$archive = "$package.zip"
$tmp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    $archivePath = Join-Path $tmp $archive
    $sumsPath = Join-Path $tmp 'SHA256SUMS.txt'
    Invoke-WebRequest "$base/$archive" -OutFile $archivePath -UseBasicParsing
    Invoke-WebRequest "$base/SHA256SUMS.txt" -OutFile $sumsPath -UseBasicParsing

    $entry = Get-Content $sumsPath | ForEach-Object { , ($_ -split '\s+', 2) } |
        Where-Object { $_.Count -eq 2 -and $_[1].TrimStart('*') -eq $archive } | Select-Object -First 1
    if (-not $entry) { throw "lumen install: $archive is not listed in SHA256SUMS.txt" }
    $actual = (Get-FileHash $archivePath -Algorithm SHA256).Hash
    if ($entry[0] -ne $actual) { throw "lumen install: checksum mismatch for $archive" }

    Expand-Archive $archivePath -DestinationPath $tmp
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Copy-Item (Join-Path $tmp "$package\*") $dir -Recurse -Force
}
finally {
    Remove-Item $tmp -Recurse -Force
}

Write-Output "lumen $version installed in $dir"
Write-Output "Add it to PATH:  `$env:Path = `"$dir;`$env:Path`""
