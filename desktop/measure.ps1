param(
    [string]$Package = $PSScriptRoot,
    [int]$Runs = 3,
    [int]$IdleSeconds = 60
)

$ErrorActionPreference = 'Stop'
$app = Join-Path $Package 'lumen-desktop.exe'
if (-not (Test-Path $app)) { throw "lumen-desktop.exe not found in $Package" }
$work = Join-Path ([IO.Path]::GetTempPath()) ("lumen-desktop-trial-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force $work | Out-Null
$script:failed = $false

function Get-Tree([int]$Root) {
    $all = @(Get-CimInstance Win32_Process)
    $top = $all | Where-Object { $_.ProcessId -eq $Root }
    if (-not $top) { return }
    $found = @($top)
    $next = @($top)
    while ($next.Count -gt 0) {
        $next = @(foreach ($parent in $next) {
            $all | Where-Object { $_.ParentProcessId -eq $parent.ProcessId -and $_.CreationDate -ge $parent.CreationDate }
        })
        $found += $next
    }
    $found
}

function Get-Alive($Processes) {
    foreach ($known in $Processes) {
        $now = Get-CimInstance Win32_Process -Filter "ProcessId=$($known.ProcessId)"
        if ($now -and $now.CreationDate -eq $known.CreationDate) { $now }
    }
}

function Get-PrivateMb($Processes) {
    $ids = @($Processes | ForEach-Object { [int]$_.ProcessId })
    $sum = (Get-CimInstance Win32_PerfFormattedData_PerfProc_Process |
        Where-Object { $ids -contains [int]$_.IDProcess } |
        Measure-Object WorkingSetPrivate -Sum).Sum
    [math]::Round($sum / 1MB, 1)
}

function Start-App([int]$Run) {
    $ready = Join-Path $work "ready-$Run.json"
    $env:LUMEN_DATA_DIR = Join-Path $work 'data'
    $env:LUMEN_DESKTOP_READY_FILE = $ready
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $process = Start-Process $app -PassThru
    while (-not (Test-Path $ready)) {
        if ($process.HasExited -or $clock.Elapsed.TotalSeconds -gt 130) {
            Stop-Started @(Get-Tree $process.Id)
            Get-Content (Join-Path $work 'data\server.log') -Tail 30 -ErrorAction SilentlyContinue | Write-Host
            throw "run $Run did not reach a usable page"
        }
        Start-Sleep -Milliseconds 50
    }
    $wall = $clock.ElapsedMilliseconds
    $report = Get-Content $ready -Raw | ConvertFrom-Json
    Write-Host "run ${Run}: usable page after $($report.ms) ms inside the app, $wall ms seen from outside"
    [pscustomobject]@{ Process = $process; ServerPid = [int]$report.server_pid }
}

function Stop-Started($Processes) {
    foreach ($left in @(Get-Alive $Processes)) {
        Stop-Process -Id $left.ProcessId -Force -ErrorAction SilentlyContinue
    }
}

function Assert-Gone($Processes, [string]$After) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        $left = @(Get-Alive $Processes)
        if ($left.Count -eq 0) {
            Write-Host "${After}: no process left ($($Processes.Count) checked)"
            return
        }
        Start-Sleep -Milliseconds 500
    } while ($clock.Elapsed.TotalSeconds -lt 20)
    Write-Host "${After}: LEFT RUNNING $(($left | ForEach-Object { "$($_.Name)#$($_.ProcessId)" }) -join ', ')"
    Stop-Started $left
    $script:failed = $true
}

try {
    for ($run = 1; $run -le $Runs; $run++) {
        $started = Start-App $run
        if ($run -eq $Runs) { Start-Sleep -Seconds $IdleSeconds }
        $tree = @(Get-Tree $started.Process.Id)
        if ($run -eq $Runs) {
            $server = @($tree | Where-Object { $_.ProcessId -eq $started.ServerPid })
            $window = @($tree | Where-Object { $_.ProcessId -ne $started.ServerPid })
            Write-Host "idle $IdleSeconds s, private working set:"
            Write-Host "  window and WebView2: $(Get-PrivateMb $window) MB in $($window.Count) processes"
            foreach ($one in $window) { Write-Host "    $($one.Name): $(Get-PrivateMb @($one)) MB" }
            Write-Host "  server: $(Get-PrivateMb $server) MB"
        }
        $started.Process.Refresh()
        if (-not $started.Process.CloseMainWindow()) { Write-Host "run ${run}: the window did not take the close request"; $script:failed = $true }
        Assert-Gone $tree "close of run $run"
    }

    $started = Start-App ($Runs + 1)
    $tree = @(Get-Tree $started.Process.Id)
    Stop-Process -Id $started.Process.Id -Force
    Assert-Gone $tree 'forced stop of the window'

    Write-Host 'sizes:'
    foreach ($file in Get-ChildItem $Package -File | Where-Object { $_.Extension -in '.exe', '.dll' }) {
        Write-Host ("  {0}: {1:N1} MB" -f $file.Name, ($file.Length / 1MB))
    }
    $total = (Get-ChildItem $Package -Recurse -File | Measure-Object Length -Sum).Sum
    Write-Host ("  whole folder: {0:N1} MB" -f ($total / 1MB))
}
finally {
    Remove-Item Env:LUMEN_DATA_DIR, Env:LUMEN_DESKTOP_READY_FILE -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 1
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
if ($script:failed) { exit 1 }
