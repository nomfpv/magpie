# Builds the desktop app and puts it into the start menu, for this user only.
# Run it again to update. -Server http://… is only needed when magpie runs on another machine.
param([string]$Server)
$ErrorActionPreference = 'Stop'

$here = $PSScriptRoot
cargo build --release --locked --manifest-path "$here\Cargo.toml"
if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }

$folder = Join-Path $env:LOCALAPPDATA 'Programs\magpie'
$exe = Join-Path $folder 'magpie-desk.exe'
New-Item -ItemType Directory -Force $folder | Out-Null
Get-Process magpie-desk -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } | Stop-Process -Force -PassThru | Wait-Process
# Windows may hold on to the file for a moment after the app has ended
foreach ($try in 1..20) {
    try { Copy-Item "$here\target\release\magpie-desk.exe" $exe -Force; break }
    catch { if ($try -eq 20) { throw }; Start-Sleep -Milliseconds 500 }
}

$link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'magpie.lnk'))
$link.TargetPath = $exe
$link.WorkingDirectory = $folder
$link.IconLocation = "$exe,0"
$link.Save()

$config = Join-Path $env:APPDATA 'magpie\desk.json'
if ($Server -and -not (Test-Path $config)) {
    New-Item -ItemType Directory -Force (Split-Path $config) | Out-Null
    # no byte order mark: the app reads plain UTF-8
    [IO.File]::WriteAllText($config, (@{ server = $Server } | ConvertTo-Json))
}
"magpie is in the start menu: $exe"
