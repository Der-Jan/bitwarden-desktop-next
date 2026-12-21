# Windows client feedback

## Proxy settings

Windows account connections read the current user's Internet Settings through
WinHTTP. Environment proxy variables are ignored on Windows. Manual HTTPS
proxies, Windows-style exception lists, PAC setup scripts and WPAD discovery
are supported. PAC evaluation and client reconstruction run on blocking workers;
the UI thread does not resolve proxies. Restart after changing Internet Settings.
Proxy credentials remain in memory and are scoped to the selected proxy endpoint.
No client certificate is supplied when retrieving a PAC script.

The settings panel identifies Windows Internet Settings as the source and links
to Windows proxy settings. Proxy credentials and PAC query parameters are not
shown in the panel. Linux continues to use its existing environment configuration.

The compact proxy section shows its external source and an action to open Windows
proxy settings. Read-only connection values are under **Connection details**, in
aligned label/value columns; authentication actions are separate. Theme and zoom
controls appear in the **Appearance** tab.

## Browser detection and tray defaults

The browser picker lists detected executables, including Microsoft Edge. Windows
detection checks normal machine/per-user locations, PATH and App Paths in both
registry views. A refresh button rescans the installed browser list. Helium is
not offered merely because it is in the supported-browser enum.

Helium discovery includes its Windows installer layout,
`imput/Helium/Application/chrome.exe`, under both per-user and system install
roots. Its executable is not named `helium.exe` in that layout. Detection and
native-host support are separate: the Windows picker now explains Helium's
existing registration restriction instead of leaving the disabled button
unexplained. Missing installation files do not count as an installed browser.

Windows browser registration now uses per-user Native Messaging entries in both
registry views for Edge, Chrome, Chromium and Firefox. Helium registration remains
unavailable on Windows. The app creates its own host copy in its application data
directory; distributing the standalone desktop EXE is sufficient. Re-register after
moving/replacing the desktop EXE; close the browser first if the host is in use.

The bridge uses an owner/SYSTEM-only, local named pipe. Both ends verify the peer
process/user, and the host verifies a signed browser executable, its signed original
filename and the browser ownership of its native-messaging stdin/stdout pipes.
The Windows system command-shell intermediary is accepted for browser versions that
use it. These checks supplement the existing current-account and approval checks;
Browser requests use the desktop approval flow. The Windows OpenSSH agent
service is unrelated to this connection.

**Undo browser connection setup** restores the previous per-user native-host
registration and preserves later changes made by another application. No machine
registration or browser policy is changed. Browser/enterprise policies may still
prohibit per-user Native Messaging.

New settings default to showing the tray icon and minimizing to the tray.
Explicitly saved preferences are preserved. Close-to-tray remains a separate
preference.

On Windows, a single or double left-click brings Bitwarden to the foreground.
Use **Show / Hide** in the tray menu to toggle visibility. When the main window
is gone, its thread still owns the tray icon. It must dispatch Windows messages
while waiting for background events, including vault lock deadlines.

To check this on a Windows desktop, minimize to the tray and leave the app
idle. Restore it with one click, then repeat with a double-click and verify
that the window stays visible. Hide it again and choose **Lock vault** from
the tray menu. Verify that reopening requires unlock. Finally, choose **Exit**
while hidden and check that the process and icon disappear.

## Server and certificate dialog

Choose a PKCS#12 file first, then enter its password. Cancelling the native file
picker preserves the selected file and password. Certificate/CA selections and
removals are drafts until **Save and close**. Certificate and CA validation occur
before committing server settings. An import error leaves the dialog and inputs
available for correction; successful saving closes it. Cancel discards the draft.
Real lock/account cleanup still clears sensitive input.

## Organization card creation

New entries inherit the selected vault/collection and folder. The only writable
collection is selected automatically when unambiguous; otherwise the expanded
collection picker explains that selection is required. Permission checks remain
in the backend.

Organization creation can return a summary response with no collection IDs, or
an empty array. Restore the requested IDs for this acknowledgement, as the SDK's
create implementation does, so the newly created item remains visible in its
collection. A nonempty, different returned collection set is rejected. Rejected
writes include their operation and HTTP status without exposing raw server data.

