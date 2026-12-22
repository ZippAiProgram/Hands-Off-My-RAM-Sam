# SPDX-FileCopyrightText: 2026 Luna Karlsson
# SPDX-License-Identifier: GPL-3.0-only

# Build from the project root using the GNU x64 Rust toolchain.
[CmdletBinding()]
param(
    [switch]$Offline,
    [switch]$VerifyRelease
)

$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    foreach ($tool in @('rustc', 'cargo', 'gcc', 'windres')) {
        Get-Command -Name $tool -CommandType Application -ErrorAction Stop | Out-Null
    }
    $hostLine = rustc -Vv | Select-String '^host:'
    if ($LASTEXITCODE -ne 0 -or "$hostLine" -notmatch 'x86_64-pc-windows-gnu') {
        throw 'Use stable-x86_64-pc-windows-gnu. See docs/BUILD.md.'
    }
    $mode = '--locked'
    if ($Offline -or (Test-Path -LiteralPath 'vendor\windows-sys-0.61.2')) {
        $mode = '--frozen'
    }

    cargo test --release $mode -- --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw 'Regression tests failed.' }
    cargo build --release $mode
    if ($LASTEXITCODE -ne 0) { throw 'Build failed.' }

    $path = Join-Path $PSScriptRoot 'target\release\HandsOffMyRAM.exe'
    $hash = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
    if ($VerifyRelease) {
        $expected = (Get-Content -LiteralPath 'release.sha256' -First 1).Split(' ')[0]
        if ($hash -ne $expected) {
            throw 'The binary differs from the reference build. Compare toolchain versions and options.'
        }
    }

    Set-Content -LiteralPath "$path.sha256" -Value $hash -Encoding Ascii
    & (Join-Path $PSScriptRoot 'Test-Funktion.ps1')
    Write-Output "Built $path"
    Write-Output "SHA-256 $hash"
} finally {
    Pop-Location
}
