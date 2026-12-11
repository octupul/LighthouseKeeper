param(
    [ValidateSet('x86_64-pc-windows-msvc', 'x86_64-pc-windows-gnullvm')]
    [string]$Target = 'x86_64-pc-windows-msvc',
    [string]$OutputDirectory = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist')
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$executable = Join-Path $root "target\$Target\release\LighthouseKeeper.exe"
if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) {
    throw "Build the application with cargo build --release --locked --target $Target before packaging."
}
$output = $OutputDirectory
New-Item -ItemType Directory -Force -Path $output | Out-Null
$archive = Join-Path $output 'LighthouseKeeper-windows-x64.zip'
$files = @($executable, (Join-Path $root 'README.md'), (Join-Path $root 'LICENSE'), (Join-Path $root 'assets'))
Compress-Archive -LiteralPath $files -DestinationPath $archive -Force
$hash = Get-FileHash -LiteralPath $archive -Algorithm SHA256
$hash.Hash.ToLowerInvariant() + '  ' + (Split-Path $archive -Leaf) |
    Set-Content -LiteralPath ($archive + '.sha256') -Encoding Ascii
Write-Output "Packaged $archive"
