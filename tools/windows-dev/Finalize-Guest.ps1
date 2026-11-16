param([string]$Account = 'bwdev')
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne $Account) { throw 'Verify dedicated account SSH access before finalizing.' }
Disable-LocalUser -Name 'vagrant'
$winlogon = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
Set-ItemProperty $winlogon -Name AutoAdminLogon -Value '0'
Remove-ItemProperty $winlogon -Name DefaultPassword -ErrorAction SilentlyContinue
# A provisioning shell may have a process-scoped Bypass policy. PowerShell
# reports an override even when the machine policy was successfully changed.
try {
    Set-ExecutionPolicy -Scope LocalMachine -ExecutionPolicy RemoteSigned -Force
} catch {
    if ((Get-ExecutionPolicy -Scope LocalMachine) -ne 'RemoteSigned') { throw }
}
if ((Get-ExecutionPolicy -Scope LocalMachine) -ne 'RemoteSigned') {
    throw 'Could not set the machine execution policy to RemoteSigned.'
}
Set-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System' -Name EnableLUA -Type DWord -Value 1
Set-NetFirewallProfile -Profile Domain,Private,Public -Enabled True
Set-Service sshd -StartupType Automatic
if (-not (Get-NetFirewallRule -Name 'BWDev-SSH' -ErrorAction SilentlyContinue)) {
    New-NetFirewallRule -Name 'BWDev-SSH' -DisplayName 'BW Windows development SSH' -Direction Inbound -Action Allow -Protocol TCP -LocalPort 22 -Profile Any -RemoteAddress LocalSubnet | Out-Null
}
Set-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server' -Name fDenyTSConnections -Value 0
Set-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations\RDP-Tcp' -Name UserAuthentication -Value 1
Enable-NetFirewallRule -DisplayGroup 'Remote Desktop'
$au = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU'
if (Test-Path $au) { Remove-ItemProperty $au -Name NoAutoUpdate -ErrorAction SilentlyContinue }
Set-Service wuauserv -StartupType Manual
Start-Service wuauserv
$defender = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows Defender'
foreach ($property in @('DisableAntiSpyware', 'DisableAntiVirus')) {
    if (Test-Path $defender) { Remove-ItemProperty $defender -Name $property -ErrorAction SilentlyContinue }
}
$rt = Join-Path $defender 'Real-Time Protection'
if (Test-Path $rt) { Remove-ItemProperty $rt -Name DisableRealtimeMonitoring -ErrorAction SilentlyContinue }
try {
    Set-MpPreference -DisableRealtimeMonitoring $false
    Start-Service WinDefend
} catch {
    Write-Warning 'Windows Defender requires follow-up after reboot; inspect Get-MpComputerStatus.'
}
foreach ($taskPath in @('\Microsoft\Windows\Windows Defender\', '\Microsoft\Windows\WindowsUpdate\', '\Microsoft\Windows\UpdateOrchestrator\')) {
    Get-ScheduledTask -TaskPath $taskPath -ErrorAction SilentlyContinue | Enable-ScheduledTask -ErrorAction Continue | Out-Null
}
# SSH is the management channel for this VM. Disable the image's bootstrap
# WinRM service instead of depending on WSMan auto-configuration on Public NAT.
Stop-Service WinRM -Force
Set-Service WinRM -StartupType Disabled
Get-NetFirewallRule -DisplayGroup 'Windows Remote Management' -ErrorAction SilentlyContinue | Disable-NetFirewallRule | Out-Null
$sshd = Join-Path $env:ProgramData 'ssh\sshd_config'
$config = Get-Content $sshd
if ($config -notcontains 'PasswordAuthentication no') {
    # Prepend a global directive before any Match block.
    @('PasswordAuthentication no') + ($config | Where-Object { $_ -notmatch '^\s*PasswordAuthentication\s' }) | Set-Content $sshd -Encoding ASCII
}
if ($env:COMPUTERNAME -ne 'BW-WINDEV') { Rename-Computer -NewName 'BW-WINDEV' -Force | Out-Null }
Set-TimeZone -Id 'W. Europe Standard Time'
# The source image can contain shared server host keys. Return the new public
# key over this authenticated connection before the caller reconnects.
$sshRoot = Join-Path $env:ProgramData 'ssh'
Get-ChildItem (Join-Path $sshRoot 'ssh_host_*_key*') | Remove-Item -Force
& "$env:WINDIR\System32\OpenSSH\ssh-keygen.exe" -A
if ($LASTEXITCODE -ne 0) { throw 'Could not generate dedicated SSH host keys.' }
Get-ChildItem (Join-Path $sshRoot 'ssh_host_*_key') | ForEach-Object {
    $acl = New-Object System.Security.AccessControl.FileSecurity
    $acl.SetAccessRuleProtection($true, $false)
    $acl.SetOwner((New-Object System.Security.Principal.SecurityIdentifier 'S-1-5-32-544'))
    foreach ($sid in @('S-1-5-32-544', 'S-1-5-18')) {
        $identity = New-Object System.Security.Principal.SecurityIdentifier $sid
        $acl.AddAccessRule((New-Object System.Security.AccessControl.FileSystemAccessRule($identity, 'FullControl', 'Allow')))
    }
    Set-Acl -Path $_.FullName -AclObject $acl
}
Get-Content (Join-Path $sshRoot 'ssh_host_ed25519_key.pub') | Set-Content 'C:\DevCache\ssh_host_ed25519_key.pub' -Encoding ASCII
Write-Output 'New SSH host public key (record before the next connection):'
Get-Content (Join-Path $sshRoot 'ssh_host_ed25519_key.pub')
Write-Output 'Finalized dedicated account, firewall, NLA, UAC and update settings. Reboot required.'
