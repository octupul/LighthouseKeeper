param([switch]$Camera, [switch]$Blackout, [switch]$ScreenSaver)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$output = Join-Path $root 'bin'
New-Item -ItemType Directory -Force -Path $output | Out-Null
$sources = @(Get-ChildItem (Join-Path $root 'src\LighthouseKeeper\*.cs') | Select-Object -ExpandProperty FullName)
$sources += Join-Path $root 'tests\LighthouseKeeper.Tests\Tests.cs'
$icon = Join-Path $root 'assets\LighthouseKeeper.ico'
& $compiler /nologo /target:exe /main:WebcamWake.Tests /platform:x64 /optimize+ /warnaserror+ `
    /reference:System.dll /reference:System.Core.dll /reference:System.Drawing.dll `
    /reference:System.Windows.Forms.dll /reference:System.Xml.dll `
    "/resource:$icon,WebcamWake.LighthouseKeeper.ico" "/out:$output\LighthouseKeeper.Tests.exe" $sources
if ($LASTEXITCODE -ne 0) { throw 'Test build failed.' }
$testArgs = @()
if ($Blackout) { $testArgs += '--blackout' }
elseif ($Camera) { $testArgs += '--camera' }
if ($ScreenSaver) { $testArgs += '--screensaver' }
& "$output\LighthouseKeeper.Tests.exe" @testArgs
if ($LASTEXITCODE -ne 0) { throw 'Tests failed.' }
