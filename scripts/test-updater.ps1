# Tests how "Update CsMango.ps1" swaps a build in and back, with no GitHub
# and no CsMango: a folder that stands in for the installed build and one
# for the downloaded build. CI runs it on Windows in both PowerShells, the
# one Windows comes with (which the app starts) and 7.
#
#   powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\test-updater.ps1

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

$OnWindows = $env:OS -eq 'Windows_NT'
# The script reads this name as it loads. Only Windows has it.
if (-not $env:LOCALAPPDATA) { $env:LOCALAPPDATA = [IO.Path]::GetTempPath() }
$packaging = Join-Path (Join-Path (Split-Path $PSScriptRoot -Parent) 'packaging') 'windows'
. (Join-Path $packaging 'Update CsMango.ps1')

$OldCommit = 'a' * 40
$NewCommit = 'b' * 40
$Root = Join-Path ([IO.Path]::GetTempPath()) "csmango-updater-test-$PID"
$script:Failures = 0

function Assert-Equal($Actual, $Expected, [string] $What) {
    if ($Actual -eq $Expected) {
        Write-Host "  ok: $What"
        return
    }
    Write-Host "  FAILED: $What. Wanted '$Expected', found '$Actual'." -ForegroundColor Red
    $script:Failures++
}

function Read-Text([string] $Folder, [string] $Name) {
    $file = Join-Path $Folder $Name
    if (-not (Test-Path -LiteralPath $file)) { return '(no file)' }
    return (Get-Content -LiteralPath $file -Raw).Trim()
}

# An installed build of two files and a downloaded one of three, in folders
# of this test's own. The functions under test read these names.
function New-TwoBuilds([string] $Name) {
    $script:AppFolder = Join-Path (Join-Path $Root $Name) 'app'
    $script:BuildFile = Join-Path $AppFolder 'build.txt'
    $script:NextFolder = Join-Path $AppFolder 'next-build'
    $script:PreviousFolder = Join-Path $AppFolder 'previous-build'
    $script:ReplacedFolder = Join-Path $AppFolder 'replaced-build'
    $script:DroppedFolder = Join-Path $AppFolder 'dropped-build'
    # A file that cannot be moved is not waited for.
    $script:MoveTries = 1
    $download = Join-Path (Join-Path $Root $Name) 'download'
    New-Item -ItemType Directory -Path $AppFolder, $download | Out-Null
    Set-Content -LiteralPath (Join-Path $AppFolder 'a.txt') -Value 'old a'
    Set-Content -LiteralPath (Join-Path $AppFolder 'b.txt') -Value 'old b'
    Set-Content -LiteralPath $BuildFile -Value $OldCommit
    Set-Content -LiteralPath (Join-Path $download 'a.txt') -Value 'new a'
    Set-Content -LiteralPath (Join-Path $download 'b.txt') -Value 'new b'
    Set-Content -LiteralPath (Join-Path $download 'c.txt') -Value 'new c'
    Set-Content -LiteralPath (Join-Path $download 'build.txt') -Value $NewCommit
    return $download
}

function Test-AWholeSwap {
    Write-Host 'A build is swapped in whole, and the one before is kept'
    $download = New-TwoBuilds 'whole'
    Copy-NextBuild $download
    Assert-Equal (Read-Text $AppFolder 'a.txt') 'old a' 'the installed build is untouched while the new one is copied and checked'
    Install-NextBuild $NewCommit
    Assert-Equal (Read-Text $AppFolder 'a.txt') 'new a' 'the first file is the new one'
    Assert-Equal (Read-Text $AppFolder 'b.txt') 'new b' 'the second file is the new one'
    Assert-Equal (Read-Text $AppFolder 'c.txt') 'new c' 'a file only the new build has is there'
    Assert-Equal (Read-Text $AppFolder 'build.txt') $NewCommit 'build.txt names the new build'
    Assert-Equal (Read-Text $PreviousFolder 'a.txt') 'old a' 'the build before is kept'
    Assert-Equal (Read-Text $PreviousFolder 'build.txt') $OldCommit 'with the build.txt that names it'
    Assert-Equal (Test-Path -LiteralPath $NextFolder) $false 'the folder the new build was checked in is gone'
    Assert-Equal (Test-Path -LiteralPath (Join-Path $packaging 'Go back one build.cmd')) $true 'the file the update names for going back is in the build'
}

