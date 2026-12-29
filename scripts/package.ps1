[CmdletBinding()]
param(
    [string]$MakeNsis = 'makensis.exe',
    [switch]$Offline
)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $compiler = (Get-Command $MakeNsis -CommandType Application).Source
    $sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { $env:ANDROID_SDK_ROOT }
    $platform = (Resolve-Path (Join-Path $sdk 'platform-tools')).Path
    $version = (Get-Content apps/windows/tauri.conf.json -Raw | ConvertFrom-Json).version
    if ($version -notmatch '^(\d+\.\d+\.\d+)(?:-beta)?$') { throw 'Invalid release version' }
    $numericVersion = $Matches[1]
    $argsOffline = @()
    if ($Offline) { $argsOffline += '--offline' }
    & "$PSScriptRoot/verify.ps1" -Target Windows -Offline:$Offline
    Push-Location apps/android
    try {
        & .\gradlew.bat :server:assembleRelease :server:testDebugUnitTest :wire:test @argsOffline
        if ($LASTEXITCODE) { throw 'Android build failed' }
    } finally { Pop-Location }
    & cargo build --release --locked -p kynk-windows @argsOffline
    if ($LASTEXITCODE) { throw 'Windows release build failed' }
    & "$PSScriptRoot/prepare-scrcpy.ps1" -Destination target/release -Offline:$Offline
    $output = New-Item -ItemType Directory -Force dist
    & $compiler /INPUTCHARSET UTF8 "/DVERSION=$version" "/DNUMERIC_VERSION=$numericVersion" "/DPLATFORM=$platform" scripts/kynk.nsi
    if ($LASTEXITCODE) { throw 'NSIS packaging failed' }
    $name = "Kynk-$version-windows-x64-setup.exe"
    $package = Join-Path $output.FullName $name
    $hash = (Get-FileHash -LiteralPath $package -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -LiteralPath "$package.sha256" -Value "$hash  $name" -Encoding ascii
    Get-Item -LiteralPath $package
} finally { Pop-Location }
