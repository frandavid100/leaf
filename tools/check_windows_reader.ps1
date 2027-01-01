# Ask Windows, as a screen reader does, for the controls of Leaf's window.
# Usage: check_windows_reader.ps1 LEAF.EXE
param([string]$Executable)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$env:LANGUAGE = 'en'
$env:GSK_RENDERER = 'cairo'
$env:APPDATA = Join-Path $env:RUNNER_TEMP 'reader roaming'
$env:LOCALAPPDATA = Join-Path $env:RUNNER_TEMP 'reader local'
$wanted = @('Main Menu', 'Bold', 'Undo', 'Document Content')
$app = Start-Process $Executable -ArgumentList '--test-document' -PassThru
try {
    $root = [System.Windows.Automation.AutomationElement]::RootElement
    $mine = New-Object System.Windows.Automation.PropertyCondition(
        [System.Windows.Automation.AutomationElement]::ProcessIdProperty, $app.Id)
    $names = @()
    # The first question is what makes AccessKit start to answer.
    for ($i = 0; $i -lt 30; $i++) {
        Start-Sleep 2
        if ($app.HasExited) { throw "Leaf closed: $($app.ExitCode)" }
        $names = @(foreach ($window in $root.FindAll('Children', $mine)) {
            foreach ($control in $window.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)) {
                $control.Current.Name
            }
        })
        $missing = @($wanted | Where-Object { $names -notcontains $_ })
        if (!$missing) { break }
    }
    Write-Output "Controls: $($names.Count)"
    $names | Where-Object { $_ } | Select-Object -Unique -First 80 | ForEach-Object { "  $_" }
    if ($missing) { throw "A screen reader doesn't find: $($missing -join ', ')" }
    Write-Output 'WINDOWS_READER_OK'
} finally {
    if (!$app.HasExited) { $app.Kill() }
}
