# SPDX-FileCopyrightText: 2026 Luna Karlsson
# SPDX-License-Identifier: GPL-3.0-only

# Read-only with respect to system settings. Does not empty memory or save raw snapshots.
[CmdletBinding()]
param([ValidateRange(1,500)][int]$Rounds=5,[switch]$RequireFull)
$ErrorActionPreference='Stop'
$exe = Join-Path $PSScriptRoot 'target\release\HandsOffMyRAM.exe'
if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Build HOMRS with Build.ps1 first.' }
$expected = (Get-Content -LiteralPath "$exe.sha256" -First 1).Trim()
if ((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -ne $expected) {
    throw 'The executable changed after the build. Run Build.ps1 again.'
}
$dir=Join-Path $PSScriptRoot ('Verification-'+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $dir |Out-Null
Write-Output "Results folder: $dir"
$proc=Start-Process -FilePath $exe -WindowStyle Hidden -WorkingDirectory $dir -ArgumentList "--verify $Rounds" -PassThru
if(!$proc.WaitForExit(130000*($Rounds+1)) -or $proc.ExitCode -ne 0){throw 'Refresh test failed'}
$rows=@(Import-Csv -LiteralPath (Join-Path $dir 'HOMRS-verify.csv'))
if($rows.Count -ne ($Rounds+1)){throw 'Report incomplete'}
$rows | Select-Object -First 1
$rows | Select-Object -Last 1
if($RequireFull -and @($rows|Where-Object {$_.mode -ne 'pages' -or [long]$_.pages -eq 0 -or [long]$_.files -eq 0 -or [long]$_.unresolved -ge [long]$_.files}).Count){throw 'Physical pages or resolved file names are missing. Check report.'}
