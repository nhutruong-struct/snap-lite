# Builds dist\SnapLite-<version>-windows-x64.exe, the name that a release gives it. Pass -Test to run the tests first.
param([switch]$Test)
$ErrorActionPreference = 'Stop'
# Cargo finds the settings in .cargo from the folder that it is started in.
Push-Location $PSScriptRoot
try {
    $where = '--locked', '--manifest-path', 'rust\Cargo.toml', '--target-dir', 'rust\target'
    if ($Test) { cargo test @where; if ($LASTEXITCODE) { exit $LASTEXITCODE } }
    # The exe names files of the code for when it crashes. Without this, it would name the folder of whoever builds it as well.
    # These flags take the place of those in .cargo\config.toml, so the one there is repeated here.
    $before = $env:CARGO_ENCODED_RUSTFLAGS
    $cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$HOME\.cargo" }
    $env:CARGO_ENCODED_RUSTFLAGS = '-Ctarget-feature=+crt-static', "--remap-path-prefix=$cargo\registry\src=crates" -join [char]0x1f
    try { cargo build --release -p snaplite @where } finally { $env:CARGO_ENCODED_RUSTFLAGS = $before }
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    $version = [regex]::Match((Get-Content -Raw rust\Cargo.toml), '(?m)^version = "(.+)"').Groups[1].Value
    $file = "dist\SnapLite-$version-windows-x64.exe"
    New-Item -ItemType Directory -Force dist | Out-Null
    Copy-Item rust\target\release\snaplite.exe $file
    Get-Item $file | Select-Object FullName, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB, 2) } }
} finally { Pop-Location }
