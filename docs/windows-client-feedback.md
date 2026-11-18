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

## Browser detection and tray defaults

The browser picker lists detected executables, including Microsoft Edge. Windows
detection checks normal machine/per-user locations, PATH and App Paths in both
registry views. A refresh button rescans the installed browser list. Helium is
not offered merely because it is in the supported-browser enum.

Browser detection does not implement Windows native messaging: browser unlock
registration remains Linux-only and the UI states that limitation explicitly.

New settings default to showing the tray icon and minimizing to the tray.
Explicitly saved preferences are preserved. Close-to-tray remains a separate
preference.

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

## Build verification

Validate generic features on Linux using the Ubuntu 24.04 production binary.
Reserve Windows validation for Windows-specific integration behavior. Use the
prepared Windows VM to build the distributable executable directly; do not compile
a separate Cargo test profile for these iterations. The focused regression tests
are added to the source for future test runs.

Build directly with the existing release dependencies:

```powershell
. C:\DevTools\Enter-DevShell.ps1
cargo build --release -p bitwarden-desktop-next --bin bitwarden-desktop-next --locked
```

Keep LTO enabled when reusing these cached libraries: their LLVM-only archives
cannot be linked with an application built with LTO disabled. App-only code
generation units may be increased with `cargo rustc ... -- -C codegen-units=16`
while retaining the existing thin-LTO mode.
Distribute just the executable when the user already has the Visual C++ runtime.
