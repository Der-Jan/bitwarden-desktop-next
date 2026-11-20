# Browser integration

Settings → Integrations provides opt-in browser registration. Linux supports
Helium, Edge, Chrome, Chromium and Firefox; Windows supports Edge, Chrome,
Chromium and Firefox. No registration is made on application startup or during
a build. Vivaldi and Brave are not registration targets.

## Trying it

1. Unlock the desired account in the desktop application.
2. Enable **Allow browser unlock from this desktop app**, select your installed browser,
   and press **Register selected browser**.
3. Sign into the official Bitwarden extension using the same account and server.
   Enable its **Unlock with biometrics** setting. The extension's terminology
   is inherited from its native messaging protocol: this application asks for
   desktop approval and performs no biometric or Polkit verification.
4. Lock the extension and request an unlock. The desktop opens a focused native
   approval window. **Always allow** is selected by default; Enter confirms it.
   Escape or closing denies the request. The duration selector also offers
   **Just this once** and **Until desktop locks**.

Desktop unlock does not perform the extension's initial login, synchronize its
cache or configure its server/mTLS transport. The extension still manages those
independently. The desktop must already be unlocked; a locked desktop is not
unlocked by a browser request. This is shared key access, not server SSO.

Use **Undo browser connection setup** to disable integration and restore
the previous native host manifest. Existing official desktop registrations are
backed up before replacement. If another application has subsequently changed
the manifest, restoration leaves it alone and retains the backup.

## Linux installation and transport

The package includes `bitwarden-browser-proxy` beside the GUI executable. A
private launcher in the application data directory selects this executable,
the exact GUI executable and a deterministic profile-specific Unix socket.
For Helium the manifest is normally installed in
`~/.config/net.imput.helium/NativeMessagingHosts/com.8bit.bitwarden.json`.
Chromium configuration follows `XDG_CONFIG_HOME`; a separate desktop preview
can set `BITWARDEN_BROWSER_CONFIG_HOME` to the real browser configuration root.
Firefox uses `~/.mozilla/native-messaging-hosts`.

The manifest allows only official Bitwarden extension IDs. The proxy checks
the browser-supplied origin, the parent browser executable and the GUI socket
peer. The GUI checks the proxy executable, browser parent and peer UID. Browser
executables must be root-owned and not group/world writable; portable user-owned
builds and sandboxed browser packages are not supported by this check. The
socket directory is private (0700), its socket is 0600, and a live foreign
listener is never replaced. Native frames, peers, concurrent requests, request
rates and approval durations are bounded.

Both native protocols are supported: the extension's legacy RSA-OAEP/SHA1 plus
AES-CBC/HMAC channel and the pinned Bitwarden SDK's Noise/CBOR IPC. Legacy
messages require authenticated encryption, fresh timestamps and unique request
IDs. SDK Noise is upstream code, exposed through the small native export patch
documented in `vendor/bitwarden-ipc/NATIVE-EXPORTS.md`; no custom Noise protocol
is implemented.

Legacy replies use the native messaging `EncString` object representation
(`encryptedString`, `encryptionType`, `iv`, `data`, `mac`). Sending only the
`toJSON()` string breaks the official browser's decrypt service and leaves its
status/unlock callback waiting until timeout. The interoperability test requires
the object and checks its fields before SDK decryption.

## Key release and limits

Only the selected account's user key is released, after an explicit current
approval or a saved permanent pairing, plus backend session checks. The master password and OAuth tokens are
never sent. The request must use the server account UUID, which can differ from
the local account ID. Lock, logout, account switch, session replacement, disable
and disconnect revoke the connection and its until-lock permission. Approval is
bound to a connection, session and UUID and expires after 50 seconds.

