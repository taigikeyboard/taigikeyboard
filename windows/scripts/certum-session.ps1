# Opens a Certum SimplySign session on a GitHub-hosted Windows runner, so that
# signtool finds the cloud certificate in the current user's store.
#
#   -Step SelfTest  check the one-time-code generator against RFC 6238 vectors
#   -Step Install   install the pinned SimplySign Desktop
#   -Step Login     log in once and write the certificate's thumbprint to
#                   WINDOWS_SIGNING_THUMBPRINT for the steps that follow
#   -Step Stop      stop SimplySign Desktop
#
# SimplySign Desktop has no command-line login, so Login types into its window.
# Login reads CERTUM_EMAIL and CERTUM_TOTP_SECRET (the otpauth:// URI of the
# activation QR code, or its bare secret). That secret can sign as the
# maintainer for as long as it lives: give it to the Login step alone, in a job
# that builds no project code. The repository is public, so nothing here takes a
# screenshot or prints the certificate's subject.
param([Parameter(Mandatory)][ValidateSet('SelfTest', 'Install', 'Login', 'Stop')][string]$Step)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

# Pinned by version AND digest. A new version can change the login window: run
# windows-sign-test.yml after moving the pin.
$Version = '9.4.5.95'
$Sha256 = '6309e8b46f1f4e786288e777aef515a2c30d885165b71a21191e9941badebd6b'
$Url = "https://files.certum.eu/software/SimplySignDesktop/Windows/$Version/SimplySignDesktop-$Version-64-bit-en.msi"
$Exe = 'C:\Program Files\Certum\SimplySign Desktop\SimplySignDesktop.exe'
$CodeSigningUsage = '1.3.6.1.5.5.7.3.3'

function ConvertFrom-Base32([string]$Text) {
    $alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'
    $bytes = New-Object System.Collections.Generic.List[byte]
    $buffer = 0; $bits = 0
    foreach ($char in ($Text.ToUpperInvariant() -replace '[\s=-]', '').ToCharArray()) {
        $value = $alphabet.IndexOf($char)
        if ($value -lt 0) { throw 'CERTUM_TOTP_SECRET is not Base32' }
        $buffer = ($buffer -shl 5) -bor $value
        $bits += 5
        if ($bits -ge 8) {
            $bits -= 8
            $bytes.Add([byte](($buffer -shr $bits) -band 0xff))
            $buffer = $buffer -band ((1 -shl $bits) - 1)
        }
    }
    return , $bytes.ToArray()
}

# The URI's own parameters win. The fallbacks are what Certum issues, which is
# also what a bare secret has to assume.
function Read-TotpSettings([string]$Stored) {
    $stored = $Stored.Trim()
    $settings = @{ secret = $stored; algorithm = 'SHA256'; digits = '6'; period = '30' }
    if ($stored -match '^otpauth://') {
        $settings.secret = ''
        # Not a cast: its error message would print the whole URI.
        $uri = $null
        if (-not [Uri]::TryCreate($stored, [UriKind]::Absolute, [ref]$uri)) { throw 'CERTUM_TOTP_SECRET is not a readable otpauth:// URI' }
        foreach ($pair in $uri.Query.TrimStart('?') -split '&') {
            $name, $value = $pair -split '=', 2
            if ($name -and $value -and $settings.ContainsKey($name)) { $settings[$name] = [Uri]::UnescapeDataString($value) }
        }
    }
    if (-not $settings.secret) { throw 'CERTUM_TOTP_SECRET carries no secret' }
    return $settings
}

function Get-Totp($Settings, [long]$UnixTime) {
    $key = ConvertFrom-Base32 $Settings.secret
    switch ($Settings.algorithm.ToUpperInvariant() -replace '-', '') {
        'SHA1' { $hmac = New-Object System.Security.Cryptography.HMACSHA1 (, $key) }
        'SHA256' { $hmac = New-Object System.Security.Cryptography.HMACSHA256 (, $key) }
        'SHA512' { $hmac = New-Object System.Security.Cryptography.HMACSHA512 (, $key) }
        default { throw 'CERTUM_TOTP_SECRET names an unknown algorithm' }
    }
    $counter = [BitConverter]::GetBytes([long][Math]::Floor($UnixTime / [int]$Settings.period))
    [Array]::Reverse($counter)
    $hash = $hmac.ComputeHash($counter)
    $offset = $hash[$hash.Length - 1] -band 0x0f
    $number = (([long]$hash[$offset] -band 0x7f) -shl 24) -bor ([long]$hash[$offset + 1] -shl 16) -bor ([long]$hash[$offset + 2] -shl 8) -bor [long]$hash[$offset + 3]
    $digits = [int]$Settings.digits
    return ($number % [long][Math]::Pow(10, $digits)).ToString().PadLeft($digits, '0')
}

