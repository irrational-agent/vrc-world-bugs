# Installs the program to %USERPROFILE%\.cargo\bin and adds it to the Start menu.
# If the program is open, the new version takes over after a restart.
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
$bin = Join-Path $env:USERPROFILE '.cargo\bin'
$exe = Join-Path $bin 'world-bugs.exe'

& (Join-Path $PSScriptRoot 'release.ps1') | Out-Null

# Windows does not let a running exe be replaced, but it does let it be renamed.
Remove-Item (Join-Path $bin 'world-bugs.old-*.exe') -ErrorAction SilentlyContinue
if (Get-Process world-bugs -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }) {
    Move-Item $exe (Join-Path $bin "world-bugs.old-$(Get-Date -Format yyyyMMddHHmmss).exe")
}
Copy-Item (Join-Path $project 'target\release\world-bugs.exe') $exe

$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'World Bugs.lnk'
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
$shortcut.TargetPath = $exe
$shortcut.WorkingDirectory = $bin
$shortcut.Description = 'Bug reports from VRChat worlds with the place where they were seen'
$shortcut.Save()
Write-Host "Added to the Start menu: $link"
