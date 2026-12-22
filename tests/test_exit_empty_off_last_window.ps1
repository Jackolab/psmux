# test_exit_empty_off_last_window.ps1 -- with exit-empty off, the end of a
# session's last window ends its server cleanly: exit code 0, no crash report,
# the session leaves the list, and other sessions run on. The server used to
# stay up with no window and panic on the first use of the current one.
#   pwsh -NoProfile -File tests/test_exit_empty_off_last_window.ps1 -Exe target/release/psmux.exe
param([string]$Exe = "$PSScriptRoot\..\target\release\psmux.exe", [string]$Tag = 'ee')
$ErrorActionPreference = 'Continue'
foreach ($v in 'PSMUX_CONFIG_FILE', 'PSMUX_TARGET_SESSION', 'PSMUX_TARGET_FULL', 'PSMUX_SESSION', 'TMUX', 'TMUX_PANE') { Remove-Item "env:$v" -ErrorAction SilentlyContinue }
$home2 = Join-Path ([IO.Path]::GetTempPath()) "psmux-ee-$Tag-$PID"
New-Item -ItemType Directory -Force $home2, "$home2\AppData\Local", "$home2\AppData\Roaming" | Out-Null
$env:USERPROFILE = $home2; $env:HOME = $home2
$env:LOCALAPPDATA = "$home2\AppData\Local"; $env:APPDATA = "$home2\AppData\Roaming"
$L = "ee-$Tag-$PID"
$data = Join-Path $home2 '.psmux'
$script:failed = 0
function P { & $Exe -L $L @args 2>$null }
function Sessions { @(P list-sessions -F '#{session_name}' | Where-Object { $_.Trim() }) }
function Server([string]$name) {
  # A Process object that already holds its handle keeps the exit code readable.
  $id = [int]((Get-Content (Join-Path $data "${L}__$name.pid")).Split(':')[0])
  $p = [System.Diagnostics.Process]::GetProcessById($id); $null = $p.SafeHandle; $p
}
function Start-Control([string]$name) {
  $i = [System.Diagnostics.ProcessStartInfo]::new($Exe)
  foreach ($a in '-L', $L, '-C', 'attach', '-t', $name) { $i.ArgumentList.Add($a) }
  $i.UseShellExecute = $false; $i.RedirectStandardInput = $true; $i.RedirectStandardOutput = $true; $i.CreateNoWindow = $true
  [System.Diagnostics.Process]::Start($i)
}
function Case([string]$what, [string]$name, [bool]$control, [scriptblock]$end) {
  P new-session -d -s $name cmd.exe | Out-Null
  P set-option -s -t $name exit-empty off | Out-Null
  $off = (P show-options -sv -t $name exit-empty) -eq 'off'
  $server = Server $name
  $client = if ($control) { Start-Control $name }
  $read = if ($client) { $client.StandardOutput.ReadToEndAsync() }
  if ($client) { for ($n = 0; $n -lt 100 -and -not (P list-clients -t $name); $n++) { Start-Sleep -Milliseconds 100 } }
  & $end $name
  $ended = $server.WaitForExit(10000)
  $code = if ($ended) { '0x{0:x}' -f $server.ExitCode } else { 'still running' }
  $gone = (Sessions) -notcontains $name
  $clean = $true
  if ($client) {
    $done = $read.Wait(10000)
    $clean = $done -and $read.Result -match '%exit' -and $read.Result -notmatch 'unexpectedly'
    if (-not $client.HasExited) { $client.Kill() }
  }
  $ok = $off -and $ended -and $server.ExitCode -eq 0 -and $gone -and $clean
  "$Tag ${what}: ok=$ok (option off=$off, exit=$code, left the list=$gone, clean %exit=$clean)"
  if (-not $ok) { $script:failed++ }
}
P new-session -d -s stay cmd.exe | Out-Null
$stay = Server 'stay'
$typed = { param($n) P send-keys -t $n 'exit' Enter | Out-Null }
Case 'exit, control client' 'a' $true $typed
Case 'exit, no client' 'b' $false $typed
Case 'kill-pane, control client' 'c' $true { param($n) P kill-pane -t $n | Out-Null }
Case 'kill-window, no client' 'd' $false { param($n) P kill-window -t $n | Out-Null }
$alone = -not $stay.HasExited -and (Sessions) -contains 'stay'
"$Tag other session untouched=$alone"
if (-not $alone) { $script:failed++ }
$crash = Join-Path $data 'crash.log'
$reports = if (Test-Path $crash) { @(Select-String -Path $crash -Pattern '^panicked at' | ForEach-Object Line) } else { @() }
"$Tag crash reports=$($reports.Count) $($reports -join '; ')"
if ($reports.Count) { $script:failed++ }
P kill-server | Out-Null
if ($script:failed) { throw "$($script:failed) exit-empty check(s) failed" }
"exit-empty off, last window: all checks passed"
