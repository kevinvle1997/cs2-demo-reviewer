# Fetches the newest Windows build of CsMango that GitHub made from main and
# puts it in this folder, in place of the copy that is here. That copy is
# kept in "previous-build" until the next update, and -Back puts it back.
# Nothing under %LOCALAPPDATA%\CsMango (the library, settings, clips) is
# touched.
#
# Run it with "Update CsMango.cmd", or from Settings > Updates in the app.
# It works in the PowerShell that comes with Windows (5.1) and in 7.
param(
    # Started by the app's Update button: no question before CsMango closes,
    # and CsMango opens again once it is updated.
    [switch] $FromApp,
    # Swaps the build the last update replaced back in. Run again, it swaps
    # the newer one in again.
    [switch] $Back
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

$Repository = 'kevinvle1997/cs2-demo-reviewer'
$Workflow = 'ci.yml'
$ArtifactName = 'csmango-windows-x64'
$Programs = @('csmango', 'csmango_worker')
$AppFolder = $PSScriptRoot
$BuildFile = Join-Path $AppFolder 'build.txt'
# The new build, copied and checked here while the installed one is whole.
$NextFolder = Join-Path $AppFolder 'next-build'
# The build the last update replaced.
$PreviousFolder = Join-Path $AppFolder 'previous-build'
# Where a swap puts the files it replaces, until it has gone through.
$ReplacedFolder = Join-Path $AppFolder 'replaced-build'
# The kept build that a newer one takes the place of, on its way out.
$DroppedFolder = Join-Path $AppFolder 'dropped-build'
# A program that just exited can hold its file for a moment longer, so a
# file is tried this often, half a second apart.
$MoveTries = 10
$DataFolder = Join-Path $env:LOCALAPPDATA 'CsMango'
# The token is kept encrypted for this Windows account alone (DPAPI).
$TokenFile = Join-Path $DataFolder 'github-token.txt'
$NewTokenPage = 'https://github.com/settings/personal-access-tokens/new'

# Windows PowerShell 5.1 on an older .NET may not offer TLS 1.2 by itself.
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

function Stop-WithProblem([string] $Text) {
    Write-Host ''
    Write-Host $Text -ForegroundColor Yellow
    if ($FromApp) {
        Write-Host ''
        Read-Host 'Press Enter to close this window' | Out-Null
    }
    exit 1
}

function Get-StatusCode($ErrorRecord) {
    $response = $ErrorRecord.Exception.PSObject.Properties['Response']
    if ($null -eq $response -or $null -eq $response.Value) { return 0 }
    return [int] $response.Value.StatusCode
}

function Invoke-GitHub([string] $Path, [string] $Token) {
    $headers = @{
        Authorization          = "Bearer $Token"
        Accept                 = 'application/vnd.github+json'
        'X-GitHub-Api-Version' = '2022-11-28'
        'User-Agent'           = 'CsMango-updater'
    }
    return Invoke-RestMethod -Uri "https://api.github.com/$Path" -Headers $headers -UseBasicParsing
}

# --- The token ---------------------------------------------------------------
# GitHub hands the builds a workflow made only to someone signed in, even from
# a public repository. The GitHub CLI's sign-in is used when it is there;
# otherwise a token is asked for once and kept.

function Get-GhToken {
    if (-not (Get-Command gh -ErrorAction SilentlyContinue)) { return $null }
    $token = & gh auth token 2>$null
    if ($LASTEXITCODE -ne 0 -or -not $token) { return $null }
    return ([string] $token).Trim()
}

function Get-SavedToken {
    if (-not (Test-Path $TokenFile)) { return $null }
    try {
        # Set-Content ends the file with a line break, and ConvertTo-SecureString
        # turns down an encrypted string that carries one.
        $secure = (Get-Content $TokenFile -Raw).Trim() | ConvertTo-SecureString
        return ConvertTo-PlainText $secure
    } catch {
        # Written by another Windows account, or damaged: ask again.
        Remove-Item $TokenFile -Force -ErrorAction SilentlyContinue
        return $null
    }
}

function ConvertTo-PlainText([Security.SecureString] $Secure) {
    $pointer = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($Secure)
    try { return [Runtime.InteropServices.Marshal]::PtrToStringBSTR($pointer) }
    finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($pointer) }
}