function Test-Totp {
    # RFC 6238 appendix B: the ASCII seeds "1234567890..." in Base32, 8 digits.
    $sha1 = 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ'
    $sha256 = 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA===='
    $cases = @(
        @("otpauth://totp/a:b?secret=$sha1&algorithm=SHA1&digits=8&period=30", 59, '94287082'),
        @("otpauth://totp/a:b?secret=$sha256&algorithm=SHA256&digits=8&period=30", 59, '46119246'),
        @("otpauth://totp/a:b?secret=$sha256&algorithm=SHA256&digits=8", 1111111109, '68084774'),
        @("otpauth://totp/a:b?secret=$sha256&digits=8", 20000000000, '77737706'),
        @(" $sha256`n", 59, '119246')
    )
    foreach ($case in $cases) {
        $actual = Get-Totp (Read-TotpSettings $case[0]) $case[1]
        if ($actual -ne $case[2]) { throw "one-time code at $($case[1]) is $actual, expected $($case[2])" }
    }
    $message = ''
    try { Read-TotpSettings "otpauth://totp:SimplySign?secret=$sha1" | Out-Null } catch { $message = "$_" }
    if ($message -ne 'CERTUM_TOTP_SECRET is not a readable otpauth:// URI') { throw 'a malformed URI was not refused with the fixed message' }
    Write-Host "one-time codes match RFC 6238 ($($cases.Count) cases)"
}

function Install-Desktop {
    $msi = Join-Path $env:RUNNER_TEMP 'SimplySignDesktop.msi'
    # Certum's server can slow to a stall: each try gives up on one and the next
    # resumes where it stopped. The digest below judges the whole file.
    for ($try = 1; $try -le 20; $try++) {
        & curl.exe --silent --show-error --fail --location --continue-at - --connect-timeout 30 --speed-limit 20000 --speed-time 20 --output $msi $Url
        if ($LASTEXITCODE -eq 0) { break }
        Write-Host "download try $try stopped (curl $LASTEXITCODE)"
        Start-Sleep -Seconds 5
    }
    if ($LASTEXITCODE -ne 0) { throw 'SimplySign Desktop could not be downloaded' }
    $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $msi).Hash.ToLower()
    if ($actual -ne $Sha256) { throw "SimplySign Desktop digest $actual, expected $Sha256" }
    $log = Join-Path $env:RUNNER_TEMP 'simplysign-install.log'
    $process = Start-Process msiexec.exe -Wait -PassThru -ArgumentList "/i `"$msi`" /qn /norestart /l* `"$log`""
    if ($process.ExitCode -notin 0, 3010) { Get-Content $log -Tail 40; throw "msiexec exited $($process.ExitCode)" }
    if (-not (Test-Path -LiteralPath $Exe)) { throw "no $Exe after the install" }
    Write-Host "installed SimplySign Desktop $Version"
}

function Get-DesktopProcess {
    Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -like '*SimplySign*' }
}

function Get-LoginHandle {
    $process = Get-DesktopProcess | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
    if ($process) { return $process.MainWindowHandle }
    return [IntPtr]::Zero
}

function Open-LoginWindow {
    # The first start only brings up the tray icon; a second one opens the window.
    for ($launch = 1; $launch -le 5; $launch++) {
        Start-Process -FilePath $Exe
        for ($i = 0; $i -lt 10; $i++) {
            Start-Sleep -Seconds 2
            if ((Get-LoginHandle) -ne [IntPtr]::Zero) { Start-Sleep -Seconds 5; return }
        }
    }
    throw 'SimplySign Desktop opened no login window'
}

