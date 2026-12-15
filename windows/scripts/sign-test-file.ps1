# Signs a throwaway executable with the certificate WINDOWS_SIGNING_THUMBPRINT
# names and checks the result (windows-sign-test.yml). Publishes nothing.
#   -Untrusted  for a self-signed certificate: check everything but the chain
param([switch]$Untrusted)
$ErrorActionPreference = 'Stop'

if ($env:WINDOWS_SIGNING_THUMBPRINT -notmatch '^[0-9A-Fa-f]{40}$') { throw 'WINDOWS_SIGNING_THUMBPRINT names no certificate' }
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" |
    Sort-Object { [Version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $signtool) { throw 'no signtool.exe in the Windows SDK' }

$file = Join-Path $env:RUNNER_TEMP 'sign-test.exe'
Remove-Item -LiteralPath $file -ErrorAction SilentlyContinue
Add-Type -OutputAssembly $file -OutputType ConsoleApplication -TypeDefinition 'public static class SignTest { public static void Main() { } }'
$before = (Get-AuthenticodeSignature -LiteralPath $file).Status
if ($before -ne 'NotSigned') { throw "the test file starts out $before" }

& $signtool.FullName sign /q /fd SHA256 /td SHA256 /tr http://time.certum.pl /sha1 $env:WINDOWS_SIGNING_THUMBPRINT $file
if ($LASTEXITCODE -ne 0) { throw "signtool sign exited $LASTEXITCODE" }

$signature = Get-AuthenticodeSignature -LiteralPath $file
if (-not $signature.SignerCertificate -or $signature.SignerCertificate.Thumbprint -ne $env:WINDOWS_SIGNING_THUMBPRINT) { throw 'signed by another certificate' }
if (-not $signature.TimeStamperCertificate) { throw 'the signature carries no timestamp' }
if (-not $Untrusted) {
    & $signtool.FullName verify /pa /q $file
    if ($LASTEXITCODE -ne 0) { throw "signtool verify exited $LASTEXITCODE" }
    if ($signature.Status -ne 'Valid') { throw "Windows reads the signature as $($signature.Status)" }
}
Write-Host "signed and timestamped; Windows reads it as $($signature.Status)"
