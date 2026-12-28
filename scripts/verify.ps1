[CmdletBinding()]
param(
    [ValidateSet('All','Windows','Android')]
    [string]$Target = 'All',
    [switch]$CheckAdb,
    [switch]$Offline
)
$ErrorActionPreference = 'Stop'
function Invoke-CheckedBuild([string]$Tool, [string[]]$Arguments) {
    & $Tool @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Tool failed ($LASTEXITCODE)" }
}

Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $offlineArgs = @()
    if ($Offline) { $offlineArgs += '--offline' }
    if ($Target -ne 'Android') {
        & "$PSScriptRoot/prepare-scrcpy.ps1" -Destination target/debug -Offline:$Offline
        Push-Location apps/windows/ui
        try {
            Invoke-CheckedBuild npm.cmd (@('ci','--no-audit','--no-fund') + $offlineArgs)
            Invoke-CheckedBuild npm.cmd @('run','build')
        } finally { Pop-Location }
        Invoke-CheckedBuild cargo @('fmt','--all','--','--check')
        Invoke-CheckedBuild cargo (@('build','--workspace','--locked') + $offlineArgs)
        Invoke-CheckedBuild cargo (@('test','--workspace','--locked') + $offlineArgs)
        if ($CheckAdb) {
            Invoke-CheckedBuild cargo (@('test','--locked','-p','rustinput-adb','--test','local') + $offlineArgs + @('--','--ignored','--nocapture'))
            Invoke-CheckedBuild cargo (@('test','--locked','-p','rustinput-core','--test','monitor') + $offlineArgs + @('--','--ignored','--nocapture'))
        }
    }
    if ($Target -ne 'Windows') {
        Push-Location apps/android
        try {
            Invoke-CheckedBuild .\gradlew.bat (@(':server:assembleDebug',
                ':server:testDebugUnitTest',':wire:test') + $offlineArgs)
        } finally { Pop-Location }
        New-Item -ItemType Directory -Force target/debug | Out-Null
        Copy-Item apps/android/server/build/outputs/apk/debug/server-debug.apk target/debug/kynk-server.apk -Force
    }
} finally { Pop-Location }
