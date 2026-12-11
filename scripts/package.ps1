$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$executable = Join-Path $root 'bin\LighthouseKeeper.exe'
if (-not (Test-Path $executable)) {
    throw 'Build the application with scripts\build.ps1 before packaging.'
}
$output = Join-Path $root 'dist'
New-Item -ItemType Directory -Force -Path $output | Out-Null
$archive = Join-Path $output 'LighthouseKeeper-windows-x64.zip'
$files = @($executable, (Join-Path $root 'README.md'), (Join-Path $root 'LICENSE'), (Join-Path $root 'assets'))
Compress-Archive -LiteralPath $files -DestinationPath $archive -Force
$hash = Get-FileHash -LiteralPath $archive -Algorithm SHA256
$hash.Hash.ToLowerInvariant() + '  ' + (Split-Path $archive -Leaf) |
    Set-Content -LiteralPath ($archive + '.sha256') -Encoding Ascii
Write-Output "Packaged $archive"
