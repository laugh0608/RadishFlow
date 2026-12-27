[CmdletBinding()]
param(
    [ValidateSet('Debug', 'Release')]
    [string]$Configuration = 'Debug',

    [string]$NativeLibDir,

    [ValidateSet('all', 'session', 'recovery', 'shutdown')]
    [string]$UnitOpScenario = 'all',

    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Get-RepositoryRoot {
    $current = $PSScriptRoot
    while ($null -ne $current) {
        if ((Test-Path -LiteralPath (Join-Path $current 'Cargo.toml')) -and
            (Test-Path -LiteralPath (Join-Path $current 'adapters\dotnet-capeopen'))) {
            return (Resolve-Path -LiteralPath $current).Path
        }

        $parent = Split-Path -Parent $current
        if ($parent -eq $current) {
            break
        }

        $current = $parent
    }

    throw 'Could not locate repository root from scripts/smoke-test.ps1.'
}

function Invoke-CheckedCommand {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Command,

        [Parameter(Mandatory = $true)]
        [string[]]$Arguments
    )

    Write-Host ("==> {0} {1}" -f $Command, ($Arguments -join ' '))
    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "command failed: $Command $($Arguments -join ' ')"
    }
}

if (-not [System.Runtime.InteropServices.RuntimeInformation]::IsOSPlatform(
        [System.Runtime.InteropServices.OSPlatform]::Windows)) {
    throw '.NET CAPE-OPEN smoke currently requires a Windows runner because it loads the Windows rf-ffi native library.'
}

$repoRoot = Get-RepositoryRoot
Set-Location -LiteralPath $repoRoot

$env:DOTNET_CLI_HOME = Join-Path $repoRoot '.dotnet-cli'
$env:APPDATA = Join-Path $repoRoot '.dotnet-appdata'
$env:LOCALAPPDATA = Join-Path $repoRoot '.dotnet-localappdata'
$env:USERPROFILE = Join-Path $repoRoot '.dotnet-home'
$env:NUGET_PACKAGES = Join-Path $env:USERPROFILE '.nuget\packages'

$targetProfile = $Configuration.ToLowerInvariant()
if ([string]::IsNullOrWhiteSpace($NativeLibDir)) {
    $NativeLibDir = Join-Path $repoRoot "target\$targetProfile"
}

$NativeLibDir = [System.IO.Path]::GetFullPath($NativeLibDir)
$smokeProject = Join-Path $repoRoot 'adapters\dotnet-capeopen\RadishFlow.CapeOpen.SmokeTests\RadishFlow.CapeOpen.SmokeTests.csproj'

if (-not $SkipBuild) {
    $cargoArgs = @('build', '--locked', '-p', 'rf-ffi')
    if ($Configuration -eq 'Release') {
        $cargoArgs += '--release'
    }

    Invoke-CheckedCommand -Command 'cargo' -Arguments $cargoArgs
    Invoke-CheckedCommand -Command 'dotnet' -Arguments @('build', $smokeProject, '-c', $Configuration, '--nologo')
}

if (-not (Test-Path -LiteralPath $NativeLibDir)) {
    throw "Native library directory was not found: $NativeLibDir"
}

$smokeArgs = @(
    'run',
    '--project',
    $smokeProject,
    '-c',
    $Configuration,
    '--no-build',
    '--',
    '--native-lib-dir',
    $NativeLibDir
)

Invoke-CheckedCommand -Command 'dotnet' -Arguments ($smokeArgs + @('--mode', 'adapter'))
Invoke-CheckedCommand -Command 'dotnet' -Arguments ($smokeArgs + @('--mode', 'unitop', '--unitop-scenario', $UnitOpScenario))

Write-Host '.NET CAPE-OPEN smoke passed.'
