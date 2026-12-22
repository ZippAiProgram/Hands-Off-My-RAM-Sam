# SPDX-FileCopyrightText: 2026 Luna Karlsson
# SPDX-License-Identifier: GPL-3.0-only

# Windows x64, PowerShell. Synthetic inputs only. No elevation or memory operations.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'target\release\HandsOffMyRAM.exe'
if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Build HOMRS with Build.ps1 first.' }
$expected = (Get-Content -LiteralPath "$exe.sha256" -First 1).Trim()
if ((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -ne $expected) {
    throw 'The executable changed after the build. Run Build.ps1 again.'
}
$dir = Join-Path $PSScriptRoot ('DemoTest-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $dir | Out-Null
function Invoke-DemoTest([string]$Options, [int]$ExpectedCode = 0) {
    $proc = Start-Process -FilePath $exe -ArgumentList $Options -WorkingDirectory $dir -WindowStyle Hidden -PassThru
    if (!$proc.WaitForExit(60000) -or $proc.ExitCode -ne $ExpectedCode) { throw "Failed $Options" }
}
function ConvertTo-Kib([string]$Value) { return [long]($Value -replace '[ K]', '') }
foreach ($name in @('DEMO','DEMO-0.3.2')) {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot "$name.rvy") -Destination $dir
    Invoke-DemoTest "--open $name.rvy --smoke"
    Invoke-DemoTest "--win32-only --open $name.rvy --smoke"
    Invoke-DemoTest "--check $name.rvy $name.txt"
    Invoke-DemoTest "--check $name.rvy $name.txt" 5
    $tabs = @{}
    foreach ($i in 1..7) {
        Invoke-DemoTest "--export-csv $name.rvy $i $name-$i.csv"
        $tabs[$i] = @(Import-Csv -Encoding UTF8 -LiteralPath (Join-Path $dir "$name-$i.csv"))
    }
    Invoke-DemoTest "--export-csv $name.rvy 7 $name-7.csv" 5
    foreach ($index in 1..7) {
        if ($tabs[$index].Count -lt 1) { throw "No data in view $index" }
    }
    $standby = @($tabs[4] | Where-Object List -eq 'Standby').Count * 4
    $priorities = ($tabs[3][0..7] | ForEach-Object { ConvertTo-Kib $_.Standby } | Measure-Object -Sum).Sum
    if ($standby -ne 4096 -or $priorities -ne $standby -or (ConvertTo-Kib $tabs[1][-1].Standby) -ne $standby) { throw 'Standby' }
    if ($tabs[4].Count -ne 1028 -or $tabs[7].Count -ne 1026) { throw 'Page count' }
    if ($tabs[2][0].Session -ne '1' -or $tabs[2][0].'Page Faults' -ne '3') { throw 'Process' }
    if ($tabs[5][0].End -ne '0x404000') { throw 'Address range' }
    foreach ($row in $tabs[6]) {
        $items = @($tabs[7] | Where-Object Path -eq $row.Path)
        if ($items.Count * 4 -ne (ConvertTo-Kib $row.Total)) { throw 'File size' }
        foreach ($kind in @('Standby','Modified','Active')) {
            if (@($items | Where-Object List -eq $kind).Count * 4 -ne (ConvertTo-Kib $row.$kind)) { throw "File $kind" }
        }
    }
    Write-Output "$name OK"
}
Invoke-DemoTest '--check DEMO.txt bad.txt' 1
Invoke-DemoTest '--open DEMO.txt --smoke' 4
Invoke-DemoTest '--export-csv DEMO.rvy 8 wrong.csv' 2
Invoke-DemoTest '--check DEMO.rvy check.exe' 2
Invoke-DemoTest '--export-csv DEMO.rvy 7 output.exe' 2
Invoke-DemoTest '--export-csv DEMO.rvy 7 NUL.csv' 5
Invoke-DemoTest '--capture unexpected.exe' 2
$truncated = [IO.File]::ReadAllBytes((Join-Path $dir 'DEMO.rvy'))
[IO.File]::WriteAllBytes((Join-Path $dir 'short.rvy'), [byte[]]$truncated[0..255])
Invoke-DemoTest '--check short.rvy short.txt' 1
foreach ($file in @('check.exe','output.exe','unexpected.exe','short.txt')) {
    if (Test-Path -LiteralPath (Join-Path $dir $file)) { throw "Unexpected output $file" }
}
if ((Test-Path -LiteralPath "$dir\bad.txt") -or (Test-Path -LiteralPath "$dir\wrong.csv")) { throw 'Unexpected output' }
Write-Output "Results folder $dir"
