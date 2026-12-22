# Windows Native Messaging fixture

Use the optimized Windows setup component from the release target directory alongside the proxy and desktop EXE with the installed Microsoft Edge browser:

```powershell
.\bitwarden-browser-setup.exe --check-windows-browser --browser-fixture C:\src\bw-native-desktop\crates\desktop\fixtures\windows-browser
```

To check a signed Chromium browser such as Helium, set
`$env:BW_FIXTURE_CHROMIUM` to its executable path before running the command.
The diagnostic then uses the Chromium registry entry instead of Edge's.

The diagnostic creates an isolated browser profile, temporarily registers its own
native host, verifies the host/browser process identities, and exchanges synthetic
JSON through the browser's Native Messaging API. It restores the previous registration,
including after a timeout. No desktop vault profile or key-release handler is loaded.

The manifest contains only the public extension identity key from the official
Bitwarden CRX (2026.10.2), giving the fixture the official Chromium extension ID.
The worker is synthetic. Use this fixture through the diagnostic rather than in
your normal browser profile. This checks the Windows relay; acceptance with the
actual extension's login, settings and vault-unlock flow is separate.

Without `--browser-fixture`, `--check-windows-browser` runs the registry rollback,
origin parsing, named-pipe framing/identity and process rejection checks only.
