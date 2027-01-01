# Tests use the build workspace only. No shell is shipped with the application.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $Work,
    [string] $Tools = 'C:\iwe\tools',
    [string] $Modules = 'C:\iwe\build\out',
    [string] $UnixTools = 'C:\iwe\msys64\usr\bin',
    [ValidateSet('Upstream','Paths','Windows')][string] $Mode = 'Windows'
)
$ErrorActionPreference = 'Stop'
[System.Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'BelowNormal'
$Tree = "$Work\u"
$Server = "$Tree\server"
$Git = "$Tools\git\cmd\git.exe"
if (!(Test-Path -LiteralPath "$Server\dist\workers\api.js") -or !(Test-Path -LiteralPath "$Tree\node_modules\.modules.yaml")) {
    throw 'Expected a server build workspace'
}
$env:NODE_OPTIONS = $env:NODE_PATH = $env:VITRINE_EMBEDDED = $env:VITRINE_LOCAL_DRIVES = $env:BASH_ENV = $null
$env:PATH = "$Tools\node;$env:SystemRoot\System32;$env:SystemRoot"
$env:TMP = $env:TEMP = "$Work\tmp"
$env:HOME = $env:USERPROFILE = "$Work\user"
$env:APPDATA = "$Work\user\Roaming"
$env:LOCALAPPDATA = "$Work\user\Local"
$env:TZ = 'UTC'
$env:FFMPEG_PATH = "$Tools\ffmpeg\ffmpeg.exe"
$env:FFPROBE_PATH = "$Tools\ffmpeg\ffprobe.exe"
$env:NO_COLOR = $env:CI = '1'
$env:VIPS_CONCURRENCY = $env:RAYON_NUM_THREADS = $env:OMP_NUM_THREADS = $env:GOMAXPROCS = '1'
$env:UV_THREADPOOL_SIZE = '2'
[IO.Directory]::CreateDirectory($env:TEMP) | Out-Null
$Native = "$Tree\native\crates\native_core_node\dist"
function Copy-TestBinary([string]$Source, [string]$Destination) {
    if ((Test-Path -LiteralPath $Destination -PathType Leaf) -and
        (Get-FileHash -LiteralPath $Source).Hash -eq (Get-FileHash -LiteralPath $Destination).Hash) { return }
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($Destination)) | Out-Null
    Copy-Item -LiteralPath $Source -Destination $Destination -Force
}
Get-ChildItem -LiteralPath "$Modules\native" -File -Recurse | ForEach-Object {
    Copy-TestBinary $_.FullName (Join-Path $Native $_.FullName.Substring("$Modules\native\".Length))
}
Copy-TestBinary "$Modules\walkrs\walkrs.node" "$Server\node_modules\@immich\walkrs\dist\walkrs.win32-x64-msvc.node"
$Config = 'test/vitest.config.mjs'
if ($Mode -ne 'Upstream') {
    foreach ($Exe in 'bash','cat','yes','sleep') {
        if (!(Test-Path -LiteralPath "$UnixTools\$Exe.exe")) { throw "Missing $Exe in $UnixTools (test only)" }
    }
    $env:PATH += ";$UnixTools"
    $Config = 'test/vitest.windows.mjs'
    Copy-Item -LiteralPath "$PSScriptRoot\tools\vitest.windows.mjs","$PSScriptRoot\windows\slash-path.mjs" "$Server\test" -Force
}
$Applied = $false
$Patch = "$PSScriptRoot\tools\windows-fixtures.patch"
Push-Location $Server
try {
    if ($Mode -eq 'Windows') {
        & $Git apply --check $Patch
        if ($LASTEXITCODE) { throw 'Fixture check failed' }
        & $Git apply $Patch
        if ($LASTEXITCODE) { throw 'Fixture patch failed' }
        $Applied = $true
    }
    & "$Tools\node\node.exe" 'node_modules/vitest/vitest.mjs' run --config $Config --maxWorkers=2 --reporter=default --reporter=json "--outputFile.json=$Work\tests-$Mode.json"
    $Result = $LASTEXITCODE
} finally {
    if ($Applied) {
        & $Git apply --reverse $Patch
        if ($LASTEXITCODE) { throw 'Could not restore upstream test fixtures' }
    }
    Pop-Location
}
exit $Result
