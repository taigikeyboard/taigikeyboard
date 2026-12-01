param([Parameter(Mandatory = $true)][double]$Minutes, [switch]$Stop)
# Starts the soak driver (soak.py, next to this script) in the logged-in
# session: a scheduled task with an interactive, limited principal, run by
# pythonw.exe so no console steals focus. Exit 0 once the driver wrote its
# `started` marker; 1 when the task could not be made or the driver never
# started (box locked or logged out, no Python). -Stop ends a running driver
# and removes the task.
$ErrorActionPreference = 'Stop'
$task = 'taigi-soak'
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..\..')
$started = Join-Path $root 'run\started'

if ($Stop) {
  Stop-ScheduledTask -TaskName $task -ErrorAction SilentlyContinue
  Unregister-ScheduledTask -TaskName $task -Confirm:$false -ErrorAction SilentlyContinue
  exit 0
}

try {
  $python = (Get-Command python).Source
  $pythonw = Join-Path (Split-Path $python -Parent) 'pythonw.exe'
  $action = New-ScheduledTaskAction -Execute $pythonw -Argument "`"$(Join-Path $PSScriptRoot 'soak.py')`" --minutes $Minutes"
  $principal = New-ScheduledTaskPrincipal -UserId $env:USERNAME -LogonType Interactive -RunLevel Limited
  Register-ScheduledTask -TaskName $task -Action $action -Principal $principal -Force | Out-Null
  Remove-Item $started -ErrorAction SilentlyContinue
  Start-ScheduledTask -TaskName $task
} catch {
  "starting the driver task failed: $_"
  exit 1
}

$deadline = (Get-Date).AddSeconds(60)
while (-not (Test-Path $started)) {
  if ((Get-Date) -gt $deadline) {
    "the driver did not start within 60 s - is the box logged in and unlocked?"
    exit 1
  }
  Start-Sleep -Milliseconds 500
}
"driver started"
exit 0
