# Installs the program to %USERPROFILE%\.cargo\bin and adds it to the Start menu.
# If the program is open, the new version takes over after a restart.
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
$bin = Join-Path $env:USERPROFILE '.cargo\bin'
$exe = Join-Path $bin 'world-bugs.exe'

# Windows does not let a running exe be replaced, but it does let it be renamed.
Remove-Item (Join-Path $bin 'world-bugs.old-*.exe') -ErrorAction SilentlyContinue
if (Get-Process world-bugs -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }) {
    $old = Join-Path $bin "world-bugs.old-$(Get-Date -Format yyyyMMddHHmmss).exe"
    Move-Item $exe $old
}

cargo install --path $project --locked --target-dir (Join-Path $project 'target')
if ($LASTEXITCODE -ne 0) {
    if ($old -and -not (Test-Path $exe)) { Move-Item $old $exe }
    exit $LASTEXITCODE
}

$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'World Bugs.lnk'
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
$shortcut.TargetPath = $exe
$shortcut.WorkingDirectory = $bin
$shortcut.Description = 'Bug reports from VRChat worlds with the place where they were seen'
$shortcut.Save()
Write-Host "Added to the Start menu: $link"