function Test-Token([string] $Token) {
    try {
        Invoke-GitHub "repos/$Repository/actions/workflows/$Workflow" $Token | Out-Null
        return $true
    } catch {
        $status = Get-StatusCode $_
        if ($status -eq 401 -or $status -eq 403 -or $status -eq 404) { return $false }
        throw
    }
}

function Read-NewToken {
    Write-Host ''
    Write-Host 'CsMango needs a GitHub token once: GitHub only hands out builds to a signed-in account.'
    Write-Host "1. In the page that opens ($NewTokenPage):"
    Write-Host '   Token name: CsMango updates. Expiration: whatever you like (a year is fine).'
    Write-Host "   Repository access: Only select repositories, then $Repository."
    Write-Host '   Permissions > Repository permissions: Actions = Read-only, Contents = Read-only.'
    Write-Host '2. Press "Generate token", copy it, and paste it here (it stays hidden).'
    Write-Host ''
    try { Start-Process $NewTokenPage } catch { }
    for ($attempt = 1; $attempt -le 3; $attempt++) {
        $secure = Read-Host 'Token' -AsSecureString
        $token = (ConvertTo-PlainText $secure).Trim()
        if (-not $token) { continue }
        if (Test-Token $token) {
            New-Item -ItemType Directory -Force -Path $DataFolder | Out-Null
            ConvertTo-SecureString $token -AsPlainText -Force | ConvertFrom-SecureString | Set-Content $TokenFile
            Write-Host "Token kept, encrypted for this Windows account, in $TokenFile"
            return $token
        }
        Write-Host 'GitHub did not accept that token for this repository. Check its repository and Actions permission, and paste it again.'
    }
    Stop-WithProblem 'No working token, so nothing was downloaded.'
}

function Get-Token {
    foreach ($name in @('CSMANGO_GITHUB_TOKEN', 'GH_TOKEN', 'GITHUB_TOKEN')) {
        $value = [Environment]::GetEnvironmentVariable($name)
        if ($value) { return $value }
    }
    $gh = Get-GhToken
    if ($gh -and (Test-Token $gh)) { return $gh }
    $saved = Get-SavedToken
    if ($saved) {
        if (Test-Token $saved) { return $saved }
        Write-Host 'The saved GitHub token no longer works (expired or removed), so a new one is needed.'
        Remove-Item $TokenFile -Force -ErrorAction SilentlyContinue
    }
    return Read-NewToken
}

# --- Which build -------------------------------------------------------------

# The newest run of CI on main that passed and left a Windows build behind.
# A run whose Windows job failed leaves none. One whose tests failed on
# Linux, where the demo tests also run, leaves one all the same, so the
# run's own verdict is read too.
function Find-NewestBuild([string] $Token) {
    $runs = (Invoke-GitHub "repos/$Repository/actions/workflows/$Workflow/runs?branch=main&event=push&per_page=20" $Token).workflow_runs
    $stillBuilding = $null
    foreach ($run in $runs) {
        if ($run.status -ne 'completed') {
            if ($null -eq $stillBuilding) { $stillBuilding = $run }
            continue
        }
        if ($run.conclusion -ne 'success') { continue }
        $artifacts = (Invoke-GitHub "repos/$Repository/actions/runs/$($run.id)/artifacts?name=$ArtifactName" $Token).artifacts
        $usable = @($artifacts | Where-Object { -not $_.expired })
        if ($usable.Count -gt 0) {
            return [pscustomobject] @{ Run = $run; Artifact = $usable[0]; StillBuilding = $stillBuilding }
        }
    }
    return [pscustomobject] @{ Run = $null; Artifact = $null; StillBuilding = $stillBuilding }
}

# What the build.txt of a folder says, or nothing when it has none.
function Read-BuildName([string] $Folder) {
    $file = Join-Path $Folder 'build.txt'
    if (-not (Test-Path -LiteralPath $file)) { return '' }
    $text = Get-Content -LiteralPath $file -Raw
    if (-not $text) { return '' }
    return $text.Trim()
}

function Get-InstalledCommit {
    $commit = Read-BuildName $AppFolder
    if ($commit -match '^[0-9a-f]{40}$') { return $commit }
    return $null
}

function Get-Short([string] $Commit) { return $Commit.Substring(0, 7) }

