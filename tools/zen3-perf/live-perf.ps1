# Live performance view of the running larp session: reads logs\play.log as larp writes it
# (no need to close the game) and refreshes every few seconds.
#   powershell -NoProfile -ExecutionPolicy Bypass -File live-perf.ps1 [-Every 5] [-Window 60] [-Once] [-Save]
# -Window: seconds of recent frames shown in the "now" line. -Once: print one report and exit.
# -Save: also copy the log so far to logs-saved\live-<start time>.log (safe while the game runs).
param([int]$Every = 5, [int]$Window = 60, [switch]$Once, [switch]$Save)

$root = Split-Path -Parent $PSScriptRoot
# larp writes its frame lines to play.log or play.log.err depending on how it was started: the newer one.
function Find-Log {
    Get-ChildItem (Join-Path $root 'logs') -Filter 'play.log*' -ErrorAction SilentlyContinue |
        Where-Object Length -gt 10000 | Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
}
$log = Find-Log
# Medians (ms/frame) of run D (upstream-perf + zen3, 2026-12-08) and official larp-amd 4.6.1, by draws per frame.
$bins = @(
    @{ Name = 'under 7k';   Lo = 3000;  Hi = 7000;   RunD = 33.3; Official = 35.5 },
    @{ Name = '7k-8.5k';    Lo = 7000;  Hi = 8500;   RunD = 37.3; Official = 40.8 },
    @{ Name = '8.5k-10k';   Lo = 8500;  Hi = 10000;  RunD = 38.7; Official = 42.6 },
    @{ Name = '10k+';       Lo = 10000; Hi = [int]::MaxValue; RunD = 44.8; Official = 49.8 }
)
$rx = [regex]'^(\S+)\s.*larp_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame .*?(\d+) draws/frame'
$ansi = [regex]([string][char]27 + '\[[0-9;]*m')

function Read-Log {
    $fs = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite')
    try { $sr = New-Object IO.StreamReader($fs); $sr.ReadToEnd() } finally { $fs.Dispose() }
}
function Get-Median($xs) {
    if (-not $xs -or $xs.Count -eq 0) { return $null }
    $s = @($xs | Sort-Object); $s[[int][math]::Floor(($s.Count - 1) / 2)]
}
function Show-Report {
    $script:log = Find-Log
    if (-not $log) { Write-Host 'No larp log yet: start the game.'; return }
    $text = $ansi.Replace((Read-Log), '')
    $rows = foreach ($line in $text -split "`n") {
        $m = $rx.Match($line)
        if ($m.Success) {
            [pscustomobject]@{ T = [datetime]::Parse($m.Groups[1].Value).ToUniversalTime(); Fps = [double]$m.Groups[2].Value; Ms = [double]$m.Groups[3].Value; Draws = [int]$m.Groups[4].Value }
        }
    }
    $game = @($rows | Where-Object Draws -ge 3000)
    $running = [bool](Get-Process larp -ErrorAction SilentlyContinue)
    if (-not $Once) { Clear-Host }
    Write-Host ('larp live performance   {0}   game {1}   frames-lines {2} (gameplay {3})' -f (Get-Date -Format 'HH:mm:ss'), ($(if ($running) { 'running' } else { 'not running' })), @($rows).Count, $game.Count)
    $sw = Select-String -InputObject $text -Pattern 'allocator: (\S+)|LARP_SLEEP0="(\w+)"' -AllMatches
    if ($sw) { Write-Host ('build switches: ' + (($sw.Matches | ForEach-Object { $_.Value }) -join ', ')) }
    if ($game.Count -eq 0) { Write-Host "`nNo gameplay frames yet (loading or menus)."; return }
    $last = $game[-1].T
    $recent = @($game | Where-Object { ($last - $_.T).TotalSeconds -le $Window })
    Write-Host ''
    Write-Host ('NOW (last {0} s): {1:N1} fps, median {2:N1} ms/frame, {3:N0} draws/frame' -f $Window, (1000 / (Get-Median ($recent.Ms))), (Get-Median ($recent.Ms)), (Get-Median ($recent.Draws)))
    Write-Host ('SESSION:          {0:N1} fps, median {1:N1} ms/frame, p75 {2:N1} ms, {3:N0} draws/frame' -f (1000 / (Get-Median ($game.Ms))), (Get-Median ($game.Ms)), (@($game.Ms | Sort-Object)[[int][math]::Floor($game.Count * 0.75)]), (Get-Median ($game.Draws)))
    Write-Host ''
    Write-Host 'By draws per frame (median ms/frame; lower is better):'
    Write-Host ('{0,-10} {1,6} {2,10} {3,10} {4,12}' -f 'draws', 'lines', 'this run', 'run D', 'official')
    foreach ($b in $bins) {
        $xs = @($game | Where-Object { $_.Draws -ge $b.Lo -and $_.Draws -lt $b.Hi } | ForEach-Object Ms)
        if ($xs.Count -gt 0) {
            $med = Get-Median $xs
            $vs = 100 * ($med - $b.RunD) / $b.RunD
            Write-Host ('{0,-10} {1,6} {2,10:N1} {3,10:N1} {4,12:N1}   {5:+0;-0}% vs run D{6}' -f $b.Name, $xs.Count, $med, $b.RunD, $b.Official, $vs, ($(if ($xs.Count -lt 10) { ' (few lines)' } else { '' })))
        } else {
            Write-Host ('{0,-10} {1,6} {2,10} {3,10:N1} {4,12:N1}' -f $b.Name, 0, '-', $b.RunD, $b.Official)
        }
    }
    $err = ([regex]::Matches($text, ' ERROR ')).Count
    $dev = ([regex]::Matches($text, 'device removed|device hung|DEVICE_HUNG|DEVICE_REMOVED')).Count
    Write-Host ''
    Write-Host ('errors in log: {0}   device lost: {1}' -f $err, $dev)
    if ($Save) {
        $stamp = if ($game.Count) { $game[0].T.ToLocalTime().ToString('MMdd-HHmm') } else { Get-Date -Format 'MMdd-HHmm' }
        New-Item -ItemType Directory -Force (Join-Path $root 'logs-saved') | Out-Null
        $dest = Join-Path $root "logs-saved\live-$stamp.log"
        [IO.File]::WriteAllText($dest, (Read-Log))
        Write-Host "log so far saved to $dest"
    }
}

if ($Once) { Show-Report; return }
while ($true) { Show-Report; Write-Host "`n(refreshing every $Every s; Ctrl+C to stop)"; Start-Sleep -Seconds $Every }
