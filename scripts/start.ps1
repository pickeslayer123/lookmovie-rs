# start.ps1
# Launch lookmovie-rs from an extracted release folder.
# If libmpv is missing, fetch it first.

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$exe  = Join-Path $root "lookmovie-rs.exe"
$dll  = Join-Path $root "libmpv-2.dll"

if (-not (Test-Path $exe)) {
    throw "lookmovie-rs.exe was not found next to start.ps1"
}

if (-not (Test-Path $dll)) {
    Write-Host "libmpv-2.dll is missing; fetching a compatible build..."
    & (Join-Path $root "fetch-mpv.ps1") -Dest $root
}

Start-Process -FilePath $exe -WorkingDirectory $root
