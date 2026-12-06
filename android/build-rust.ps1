# Builds libenglishmyanmar.so for phones and for the emulator, into jniLibs.
# Needs: Android SDK with an NDK, rustup targets aarch64-linux-android and
# x86_64-linux-android, and cargo-ndk (cargo install cargo-ndk).
$ErrorActionPreference = 'Stop'

$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } elseif ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } else { 'C:\Android\Sdk' }
$ndk = Get-ChildItem "$sdk\ndk" -Directory -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -Last 1
if (-not $ndk) { throw "No NDK under $sdk\ndk" }
$env:ANDROID_NDK_HOME = $ndk.FullName
Write-Output "NDK: $($ndk.Name)"

Push-Location (Join-Path $PSScriptRoot 'rust')
try {
    cargo ndk -t arm64-v8a -t x86_64 -o ../app/src/main/jniLibs build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo ndk failed" }
} finally {
    Pop-Location
}

Get-ChildItem (Join-Path $PSScriptRoot 'app\src\main\jniLibs') -Recurse -Filter *.so |
    ForEach-Object { "{0,10:N0} KB  {1}" -f ($_.Length / 1KB), $_.FullName.Substring($PSScriptRoot.Length + 1) }