# The first line of each change between the two builds, merges left out
# because their own line only names a branch.
function Show-Changes([string] $From, [string] $To, [string] $Token) {
    try {
        $compare = Invoke-GitHub "repos/$Repository/compare/$From...$To" $Token
    } catch {
        Write-Host '(The list of changes could not be read. The token needs Contents = Read-only for it.)'
        return
    }
    $lines = @($compare.commits | Where-Object { $_.parents.Count -lt 2 } | ForEach-Object { ($_.commit.message -split "`n")[0] })
    if ($lines.Count -eq 0) { return }
    Write-Host 'What changed:'
    $shown = [Math]::Min($lines.Count, 25)
    # Oldest first from GitHub; the newest is the most interesting.
    for ($index = $lines.Count - 1; $index -ge $lines.Count - $shown; $index--) {
        Write-Host "  - $($lines[$index])"
    }
    if ($lines.Count -gt $shown) { Write-Host "  ... and $($lines.Count - $shown) older ones" }
}

function Show-StillBuilding($Run) {
    if ($null -eq $Run) { return }
    $started = ([datetime] $Run.created_at).ToLocalTime().ToString('HH:mm')
    Write-Host "A newer build is still being made on GitHub (started $started). It takes about 40 minutes; run this again after that for it."
}

# --- Swapping it in ------------------------------------------------------------

function Get-RunningCopies {
    return (Get-Process -Name $Programs -ErrorAction SilentlyContinue | Where-Object {
            $path = $null
            try { $path = $_.Path } catch { }
            $path -and ((Split-Path $path -Parent) -eq $AppFolder)
        })
}

# Asks the window to close as a click on its X would, then waits for it and
# for the worker it started, which stops once the window is gone.
function Close-RunningCopies {
    $running = @(Get-RunningCopies)
    if ($running.Count -eq 0) { return $false }
    $windows = @($running | Where-Object { $_.ProcessName -eq 'csmango' })
    if ($windows.Count -gt 0 -and -not $FromApp) {
        Read-Host 'CsMango is open. Press Enter to close it and go on (it opens again afterwards), or close this window to stop' | Out-Null
    }
    Write-Host 'Closing CsMango...'
    foreach ($process in $windows) { [void] $process.CloseMainWindow() }
    $deadline = (Get-Date).AddSeconds(60)
    while (@(Get-RunningCopies).Count -gt 0) {
        if ((Get-Date) -gt $deadline) {
            Stop-WithProblem 'CsMango did not close within a minute, so nothing was replaced. Close it yourself and run this again.'
        }
        Start-Sleep -Milliseconds 500
    }
    return ($windows.Count -gt 0)
}

# build.txt names the build this folder holds. It is left out of the swap
# and written once every other file is in place: a swap that stops midway
# still reads as the older build, and the next run does it again instead
# of saying CsMango is up to date. By name, so that the order is the same
# on every disk.
function Get-BuildFiles([string] $From) {
    Get-ChildItem -LiteralPath $From -File | Where-Object { $_.Name -ne 'build.txt' } | Sort-Object Name
}

# Copies the new build into a folder beside the installed one and checks
# every file there. The installed build is whole while this runs and may
# still be open: a full disk, or a program the antivirus refuses, stops the
# update before anything is replaced.
function Copy-NextBuild([string] $From) {
    if (Test-Path -LiteralPath $NextFolder) { Remove-Item -LiteralPath $NextFolder -Recurse -Force }
    New-Item -ItemType Directory -Path $NextFolder | Out-Null
    foreach ($file in (Get-BuildFiles $From)) {
        $copied = Join-Path $NextFolder $file.Name
        Copy-Item -LiteralPath $file.FullName -Destination $copied
        $want = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
        $have = (Get-FileHash -LiteralPath $copied -Algorithm SHA256).Hash
        if ($want -ne $have) { throw "$($file.Name) did not copy whole, so nothing was replaced." }
    }
}

function Move-WithPatience([string] $From, [string] $To) {
    for ($attempt = 1; ; $attempt++) {
        try {
            Move-Item -LiteralPath $From -Destination $To
            return
        } catch {
            if ($attempt -ge $MoveTries) { throw }
            Start-Sleep -Milliseconds 500
        }
    }
}

