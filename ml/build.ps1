# Windows PowerShell 5.1+, from verified Immich 4.0.1 source. No installed Python or pip needed.
[CmdletBinding()]
param(
    [string] $Source = 'C:\iwe\src\immich\machine-learning',
    [string] $Cache = 'C:\iwe\astra\ia\cache',
    [string] $Git = 'C:\iwe\tools\git\cmd\git.exe',
    [string] $Destination = 'C:\iwe\build\out\ml',
    [string] $Crt,
    [switch] $Online
)
$ErrorActionPreference = 'Stop'
[System.Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'BelowNormal'
if (Test-Path -LiteralPath $Destination) { throw 'Choose a new output directory' }
if (!(Test-Path -LiteralPath $Git -PathType Leaf)) { throw 'Missing git.exe' }
$Cache = [IO.Directory]::CreateDirectory($Cache).FullName
$Lock = Get-Content -LiteralPath "$PSScriptRoot\wheels.json" -Raw -Encoding UTF8 | ConvertFrom-Json
foreach ($Item in $Lock.PSObject.Properties) {
    $Target = Join-Path $Cache $Item.Name
    $Url, $Sha = $Item.Value
    if (!(Test-Path -LiteralPath $Target -PathType Leaf)) {
        if (!$Online) { throw "Missing $($Item.Name) in offline cache" }
        $Temp = Join-Path $Cache ([guid]::NewGuid().ToString('N') + '.partial')
        try {
            & "$env:SystemRoot\System32\curl.exe" -q -fsSL --retry 2 --proto '=https' --proto-redir '=https' -o $Temp $Url
            if ($LASTEXITCODE -ne 0 -or (Get-FileHash -LiteralPath $Temp -Algorithm SHA256).Hash -ne $Sha) {
                throw "Download failed for $($Item.Name)"
            }
            Move-Item -LiteralPath $Temp -Destination $Target
        } finally {
            if (Test-Path -LiteralPath $Temp) { Remove-Item -LiteralPath $Temp }
        }
    }
    if ((Get-FileHash -LiteralPath $Target -Algorithm SHA256).Hash -ne $Sha) {
        throw "Unexpected SHA256 for $($Item.Name)"
    }
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
$TempName = 'python-' + [guid]::NewGuid().ToString('N')
$Work = Join-Path $Cache $TempName
$Zip = Join-Path $Cache 'python-3.14.11-embed-amd64.zip'
try {
    [IO.Compression.ZipFile]::ExtractToDirectory($Zip, $Work)
    & "$Work\python.exe" -I -B "$PSScriptRoot\assemble.py" $Source $Cache $Destination $Git
    if ($LASTEXITCODE -ne 0) { throw 'ML assembly failed' }
    # Optional app-local files from the builder's licensed x64 VC runtime, never from System32.
    if ($Crt) {
        foreach ($Dll in 'msvcp140.dll','msvcp140_1.dll') {
            Copy-Item -LiteralPath (Join-Path $Crt $Dll) -Destination (Join-Path "$Destination\python" $Dll)
        }
    }
} finally {
    if (Test-Path -LiteralPath $Work) {
        $Resolved = (Resolve-Path -LiteralPath $Work).ProviderPath
        if ((Split-Path -Parent $Resolved) -eq $Cache -and (Split-Path -Leaf $Resolved) -eq $TempName) {
            Remove-Item -LiteralPath $Resolved -Recurse -Force
        }
    }
}
