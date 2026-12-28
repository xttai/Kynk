[CmdletBinding()]
param(
    [switch]$Offline,
    [ValidateNotNullOrEmpty()]
    [string]$ReleaseSigningAlias
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$flags = @()
if ($Offline) { $flags += '--offline' }

Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { $env:ANDROID_SDK_ROOT }
    Push-Location apps/windows/ui
    try {
        & npm.cmd ci --no-audit --no-fund @flags
        & npm.cmd run build:android
    } finally { Pop-Location }

    $controller = 'apps/android/controller'
    & "$PSScriptRoot/prepare-scrcpy.ps1" -Offline:$Offline
    $variant = if ($ReleaseSigningAlias) { 'Release' } else { 'Debug' }
    & "$controller/gradlew.bat" -p $controller testDebugUnitTest "assemble$variant" "lint$variant" @flags
    if ($LASTEXITCODE) { throw 'Controller build failed' }
    $folder = "$controller/build/outputs/apk/$($variant.ToLowerInvariant())"
    $metadata = Get-Content "$folder/output-metadata.json" -Raw | ConvertFrom-Json
    if ($metadata.elements.Count -ne 1 -or $metadata.applicationId -ne 'dev.rustinput.controller') {
        throw 'Unexpected controller package'
    }
    $apk = Join-Path $folder $metadata.elements[0].outputFile
    $version = $metadata.elements[0].versionName
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Invalid Android controller version' }
    $signer = "$sdk/build-tools/36.0.0/apksigner.bat"
    $name = "Kynk-$version-android-controller-debug.apk"
    if ($ReleaseSigningAlias) {
        # The signing key stays in the Windows user's personal certificate store.
        $name = "Kynk-$version-android.apk"
        $signed = Join-Path $folder $name
        & $signer sign --ks NONE --ks-type Windows-MY --ks-pass 'pass:' --ks-key-alias $ReleaseSigningAlias `
            --v4-signing-enabled false --out $signed $apk
        if ($LASTEXITCODE) { throw 'APK signing failed' }
        $apk = $signed
    }
    & $signer verify $apk
    if ($LASTEXITCODE) { throw 'APK signature verification failed' }

    $output = New-Item -ItemType Directory -Force dist
    $package = Join-Path $output.FullName $name
    Copy-Item -LiteralPath $apk -Destination $package
    $hash = (Get-FileHash -LiteralPath $package -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -LiteralPath "$package.sha256" -Value "$hash  $name" -Encoding ascii
    Get-Item -LiteralPath $package
} finally { Pop-Location }
