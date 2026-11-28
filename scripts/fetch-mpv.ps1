# fetch-mpv.ps1
# Downloads the pinned shinchiro Windows libmpv dev build and copies
# libmpv-2.dll next to the lookmovie-rs executables.
#
# The archive is a .7z. Windows' bundled bsdtar can extract it.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File .\scripts\fetch-mpv.ps1
#   powershell -ExecutionPolicy Bypass -File .\scripts\fetch-mpv.ps1 -Dest C:\path\to\exe-folder
#
# If the pinned release disappears, pass a newer -Version/-Commit from:
#   https://github.com/shinchiro/mpv-winbuild-cmake/releases

[CmdletBinding()]
param(
    [string]$Version = "20261111",
    [string]$Commit  = "bcde6b93cc",
    [string]$Dest    = ""
)

$ErrorActionPreference = "Stop"

$project = Split-Path -Parent $PSScriptRoot
$asset   = "mpv-dev-x86_64-$Version-git-$Commit.7z"
$url     = "https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/$Version/$asset"

$cache   = Join-Path $env:TEMP "lookmovie-rs-mpv"
$archive = Join-Path $cache $asset
$extract = Join-Path $cache "extract"

New-Item -ItemType Directory -Force $cache | Out-Null

if (-not (Test-Path $archive)) {
    Write-Host "Downloading $url"
    Invoke-WebRequest -Uri $url -OutFile $archive -UseBasicParsing
} else {
    Write-Host "Using cached $archive"
}

if (Test-Path $extract) {
    Remove-Item -Recurse -Force $extract
}
New-Item -ItemType Directory -Force $extract | Out-Null

Write-Host "Extracting $asset"
tar -xf $archive -C $extract

$dll = Join-Path $extract "libmpv-2.dll"
if (-not (Test-Path $dll)) {
    throw "libmpv-2.dll was not found in $archive"
}

$destDirs = @()
if ($Dest) {
    $destDirs = @($Dest)
} else {
    foreach ($relative in @("target\debug", "target\release")) {
        $full = Join-Path $project $relative
        if (Test-Path $full) {
            $destDirs += $full
        }
    }
    if ($destDirs.Count -eq 0) {
        $full = Join-Path $project "target\debug"
        New-Item -ItemType Directory -Force $full | Out-Null
        $destDirs += $full
    }
}

foreach ($dir in $destDirs) {
    New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item $dll (Join-Path $dir "libmpv-2.dll") -Force
    Write-Host "Copied libmpv-2.dll -> $dir"
}

Write-Host "Done."
