# Ask Windows, as a screen reader does, for the controls of Leaf's window and the text of its page.
# Usage: check_windows_reader.ps1 LEAF.EXE
param([string]$Executable)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$env:LANGUAGE = 'en'
$env:GSK_RENDERER = 'cairo'
$env:APPDATA = Join-Path $env:RUNNER_TEMP 'reader roaming'
$env:LOCALAPPDATA = Join-Path $env:RUNNER_TEMP 'reader local'
$wanted = @('Main Menu', 'Bold', 'Undo', 'Document Content')
$line = 'The reader hears this line.'
$document = Join-Path $env:RUNNER_TEMP 'reader.txt'
Set-Content $document "$line`n`nAnd this one."
$app = Start-Process $Executable -ArgumentList "`"$document`"" -PassThru
try {
    $root = [System.Windows.Automation.AutomationElement]::RootElement
    $mine = New-Object System.Windows.Automation.PropertyCondition(
        [System.Windows.Automation.AutomationElement]::ProcessIdProperty, $app.Id)
    $names = @()
    $pattern = [System.Windows.Automation.TextPattern]::Pattern
    # The first question is what makes AccessKit start to answer.
    for ($i = 0; $i -lt 30; $i++) {
        Start-Sleep 2
        if ($app.HasExited) { throw "Leaf closed: $($app.ExitCode)" }
        $text = ''
        $names = @(foreach ($window in $root.FindAll('Children', $mine)) {
            foreach ($control in $window.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)) {
                $control.Current.Name
                $found = $null
                if ($control.Current.Name -eq 'Document Content' -and $control.TryGetCurrentPattern($pattern, [ref]$found)) {
                    $text = $found.DocumentRange.GetText(-1)
                }
            }
        })
        $missing = @($wanted | Where-Object { $names -notcontains $_ })
        if (!$text.Contains($line)) { $missing += 'the text of the page' }
        if (!$missing) { break }
    }
    Write-Output "Controls: $($names.Count)"
    $names | Where-Object { $_ } | Select-Object -Unique -First 80 | ForEach-Object { "  $_" }
    Write-Output "Text of the page: $text"
    if ($missing) { throw "A screen reader doesn't find: $($missing -join ', ')" }
    Write-Output 'WINDOWS_READER_OK'
} finally {
    if (!$app.HasExited) { $app.Kill() }
}
