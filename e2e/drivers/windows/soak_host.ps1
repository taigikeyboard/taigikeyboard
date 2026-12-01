param([string]$Dir, [string]$Title = "soakhost")
# The soak run's text field on Windows: one WPF TextBox (a TSF host).
# Writes $Dir\<title>.state.json whenever it changes:
#   {"pid", "text": committed text, "preedit": the open composition, "focused", "ack"}
# and runs commands the driver writes to $Dir\<title>.cmd ("<seq> <command> [argument]"):
#   clear | present | move center|bottom|right
# The composition comes from WPF's text-composition events (TextInputStart /
# TextInputUpdate carry it, TextInput ends it), since a TSF composition sits
# inside TextBox.Text until it is committed (spiked 2026-12-01).
Add-Type -AssemblyName PresentationFramework
$state = Join-Path $Dir "$Title.state.json"
$cmdFile = Join-Path $Dir "$Title.cmd"
$utf8 = New-Object Text.UTF8Encoding($false)
$script:composition = ""
$script:ack = 0
$script:last = ""
# Set by every event that can change the state; the timer serializes only then,
# so the host adds little CPU to the idle samples of the process it shares with the TIP.
$script:dirty = $true

$win = New-Object Windows.Window
$win.Title = $Title
$win.Width = 900; $win.Height = 90
$win.WindowStartupLocation = 'CenterScreen'
$tb = New-Object Windows.Controls.TextBox
$tb.FontSize = 18
$win.Content = $tb
$win.Add_ContentRendered({ $win.Activate(); $tb.Focus() | Out-Null })

$onComposition = [Windows.Input.TextCompositionEventHandler]{ param($s, $e) $script:composition = $e.TextComposition.CompositionText; $script:dirty = $true }
[Windows.Input.TextCompositionManager]::AddPreviewTextInputStartHandler($tb, $onComposition)
[Windows.Input.TextCompositionManager]::AddPreviewTextInputUpdateHandler($tb, $onComposition)
[Windows.Input.TextCompositionManager]::AddPreviewTextInputHandler($tb, [Windows.Input.TextCompositionEventHandler]{ param($s, $e) $script:composition = ""; $script:dirty = $true })
$tb.Add_TextChanged({ $script:dirty = $true })
$tb.Add_IsKeyboardFocusedChanged({ $script:dirty = $true })
$win.Add_Activated({ $script:dirty = $true })
$win.Add_Deactivated({ $script:dirty = $true })

function Committed {
  $text = $tb.Text
  # A cancelled composition sends no event: a composition no longer in the text is gone.
  if ($script:composition -and -not $text.Contains($script:composition)) { $script:composition = "" }
  if ($script:composition) {
    $at = $text.LastIndexOf($script:composition)
    $text = $text.Remove($at, $script:composition.Length)
  }
  return $text
}

function Move-Host([string]$where) {
  $area = [Windows.SystemParameters]::WorkArea
  $margin = 24
  $win.Left = if ($where -eq 'right') { $area.Right - $win.Width - $margin } else { $area.Left + ($area.Width - $win.Width) / 2 }
  $win.Top = if ($where -eq 'bottom') { $area.Bottom - $win.Height - $margin } else { $area.Top + ($area.Height - $win.Height) / 2 }
}

$timer = New-Object Windows.Threading.DispatcherTimer
$timer.Interval = [TimeSpan]::FromMilliseconds(15)
$timer.Add_Tick({
  try {
    if ([IO.File]::Exists($cmdFile)) {
      $line = [IO.File]::ReadAllText($cmdFile, $utf8).Trim()
      Remove-Item $cmdFile -Force
      $parts = $line.Split(' ', 3)
      switch ($parts[1]) {
        'clear' { $tb.Clear(); $script:composition = "" }
        'present' { $win.Activate() | Out-Null; $tb.Focus() | Out-Null }
        'move' { Move-Host $parts[2] }
      }
      $script:ack = [int]$parts[0]
      $script:dirty = $true
    }
    if (-not $script:dirty) { return }
    $json = @{ pid = $PID; text = (Committed); preedit = $script:composition
               focused = ($win.IsActive -and $tb.IsKeyboardFocused); ack = $script:ack } | ConvertTo-Json -Compress
    if ($json -ne $script:last) {
      [IO.File]::WriteAllText("$state.tmp", $json, $utf8)
      # Fails while the driver is reading the file: then the next tick writes it again.
      Move-Item -Force "$state.tmp" $state -ErrorAction Stop
      $script:last = $json
    }
    $script:dirty = $false
  } catch {}
})
$timer.Start()
$win.ShowDialog() | Out-Null
