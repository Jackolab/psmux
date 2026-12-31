# A session left with "exit" ends its server with code 0, also while other
# psmux commands run. Every psmux command ends left-over servers: older than
# 10 s, claimed by a marker, named by no .port file. A closing server removed
# its .port file first and kept its marker, so any command in the next tenth of
# a second ended it with code 1. A host that reads the code took that for a crash.
#
# A server that really hangs is still ended: the first command that sees it
# writes a note, and a command at least 10 s later ends it.
#
# Everything runs in a data folder of its own. PSMUX_TEST_COMMANDS_BIN lets the
# commands beside the server come from another psmux than the server.

$ErrorActionPreference = "Continue"
$PSMUX = if ($env:PSMUX_TEST_BIN) { $env:PSMUX_TEST_BIN } else { (Get-Command psmux -EA Stop).Source }
$BESIDE = if ($env:PSMUX_TEST_COMMANDS_BIN) { $env:PSMUX_TEST_COMMANDS_BIN } else { $PSMUX }
$Rounds = if ($env:PSMUX_TEST_ROUNDS) { [int]$env:PSMUX_TEST_ROUNDS } else { 4 }
. "$PSScriptRoot\hang_server.ps1"
$Ns = "exitcmd_$(Get-Random)"
$Data = Join-Path ([IO.Path]::GetTempPath()) $Ns
New-Item -ItemType Directory -Force $Data | Out-Null
$oldData = $env:PSMUX_DATA_DIR
$env:PSMUX_DATA_DIR = $Data
$script:Failed = 0
function Write-Pass($m) { Write-Host "  [PASS] $m" -ForegroundColor Green }
function Write-Fail($m) { Write-Host "  [FAIL] $m" -ForegroundColor Red; $script:Failed++ }

function New-Server($name) {
    & $PSMUX -L $Ns new-session -d -s $name -- "$env:SystemRoot\System32\cmd.exe" 2>&1 | Out-Null
    $file = "$Data\${Ns}__$name.pid"
    for ($i = 0; $i -lt 60 -and -not (Test-Path $file); $i++) { Start-Sleep -Milliseconds 200 }
    $p = [Diagnostics.Process]::GetProcessById([int]((Get-Content $file -Raw).Trim().Split(':')[0]))
    $null = $p.Handle
    $p
}
function Wait-Age($p) { while (((Get-Date) - $p.StartTime).TotalSeconds -lt 11) { Start-Sleep -Milliseconds 200 } }

# $leave ends the session $name. Commands from another namespace run without a pause meanwhile.
function Test-Leave($what, [scriptblock]$leave) {
    $servers = 1..$Rounds | ForEach-Object { New-Server "$what$_" }
    $servers | ForEach-Object { Wait-Age $_ }
    $beside = Start-ThreadJob -ArgumentList $BESIDE -ScriptBlock { param($px) while ($true) { & $px -L exitcmd_beside list-sessions 2>&1 | Out-Null } }
    Start-Sleep 1
    1..$Rounds | ForEach-Object { & $leave "$what$_"; Start-Sleep -Milliseconds 500 }
    $codes = $servers | ForEach-Object { if ($_.WaitForExit(8000)) { $_.ExitCode } else { 'alive' } }
    Stop-Job $beside; Remove-Job $beside -Force
    $line = "${what}: exit codes of $Rounds servers while commands run: $($codes -join ' ')"
    if (@($codes | Where-Object { $_ -ne 0 }).Count) { Write-Fail $line } else { Write-Pass $line }
}

try {
    Test-Leave 'exit' { param($s) & $PSMUX -L $Ns send-keys -t $s 'exit' Enter 2>&1 | Out-Null }
    Test-Leave 'killsession' { param($s) & $PSMUX -L $Ns kill-session -t $s 2>&1 | Out-Null }

    $hung = New-Server 'hung'
    Wait-Age $hung
    Suspend-Server $hung.Id
    Remove-Item "$Data\${Ns}__hung.*" -Force
    $clock = [Diagnostics.Stopwatch]::StartNew()
    & $BESIDE -L exitcmd_beside list-sessions 2>&1 | Out-Null
    $first = $clock.ElapsedMilliseconds
    if ($hung.WaitForExit(1500)) { Write-Fail "a server without a .port file is ended at first sight" }
    else { Write-Pass "a server without a .port file is left alone at first sight ($first ms)" }
    Start-Sleep 11
    & $BESIDE -L exitcmd_beside list-sessions 2>&1 | Out-Null
    if ($hung.WaitForExit(3000)) { Write-Pass "a hung server is ended by a command 10 s later" }
    else { Write-Fail "a hung server stays"; $hung.Kill() }
    if ($hung.HasExited) {
        $id = $hung.Id
        # An open handle keeps the ended process, and with it its marker.
        $hung.Dispose(); [GC]::Collect(); [GC]::WaitForPendingFinalizers()
        & $BESIDE -L exitcmd_beside list-sessions 2>&1 | Out-Null
        $rest = @(Get-ChildItem "$Data\servers" | Where-Object { $_.Name -match "^$id(\.|$)" })
        if ($rest.Count) { Write-Fail "files of the ended server stay: $($rest.Name -join ', ')" } else { Write-Pass "its marker and its note are gone" }
    }
} finally {
    & $PSMUX -L $Ns kill-server 2>&1 | Out-Null
    & $BESIDE -L exitcmd_beside kill-server 2>&1 | Out-Null
    Start-Sleep 2
    $env:PSMUX_DATA_DIR = $oldData
    Remove-Item $Data -Recurse -Force -EA SilentlyContinue
}
exit $script:Failed
