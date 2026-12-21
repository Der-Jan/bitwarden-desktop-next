$ErrorActionPreference = 'Stop'
# Keep the toolchain and OpenSSL paths supplied by the hosted runner.
if ($env:GITHUB_ACTIONS -ne 'true') {
    $env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
    foreach ($name in @('CARGO_HOME', 'RUSTUP_HOME', 'VCPKG_ROOT', 'VCPKGRS_TRIPLET', 'OPENSSL_DIR', 'OPENSSL_STATIC', 'CARGO_BUILD_JOBS')) {
        $value = [Environment]::GetEnvironmentVariable($name, 'Machine')
        if ($value) { Set-Item "Env:$name" $value }
    }
}
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products '*' -version '[17.0,19.0)' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'MSVC x64 build tools were not found.' }
Import-Module (Join-Path $vs 'Common7\Tools\Microsoft.VisualStudio.DevShell.dll')
Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64' | Out-Null
if (Test-Path 'C:\src\bw-native-desktop') { Set-Location 'C:\src\bw-native-desktop' }
Write-Output 'Windows x64 MSVC/Rust development environment loaded.'
