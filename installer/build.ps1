# Windows PowerShell 5.1 and PowerShell 7. Nothing is fetched by this script.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Destination,
    [string]$Stage = 'C:\iwe\build\stage-dev\versions\dev',
    [string]$Server,
    [string]$Launcher = 'C:\iwe\build\target-host\release\ImmichWindowsEdition.exe',
    [string]$Panel,
    [string]$SourceCommit,
    [string]$Git = 'C:\iwe\tools\git\cmd\git.exe',
    [string]$Nuget = 'C:\iwe\nuget',
    [string]$Msys = 'C:\iwe\msys64',
    [string]$Compiler = 'C:\iwe\tools\inno',
    [string]$Lock,
    [switch]$StageOnly,
    [switch]$Freeze,
    [switch]$TrialBuild
)
$ErrorActionPreference = 'Stop'
# Windows PowerShell 5.1 may evaluate parameter defaults before PSScriptRoot is set.
if (!$Lock) { $Lock = Join-Path $PSScriptRoot 'versions.json' }
[Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'BelowNormal'
$Version = (Get-Content -LiteralPath (Join-Path $PSScriptRoot 'release.txt') -Raw).Trim()
if ($Version -eq '4.0.1.6') { throw 'This number was published before 4.0.1.1: use 4.0.1.7.' }
$ReleaseBuild = !$Freeze -and !$StageOnly -and !$TrialBuild
if ($ReleaseBuild -and !$SourceCommit) {
    $SourceCommit = (& $Git -C $PSScriptRoot rev-parse --verify HEAD)
    if ($LASTEXITCODE -ne 0) { throw 'Cannot identify the release commit.' }
}
if ($SourceCommit -and $SourceCommit -cnotmatch '^[0-9a-f]{40}$') { throw 'Use the full source commit SHA.' }
$Node = Join-Path $Stage 'node\node.exe'
$Destination = [IO.Path]::GetFullPath($Destination)
$Bundle = Join-Path $Destination 'ImmichWindowsEdition'
$env:NODE_OPTIONS = $env:NODE_PATH = $env:NODE_COMPILE_CACHE = $null
$env:UV_THREADPOOL_SIZE = '2'
function Assert-FileHash([string]$Path, [string]$Expected) {
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Expected) { throw "SHA256 mismatch: $Path" }
}
if (!$Freeze) {
    $Pins = Get-Content -LiteralPath $Lock -Encoding UTF8 -Raw | ConvertFrom-Json
    Assert-FileHash $Node $Pins.'node.exe'
    if (Test-Path -LiteralPath $Destination) { throw 'Use an empty, new destination.' }
    if (!$StageOnly) {
        $Hashes = Get-Content -LiteralPath "$PSScriptRoot\compiler.json" -Raw | ConvertFrom-Json
        foreach ($Entry in $Hashes.PSObject.Properties) {
            Assert-FileHash (Join-Path $Compiler $Entry.Name) $Entry.Value
        }
    }
} elseif (Test-Path -LiteralPath $Lock) { throw 'Freeze writes a new candidate lock only.' }
$Options = @('--stage', $Stage, '--host', $Launcher, '--msys', $Msys, '--dest', $Bundle, '--version', $Version,
    '--lock', $Lock)
if ($Server) { $Options += @('--server', $Server) }
if ($Panel) { $Options += @('--panel', $Panel, '--nuget', $Nuget) }
if ($Freeze) { $Options += '--freeze' }
& $Node "$PSScriptRoot\assemble.mjs" @Options
if ($LASTEXITCODE) { throw 'Assembly failed' }
if ($Freeze) { return }
if ($SourceCommit) {
    & $Node "$PSScriptRoot\sources.mjs" $Git $Bundle $Version $SourceCommit
    if ($LASTEXITCODE) { throw 'The source archive did not match the release.' }
}
$Utf8 = [Text.UTF8Encoding]::new($false)
[IO.File]::WriteAllText("$Bundle\install.json", ('{"current":"' + $Version + '"}'), $Utf8)
& $Node "$PSScriptRoot\warm.mjs" $Bundle "$Destination\scratch\warm"
if ($LASTEXITCODE) { throw 'Cold start or clean shutdown failed' }
if ($StageOnly) { return }
$LauncherHelp = (& "$Bundle\ImmichWindowsEdition.exe" --help | Out-String)
if ($LASTEXITCODE -ne 0 -or $LauncherHelp -notmatch '(?m)^\s+cleanup\s' -or $LauncherHelp -notmatch '(?m)^\s+quit\s') {
    throw 'Launcher must implement quit and cleanup. Do not install this revision.'
}
$Switches = @("/DBundle=$Bundle", "/DOutput=$Destination", "/DRelease=$Version")
if ($TrialBuild) { $Switches += '/DTrialBuild' }
& "$Compiler\ISCC.exe" '/Qp' @Switches "$PSScriptRoot\setup.iss"
if ($LASTEXITCODE) { throw 'Inno Setup failed' }
Get-ChildItem -LiteralPath $Destination -File -Filter '*.exe' | Get-FileHash -Algorithm SHA256
