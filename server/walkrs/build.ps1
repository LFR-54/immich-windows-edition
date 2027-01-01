# Windows PowerShell 5.1. Rebuilds the file walker of Immich for Windows, with the CLANG64 Rust toolchain.
# -Source is a checkout or an extracted archive of immich-app/walkrs at the commit below.
[CmdletBinding()]
param(
    [string] $Source = 'C:\iwe\src\walkrs',
    [Parameter(Mandatory)][string] $Work,
    [Parameter(Mandatory)][string] $Output,
    [string] $Msys = 'C:\iwe\msys64',
    [string] $Git = 'C:\iwe\tools\git\cmd\git.exe',
    [string] $CargoHome = 'C:\iwe\cargo',
    [ValidateRange(1,8)][int] $Jobs = 2,
    [switch] $Online
)
$ErrorActionPreference = 'Stop'
[System.Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'BelowNormal'
# 92a1516cc347726670848f26bcfcbe5dc343a5b8, release 0.0.17
foreach ($Path in $Work, $Output) { if (Test-Path -LiteralPath $Path) { throw "Use a new directory: $Path" } }
$Work = [IO.Directory]::CreateDirectory($Work).FullName
$Tree = [IO.Directory]::CreateDirectory("$Work\src").FullName
$Prefix = "$Msys\clang64"
$env:PATH = "$Prefix\bin;$env:SystemRoot\System32;$env:SystemRoot"
$env:CARGO_HOME = $CargoHome
$env:CARGO_TARGET_DIR = "$Work\target"
$env:CARGO_BUILD_JOBS = "$Jobs"
$env:CARGO_TERM_COLOR = 'never'
$env:TEMP = $env:TMP = $Work
Copy-Item -LiteralPath "$Source\src", "$Source\Cargo.toml", "$Source\build.rs" -Destination $Tree -Recurse
# A checkout may have Windows line endings. The patch and the archive do not.
foreach ($File in Get-ChildItem -LiteralPath $Tree -Recurse -File) {
    $Text = [IO.File]::ReadAllText($File.FullName)
    [IO.File]::WriteAllText($File.FullName, $Text.Replace("`r`n", "`n"))
}
# Upstream publishes no lock file. This one fixes the crates of the shipped module.
Copy-Item -LiteralPath "$PSScriptRoot\Cargo.lock" -Destination $Tree
Push-Location -LiteralPath $Tree
try {
    foreach ($Flags in @('--check', '--apply')) {
        & $Git apply $Flags "$PSScriptRoot\windows-paths.patch"
        if ($LASTEXITCODE) { throw 'Unable to apply the Windows paths' }
    }
    # Same workaround as native/build.ps1: the symbols of Node are resolved when the module loads.
    $env:LIBNODE_PATH = [IO.Directory]::CreateDirectory("$Work\libnode").FullName
    [IO.File]::WriteAllBytes("$env:LIBNODE_PATH\libnode.dll", [byte[]]@())
    & "$Prefix\bin\llvm-ar.exe" rcs "$env:LIBNODE_PATH\libnode.dll.a"
    if ($LASTEXITCODE) { throw 'Unable to create the empty import archive' }
    $LockMode = if ($Online) { '--locked' } else { '--frozen' }
    & "$Prefix\bin\cargo.exe" test --release $LockMode
    if ($LASTEXITCODE) { throw 'The tests of walkrs failed' }
    & "$Prefix\bin\cargo.exe" build --release $LockMode
    if ($LASTEXITCODE) { throw 'The build of walkrs failed' }
} finally {
    Pop-Location
}
$Output = [IO.Directory]::CreateDirectory($Output).FullName
Copy-Item -LiteralPath "$env:CARGO_TARGET_DIR\release\walkrs.dll" -Destination "$Output\walkrs.node"
Copy-Item -LiteralPath "$Source\LICENSE", "$PSScriptRoot\index.js", "$PSScriptRoot\package.json" -Destination $Output
Get-FileHash -LiteralPath "$Output\walkrs.node" | Select-Object Hash, Path
