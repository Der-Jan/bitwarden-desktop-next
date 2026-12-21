[CmdletBinding()]
param(
    [switch]$Unsigned,
    [switch]$Sign,
    [switch]$UserStore,
    [string]$SigningThumbprint,
    [string]$TimestampUrl = 'http://timestamp.digicert.com',
    [string]$SourceDirectory = (Join-Path $PSScriptRoot '..\..')
)

$ErrorActionPreference = 'Stop'
if ($Sign -and $Unsigned) { throw 'Choose either -Sign or -Unsigned.' }
$source = (Resolve-Path -LiteralPath $SourceDirectory).Path
$publisher = 'CN=windows-signing.jans.space'

. "$PSScriptRoot\Enter-DevShell.ps1"
Push-Location $source
try {
    $signer = $null
    if ($Sign) {
        $signTool = (Get-Command signtool.exe -CommandType Application | Select-Object -First 1).Source
        $store = if ($UserStore) { 'CurrentUser' } else { 'LocalMachine' }
        $storePath = "Cert:\$store\My"
        $now = Get-Date
        $candidates = @(Get-ChildItem $storePath -CodeSigningCert | Where-Object {
            $_.Subject -eq $publisher -and $_.HasPrivateKey -and
            $_.NotBefore -le $now -and $_.NotAfter -gt $now -and
            (-not $SigningThumbprint -or $_.Thumbprint -eq $SigningThumbprint)
        })
        if ($candidates.Count -eq 0) {
            throw "No valid $publisher code-signing certificate with a private key in $storePath for $env:USERNAME. See tools/windows-dev/README.md."
        }
        if ($candidates.Count -gt 1) {
            throw 'Multiple signing certificates found. Specify -SigningThumbprint.'
        }
        $signer = $candidates[0]
        $storeArgs = @(if (-not $UserStore) { '/sm' })
        try {
            $key = [System.Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPrivateKey($signer)
            if (-not $key) { throw 'The certificate has no RSA private key.' }
            $key.Dispose()
        } catch {
            throw "Cannot open the signing key as $env:USERNAME. $($_.Exception.Message)"
        }
    }

    $revision = & git.exe rev-parse HEAD
    if ($LASTEXITCODE) { throw 'Cannot determine Git revision.' }
    $sourceChanges = @(& git.exe status --short)
    if ($LASTEXITCODE) { throw 'Cannot inspect the source checkout.' }

    $targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $source 'target' }
    & cargo.exe rustc --release -p bitwarden-desktop-next --bin bitwarden-desktop-next `
        --locked --jobs 4 --target-dir $targetDir -- -C codegen-units=16
    if ($LASTEXITCODE) { throw 'Windows release build failed.' }

    $stage = Join-Path $targetDir ("windows-release-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $stage | Out-Null
    try {
        $exe = Join-Path $stage 'bitwarden-desktop-next.exe'
        Copy-Item -LiteralPath (Join-Path $targetDir 'release\bitwarden-desktop-next.exe') -Destination $exe
        $info = (Get-Item -LiteralPath $exe).VersionInfo
        $version = $info.ProductVersion
        if (-not $version -or $info.FileVersion -ne $version -or
            $info.FileDescription -ne 'Bitwarden Desktop Next' -or $info.ProductName -ne $info.FileDescription) {
            throw 'Missing or inconsistent Windows version information.'
        }
        if ($signer) {
            & $signTool sign @storeArgs /sha1 $signer.Thumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $exe
            if ($LASTEXITCODE) { throw 'Authenticode signing or timestamping failed.' }
            & $signTool verify /pa /v /tw $exe
            if ($LASTEXITCODE) { throw 'Authenticode verification failed.' }
        }

        $hash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
        $manifest = [ordered]@{
            version = $version
            sourceRevision = $revision
            sourceChanges = $sourceChanges
            target = 'x86_64-pc-windows-msvc'
            profile = 'release'
            executableSha256 = $hash
            bytes = (Get-Item -LiteralPath $exe).Length
            authenticode = $null
        }
        if ($signer) {
            $manifest.authenticode = @{ subject = $signer.Subject; thumbprint = $signer.Thumbprint }
        }
        $json = $manifest | ConvertTo-Json -Depth 3

        $dist = Join-Path $source 'dist\windows-x64'
        New-Item -ItemType Directory -Path $dist -Force | Out-Null
        $stem = 'bitwarden-desktop-next-windows-x64'
        foreach ($name in @("$stem-$version-$($revision.Substring(0, 7)).exe", "$stem.exe")) {
            $outputPath = Join-Path $dist $name
            Copy-Item -LiteralPath $exe -Destination $outputPath -Force
            Set-Content -LiteralPath "$outputPath.sha256" -Value "$hash  $name" -Encoding ascii
            Set-Content -LiteralPath "$outputPath.build.json" -Value $json -Encoding UTF8
            Write-Output $outputPath
        }
    } finally {
        Remove-Item -LiteralPath $stage -Recurse -Force
    }
} finally {
    Pop-Location
}
