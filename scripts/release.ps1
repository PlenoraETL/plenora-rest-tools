[CmdletBinding()]
param(
    [string]$SourceDateEpoch = "",
    [switch]$SkipManifestCheck,
    # Una sola costruzione: la prova di riproducibilita' (due build confrontate)
    # vive nella prova a secco e nella build doppia di lunghe.yml; sul tag si
    # costruisce una volta con la stessa immagine e gli stessi flag.
    [switch]$Singola,
    # Directory holding the Windows abi3 wheel and the Windows CLI executable
    # built and tested by the windows-wheel jobs of the Release workflow. They
    # join the release before the SBOM and SHA256SUMS are produced, so both
    # describe them.
    [string]$ExtraArtifacts = ""
)

$ErrorActionPreference = "Stop"
$repositoryRoot = [System.IO.Path]::GetFullPath((Split-Path -Parent $PSScriptRoot))
$releaseRoot = [System.IO.Path]::GetFullPath((Join-Path $repositoryRoot ".release"))

if ([System.IO.Path]::GetDirectoryName($releaseRoot) -ne $repositoryRoot) {
    throw "Refusing to use a release directory outside the repository."
}

$pythonCommand = Get-Command python -ErrorAction SilentlyContinue
if ($null -eq $pythonCommand) {
    $pythonCommand = Get-Command python3 -ErrorAction Stop
}

$releaseTool = Join-Path $PSScriptRoot "release.py"
$version = (& $pythonCommand.Source $releaseTool current-version | Select-Object -Last 1).Trim()
if ($LASTEXITCODE -ne 0) {
    throw "Version validation failed."
}

if ([string]::IsNullOrWhiteSpace($SourceDateEpoch)) {
    $SourceDateEpoch = (& $pythonCommand.Source $releaseTool source-date-epoch).Trim()
    if ($LASTEXITCODE -ne 0) {
        throw "Cannot read SOURCE_DATE_EPOCH from release-metadata.json."
    }
}
if ($SourceDateEpoch -notmatch "^[0-9]+$") {
    throw "SourceDateEpoch must be a Unix timestamp."
}

if (Test-Path -LiteralPath $releaseRoot) {
    Remove-Item -LiteralPath $releaseRoot -Recurse -Force
}
$firstBuild = New-Item -ItemType Directory -Path (Join-Path $releaseRoot "repro-a")
$secondBuild = New-Item -ItemType Directory -Path (Join-Path $releaseRoot "repro-b")
$distribution = New-Item -ItemType Directory -Path (Join-Path $repositoryRoot "dist") -Force

Get-ChildItem -LiteralPath $distribution.FullName -File | Remove-Item -Force

function Invoke-ReproducibleBuild {
    param([string]$Destination)

    $buildArguments = @(
        "build",
        "--no-cache",
        "--file", (Join-Path $repositoryRoot "Dockerfile.release"),
        "--target", "artifacts",
        "--build-arg", "SOURCE_DATE_EPOCH=$SourceDateEpoch",
        "--output", "type=local,dest=$Destination",
        $repositoryRoot
    )
    & docker @buildArguments
    if ($LASTEXITCODE -ne 0) {
        throw "Release build failed with exit code $LASTEXITCODE."
    }
}

Invoke-ReproducibleBuild -Destination $firstBuild.FullName
if ($Singola) {
    Copy-Item -Path (Join-Path $firstBuild.FullName "*") -Destination $distribution.FullName
}
else {
    Invoke-ReproducibleBuild -Destination $secondBuild.FullName

    $compareArguments = @(
        $releaseTool,
        "compare",
        $firstBuild.FullName,
        $secondBuild.FullName,
        "--copy-to",
        $distribution.FullName
    )
    & $pythonCommand.Source @compareArguments
    if ($LASTEXITCODE -ne 0) {
        throw "The two release builds are not byte-for-byte reproducible."
    }
}

if (-not [string]::IsNullOrWhiteSpace($ExtraArtifacts)) {
    $extra = @(Get-ChildItem -LiteralPath $ExtraArtifacts -Force)
    $windowsWheels = @($extra | Where-Object { -not $_.PSIsContainer -and $_.Name -ceq "plenora_rest-$version-cp314-abi3-win_amd64.whl" })
    $windowsCli = @($extra | Where-Object { -not $_.PSIsContainer -and $_.Name -ceq "plenora-rest-windows-x86_64.exe" })
    if ($extra.Count -ne 2 -or $windowsWheels.Count -ne 1 -or $windowsCli.Count -ne 1) {
        throw "ExtraArtifacts must contain exactly the plenora_rest $version cp314-abi3-win_amd64 wheel and plenora-rest-windows-x86_64.exe."
    }
    Copy-Item -LiteralPath $windowsWheels[0].FullName -Destination $distribution.FullName
    Copy-Item -LiteralPath $windowsCli[0].FullName -Destination $distribution.FullName
}

$sbomName = "plenora-rest-tools-$version.spdx.json"
$sbomPath = Join-Path $distribution.FullName $sbomName
$syftArguments = @(
    "run", "--rm",
    "--volume", "$($repositoryRoot):/source:ro",
    "--volume", "$($distribution.FullName):/out",
    "anchore/syft@sha256:678bfa565b60f747aac0f8e964fe5588a24445b8d0a480e91f6efd70020dfbb0",
    "scan", "dir:/source",
    "--config", "/source/scripts/syft-release.yaml",
    "--source-name", "plenora-rest-tools",
    "--source-version", $version,
    "--output", "spdx-json@2.3"
)
$sbomJson = & docker @syftArguments
if ($LASTEXITCODE -ne 0) {
    throw "SBOM generation failed with exit code $LASTEXITCODE."
}

$utf8WithoutBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText(
    $sbomPath,
    (($sbomJson -join "`n") + "`n"),
    $utf8WithoutBom
)
& $pythonCommand.Source $releaseTool normalize-sbom $sbomPath $version
if ($LASTEXITCODE -ne 0) {
    throw "SBOM normalization failed."
}

$checksumPath = Join-Path $distribution.FullName "SHA256SUMS"
& $pythonCommand.Source $releaseTool checksums $distribution.FullName $checksumPath
if ($LASTEXITCODE -ne 0) {
    throw "Checksum generation failed."
}

if (-not $SkipManifestCheck) {
    # The manifest records the reproducible Linux artifacts (crate, wheel and
    # CLI binary); the Windows wheel and executable, built on a runner whose
    # toolchain image is not pinned, are attested and checksummed but have no
    # committed digest to compare with.
    & $pythonCommand.Source $releaseTool check-manifest $firstBuild.FullName
    if ($LASTEXITCODE -ne 0) {
        throw "Adoption manifest verification failed."
    }
}

Write-Host "Release $version is reproducible."
Get-ChildItem -LiteralPath $distribution.FullName -File |
    Sort-Object Name |
    Select-Object Name, Length
