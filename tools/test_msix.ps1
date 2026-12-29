# Install the Store package on this machine, as Windows would, and use Leaf inside it.
# For disposable test machines: it trusts a throwaway certificate and types on the desktop.
param([string]$Output = "$PSScriptRoot/../dist/store")
$ErrorActionPreference = 'Stop'
$Output = (Resolve-Path $Output).Path
$info = Get-Content "$Output/package.json" -Raw | ConvertFrom-Json
$logs = Join-Path $Output 'logs'
New-Item $logs -ItemType Directory -Force | Out-Null
$kit = (Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1).FullName

# Sign a copy: the package for the Store stays unsigned.
$signed = Join-Path $env:RUNNER_TEMP 'leaf-signed.msix'
Copy-Item "$Output/$($info.file)" $signed -Force
$certificate = New-SelfSignedCertificate -Type Custom -Subject $info.publisher -KeyUsage DigitalSignature `
    -CertStoreLocation Cert:\CurrentUser\My -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
$public = Join-Path $env:RUNNER_TEMP 'leaf-test.cer'
Export-Certificate -Cert $certificate -FilePath $public | Out-Null
Import-Certificate -FilePath $public -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
& $kit sign /fd SHA256 /sha1 $certificate.Thumbprint $signed
if ($LASTEXITCODE -ne 0) { throw 'Test signature failed' }

Import-Module Appx -UseWindowsPowerShell -WarningAction SilentlyContinue
Add-AppxPackage $signed
$installed = Get-AppxPackage $info.identityName
if (!$installed) { throw 'The package is not installed' }
$family = $installed.PackageFamilyName
$private = Join-Path $env:LOCALAPPDATA "Packages\$family\LocalCache"
Write-Output "Installed $($installed.PackageFullName)"

function Wait-For([scriptblock]$Condition, [string]$What, [int]$Seconds = 60) {
    $end = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $end) { $value = & $Condition; if ($value) { return $value }; Start-Sleep -Milliseconds 500 }
    Save-Screen 'failure'
    throw "Timed out: $What"
}
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Save-Screen([string]$Name) {
    $bounds = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = [Drawing.Bitmap]::new($bounds.Width, $bounds.Height)
    [Drawing.Graphics]::FromImage($image).CopyFromScreen($bounds.Location, [Drawing.Point]::Empty, $bounds.Size)
    $image.Save("$logs/$Name.png")
}

# 1. Leaf's own checks, with the identity and redirected folders of the package.
$program = Join-Path $installed.InstallLocation 'bin\leaf.exe'
function Test-Inside([string]$Argument, [string]$Marker, [string]$Language = 'en') {
    $name = "$($Argument.Trim('-'))-$Language"
    $script = Join-Path $env:RUNNER_TEMP "$name.cmd"
    Set-Content $script -Encoding ascii @"
@echo off
set PATH=%SystemRoot%\system32;%SystemRoot%
set GSK_RENDERER=cairo
set LC_ALL=en_US.UTF-8
set LANGUAGE=$Language
"$program" $Argument > "$logs\$name.log" 2>&1
> "$logs\$name.exit" echo exit=%ERRORLEVEL%
"@
    Remove-Item "$logs\$name.exit" -ErrorAction SilentlyContinue
    Invoke-CommandInDesktopPackage -PackageFamilyName $family -AppId Leaf -Command cmd.exe -Args "/c `"$script`"" -PreventBreakaway
    [void](Wait-For { Test-Path "$logs\$name.exit" } $name 120)
    Start-Sleep 1
    Get-Content "$logs\$name.log" | Select-Object -Last 15
    if (!(Get-Content "$logs\$name.exit" -Raw).Contains('exit=0') -or
        !(Get-Content "$logs\$name.log" -Raw).Contains($Marker)) { throw "Failed inside the package: $name" }
}
Test-Inside '--localization-ui-test' 'LOCALIZATION_UI_OK' 'en'
Test-Inside '--localization-ui-test' 'LOCALIZATION_UI_OK' 'es'
Test-Inside '--windows-package-test' 'WINDOWS_PACKAGE_RESOURCES_OK'
Test-Inside '--multiwindow-test' 'MULTIWINDOW_OK'
if (!(Test-Path "$private\Roaming\Leaf\preferences.json")) { throw 'Preferences are not in the private folder of the package' }
Write-Output 'Preferences are stored in the package data'

