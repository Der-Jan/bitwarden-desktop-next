# Run once over the image's temporary bootstrap SSH access. Read secrets only
# from encrypted SSH stdin; never put passwords in arguments or transcripts.
$ErrorActionPreference = 'Stop'
$settings = [Console]::In.ReadToEnd() | ConvertFrom-Json
$name = [string]$settings.account
if ($name -notmatch '^[a-z][a-z0-9-]{2,19}$') { throw 'Invalid development account name.' }
$publicKey = [string]$settings.publicKey
if ($publicKey -notmatch '^ssh-ed25519 [A-Za-z0-9+/=]+(?: .*)?$') { throw 'Expected one Ed25519 public key.' }
$password = ConvertTo-SecureString ([string]$settings.password) -AsPlainText -Force
if (Get-LocalUser -Name $name -ErrorAction SilentlyContinue) {
    Set-LocalUser -Name $name -Password $password -PasswordNeverExpires $true
} else {
    New-LocalUser -Name $name -Password $password -PasswordNeverExpires -Description 'Local Rust development VM' | Out-Null
}
foreach ($sid in @('S-1-5-32-544', 'S-1-5-32-555')) {
    $group = Get-LocalGroup -SID $sid
    if (-not (Get-LocalGroupMember -Group $group | Where-Object { $_.SID -eq (Get-LocalUser $name).SID })) {
        Add-LocalGroupMember -Group $group -Member $name
    }
}
$keyPath = Join-Path $env:ProgramData 'ssh\administrators_authorized_keys'
$publicKey | Set-Content -Path $keyPath -Encoding ASCII
& icacls.exe $keyPath /setowner '*S-1-5-32-544' | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Could not set guest authorized-keys ownership.' }
& icacls.exe $keyPath /inheritance:r /grant:r '*S-1-5-32-544:F' '*S-1-5-18:F' | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Could not protect the guest authorized-keys file.' }
$sshdConfig = Join-Path $env:ProgramData 'ssh\sshd_config'
$lines = @(Get-Content $sshdConfig | ForEach-Object {
    if ($_ -match '^\s*#\s*Match Group administrators\s*$') { 'Match Group administrators' }
    elseif ($_ -match '^\s*#\s*AuthorizedKeysFile\s+__PROGRAMDATA__/ssh/administrators_authorized_keys\s*$') { '    AuthorizedKeysFile __PROGRAMDATA__/ssh/administrators_authorized_keys' }
    else { $_ }
})
if (-not ($lines -match '^\s*Match Group administrators\s*$')) {
    $lines += @('Match Group administrators', '    AuthorizedKeysFile __PROGRAMDATA__/ssh/administrators_authorized_keys')
}
$lines | Set-Content $sshdConfig -Encoding ASCII
Set-Service sshd -StartupType Automatic
# The image comments out Microsoft's administrator-key rule. Reload sshd from
# a separate SYSTEM task so ending this bootstrap connection cannot interrupt it.
$action = New-ScheduledTaskAction -Execute "$env:WINDIR\System32\WindowsPowerShell\v1.0\powershell.exe" -Argument '-NoProfile -NonInteractive -Command "Restart-Service sshd"'
$trigger = New-ScheduledTaskTrigger -Once -At (Get-Date).AddSeconds(8)
Register-ScheduledTask -TaskName 'BWDev-ReloadSSH' -Action $action -Trigger $trigger -User SYSTEM -RunLevel Highest -Force | Out-Null
# The shared bootstrap key and password must stop working immediately.
$oldKey = 'C:\Users\vagrant\.ssh\authorized_keys'
if (Test-Path $oldKey) { Remove-Item $oldKey -Force }
$random = New-Object byte[] 32
$rng = [Security.Cryptography.RandomNumberGenerator]::Create()
try { $rng.GetBytes($random) } finally { $rng.Dispose() }
$temporary = ConvertTo-SecureString ([Convert]::ToBase64String($random) + 'aA1!') -AsPlainText -Force
Set-LocalUser -Name 'vagrant' -Password $temporary
foreach ($path in @('C:\DevTools', 'C:\DevCache', 'C:\src')) {
    New-Item -ItemType Directory -Force $path | Out-Null
    $grant = '*' + (Get-LocalUser $name).SID.Value + ':(OI)(CI)M'
    & icacls.exe $path /grant $grant | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Could not grant development directory access.' }
}
Write-Output 'Development account and dedicated SSH access initialized; shared bootstrap access removed.'