A regression fixture covers creating a card directly in an organization while
the server returns an empty collection list. The user's original error was not
available; this response-handling defect is verified by inspection, but whether
it explains that exact report still needs confirmation with the updated app.

## SSH agent and Windows policies

The app hosts its own agent on a private per-user named pipe. It does not start,
configure or depend on the Windows OpenSSH Authentication Agent service.
On the development VM, the service was **Stopped / Disabled** while native Windows
OpenSSH 9.5.6.4 `ssh-add -l` successfully contacted a separate named pipe supplied
through `SSH_AUTH_SOCK` and received an empty identity list. This synthetic probe
checked native client/pipe compatibility; it did not exercise vault key signing.

Disabling only the service therefore does not prevent using an app-hosted agent.
A policy restricting SSH executables or process/IPC access can have a different
result. The user's policy name is unknown, so compatibility with that specific
managed PC remains unverified. The check did not change any policy or service.

## Build verification

Validate generic features on Linux using the Ubuntu 24.04 production binary.
Reserve Windows validation for Windows-specific integration behavior. Use the
prepared Windows VM to build the distributable executable directly; do not compile
a separate Cargo test profile for these iterations. The focused regression tests
are added to the source for future test runs.

The compact settings layout passed a Linux production release build and was
reviewed in an isolated Webtop Xvfb desktop with an empty synthetic profile:
collapsed and expanded proxy details, separate credential actions, and Theme/Zoom
at the bottom. The running user client and existing profiles were not modified.

Build the portable release with the existing release dependencies.

```powershell
.\tools\windows-dev\Build-Release.ps1
```

See the [Windows build instructions](../tools/windows-dev/README.md#signed-portable-release)
for the optional signing switch and certificate setup.

Keep LTO enabled when reusing these cached libraries: their LLVM-only archives
cannot be linked with an application built with LTO disabled. App-only code
generation units may be increased with `cargo rustc ... -- -C codegen-units=16`
while retaining the existing thin-LTO mode.
Distribute just the executable when the user already has the Visual C++ runtime.

## Settings tabs

Settings are grouped into General (language, URL matching, desktop behavior),
Security (screen capture, account locks/unlock, clipboard and organization policies),
Integrations (browser and SSH), Appearance (theme, zoom and website icons) and
Connection (account connection check, server/mTLS and proxy). The tab bar stays
visible while content scrolls; tabs retain separate scroll positions while Settings
is open.

The tabbed layout passed a Linux production build and a visual navigation check
of all five tabs in an isolated Xvfb desktop using an empty synthetic profile.

## Monospace fonts and identifiers

Windows now chooses a named text face (Consolas, Cascadia Mono, Lucida Console,
then Courier New) instead of selecting whichever installed face first reports
fixed pitch. Symbol fonts can also report fixed pitch, making that old selection
unsafe for UUIDs, certificate fingerprints, SSH details and generated passwords.
The existing proportional text face remains the fallback if no listed mono face
is available.

The production EXE accepts `--check-fonts` without opening a vault. It validates
printable ASCII in the primary proportional and mono faces independently of
fallback fonts, then validates each complete font family through egui. It also
reports the selected mono family. `--check-installed-browsers` reports discovery
without opening the GUI or changing any browser registration.

Verification on 2026-11-27: the optimized Ubuntu 24.04 and Windows builds both
passed the production glyph check. Windows selected Consolas; Ubuntu selected
DejaVu Sans Mono. A temporary Windows per-user Helium installation layout was
recognized, and removing its executable removed that detection. These checks
used the production EXEs without separate Cargo test binaries. The reported
screen on the user's desktop has not been reproduced directly.


## Windows Hello vault unlock

Enable OS credential-store unlock for an unlocked server account in Settings →
Security and confirm the master password. Enabling it with a locked vault shows
an error in Settings. Enrollment checks that Windows Hello is available.

The selected startup account requests verification automatically. After a manual
or idle lock, use **Unlock with Windows Hello**. Windows chooses among the PIN and
biometric methods configured for the signed-in user. Cancellation, policy blocks
and failed verification leave the vault locked, with master-password unlock
available. Existing enrolled accounts use the prompt after updating.

The app checks Windows Hello consent before reading the account-bound vault key.
Windows Credential Manager continues to protect the saved key under the Windows
user account. The Hello prompt enforces consent in this app's unlock flow.
