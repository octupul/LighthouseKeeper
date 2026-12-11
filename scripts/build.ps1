$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (-not (Test-Path $compiler)) {
    throw 'The Windows .NET Framework 4.x C# compiler is required.'
}
$output = Join-Path $root 'bin'
New-Item -ItemType Directory -Force -Path $output | Out-Null
$sources = @(Get-ChildItem (Join-Path $root 'src\LighthouseKeeper\*.cs') | Select-Object -ExpandProperty FullName)
$icon = Join-Path $root 'assets\LighthouseKeeper.ico'
& $compiler /nologo /target:winexe /platform:x64 /optimize+ /warnaserror+ `
    /reference:System.dll /reference:System.Core.dll /reference:System.Drawing.dll `
    /reference:System.Windows.Forms.dll /reference:System.Xml.dll `
    "/win32icon:$icon" "/resource:$icon,WebcamWake.LighthouseKeeper.ico" `
    "/out:$output\LighthouseKeeper.exe" $sources
if ($LASTEXITCODE -ne 0) { throw 'Application build failed.' }
Write-Output "Built $output\LighthouseKeeper.exe"
