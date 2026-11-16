param([string]$Root = 'C:\DevTools', [string]$CacheRoot = 'C:\DevCache')
$ErrorActionPreference = 'Stop'
$env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
foreach ($variable in @('CARGO_HOME', 'RUSTUP_HOME', 'VCPKG_ROOT', 'VCPKGRS_TRIPLET', 'OPENSSL_DIR', 'OPENSSL_STATIC')) {
    $value = [Environment]::GetEnvironmentVariable($variable, 'Machine')
    if (-not $value) { throw "Missing development environment variable: $variable" }
    Set-Item "Env:$variable" $value
}
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products '*' -version '[17.0,18.0)' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'MSVC x64 build tools are missing.' }
Import-Module (Join-Path $vs 'Common7\Tools\Microsoft.VisualStudio.DevShell.dll')
Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64' | Out-Null
foreach ($command in @('rustc.exe', 'cargo.exe', 'git.exe', 'cmake.exe', 'ninja.exe', 'nasm.exe', 'python.exe', 'makensis.exe', 'cl.exe', 'link.exe', 'rc.exe')) {
    $resolved = Get-Command $command -ErrorAction Stop
    Write-Output ($command + ': ' + $resolved.Source)
}
$probe = Join-Path $CacheRoot 'toolchain-check'
New-Item -ItemType Directory -Force $probe | Out-Null
'fn main() { println!("Windows MSVC Rust toolchain OK"); }' | Set-Content (Join-Path $probe 'main.rs') -Encoding ASCII
& rustc.exe --target x86_64-pc-windows-msvc (Join-Path $probe 'main.rs') -o (Join-Path $probe 'rust-toolchain-check.exe')
if ($LASTEXITCODE -ne 0) { throw 'Rust/MSVC compile-link check failed.' }
& (Join-Path $probe 'rust-toolchain-check.exe')
if ($LASTEXITCODE -ne 0) { throw 'Compiled Windows executable did not run.' }
foreach ($library in @('libssl.lib', 'libcrypto.lib')) {
    if (-not (Test-Path (Join-Path $env:OPENSSL_DIR ('lib\' + $library)))) { throw "Missing OpenSSL library $library" }
}
& (Join-Path $env:OPENSSL_DIR 'tools\openssl\openssl.exe') version
if ($LASTEXITCODE -ne 0) { throw 'OpenSSL executable did not run.' }
Get-Content (Join-Path $CacheRoot 'tool-versions.json')
Write-Output 'Development toolchain validation passed.'
