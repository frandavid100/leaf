# Press Install in the real Windows font viewer for each style Leaf hands over (issue 279).
param([Parameter(Mandatory)][string]$Binary)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$acks = Join-Path $env:RUNNER_TEMP 'font279'
New-Item -ItemType Directory -Force $acks | Out-Null
$env:LEAF279_ACK_DIR = $acks
$folders = @("$env:LOCALAPPDATA\Microsoft\Windows\Fonts", "$env:SystemRoot\Fonts")
function Installed([string]$Style) {
    $folders | ForEach-Object { Get-ChildItem $_ -Filter "Poppins-$Style*.ttf" -ErrorAction SilentlyContinue }
}
function Elements($Window) {
    $Window.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)
}
$leaf = Start-Process $Binary '--font279-ui-test' -PassThru -RedirectStandardOutput "$acks/out.log" -RedirectStandardError "$acks/err.log"
try {
    foreach ($style in 'Regular', 'Bold', 'Italic', 'BoldItalic') {
        for ($i = 0; $i -lt 600 -and !(Test-Path "$acks/ready-$style"); $i++) {
            if ($leaf.HasExited) { throw "Leaf stopped before $style" }
            Start-Sleep -Milliseconds 200
        }
        $pressed = $false
        for ($i = 0; $i -lt 60 -and !(Installed $style); $i++) {
            $viewer = Get-Process fontview -ErrorAction SilentlyContinue | Where-Object MainWindowHandle | Select-Object -First 1
            if ($viewer -and !$pressed) {
                $window = [Windows.Automation.AutomationElement]::FromHandle($viewer.MainWindowHandle)
                foreach ($element in Elements $window) {
                    if ($element.Current.Name -eq 'Install' -and $element.Current.IsEnabled) {
                        $pattern = $null
                        if ($element.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$pattern)) {
                            $pattern.Invoke()
                            $pressed = $true
                            Write-Output "FONT279_VIEWER_INSTALL_ACTIVATED $style"
                            break
                        }
                    }
                }
            }
            Start-Sleep -Milliseconds 500
        }
        if (!(Installed $style)) {
            Get-Process | Where-Object MainWindowTitle | Format-Table ProcessName, MainWindowTitle | Out-String | Write-Output
            if ($viewer) { Elements $window | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName) '$($_.Current.Name)' enabled=$($_.Current.IsEnabled)" } }
            throw "The system font viewer did not install $style"
        }
        Installed $style | ForEach-Object { Write-Output "FONT279_INSTALLED $($_.FullName)" }
        Get-Process fontview -ErrorAction SilentlyContinue | Stop-Process
        New-Item -ItemType File "$acks/installed-$style" | Out-Null
    }
    if (!$leaf.WaitForExit(60000)) { throw 'Leaf did not finish' }
} finally {
    if (!$leaf.HasExited) { $leaf.Kill() }
    Get-Content "$acks/out.log", "$acks/err.log"
}
if (!(Get-Content "$acks/err.log" -Raw).Contains('FONT279_SYSTEM_INSTALL_OK styles=Regular,Bold,Italic,BoldItalic')) { throw 'Missing marker' }
