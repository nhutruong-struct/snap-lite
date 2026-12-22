# Builds SnapLite.exe (Native AOT, single file) into dist\. Pass -Test to run the tests first.
param([switch]$Test)
$ErrorActionPreference = 'Stop'
# The Native AOT linker finds Visual Studio through vswhere, which is usually not on the PATH.
$env:PATH = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer;$env:PATH"
if ($Test) { dotnet test "$PSScriptRoot\tests\SnapLite.Tests" --nologo -v q; if ($LASTEXITCODE) { exit $LASTEXITCODE } }
dotnet publish "$PSScriptRoot\src\SnapLite" -c Release -o "$PSScriptRoot\dist" --nologo -v q -p:DebugType=none -p:NativeDebugSymbols=false
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Get-Item "$PSScriptRoot\dist\SnapLite.exe" | Select-Object FullName, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB, 2) } }
