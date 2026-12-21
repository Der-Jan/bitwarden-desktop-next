# Local Windows development VM

This environment uses a conventional libvirt/KVM Windows guest. It does not use
Windows-in-Docker. The base is the publisher's
[Visual Studio 2022 Community on Windows 11 image](https://packer.gusztavvargadr.me/images/visual-studio/2022-community-windows-11/),
version **2607.1.0**, provider **libvirt/amd64**. Its published archive SHA-256 is:

```text
7520801f66043d697e5c3e46a4015e5ae860fd0f501057b36f8feff7f866c0df
```

The guest reports Windows 11 Enterprise Evaluation; its evaluation period and
activation status are separate from installing the development tools.

## VM and storage

The local VM is named `bw-windows-dev`, with eight vCPUs in one socket, 8 GiB RAM,
a 200 GiB qcow2 disk, Q35, UEFI and TPM 2.0. Boot uses the base image's SATA,
e1000e and QXL settings. The existing `default` libvirt NAT network provides
connectivity. The SPICE console listens only on host loopback. The VM is not
configured to start automatically with the host.
Its MAC has a persistent DHCP reservation for `192.168.123.253` on that network.

The VM definition is available from `virsh -c qemu:///system dumpxml bw-windows-dev`.
Download/import caches and generated manifests are under the ignored
`target/windows-dev/` directory. The live disk is in the host's default libvirt
storage pool. The image archive was verified before import; it has no backing
file or external data file. The C: partition was expanded to use the larger disk.

## Access

Dedicated account: `bwdev`. The host-side SSH key and connection configuration
are separate from other projects:

```sh
ssh -F ~/.ssh/bw-windows-dev.conf bw-windows-dev
```

The generated RDP password is stored only in the private host file
`~/.config/bw-windows-dev/credentials.json` (mode 0600). Do not commit it, copy it
into scripts, or print it in build logs. Access RDP through the private network
or an SSH tunnel; no public RDP port is added on the host.
SSH starts automatically and has a firewall rule limited to the local subnet,
including when Windows classifies the NAT network as Public.

`Initialize-Guest.ps1` reads account/password/public-key JSON on encrypted SSH
stdin, creates the dedicated administrator/development account, protects its
authorized-key file, removes the shared Vagrant key and changes the shared
password. This base image comments out the Windows administrator-key rule in
sshd_config; initialization enables it and schedules a separate SYSTEM task to
reload sshd. Verify dedicated access before finalizing or disabling bootstrap
accounts. Do not expose the unmodified image's shared access credentials.

## Provisioning and verification

Run the scripts in an administrative Windows PowerShell session under the
dedicated development account:

```powershell
.\Provision-Tools.ps1
.\Verify-Tools.ps1
.\Finalize-Guest.ps1
```

Provisioning adds the Visual Studio C++ desktop workload/Windows SDK if missing,
Rust stable for `x86_64-pc-windows-msvc`, rustfmt, Clippy, rust-analyzer, Git,
CMake, Ninja, NASM, Python, NSIS, VS Code and the Rust extension. OpenSSL is built
with vcpkg's `x64-windows-static-md` triplet and configured for openssl-sys.
Machine environment variables use `C:\DevTools` for tools and `C:\DevCache`
for provisioning/download caches; Cargo build concurrency starts at two jobs
for this 8 GiB guest. Exact installed versions and the vcpkg revision are recorded
in `C:\DevCache\tool-versions.json`.

Verification resolves MSVC, its linker/resource compiler and all build tools,
compiles and runs a small Rust/MSVC executable, and checks the OpenSSL libraries
and executable. It does not compile the application or separate Cargo test
profiles. Copy `Enter-DevShell.ps1` to `C:\DevTools` and use it to enter the
development environment for later application builds.

Finalization disables the bootstrap account/automatic logon, restores UAC,
firewall, NLA and update settings, attempts to restore Defender, and generates
dedicated server host keys. The unused bootstrap WinRM service and its firewall
rules are disabled; management uses SSH. Record the new public host key printed
by finalization over the existing authenticated connection, then update the
dedicated known-hosts file before reconnecting. The trusted hypervisor guest
agent can also supply this public key. Windows SSH can use the new key on the
next connection. Reboot and verify access and actual security-service status. Do not disable host-key
checking to work around the intentional key rotation. Defender status must be
checked after reboot; a warning is not proof that protection was restored.

The current committed source can be transferred as a Git bundle, without host
vault profiles, browser state or credential-store contents. Application Windows
build/GUI/platform compatibility remains a separate porting task; provisioning
the VM does not establish that the app works on Windows.

## Windows release

Run the release build from the Windows source checkout as `bwdev`. It produces
an unsigned portable EXE and a per-user installer in `dist/windows-x64`.
Install NSIS 3 with `choco install nsis -y` before building. The release script
builds the proxy first, then embeds its SHA-256 digest in the desktop app.
Only the installer manages [browser integration](../../docs/browser-integration.md).
The installer component used to manage registrations runs from a temporary
directory. The installed browser proxy is a separate executable.

```powershell
.\tools\windows-dev\Build-Release.ps1
```

When `Build-Release.ps1` is installed next to `Enter-DevShell.ps1` on the VM,
pass the location of the checkout explicitly.

```powershell
C:\DevTools\Build-Release.ps1 -SourceDirectory C:\src\bw-native-desktop
```

Pass `-Sign` to explicitly enable signing. With that switch, the build looks
for a certificate with the subject
`CN=windows-signing.jans.space`, the Code Signing usage and an accessible RSA
private key in `Cert:\LocalMachine\My`. Use the machine store for the VM's
SSH-based builds because public-key SSH sessions may be unable to open keys in
the user's Windows certificate store. [Windows OpenSSH issue](https://github.com/PowerShell/Win32-OpenSSH/issues/1935)

On the VM, use an elevated PowerShell as `bwdev` to create the request. The
included INF makes the private key non-exportable and stores it in the machine
context. If you already generated a user key, create a fresh request here.

```powershell
New-Item -ItemType Directory -Force C:\DevCache\code-signing | Out-Null
Set-Location C:\DevCache\code-signing
certreq -new C:\src\bw-native-desktop\tools\windows-dev\CodeSigningRequest.inf signer.req
```

Copy `signer.req` to Linux and use the Vault CLI to issue the certificate.

```bash
vault write -field=certificate pki-code/sign/desktop \
  csr=@signer.req exclude_cn_from_sans=true ttl=8760h > signer.cer
```

Return `signer.cer` and `code-signing-root.cer` to the VM, for example to
`C:\DevCache\code-signing`. Verify the CA certificate's fingerprint before
importing it. In elevated PowerShell on the same VM, import the CA certificate
and attach the issued certificate to the pending machine key.

```powershell
Set-Location C:\DevCache\code-signing
Import-Certificate -FilePath .\code-signing-root.cer -CertStoreLocation Cert:\LocalMachine\Root
certreq -accept -machine signer.cer
```

If the key is inaccessible to the build account, use **Manage Private Keys** on
the signing certificate in `certlm.msc` to grant `bwdev` read access. Install the
public CA certificate on each test PC that needs to verify the private signature.
Only the Linux certificate issuance step uses a Vault token. [Microsoft certreq documentation](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/certreq_1)

The desktop version comes from `crates/desktop/Cargo.toml`. Windows uses
**Bitwarden Desktop Next** as the file description and product name.
The script writes a copy labelled with the version and Git revision, an
unversioned latest copy, SHA-256 files, and build
manifests in `dist\windows-x64`. With `-Sign`, it first signs and timestamps a
copy of the compiled EXE and verifies it with SignTool. The compiler output
remains available for incremental builds. Use `-SigningThumbprint` to select the
certificate when two valid certificates overlap, or `-UserStore` for a key used
in an interactive Windows session. `-Unsigned` also selects the default mode.

## Prepared checkpoint

The local cold checkpoint is **`tools-ready-20261116`**, created after a clean
Windows shutdown. Rust/MSVC compile-and-run and OpenSSL checks passed before
and after the provisioning reboot. Defender, UAC, firewall, the dedicated
account, disabled bootstrap account and RDP/NLA were checked after reboot.

The libvirt external snapshot preserves
`/var/lib/libvirt/images/bw-windows-dev.qcow2` as the prepared base. Subsequent
writes go to `bw-windows-dev-working.qcow2` in the same directory; keep the base
file because the working overlay depends on it. Inspect the snapshot with:

```sh
virsh -c qemu:///system snapshot-info bw-windows-dev tools-ready-20261116
```

Matching VM XML, snapshot XML, UEFI variables, TPM state and a checksum manifest
are stored in the private host directory
`~/.local/share/bw-windows-dev/checkpoints/tools-ready-20261116/`.
Restoring the complete checkpoint requires shutting off the VM and restoring
the matching disk, UEFI and TPM state together. A disk-only revert does not
restore all of these files. The original evaluation license remains applicable.