# 2. The way people use it: Windows starts Leaf, and later hands it a document.
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class LeafActivation {
  [ComImport, Guid("45BA127D-10A8-46EA-8AB7-56EA9078943C")] class Manager {}
  [ComImport, Guid("2e941141-7f97-4756-ba1d-9decde894a3d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IManager {
    int ActivateApplication([MarshalAs(UnmanagedType.LPWStr)] string id, [MarshalAs(UnmanagedType.LPWStr)] string args, int options, out uint pid);
    int ActivateForFile([MarshalAs(UnmanagedType.LPWStr)] string id, IntPtr items, [MarshalAs(UnmanagedType.LPWStr)] string verb, out uint pid);
  }
  [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
  static extern void SHCreateItemFromParsingName(string path, IntPtr context, [In] ref Guid iid, out IntPtr item);
  [DllImport("shell32.dll", PreserveSig = false)]
  static extern void SHCreateShellItemArrayFromShellItem(IntPtr item, [In] ref Guid iid, out IntPtr array);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  public static uint Open(string id) { uint pid; ((IManager)new Manager()).ActivateApplication(id, null, 0, out pid); return pid; }
  public static uint OpenFile(string id, string path) {
    Guid item = new Guid("43826d1e-e718-42ee-bc55-a1e261c37bfe"), array = new Guid("b63ea76d-1f85-456f-a19c-48159efa858b");
    IntPtr one, many; uint pid;
    SHCreateItemFromParsingName(path, IntPtr.Zero, ref item, out one);
    SHCreateShellItemArrayFromShellItem(one, ref array, out many);
    ((IManager)new Manager()).ActivateForFile(id, many, "open", out pid); return pid;
  }
}
'@
$app = "$family!Leaf"
[void][LeafActivation]::Open($app)
$leaf = Wait-For { Get-Process leaf -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1 } 'first window'
if (!$leaf.Path.StartsWith($installed.InstallLocation)) { throw "Another Leaf was started: $($leaf.Path)" }
Start-Sleep 5
Save-Screen '1-start'
Write-Output "Started: '$($leaf.MainWindowTitle)' $($leaf.Path)"

# Every type of the manifest must reach Leaf through Windows' own file activation.
$documents = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'Leaf prueba ñ'
New-Item $documents -ItemType Directory -Force | Out-Null
$text = Join-Path $documents 'Carta con eñe.txt'
Set-Content $text 'Texto de prueba' -Encoding utf8NoBOM
[void][LeafActivation]::OpenFile($app, $text)
Start-Sleep 8
Save-Screen '2-opened-file'
$windows = Get-Process leaf | Select-Object Id, MainWindowTitle, MainWindowHandle
$windows | Format-Table | Out-String | Write-Output

# 3. Edit and save in Documents, and leave another change to the recovery copies.
$window = Wait-For { Get-Process leaf | Where-Object MainWindowTitle -like '*Carta*' | Select-Object -First 1 } 'window of the document'
[void][LeafActivation]::SetForegroundWindow($window.MainWindowHandle)
Start-Sleep 2
[Windows.Forms.SendKeys]::SendWait('Guardado ')
Start-Sleep 3
Save-Screen '3-edited'
[void](Wait-For { Get-ChildItem "$private\Local\Leaf\recovery" -Recurse -File -ErrorAction SilentlyContinue } 'recovery copy in the private folder' 90)
Get-ChildItem "$private\Local\Leaf\recovery" -Recurse -File | Select-Object FullName, Length | Format-List | Out-String | Write-Output
[Windows.Forms.SendKeys]::SendWait('^s')
[void](Wait-For { (Get-Content $text -Raw).Contains('Guardado') } 'saved document in Documents' 40)
Save-Screen '4-saved'
Write-Output "Saved: $(Get-Content $text -Raw)"

# 4. Removal takes the program and its private data, and leaves the documents.
Get-Process leaf | Stop-Process -Force
Start-Sleep 2
Remove-AppxPackage $installed.PackageFullName
[void](Wait-For { !(Get-AppxPackage $info.identityName) } 'removal')
if (Test-Path "$private\Roaming\Leaf") { throw 'Private data remains after the removal' }
if (!(Test-Path $text)) { throw 'The removal deleted a document' }
Write-Output 'MSIX_TEST_OK'