function Test-ASecondUpdate {
    Write-Host 'The next update keeps the build it replaces, in place of the one kept before'
    $download = New-TwoBuilds 'second'
    Copy-NextBuild $download
    Install-NextBuild $NewCommit
    Set-Content -LiteralPath (Join-Path $download 'a.txt') -Value 'newest a'
    Copy-NextBuild $download
    Install-NextBuild ('c' * 40)
    Assert-Equal (Read-Text $AppFolder 'a.txt') 'newest a' 'the newest build is in place'
    Assert-Equal (Read-Text $PreviousFolder 'a.txt') 'new a' 'the build it replaced is the one kept'
    Assert-Equal (Read-Text $PreviousFolder 'build.txt') $NewCommit 'with the build.txt that names it'
    Assert-Equal (Test-Path -LiteralPath $DroppedFolder) $false 'and the build kept before is gone'
}

# The second file is held open with no sharing, as a program that has not
# let go of it would hold it, so the swap fails after the first file was
# swapped. Only Windows keeps an open file from being moved, so only there
# is this run.
function Test-AFailedSwap {
    Write-Host 'A file that cannot be replaced leaves the build that was there, whole'
    if (-not $OnWindows) {
        Write-Host '  not run: only Windows keeps an open file from being moved'
        return
    }
    $download = New-TwoBuilds 'failed'
    New-Item -ItemType Directory -Path $PreviousFolder | Out-Null
    Set-Content -LiteralPath (Join-Path $PreviousFolder 'a.txt') -Value 'older a'
    Copy-NextBuild $download
    $held = [IO.File]::Open((Join-Path $AppFolder 'b.txt'), 'Open', 'Read', 'None')
    $said = ''
    try { Install-NextBuild $NewCommit } catch { $said = $_.Exception.Message } finally { $held.Dispose() }
    Assert-Equal ($said -like '*was put back*') $true "the swap stops and says the build was put back (it said: $said)"
    Assert-Equal (Read-Text $AppFolder 'a.txt') 'old a' 'the file that was already swapped is the old one again'
    Assert-Equal (Read-Text $AppFolder 'b.txt') 'old b' 'the file that could not be replaced is the old one'
    Assert-Equal (Read-Text $AppFolder 'c.txt') '(no file)' 'no file of the new build was left behind'
    Assert-Equal (Read-Text $AppFolder 'build.txt') $OldCommit 'build.txt still names the old build, so the next run updates again'
    Assert-Equal (Read-Text $PreviousFolder 'a.txt') 'older a' 'the build kept from the update before is still the way back'
}

function Test-GoingBack {
    Write-Host 'Going back swaps the build before in, and going back again returns'
    $download = New-TwoBuilds 'back'
    Copy-NextBuild $download
    Install-NextBuild $NewCommit
    Switch-ToPreviousBuild
    Assert-Equal (Read-Text $AppFolder 'a.txt') 'old a' 'the first file is the old one'
    Assert-Equal (Read-Text $AppFolder 'b.txt') 'old b' 'the second file is the old one'
    Assert-Equal (Read-Text $AppFolder 'build.txt') $OldCommit 'build.txt names the old build'
    Assert-Equal (Read-Text $PreviousFolder 'a.txt') 'new a' 'the newer build is the one kept now'
    Switch-ToPreviousBuild
    Assert-Equal (Read-Text $AppFolder 'a.txt') 'new a' 'back again, the first file is the new one'
    Assert-Equal (Read-Text $AppFolder 'build.txt') $NewCommit 'and build.txt names the new build'
    Assert-Equal (Read-Text $PreviousFolder 'build.txt') $OldCommit 'with the old build kept once more'
}

function Test-NothingToGoBackTo {
    Write-Host 'With no build kept, going back changes nothing and says so'
    New-TwoBuilds 'nothing-kept' | Out-Null
    $said = ''
    try { Switch-ToPreviousBuild } catch { $said = $_.Exception.Message }
    Assert-Equal $said 'No earlier build is kept here.' 'it says that no earlier build is kept'
    Assert-Equal (Read-Text $AppFolder 'a.txt') 'old a' 'the installed build is untouched'
    Assert-Equal (Read-Text $AppFolder 'build.txt') $OldCommit 'and so is its build.txt'
}

try {
    Test-AWholeSwap
    Test-ASecondUpdate
    Test-AFailedSwap
    Test-GoingBack
    Test-NothingToGoBackTo
} finally {
    Remove-Item -LiteralPath $Root -Recurse -Force -ErrorAction SilentlyContinue
}
if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) checks failed." -ForegroundColor Red
    exit 1
}
Write-Host 'All checks passed.'
