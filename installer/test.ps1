[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$Bundle,
  [Parameter(Mandatory)][string]$Work,
  [Parameter(Mandatory)][string]$Photo,
  [string]$Compiler = 'C:\iwe\tools\inno',
  [string]$Python = 'C:\iwe\astra\embed\python.exe',
  # Program already delivered, from which the update will start. Without it, the three versions have the same content.
  [string]$Previous,
  [switch]$Reuse,
  [switch]$SkipCaptures
)
$ErrorActionPreference = 'Stop'
[Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'BelowNormal'
$Work = [IO.Path]::GetFullPath($Work)
$Release = (Get-Content -LiteralPath "$PSScriptRoot\release.txt" -Raw).Trim()
$Node = Join-Path $Bundle "versions\$Release\node\node.exe"
$env:TEMP = $env:TMP = "$Work\temp"
$env:ProgramData = "$Work\aliases"
$env:NODE_OPTIONS = $env:NODE_PATH = $null
foreach ($Folder in $env:TEMP, $env:ProgramData) { [IO.Directory]::CreateDirectory($Folder) | Out-Null }
$LauncherHelp = (& "$Bundle\ImmichWindowsEdition.exe" --help | Out-String)
if ($LASTEXITCODE -ne 0 -or $LauncherHelp -notmatch '(?m)^\s+cleanup\s' -or $LauncherHelp -notmatch '(?m)^\s+quit\s') {
    throw 'Launcher must implement quit and cleanup. Do not install this revision.'
}
if (!$Reuse -and (Get-ChildItem -LiteralPath $Work -Filter '*-x64.exe')) {
  throw 'Use an empty test directory.'
}
$Hashes = Get-Content -LiteralPath "$PSScriptRoot\compiler.json" -Raw | ConvertFrom-Json
foreach ($Entry in $Hashes.PSObject.Properties) {
    if ((Get-FileHash -LiteralPath (Join-Path $Compiler $Entry.Name) -Algorithm SHA256).Hash -ne $Entry.Value) {
        throw "Unexpected compiler file: $($Entry.Name)"
    }
}
& $Node "$PSScriptRoot\test-paths.mjs" $Work "$Bundle\ImmichWindowsEdition.exe"
if ($LASTEXITCODE) { throw 'Path checks failed.' }
if (!$Reuse) {
  # The delivered version installs with its own installer, taken from the sources that come with it.
  if ($Previous) {
    $Archive = Get-ChildItem -LiteralPath "$Previous\licences" -Filter '*-sources.zip'
    Expand-Archive -LiteralPath $Archive.FullName -DestinationPath "$Work\precedent"
  }
  # Together: each one only compresses on one core.
  $Compilations = foreach ($Number in 1,2,3) {
    $From, $Source, $Script, $Name = $Bundle, $Release, "$PSScriptRoot\setup.iss", "4.0.1.$Number"
    if ($Number -eq 1 -and $Previous) {
      $From, $Source = $Previous, (Get-ChildItem -LiteralPath "$Previous\versions" -Directory).Name
      $Script = (Get-ChildItem -LiteralPath "$Work\precedent\installer" -Filter '*.iss').FullName
      # Its number keeps its spelling: 4.0.1-5 and before, 4.0.1.6 and after.
      if ($Source -match '-\d+$') { $Name = '4.0.1-1' }
    }
    $Settings = @('/Q', '/DTrialBuild', "/DSourceRelease=$Source", "/DRelease=$Name", "/DBundle=$From", "/DOutput=$Work")
    if ($Number -eq 3) { $Settings += '/DBrokenBuild' }
    $Line = ($Settings + $Script | ForEach-Object { '"' + $_ + '"' }) -join ' '
    $Compilation = Start-Process "$Compiler\ISCC.exe" -ArgumentList $Line -WindowStyle Hidden -PassThru
    # Without this read, PowerShell 5.1 does not return the exit code.
    $null = $Compilation.Handle
    $Compilation
  }
  $Compilations | ForEach-Object { $_.WaitForExit() }
  if ($Compilations | Where-Object ExitCode) { throw 'ISCC failed' }
}
& $Node "$PSScriptRoot\test-setup.mjs" $Work $Photo $Python $Bundle ([Environment]::GetFolderPath('Desktop'))
if ($LASTEXITCODE) { throw 'Installation test failed.' }

if (!$SkipCaptures) {
  foreach ($Mode in 'light','dark') {
    $Out = Join-Path $Work "assistant-$Mode"
    [IO.Directory]::CreateDirectory($Out) | Out-Null
    $Settings = @('/Q', '/NC', '/DTrialBuild', '/DCapture', "/DStyle=$Mode", "/DBundle=$Bundle", "/DOutput=$Out")
    & "$Compiler\ISCC.exe" @Settings "$PSScriptRoot\setup.iss"
    if ($LASTEXITCODE) { throw "ISCC $Mode failed" }
    & $Python -I -B "$PSScriptRoot\wizard.py" $Mode "$Out\Immich-Windows-Edition-Essai-$Release-x64.exe" $Work "$Work\Data $Mode"
    if ($LASTEXITCODE) { throw "Assistant $Mode failed" }
  }
}
