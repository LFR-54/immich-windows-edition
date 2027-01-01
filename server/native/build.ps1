# Windows PowerShell 5.1. Use CLANG64 for Rust, libvips and its UCRT descriptor table.
[CmdletBinding()]
param(
    [string] $Source = 'C:\iwe\src\immich\native',
    [string] $Work = 'C:\iwe\astra\native-build',
    [string] $Output = 'C:\iwe\build\out\native',
    [string] $Target,
    [string] $Msys = 'C:\iwe\msys64',
    [string] $Git = 'C:\iwe\tools\git\cmd\git.exe',
    [string] $CargoHome = 'C:\iwe\cargo',
    [ValidateRange(1,8)][int] $Jobs = 2,
    [switch] $Online
)
$ErrorActionPreference = 'Stop'
[System.Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'BelowNormal'
if (Test-Path -LiteralPath $Output) { throw 'Output must be a new directory' }
if (Test-Path -LiteralPath "$Work\src") { throw 'Choose a clean source workspace' }
if ((Get-FileHash -LiteralPath "$Source\Cargo.lock" -Algorithm SHA256).Hash -ne '2D375ED794D30F341D0D8CA662A01A234E9F1904E4C61BF67F35D13868ECAC88') {
    throw 'Expected the Immich 4.0.1 native dependency lock'
}
$Work = [IO.Directory]::CreateDirectory($Work).FullName
$Prefix = "$Msys\clang64"
$env:PATH = "$Prefix\bin;$Msys\usr\bin;$env:SystemRoot\System32;$env:SystemRoot"
$env:MSYSTEM = 'CLANG64'
$env:CARGO_HOME = $CargoHome
$env:CARGO_TARGET_DIR = if ($Target) { [IO.Directory]::CreateDirectory($Target).FullName } else { "$Work\target" }
$env:CARGO_BUILD_JOBS = "$Jobs"
$env:CARGO_TERM_COLOR = 'never'
$env:CC = 'clang'
$env:CXX = 'clang++'
$env:PKG_CONFIG_PATH = "$Prefix\lib\pkgconfig"
$env:TEMP = $env:TMP = $Work
Copy-Item -LiteralPath $Source -Destination "$Work\src" -Recurse
Push-Location -LiteralPath "$Work\src"
try {
    foreach ($Flags in @('--check','--apply')) {
        & $Git apply $Flags "$PSScriptRoot\unicode-raw.patch"
        if ($LASTEXITCODE) { throw 'Unable to apply Windows RAW support' }
    }

    # napi-rs resolves symbols dynamically in this workspace. napi-build on GNU still
    # checks for libnode.dll and links -lnode. No Node DLL is loaded or shipped.
    $env:LIBNODE_PATH = [IO.Directory]::CreateDirectory("$Work\libnode").FullName
    [IO.File]::WriteAllBytes("$env:LIBNODE_PATH\libnode.dll", [byte[]]@())
    & "$Prefix\bin\llvm-ar.exe" rcs "$env:LIBNODE_PATH\libnode.dll.a"
    if ($LASTEXITCODE) { throw 'Unable to create the empty import archive' }
    $LockMode = if ($Online) { '--locked' } else { '--frozen' }
    & "$Prefix\bin\cargo.exe" build --release $LockMode -p native_core_node
    if ($LASTEXITCODE) { throw 'Native build failed' }
} finally {
    Pop-Location
}

$Modules = 'lib\vips-modules-8.19'
$Bin = [IO.Directory]::CreateDirectory("$Output\bin").FullName
$Plugins = [IO.Directory]::CreateDirectory("$Output\$Modules").FullName
$Seen = @{}
function Copy-NativeDependencies([string] $Image) {
    $List = & "$Prefix\bin\llvm-readobj.exe" --coff-imports $Image
    if ($LASTEXITCODE) { throw "Cannot inspect $Image" }
    foreach ($Line in $List) {
        if ($Line -notmatch '^  Name: ([^\\/:]+)$') { continue }
        $Dll = $Matches[1]
        if ($Seen.ContainsKey($Dll)) { continue }
        $Seen[$Dll] = $true
        $File = Join-Path "$Prefix\bin" $Dll
        if (Test-Path -LiteralPath $File -PathType Leaf) {
            Copy-Item -LiteralPath $File -Destination $Bin
            Copy-NativeDependencies $File
        } elseif ($Dll -notlike 'api-ms-win-*' -and !(Test-Path -LiteralPath "$env:SystemRoot\System32\$Dll")) {
            throw "Unresolved DLL dependency $Dll"
        }
    }
}
Copy-Item -LiteralPath "$env:CARGO_TARGET_DIR\release\native_core_node.dll" -Destination "$Bin\native-core.node"
Copy-NativeDependencies "$Bin\native-core.node"
foreach ($Plugin in 'vips-heif.dll','vips-jxl.dll') {
    Copy-Item -LiteralPath "$Prefix\$Modules\$Plugin" -Destination $Plugins
    Copy-NativeDependencies "$Plugins\$Plugin"
}
Copy-Item -LiteralPath "$PSScriptRoot\index.js","$PSScriptRoot\package.json" -Destination $Output
Write-Host "Native-core and $((Get-ChildItem -LiteralPath $Output -Recurse -Filter *.dll).Count) DLLs in $Output"
