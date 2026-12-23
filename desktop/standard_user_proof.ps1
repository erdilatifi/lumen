param([Parameter(Mandatory)] [string] $Setup)

$ErrorActionPreference = 'Stop'
$name = 'lumen-standard'
$password = "Aa1!$([guid]::NewGuid().ToString('N'))"
$secure = ConvertTo-SecureString $password -AsPlainText -Force
$null = New-LocalUser -Name $name -Password $secure
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $name
if (Get-LocalGroupMember -SID 'S-1-5-32-544' | Where-Object Name -like "*\$name") { throw 'the test user is an administrator' }
$credential = New-Object System.Management.Automation.PSCredential($name, $secure)
$shared = Join-Path $env:PUBLIC 'lumen-setup.exe'
Copy-Item $Setup $shared

function Invoke-AsUser([string] $File, [string[]] $Arguments) {
    $process = Start-Process -FilePath $File -ArgumentList $Arguments -Credential $credential -LoadUserProfile `
        -WorkingDirectory $env:PUBLIC -PassThru -Wait
    if ($process.ExitCode -ne 0) { throw "$File ended with $($process.ExitCode)" }
}

Invoke-AsUser $shared @('/S')
$program = "C:\Users\$name\AppData\Local\Lumen"
if (-not (Test-Path "$program\lumen-desktop.exe")) { throw "nothing was installed in $program" }
Invoke-AsUser "$program\lumen.exe" @('--version')
Invoke-AsUser "$program\uninstall.exe" @('/S')
$deadline = (Get-Date).AddMinutes(2)
while (Test-Path "$program\lumen-desktop.exe") {
    if ((Get-Date) -gt $deadline) { throw 'the standard user could not remove the program' }
    Start-Sleep -Seconds 1
}
Write-Output 'a standard user installed, ran and removed Lumen without an administrator'
