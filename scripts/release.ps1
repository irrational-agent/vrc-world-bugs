# Builds target\release\world-bugs.exe for people who download it.
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
# The first flag repeats .cargo\config.toml, because this variable replaces the flags from there. The others keep the
# paths of this PC out of the exe.
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-Ctarget-feature=+crt-static'
    "--remap-path-prefix=$env:USERPROFILE=~"
    "--remap-path-prefix=$project=."
) -join [char]0x1f
cargo build --release --locked --bins --manifest-path (Join-Path $project 'Cargo.toml')
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$exe = Join-Path $project 'target\release\world-bugs.exe'
$text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exe))
foreach ($bad in 'vcruntime140', $env:USERPROFILE) {
    if ($text.IndexOf($bad, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "$exe contains $bad" }
}
Get-Item $exe | Select-Object FullName, Length