# Swaps the files of $From in: each installed file moves to the folder for
# replaced files, and the one from $From takes its name. A move on one disk
# happens or does not, so no file is ever half written. If a file cannot be
# swapped, those already swapped are put back: the installed build is as it
# was, and so is the build kept from the update before.
function Switch-Build([string] $From) {
    if (Test-Path -LiteralPath $ReplacedFolder) { Remove-Item -LiteralPath $ReplacedFolder -Recurse -Force }
    New-Item -ItemType Directory -Path $ReplacedFolder | Out-Null
    $swapped = @()
    try {
        foreach ($file in (Get-BuildFiles $From)) {
            $installed = Join-Path $AppFolder $file.Name
            $step = [pscustomobject] @{ Name = $file.Name; Had = (Test-Path -LiteralPath $installed); NewInPlace = $false }
            if ($step.Had) { Move-WithPatience $installed (Join-Path $ReplacedFolder $file.Name) }
            $swapped += $step
            Move-WithPatience $file.FullName $installed
            $step.NewInPlace = $true
        }
    } catch {
        $why = $_.Exception.Message
        try {
            Undo-Switch $swapped $From
        } catch {
            throw "A file could not be replaced ($why), and the files already replaced could not be put back ($($_.Exception.Message)). This folder now holds files of two builds. Run this again, and if it repeats unzip a build by hand."
        }
        throw "A file could not be replaced, so the build that was here was put back. $why"
    }
}

function Undo-Switch($Swapped, [string] $From) {
    $steps = @($Swapped)
    for ($index = $steps.Count - 1; $index -ge 0; $index--) {
        $step = $steps[$index]
        $installed = Join-Path $AppFolder $step.Name
        if ($step.NewInPlace) { Move-WithPatience $installed (Join-Path $From $step.Name) }
        if ($step.Had) { Move-WithPatience (Join-Path $ReplacedFolder $step.Name) $installed }
    }
    Remove-Item -LiteralPath $ReplacedFolder -Recurse -Force
}

# After a swap that went through: the build it replaced, with the build.txt
# that names it, becomes the one kept, in place of the one kept before.
# Folders are renamed, which happens or does not, so the kept build is
# always a whole one.
function Save-ReplacedBuild {
    try {
        if (Test-Path -LiteralPath $BuildFile) { Move-WithPatience $BuildFile (Join-Path $ReplacedFolder 'build.txt') }
        if (Test-Path -LiteralPath $DroppedFolder) { Remove-Item -LiteralPath $DroppedFolder -Recurse -Force }
        if (Test-Path -LiteralPath $PreviousFolder) { Move-WithPatience $PreviousFolder $DroppedFolder }
        Move-WithPatience $ReplacedFolder $PreviousFolder
    } catch {
        throw "The files were swapped, but the build they replaced could not be kept to return to. $($_.Exception.Message)"
    }
    Remove-Item -LiteralPath $DroppedFolder -Recurse -Force -ErrorAction SilentlyContinue
}

# Swaps the copied build in and keeps the one it replaces until the next
# update. build.txt is written last, and also when the replaced build could
# not be kept: the new one is in place all the same.
function Install-NextBuild([string] $Commit) {
    Switch-Build $NextFolder
    try { Save-ReplacedBuild } finally { Set-Content -LiteralPath $BuildFile -Value $Commit }
    Remove-Item -LiteralPath $NextFolder -Recurse -Force -ErrorAction SilentlyContinue
}

function Test-KeptBuild {
    return (Test-Path -LiteralPath $PreviousFolder) -and (@(Get-BuildFiles $PreviousFolder).Count -gt 0)
}

# Swaps the kept build in and keeps the one it replaces in its place, so
# that the same step run again goes forward again. A file that only the
# newer build has stays where it is.
function Switch-ToPreviousBuild {
    if (-not (Test-KeptBuild)) { throw 'No earlier build is kept here.' }
    $name = Read-BuildName $PreviousFolder
    Switch-Build $PreviousFolder
    try { Save-ReplacedBuild } finally { if ($name) { Set-Content -LiteralPath $BuildFile -Value $name } }
}

function Start-App {
    Start-Process -FilePath (Join-Path $AppFolder 'csmango.exe') -WorkingDirectory $AppFolder
}

