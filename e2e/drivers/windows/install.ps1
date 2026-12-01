param([Parameter(Mandatory = $true)][string]$Installer)
# Clean install for a soak run (run elevated, over ssh): stop the soak hosts
# and driver, uninstall whatever TaigiKeyboard is installed, delete the
# user's settings and learned data (the uninstaller keeps
# %APPDATA%\TaigiKeyboard on purpose, windows/installer/TaigiKeyboard.iss),
# then install $Installer. Installing and uninstalling, and checking what the
# machine was left with, is windows/scripts/smoke-installer.ps1's job (run.py
# copies it next to this script); the install registers the TIP from Program
# Files, replacing a dev registration (install-dev.ps1).
# Exit 0 = installed and read back.
$ErrorActionPreference = 'Stop'
$smoke = Join-Path $PSScriptRoot 'smoke-installer.ps1'

Get-CimInstance Win32_Process |
  Where-Object { ($_.Name -eq 'powershell.exe' -and $_.CommandLine -match 'soak_host\.ps1') -or ($_.Name -eq 'pythonw.exe' -and $_.CommandLine -match 'drivers\\windows\\soak\.py') } |
  ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }

if (Test-Path (Join-Path $env:ProgramFiles 'TaigiKeyboard\unins000.exe')) {
  & powershell -NoProfile -ExecutionPolicy Bypass -File $smoke -Action Uninstall
  if ($LASTEXITCODE -ne 0) { exit 1 }
}
foreach ($dir in (Join-Path $env:APPDATA 'TaigiKeyboard'), (Join-Path $env:LOCALAPPDATA 'TaigiKeyboard')) {
  if (Test-Path $dir) { Remove-Item -Recurse -Force $dir; "removed $dir" }
}
& powershell -NoProfile -ExecutionPolicy Bypass -File $smoke -Action Install -Installer $Installer
exit $LASTEXITCODE