# Typed keys go to whatever window is in front, so this runs before each field.
function Set-LoginFocus {
    for ($round = 1; $round -le 10; $round++) {
        $handle = Get-LoginHandle
        if ($handle -eq [IntPtr]::Zero) { throw 'the SimplySign login window is gone' }
        if ([CertumWindow]::GetForegroundWindow() -eq $handle) { return }
        [CertumWindow]::ShowWindow($handle, 9) | Out-Null
        # An Alt press lets this process hand the foreground to another window.
        [CertumWindow]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero)
        [CertumWindow]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero)
        [CertumWindow]::SetForegroundWindow($handle) | Out-Null
        Start-Sleep -Milliseconds 500
    }
    throw 'the SimplySign login window never came to the front'
}

function Send-Keys([string]$Keys) { [System.Windows.Forms.SendKeys]::SendWait($Keys) }
function Send-Text([string]$Text) { Send-Keys ($Text -replace '([+^%~(){}\[\]])', '{$1}') }

function Get-SigningCertificates {
    @(Get-ChildItem Cert:\CurrentUser\My | Where-Object {
            $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date) -and
            (@($_.EnhancedKeyUsageList | ForEach-Object { $_.ObjectId }) -contains $CodeSigningUsage)
        })
}

function Open-Session {
    if (-not $env:CERTUM_EMAIL -or -not $env:CERTUM_TOTP_SECRET) { throw 'CERTUM_EMAIL and CERTUM_TOTP_SECRET are required' }
    $email = $env:CERTUM_EMAIL.Trim()
    $settings = Read-TotpSettings $env:CERTUM_TOTP_SECRET
    Write-Host "::add-mask::$email"
    Write-Host "::add-mask::$($settings.secret)"
    # SimplySign Desktop outlives this step and would inherit both.
    Remove-Item Env:CERTUM_EMAIL, Env:CERTUM_TOTP_SECRET
    if (@(Get-SigningCertificates).Count -ne 0) { throw 'a code-signing certificate is already in the store before the login' }

    Add-Type -AssemblyName System.Windows.Forms
    Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class CertumWindow {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int command);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
}
'@
    Open-LoginWindow
    Set-LoginFocus
    Send-Keys '{END}{BACKSPACE 100}'
    Send-Text $email
    Send-Keys '{TAB}'

    # Certum takes each code once and only inside its period: start early in one.
    $period = [int]$settings.period
    $left = $period - ([DateTimeOffset]::UtcNow.ToUnixTimeSeconds() % $period)
    if ($left -lt 15) { Start-Sleep -Seconds ($left + 1) }
    $code = Get-Totp $settings ([DateTimeOffset]::UtcNow.ToUnixTimeSeconds())
    Write-Host "::add-mask::$code"
    Set-LoginFocus
    Send-Text $code
    Send-Keys '{ENTER}'

    # One attempt only: a wrong secret retried is a locked account.
    $deadline = (Get-Date).AddSeconds(90)
    do {
        Start-Sleep -Seconds 3
        $found = @(Get-SigningCertificates)
    } while ($found.Count -eq 0 -and (Get-Date) -lt $deadline)
    if ($found.Count -eq 0) {
        $state = if ((Get-LoginHandle) -ne [IntPtr]::Zero) { 'a SimplySign window is still open: the login was refused, or never submitted' } else { 'the login window closed: the account may hold no certificate' }
        throw "no code-signing certificate after the login ($state)"
    }
    # Around a renewal the account holds the old certificate and the new one.
    $certificate = $found | Sort-Object NotAfter | Select-Object -Last 1
    Write-Host "certificate $($certificate.Thumbprint), valid until $($certificate.NotAfter.ToString('yyyy-MM-dd'))"
    "WINDOWS_SIGNING_THUMBPRINT=$($certificate.Thumbprint)" | Out-File -FilePath $env:GITHUB_ENV -Encoding utf8 -Append
}

switch ($Step) {
    'SelfTest' { Test-Totp }
    'Install' { Install-Desktop }
    'Login' { Open-Session }
    'Stop' { Get-DesktopProcess | Stop-Process -Force -ErrorAction SilentlyContinue; Write-Host 'SimplySign Desktop stopped' }
}