function Receive-Build($Artifact, [string] $Token, [string] $Into) {
    $zip = Join-Path $Into 'build.zip'
    $megabytes = [Math]::Round($Artifact.size_in_bytes / 1MB, 1)
    Write-Host "Downloading $megabytes MB..."
    # curl.exe comes with Windows 10 and 11. It follows GitHub's redirect to
    # the file's storage without passing the token on to that other host, and
    # reads the token from its input so it never shows in a command line.
    "Authorization: Bearer $Token" | & curl.exe --fail --location --silent --show-error --retry 3 `
        -H '@-' -H 'User-Agent: CsMango-updater' -o $zip $Artifact.archive_download_url
    if ($LASTEXITCODE -ne 0) { Stop-WithProblem 'The download did not finish. Check the internet connection and run this again.' }
    $unpacked = Join-Path $Into 'build'
    Expand-Archive -Path $zip -DestinationPath $unpacked -Force
    foreach ($program in $Programs) {
        if (-not (Test-Path (Join-Path $unpacked "$program.exe"))) {
            Stop-WithProblem "The downloaded build has no $program.exe, so nothing was replaced."
        }
    }
    return $unpacked
}

# --- The steps -------------------------------------------------------------------

function Update-CsMango {
    Write-Host 'CsMango update'
    Write-Host '=============='
    $token = Get-Token
    $installed = Get-InstalledCommit
    if ($installed) { Write-Host "This copy: build $(Get-Short $installed)" } else { Write-Host 'This copy: no build number (made before builds were stamped, or on this PC).' }

    Write-Host 'Looking for the newest build on GitHub...'
    $newest = Find-NewestBuild $token
    if ($null -eq $newest.Artifact) {
        Show-StillBuilding $newest.StillBuilding
        Stop-WithProblem 'GitHub has no Windows build of main to download (builds are kept 90 days, and a failed one leaves none).'
    }
    $commit = $newest.Run.head_sha
    $made = ([datetime] $newest.Run.updated_at).ToLocalTime().ToString('yyyy-MM-dd HH:mm')
    if ($installed -eq $commit) {
        Write-Host "CsMango is up to date: build $(Get-Short $commit), made $made."
        Show-StillBuilding $newest.StillBuilding
        if ($FromApp) { Start-Sleep -Seconds 6 }
        return
    }
    Write-Host "Newest build: $(Get-Short $commit), made $made."
    if ($installed) { Show-Changes $installed $commit $token }
    Show-StillBuilding $newest.StillBuilding

    $work = Join-Path ([IO.Path]::GetTempPath()) "csmango-update-$(Get-Short $commit)"
    if (Test-Path $work) { Remove-Item $work -Recurse -Force }
    New-Item -ItemType Directory -Path $work | Out-Null
    try {
        $build = Receive-Build $newest.Artifact $token $work
        Copy-NextBuild $build
        $wasOpen = Close-RunningCopies
        Write-Host 'Putting the new build in place...'
        Install-NextBuild $commit
    } finally {
        Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host "Updated to build $(Get-Short $commit). The build before is kept: ""Go back one build.cmd"" returns to it."
    if ($wasOpen -or $FromApp) {
        Write-Host 'Opening CsMango...'
        Start-App
    }
    if ($FromApp) { Start-Sleep -Seconds 6 }
}

function Restore-PreviousBuild {
    Write-Host 'CsMango: back one build'
    Write-Host '======================='
    if (-not (Test-KeptBuild)) {
        Stop-WithProblem 'No earlier build is kept in this folder. The next update keeps the one it replaces.'
    }
    $wasOpen = Close-RunningCopies
    Switch-ToPreviousBuild
    $now = Get-InstalledCommit
    if ($now) { Write-Host "Back on build $(Get-Short $now)." } else { Write-Host 'Back on the build before.' }
    Write-Host 'The build it replaced is kept: the same step again returns to it.'
    Write-Host 'If CsMango now says a newer CsMango has used this library, the newer build changed how matches are kept. Return to it.'
    if ($wasOpen) {
        Write-Host 'Opening CsMango...'
        Start-App
    }
}

# Loaded with a dot by the script that tests it, this file only defines
# what is above.
if ($MyInvocation.InvocationName -ne '.') {
    try {
        if ($Back) { Restore-PreviousBuild } else { Update-CsMango }
    } catch {
        Stop-WithProblem "The update stopped: $($_.Exception.Message)"
    }
}
