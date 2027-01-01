# Windows PowerShell 5.1 or pwsh. Use a fresh, short work directory per build.
[CmdletBinding()]
param(
    [string] $Source = 'C:\iwe\src\immich',
    [string] $Work = "C:\iwe\astra\s-$PID",
    [string] $Tools = 'C:\iwe\tools',
    [string] $Cache = 'C:\iwe\astra\spike-server',
    [string] $Modules = 'C:\iwe\build\out',
    [string] $Resources = "$Cache\build",
    [string] $Output = 'C:\iwe\build\out',
    [switch] $Online
)
$ErrorActionPreference = 'Stop'
[System.Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'BelowNormal'
function Assert-InputHash([string] $File, [string] $Digest) {
    if ((Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash -ne $Digest) { throw "Unexpected SHA256 for $File" }
}
function Invoke-BuildStep([string] $Exe, [string[]] $Arguments) {
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "Exit $LASTEXITCODE from $Exe $Arguments" }
}
function New-BuildDirectory([string] $Path) {
    [System.IO.Directory]::CreateDirectory($Path) | Out-Null
}
foreach ($Path in @($Source,$Work,$Tools,$Cache,$Modules,$Resources,$Output)) {
    if ($Path -notmatch '^[A-Za-z]:[\\/]') { throw "Use an absolute drive path for $Path" }
}
$Node = "$Tools\node\node.exe"
$Git = "$Tools\git\cmd\git.exe"
$Pnpm = "$Cache\pnpm\pnpm-native.exe"
Assert-InputHash $Node 'B1ACE379282A421FDD144E7B4B6870BEC23DABA268F8919E3405B307D7C5500E'
Assert-InputHash $Pnpm 'A121FBE80676CC0C336895792A7A5903C97AD5721BDEF048821966552C3282B9'
if (Test-Path -LiteralPath $Work) { throw "Work directory already exists: $Work" }
foreach ($Name in 'build','server') {
    if (Test-Path -LiteralPath "$Output\$Name") { throw "Use an empty output. Already exists: $Output\$Name" }
}
$Tree = "$Work\u"
$Prod = "$Work\prod"
$Here = $PSScriptRoot
$env:TMP = $env:TEMP = "$Work\tmp"
New-BuildDirectory $env:TEMP
$env:HOME = $env:USERPROFILE = "$Work\user"
$env:APPDATA = "$Work\user\Roaming"
$env:LOCALAPPDATA = "$Work\user\Local"
$env:PNPM_HOME = "$Work\pn"
$env:PATH = "$Tools\node;$Tools\git\cmd;$Cache\pnpm;$env:SystemRoot\System32;$env:SystemRoot"
$env:CI = 'true'
$env:PNPM_CONFIG_VERIFY_DEPS_BEFORE_RUN = 'false'
$env:PNPM_CONFIG_STORE_DIR = "$Cache\st"
$env:PNPM_CONFIG_CACHE_DIR = "$Cache\cache"
$env:PNPM_CONFIG_IGNORE_SCRIPTS = 'true'
$env:GOMAXPROCS = $env:RAYON_NUM_THREADS = $env:UV_THREADPOOL_SIZE = '2'
$env:OMP_NUM_THREADS = $env:VIPS_CONCURRENCY = '1'
$env:NODE_OPTIONS = $env:NODE_PATH = $null
$Install = @('install','--frozen-lockfile','--ignore-scripts','--reporter=append-only',
    '--network-concurrency','4','--child-concurrency','1',
    '--store-dir',"$Cache\st",'--cache-dir',"$Cache\cache")
if (!$Online) { $Install += '--offline' }
Invoke-BuildStep $Node @("$Here\tools\check-encoding.mjs","patches","$Here\patches")
Invoke-BuildStep $Node @("$Here\tools\input.mjs",$Source,$Tree)
Push-Location $Tree
try {
    $Patches = @(Get-ChildItem -LiteralPath "$Here\patches" -File -Filter '*.patch' | Sort-Object Name)
    if ($Patches.Count -ne 31) { throw 'Unexpected patch set' }
    foreach ($Patch in $Patches) {
        Write-Host "Checking $($Patch.Name)"
        Invoke-BuildStep $Git @('apply','--check',$Patch.FullName)
        Invoke-BuildStep $Git @('apply',$Patch.FullName)
    }
    Invoke-BuildStep $Pnpm $Install
    $NativeDist = "$Tree\native\crates\native_core_node\dist"
    New-BuildDirectory $NativeDist
    Copy-Item -LiteralPath "$Here\tools\native.d.ts" "$NativeDist\index.d.ts"
    foreach ($Project in 'packages/sdk','packages/plugin-sdk','web','server') {
        Set-Location -LiteralPath "$Tree\$Project"
        Invoke-BuildStep $Pnpm @('run','build')
    }
    # Reinstall production dependencies only. Keep both levels of hoisting for version conflicts.
    foreach ($File in 'package.json','pnpm-lock.yaml','pnpm-workspace.yaml','.pnpmfile.cjs',
        'native/crates/native_core_node/package.json','server/package.json',
        'packages/plugin-sdk/package.json','packages/sdk/package.json') {
        $Target = Join-Path $Prod $File
        New-BuildDirectory (Split-Path $Target)
        Copy-Item -LiteralPath "$Tree\$File" -Destination $Target
    }
    Set-Location -LiteralPath $Prod
    Invoke-BuildStep $Pnpm (@('--filter','immich','--config.node-linker=hoisted') + $Install + '--prod')
    Invoke-BuildStep $Node @("$Here\tools\check-encoding.mjs","www","$Tree\web\build")
    $Grouped = "$Work\grouped"
    Invoke-BuildStep $Node @("$Here\tools\bundle.mjs",$Prod,$Grouped,$Tree)
    Invoke-BuildStep $Node @("$Here\tools\pack.mjs",$Tree,$Prod,$Modules,$Resources,$Output,$Grouped)
    Set-Location -LiteralPath "$Output\server"
    Invoke-BuildStep $Node @('--import','./windows/preload.mjs',"$Here\tools\smoke.mjs")
    Invoke-BuildStep $Node @('--import','./windows/preload.mjs',"$Here\tools\remote-smoke.mjs")
    Invoke-BuildStep $Node @('--import','./windows/preload.mjs',"$Here\tools\optional-smoke.mjs")
    Write-Host "Validated $Output\server and $Output\build"
} finally {
    Pop-Location
}
