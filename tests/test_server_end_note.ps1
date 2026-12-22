# test_server_end_note.ps1 -- a server that ends leaves one note with its pid,
# its creation time and the reason, and no session name in it.
#   pwsh -NoProfile -File tests/test_server_end_note.ps1 -Exe target/release/psmux.exe
param([string]$Exe = "$PSScriptRoot\..\target\release\psmux.exe", [string]$Tag = 'en')
$ErrorActionPreference = 'Continue'
foreach ($v in 'PSMUX_CONFIG_FILE', 'PSMUX_TARGET_SESSION', 'PSMUX_TARGET_FULL', 'PSMUX_SESSION', 'TMUX', 'TMUX_PANE') { Remove-Item "env:$v" -ErrorAction SilentlyContinue }
$home2 = Join-Path ([IO.Path]::GetTempPath()) "psmux-en-$Tag-$PID"
New-Item -ItemType Directory -Force $home2, "$home2\AppData\Local", "$home2\AppData\Roaming" | Out-Null
$env:USERPROFILE = $home2; $env:HOME = $home2
$env:LOCALAPPDATA = "$home2\AppData\Local"; $env:APPDATA = "$home2\AppData\Roaming"
$L = "en-$Tag-$PID"
$data = Join-Path $home2 '.psmux'
$script:failed = 0
function P { & $Exe -L $L @args 2>$null }
function Case([string]$name, [string]$reason, [scriptblock]$end) {
  P new-session -d -s $name cmd.exe | Out-Null
  $id, $born = (Get-Content (Join-Path $data "${L}__$name.pid")).Trim().Split(':')
  $p = [System.Diagnostics.Process]::GetProcessById([int]$id); $null = $p.SafeHandle
  & $end $name
  $ended = $p.WaitForExit(10000)
  $note = Join-Path $data "ended\$id-$born"
  $got = if (Test-Path $note) { (Get-Content -Raw $note) -replace "`r", '' } else { 'no note' }
  $want = "pid $id`nborn $born`nreason $reason`nshell 0`nrequested 0`n"
  $ok = $ended -and $got -ceq $want
  "$Tag ${name}: ok=$ok (ended=$ended, $($got.Trim() -replace "`n", ', '))"
  if (-not $ok) { $script:failed++ }
}
Case 'typed' 'last-window' { param($n) P send-keys -t $n 'exit' Enter | Out-Null }
Case 'pane' 'last-window' { param($n) P kill-pane -t $n | Out-Null }
Case 'session' 'kill-session' { param($n) P kill-session -t $n | Out-Null }
Case 'server' 'kill-server' { param($n) P kill-server | Out-Null }
$parts = @(Get-ChildItem (Join-Path $data 'ended') -Filter *.part -ErrorAction SilentlyContinue)
"$Tag half written notes=$($parts.Count)"
if ($parts.Count) { $script:failed++ }
# A place that cannot be written changes nothing for the server.
Remove-Item -Recurse -Force (Join-Path $data 'ended') -ErrorAction SilentlyContinue
Set-Content (Join-Path $data 'ended') 'a file in the way'
P new-session -d -s blocked cmd.exe | Out-Null
$p = [System.Diagnostics.Process]::GetProcessById([int](Get-Content (Join-Path $data "${L}__blocked.pid")).Split(':')[0]); $null = $p.SafeHandle
P kill-session -t blocked | Out-Null
$ok = $p.WaitForExit(10000) -and $p.ExitCode -eq 0
"$Tag a failed write: clean end=$ok"
if (-not $ok) { $script:failed++ }
P kill-server | Out-Null
if ($script:failed) { throw "$($script:failed) end-note check(s) failed" }
"server end note: all checks passed"
