# Press Install in the real Windows font viewer for each style Leaf hands over (issue 279).
param([Parameter(Mandatory)][string]$Binary)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -Namespace Leaf -Name Pointer -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint x, uint y, uint data, UIntPtr extra);
'@
[Leaf.Pointer]::SetProcessDPIAware() | Out-Null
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
        for ($i = 0; $i -lt 60 -and !(Installed $style); $i++) {
            $viewer = Get-Process fontview -ErrorAction SilentlyContinue | Where-Object MainWindowHandle | Select-Object -First 1
            # The viewer paints its own buttons, without an accessible action: use the pointer.
            if ($viewer -and $i % 8 -eq 2) {
                $window = [Windows.Automation.AutomationElement]::FromHandle($viewer.MainWindowHandle)
                $button = Elements $window | Where-Object { $_.Current.Name.Trim() -eq 'Install' } | Select-Object -First 1
                if ($button) {
                    $box = $button.Current.BoundingRectangle
                    [Leaf.Pointer]::SetForegroundWindow($viewer.MainWindowHandle) | Out-Null
                    Start-Sleep -Milliseconds 300
                    [Leaf.Pointer]::SetCursorPos([int]($box.X + $box.Width / 2), [int]($box.Y + $box.Height / 2)) | Out-Null
                    [Leaf.Pointer]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
                    Start-Sleep -Milliseconds 80
                    [Leaf.Pointer]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
                    Write-Output "FONT279_VIEWER_INSTALL_ACTIVATED $style class=$($button.Current.ClassName) box=$box"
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
