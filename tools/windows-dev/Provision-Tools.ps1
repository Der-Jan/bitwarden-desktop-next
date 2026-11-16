param(
    [string]$Root = 'C:\DevTools',
    [string]$CacheRoot = 'C:\DevCache',
    [string]$RustToolchain = 'stable'
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
New-Item -ItemType Directory -Force $Root, $CacheRoot, 'C:\src' | Out-Null
Start-Transcript -Path (Join-Path $CacheRoot 'provision-tools.log') -Append | Out-Null

function Invoke-Checked {
    param([string]$File, [string[]]$Arguments)
    & $File @Arguments
    if ($LASTEXITCODE -notin @(0, 3010, 1641)) {
        throw "$File failed with exit code $LASTEXITCODE"
    }
}
function Set-DevEnvironment {
    param([string]$Name, [string]$Value)
    [Environment]::SetEnvironmentVariable($Name, $Value, 'Machine')
    Set-Item -Path "Env:$Name" -Value $Value
}
function Refresh-DevPath {
    $env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' +
        [Environment]::GetEnvironmentVariable('Path', 'User')
}
try {
    Set-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem' -Name LongPathsEnabled -Type DWord -Value 1
    # Recommended C++ components can use DISM/Windows Update to add Graphics
    # Tools. The base image disables this service, so restore servicing first.
    Set-Service wuauserv -StartupType Manual
    Start-Service wuauserv
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (-not (Test-Path $vswhere)) { throw 'The selected image must contain Visual Studio.' }
    $vs = & $vswhere -latest -products '*' -version '[17.0,18.0)' -property installationPath
    if (-not $vs) { throw 'Visual Studio 2022 was not found.' }
    $native = & $vswhere -latest -products '*' -version '[17.0,18.0)' `
        -requires Microsoft.VisualStudio.Workload.NativeDesktop Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    $sdk = Test-Path "${env:ProgramFiles(x86)}\Windows Kits\10\Lib\*\um\x64\kernel32.lib"
    if ((-not $native) -or (-not $sdk)) {
        Write-Output 'Adding the Visual Studio C++ desktop workload and recommended Windows SDK.'
        $setup = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\setup.exe"
        $arguments = 'modify --installPath "' + $vs + '" --add Microsoft.VisualStudio.Workload.NativeDesktop --includeRecommended --quiet --norestart'
        $install = Start-Process -FilePath $setup -ArgumentList $arguments -Wait -PassThru
        if ($install.ExitCode -notin @(0, 3010, 1641)) { throw "Visual Studio modification failed: $($install.ExitCode)" }
    }
    if (-not (Get-Command choco.exe -ErrorAction SilentlyContinue)) {
        $installer = Join-Path $CacheRoot 'install-chocolatey.ps1'
        Invoke-WebRequest 'https://community.chocolatey.org/install.ps1' -OutFile $installer -UseBasicParsing
        & $installer
        Refresh-DevPath
    }
    # Keep installers/caches in the guest; no host credential/profile mounts.
    Invoke-Checked -File choco.exe -Arguments @('install', 'git', 'cmake', 'ninja', 'nasm', 'python', 'nsis', 'vscode', '-y', '--no-progress', '--limit-output')
    $machinePath = [Environment]::GetEnvironmentVariable('Path', 'Machine')
    foreach ($extra in @((Join-Path $env:ProgramFiles 'CMake\bin'), (Join-Path $env:ProgramFiles 'NASM'), (Join-Path ${env:ProgramFiles(x86)} 'NSIS'), (Join-Path $env:ProgramFiles 'Microsoft VS Code\bin'))) {
        if ((Test-Path $extra) -and ($machinePath.Split(';') -notcontains $extra)) { $machinePath += ';' + $extra }
    }
    [Environment]::SetEnvironmentVariable('Path', $machinePath, 'Machine')
    Refresh-DevPath
    Invoke-Checked -File git.exe -Arguments @('config', '--system', 'core.longpaths', 'true')
    $CargoRoot = Join-Path $Root 'cargo'
    $RustupRoot = Join-Path $Root 'rustup'
    New-Item -ItemType Directory -Force $CargoRoot, $RustupRoot, (Join-Path $CacheRoot 'vcpkg') | Out-Null
    Set-DevEnvironment CARGO_HOME $CargoRoot
    Set-DevEnvironment RUSTUP_HOME $RustupRoot
    Set-DevEnvironment CARGO_BUILD_JOBS '2'
    $cargoBin = Join-Path $CargoRoot 'bin'
    $machinePath = [Environment]::GetEnvironmentVariable('Path', 'Machine')
    if ($machinePath.Split(';') -notcontains $cargoBin) {
        [Environment]::SetEnvironmentVariable('Path', $cargoBin + ';' + $machinePath, 'Machine')
    }
    Refresh-DevPath
    if (-not (Test-Path (Join-Path $cargoBin 'rustup.exe'))) {
        $rustInstaller = Join-Path $CacheRoot 'rustup-init.exe'
        Invoke-WebRequest 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe' -OutFile $rustInstaller -UseBasicParsing
        Invoke-Checked -File $rustInstaller -Arguments @('-y', '--no-modify-path', '--default-host', 'x86_64-pc-windows-msvc', '--default-toolchain', $RustToolchain, '--profile', 'minimal')
    }
    Invoke-Checked -File (Join-Path $cargoBin 'rustup.exe') -Arguments @('toolchain', 'install', $RustToolchain, '--profile', 'minimal', '--component', 'rustfmt', '--component', 'clippy', '--component', 'rust-analyzer')
    Invoke-Checked -File (Join-Path $cargoBin 'rustup.exe') -Arguments @('default', $RustToolchain)
    $vcpkg = Join-Path $Root 'vcpkg'
    if (-not (Test-Path (Join-Path $vcpkg '.git'))) {
        Invoke-Checked -File git.exe -Arguments @('clone', '--depth', '1', 'https://github.com/microsoft/vcpkg.git', $vcpkg)
    }
    if (-not (Test-Path (Join-Path $vcpkg 'vcpkg.exe'))) {
        Invoke-Checked -File (Join-Path $vcpkg 'bootstrap-vcpkg.bat') -Arguments @('-disableMetrics')
    }
    Set-DevEnvironment VCPKG_ROOT $vcpkg
    Set-DevEnvironment VCPKG_DEFAULT_TRIPLET 'x64-windows-static-md'
    Set-DevEnvironment VCPKGRS_TRIPLET 'x64-windows-static-md'
    Set-DevEnvironment VCPKG_DEFAULT_BINARY_CACHE (Join-Path $CacheRoot 'vcpkg')
    Set-DevEnvironment VCPKG_DISABLE_METRICS '1'
    Set-DevEnvironment OPENSSL_STATIC '1'
    Invoke-Checked -File (Join-Path $vcpkg 'vcpkg.exe') -Arguments @('install', 'openssl[tools]:x64-windows-static-md', '--disable-metrics')
    Set-DevEnvironment OPENSSL_DIR (Join-Path $vcpkg 'installed\x64-windows-static-md')
    $code = Join-Path $env:ProgramFiles 'Microsoft VS Code\bin\code.cmd'
    if (Test-Path $code) {
        Invoke-Checked -File $code -Arguments @('--install-extension', 'rust-lang.rust-analyzer')
    }
    $manifest = [ordered]@{
        created = (Get-Date).ToUniversalTime().ToString('o')
        visualStudio = $vs
        rust = (& (Join-Path $cargoBin 'rustc.exe') --version)
        cargo = (& (Join-Path $cargoBin 'cargo.exe') --version)
        cmake = ((& cmake.exe --version) | Select-Object -First 1)
        ninja = (& ninja.exe --version)
        nasm = (& nasm.exe -v)
        git = (& git.exe --version)
        python = (& python.exe --version)
        vcpkgRevision = (& git.exe -C $vcpkg rev-parse HEAD)
        openssl = (& (Join-Path $vcpkg 'installed\x64-windows-static-md\tools\openssl\openssl.exe') version)
    }
    $manifest | ConvertTo-Json | Set-Content (Join-Path $CacheRoot 'tool-versions.json') -Encoding UTF8
    $manifest | ConvertTo-Json
} finally {
    Stop-Transcript | Out-Null
}
