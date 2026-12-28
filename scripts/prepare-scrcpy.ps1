[CmdletBinding()]
param([string]$Destination, [switch]$Offline)
$ErrorActionPreference = 'Stop'

# Both clients use scrcpy's version-specific wire format. Reuse the verified
# controller cache without running Gradle or requiring an Android controller build.
$controller = Join-Path $PSScriptRoot '../apps/android/controller'
$deps = New-Item -ItemType Directory -Force "$controller/build/dependencies"
function Get-KynkMirrorAsset([string]$Name, [string]$Url, [string]$Hash) {
    $path = Join-Path $deps.FullName $Name
    if (!(Test-Path -LiteralPath $path) -or (Get-FileHash -LiteralPath $path).Hash -ne $Hash) {
        if ($Offline) { throw "Missing or invalid $Name. Run once without -Offline." }
        Invoke-WebRequest -Uri $Url -OutFile $path -TimeoutSec 90
        if ((Get-FileHash -LiteralPath $path).Hash -ne $Hash) { throw "Invalid SHA-256 for $Name" }
    }
}
Get-KynkMirrorAsset 'scrcpy-server-v4.0' 'https://github.com/Genymobile/scrcpy/releases/download/v4.0/scrcpy-server-v4.0' '84924bd564a1eb6089c872c7521f968058977f91f5ff02514a8c74aff3210f3a'
Get-KynkMirrorAsset 'LICENSE' 'https://raw.githubusercontent.com/Genymobile/scrcpy/v4.0/LICENSE' '01c12035bf35af37241298dc7ad538eb2a07e5c940437bc6876feeaa9d1951d0'

if ($Destination) {
    $out = New-Item -ItemType Directory -Force $Destination
    Copy-Item -LiteralPath "$deps/scrcpy-server-v4.0" -Destination $out.FullName -Force
    Copy-Item -LiteralPath "$deps/LICENSE" -Destination "$out/scrcpy-LICENSE.txt" -Force
}