**Always allow** saves a pairing bound to the canonical browser executable path,
exact extension origin, local account ID, server account UUID and desktop server
URL. It survives reconnect, lock/unlock and application restart; the desktop must
still be unlocked, and all live session fences remain enforced. It applies to
that browser's extension across profiles using the same account. The private
`browser-host/trusted-browsers.json` stores identity digests only, never keys or
passwords. A failed durable save denies key release. Invalid/oversized storage
loads without permissions. **Forget saved approvals** in Settings clears all
saved pairings and disconnects live peers so even until-lock grants stop working.
A storage failure during revocation is reported and must be resolved to make the
removal durable across restart.


The approval identifies the browser, extension, desktop email and server. The
biometric RPC identifies an account UUID but does not attest the browser's
configured server URL: the user must check that both accounts use the same
server. Process/origin checks do not protect against an attacker who already
controls the user's desktop session or the approved extension. Approval grants
the extension the ability to decrypt that account's entire cached vault.

Revocation prevents further key releases; it cannot retract a key already
received by the extension. Browser auto-lock remains the extension's policy.
The newer `SharedUnlockSync` state propagation and OS user-verification RPCs
are not implemented. An extension rollout that requires those exclusively needs
additional integration; no successful biometric verification is fabricated.

## Webtop approval-window finding and temporary workaround (2026-11-12)

The separate native browser-approval window was intentional: it could request
focus and attention above the browser while the main vault window remained
behind it. An approval rendered only inside the main window does not provide
the same visibility. Desktop focus-stealing prevention can leave the request
behind Chrome until it expires. Restoring reliable foreground attention is
pending; the current modal is a temporary stability workaround, not the final
approval-window design.

In the Ubuntu 24.04 Webtop KDE session, two stale **Allow browser unlock**
windows were observed alongside the main Bitwarden window, all belonging to the
same app process. The app used X11 in that session. The original deferred
viewport callback returned on an expired request without explicitly closing its
window. A subsequent immediate-viewport implementation with per-request IDs
crashed when native window initialization failed with `GLXBadWindow`. eframe
reported the failed immediate viewport, then egui panicked because the viewport
callback had never run. The `org.a11y.Bus` warning and clipboard worker shutdown
message were not the cause of this panic.

The current implementation renders browser approval as a request-specific egui
modal in the existing main window/GL context. It removes the browser child
viewport and retains UUID-bound decisions, expiry/session checks, Escape denial
and permission-duration choices. The existing standalone approval surface used
while the main window is hidden remains a separate path. Other native auxiliary
windows have not been converted by this workaround.

A future solution must recover the original foreground-attention behavior,
clean up expired/replaced approvals, and handle native renderer/window creation
failure without a panic or key release. Validate it with Chrome in front of the
vault on real X11/GLX and Wayland/EGL sessions, including repeated requests,
timeout, disconnect, close, lock and hidden-main-window cases. A successful
EGL/Xvfb run alone does not cover the observed GLX failure.

During the same investigation, KWallet was unlocked, shared the app's D-Bus
session, and had the QCA plugin and graphical pinentry installed. A synthetic
text write/read/delete succeeded; raw binary values still failed exact readback.
Existing secrets were not inspected. The reported generic credential-store
`cause="platform"` failure was not reproduced and remains undiagnosed. Errors
now include read/write/delete and allowlisted backend cause codes without
logging arbitrary backend messages or secret values.

The replacement Ubuntu 24.04 release build and package assembly succeeded.
The keyboard regression was updated to exercise the modal and assert that it
creates no child viewport. Tests and installed-app runtime validation were not
run for this replacement at the user's request; the workaround has not yet
passed an interactive acceptance check.

## Validation

Workspace tests cover actual SDK Noise interoperation, legacy SDK encryption
interoperation, approval/denial, incorrect accounts, expired/replayed/tampered
requests, lock/session/disconnect revocation, socket permissions, framing limits,
and registration backup/restoration. A disposable TLS account verifies that
local and server account IDs remain distinct.

A native test used the installed Helium executable with a separate disposable
profile and a synthetic extension exercising the official native protocol. It
verified Enter approval, Escape denial, until-lock reuse and browser disconnect
on desktop lock. No real vault or browser storage was used. This validates the
transport and approval flow; the installed official extension's settings flow
still needs an interactive acceptance check.

A follow-up test also loaded the public WASM SDK and JavaScript bindings from
the installed official extension version 2026.10.2 into the disposable test
extension. Discover, status, approval, denial, remembered approval and lock
revocation pass against this actual browser SDK as well.

The native test passed with EGL under Xvfb (GLX disabled). Raw Xvfb with GLX
failed when repeatedly recreating child windows with `GLXBadWindow`; this is an
unresolved X11/GLX renderer limitation, not a passed acceptance check. The actual
KDE preview uses Wayland/EGL.

## Windows Native Messaging

Under Settings → Integrations, enable browser unlock, choose an installed browser
and use **Register selected browser**. Edge, Chrome, Chromium and Firefox have
per-user registry targets. Helium is not yet a Windows registration target.
The standalone desktop EXE installs a private host copy named
`browser-host/bitwarden-browser-proxy.exe` with its profile-specific configuration.
It enters a bounded stdio relay before initializing the GUI, logging or any vault
profile. No installer or separately downloaded helper EXE is needed.

Both native-host registry views are backed up before modification. Restoration
compares the currently installed value, restores its exact original type/data or
removes only this app's default value, and leaves external replacements alone.
Per-browser manifests restrict access to the existing official extension ID list.
Register again after moving or replacing the desktop EXE. If Windows locks the
running host during an update, close the browser and repeat registration.

The named pipe has an explicit owner/SYSTEM DACL, rejects remote clients and
uses first-instance protection. OS-reported peer PIDs, user SIDs and executable
paths are checked in both directions; the host and desktop executable contents
must match. The native host verifies the signed browser executable and its signed
original filename. It accepts only a direct browser parent or one Windows system
command-shell intermediary and checks creation times to reject reused parent PIDs.
The shell is pinned to the OS-protected system directory returned by Windows;
copied shells are rejected.
This supports Windows’ catalogue signatures and localized shell version resources.
It additionally binds both stdin/stdout pipe creators to that browser PID; a
parent PID alone is insufficient to authenticate a Windows caller. Process handles
are held for the connection lifetime. Pipe-client impersonation is restricted to
identification level.

Encrypted SDK/legacy messages, desktop approval, account matching, revocation and
saved browser grants use the existing shared implementation. The extension's
“biometrics” wording still means desktop approval; this port does not add Windows
Hello. It neither enables OpenSSH services nor overrides enterprise browser policy.
Unsigned browser builds or policies blocking user-level native hosts can prevent
registration/connection.

The Windows production EXE supports `--check-windows-browser` for synthetic checks
of registry backup/restore, origin parsing, private-pipe framing/peer identities,
Edge signatures, renamed executable rejection and unrecognized host callers. It
opens no vault profile. The optional explicit `--browser-fixture <directory>` check
uses an isolated Edge profile and synthetic Native Messaging extension; it restores
the temporary Edge host registration even on timeout. It has no vault/key handler.
The fixture public identity key is derived from the official public CRX; the fixture
worker is synthetic and uses no real browser profile or login. The reproducible
fixture and command are in [crates/desktop/fixtures/windows-browser](../crates/desktop/fixtures/windows-browser/README.md).

Protocol references: [Chrome Native Messaging](https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging),
[Firefox Native Messaging](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Native_messaging).

### Windows verification (2026-11-20)

The optimized MSVC production EXE passed the synthetic checks above and a real
Microsoft Edge 157 native-messaging exchange using the isolated fixture. This
exercised production registration/restoration, the system-shell launch path,
browser/host authentication and bidirectional relay. Both stdin/stdout pipe
creators were confirmed to be the Edge process. The shared desktop code also
built in the Ubuntu 24.04 production environment; no separate Cargo test binaries
were compiled for this change.

The actual official extension's interactive login/settings/vault-unlock flow,
other Windows browsers and Windows Hello remain outside this acceptance result.
