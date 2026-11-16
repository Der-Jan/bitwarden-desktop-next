# Validation

For interactive work in this repository, the user's default is to build the
Ubuntu 24.04 binaries/package directly with `python3 tools/build-ubuntu-deb.py
--engine docker` and use those binaries for needed runtime validation. Reuse the
Ubuntu build cache; do not build separate test binaries or additional Cargo
check/Clippy profiles by default. Use a fresh synthetic profile for runtime tests.
`cargo fmt --all --check` and `git diff --check` are lightweight checks.

When the user requests the automated regression suite, run `cargo test
--workspace` and `cargo clippy --workspace --all-targets`. The workspace is
intentional: SDK feature unification differs for a single package invocation.
The sections below document those available tests, rather than a requirement to
run them on every local change.

Backend tests cover mTLS login/sync against disposable TLS servers, invalid and
expired certificates, origin permissions, encrypted SQLite snapshot commit and
restart, revocation/leases, durable logout, staged exports, one-shot protected
operations, clipboard ownership/TTL, timeout calculations, SSH signing/session
binding, socket permissions and tray protocol behavior. Three OS-dependent tests
are ignored by default (a real OpenSSH server, a desktop StatusNotifier host and
a native Wayland/OpenGL settings-size test).

`core/tests.rs` covers presentation/session revocation, late workers, plaintext
cleanup, protected prompt persistence/cancellation/retry and all eight SDK draft
schemas. `ui/tests.rs` runs actual production egui frames with a test-only font:
list focus, arrows/page keys, Escape, text-input isolation, password prompt focus
and Enter, and secret state cleanup. Tests clear unconsumed texture deltas.

Normal application startup never loads mock vaults. For manual native testing,
generate a new disposable fixture with `fake-data --output` and launch it through
`--demo`. Use a distinct SSH socket override for parallel test instances. Never
copy credentials, certificates or a real account database into tests; capture
screenshots only of the exact synthetic test process/window.

For a local Linux build/preview, register its desktop launcher from the normal
desktop environment (before the launcher overrides XDG profile directories):
`python3 tools/install-linux-desktop.py /absolute/path/to/launcher-or-binary`.
This installs a user-local desktop entry and the existing blue shield icon.
The Wayland app ID matches cargo-packager's `bitwarden-desktop-next.desktop`
filename. Without a matching desktop entry KDE may display its generic yellow
Wayland W instead of the embedded window icon. SSH and quick-search windows use
the same app ID and shield. Installed packages provide their own desktop entry.

The independent comparison demo can be tested separately:
`cargo test --manifest-path tools/egui-demo/Cargo.toml`.

Local-edit validation uses disposable mTLS accounts and real SDK SQLite storage:
encrypted title/username/password persistence, lock/restart, stale revision
rejection, metadata ownership checks, permission denial, one-shot password
authorization, organization-key reload, read-sync pause and per-item discard.
Request counts assert that saves and discards never contact the server.

The 2026-11-08 follow-up passes 165 desktop tests and one fixture test (two
existing OS tests ignored at that checkpoint). Native synthetic-profile checks cover settings
without a scrollbar at 1080px monitor height and with a scrollbar at 700px,
independent tool windows, and editing a real-account cache followed by process
restart with the modified name/username still present.

The settings-size regression additionally runs on the real Wayland compositor:
`cargo test --workspace native_wayland_settings_fit_the_available_screen -- --ignored --nocapture`.
It uses only a synthetic in-memory account and closes its native windows after
two seconds. Before the fix the native window stayed at 760px for 869px of
content; after the fix it reaches 893px on the same desktop. This catches the
Wayland behavior that the earlier X11/Xvfb checks did not reproduce.

The browser integration checkpoint passes 178 desktop tests and one fixture
test, with three OS-dependent tests ignored. It adds SDK Noise and legacy native
messaging interoperation, approval/revocation, account identity and registration
backup checks. The separate Helium/EGL synthetic native test passes approval,
denial, until-lock reuse and disconnect on desktop lock. See
[browser integration](browser-integration.md) for setup, acceptance scope and the
unresolved raw-Xvfb GLX child-window limitation.
The expanded Settings also passes the native Wayland sizing test: 1170px of
actual height for 1146px of content on the 1878px logical monitor.

Permanent browser pairing passes 181 desktop tests and one fixture test. Added
coverage includes restart/reconnect reuse, lock and wrong-account rejection,
all browser/extension/account/server identity fields, durable revocation,
storage failure and invalidated approvals. Actual egui frames verify the default
Always action, alternate durations, Enter focus and Escape denial. A synthetic
Helium run confirms that Enter pairs once and the next request needs no prompt;
Light and Dark native views and expanded details were inspected. The expanded
Settings passes the Wayland sizing test (1206px window, 1182px content).

Website icons for server accounts pass disposable TLS tests: required client
identity/private CA, `/vault/` subpath preservation, absence of OAuth/cookie
headers, lazy deduplication, blocked redirects/oversized/invalid responses,
profile and lock revocation, and late responses after cache recreation. A compact
PNG with excessive dimensions is rejected before full decoding. The checkpoint
passes 185 desktop tests and one fixture test (three OS tests ignored).

## Real credential-store smoke test

Pure regression tests exercise all byte values, legacy 32-byte entries, strict
versioned Base64 decoding, and redacted error classification:

```sh
cargo test -p bitwarden-desktop-next services::accounts::storage
```

In a disposable desktop user session with the intended provider selected, run:

```sh
cargo test -p bitwarden-desktop-next os_key_store_roundtrip -- --ignored --nocapture
```

Run this separately on Ubuntu 24.04/KWallet 5 (including a GPG wallet and graphical
pinentry) and GNOME Keyring. Start with the collection locked and complete the
unlock prompt. The test writes only synthetic keys under a random UUID using the
production OsKeyStore path, checks exact reads after writes/updates, and deletes
its entry even after a roundtrip failure. Cleanup success cannot mask a mismatch.
A crash can leave a synthetic `secret-UUID` entry; never clear the whole wallet.

For package acceptance, install the built DEB in a fresh session, inspect its
Depends field, and repeat with `--no-install-recommends`. Verify the selected
provider starts and the app can import a synthetic certificate, restart, and
read it. Native KWallet `isOpen` alone is insufficient: the encrypted Secret
Service session and write/read cycle must succeed. Missing QCA must produce the
specific plugin diagnostic; locked/denied storage and a missing key must produce
distinct errors. Do not log or inspect real credentials during testing.

### Webtop/KWallet startup activation

On 2026-11-16, Webtop2 had an enrolled OS-unlock account and its encrypted
unlock envelope, but its desktop bus had neither an owner nor an activatable
service for `org.freedesktop.secrets`. KWallet 5 was installed and activatable
as `org.kde.kwalletd5`; starting it exposed Secret Service on the same bus.
The wallet collection remained locked, requiring the user's normal wallet prompt.

For this existing KWallet installation, the persistent user-level repair was
`~/.local/share/dbus-1/services/org.freedesktop.secrets.service`:

```ini
[D-BUS Service]
Name=org.freedesktop.secrets
Exec=/usr/bin/kwalletd5
```

Reload the user's D-Bus configuration (or start a new desktop session), then
verify both name ownership and activation availability. Use this entry only
when KWallet is the intended existing provider and no other Secret Service
activation entry is configured. Do not overwrite an existing provider or start
competing wallets. This repair was verified through service/collection metadata;
no real credential values were retrieved or changed, and successful vault
unlock still requires completing the locked wallet's prompt. Startup unlock is
one attempt per app startup; use **Unlock with OS credential store** to retry
after making the provider available. A cold-session acceptance check remains open.

The client now also checks provider availability before OS credential-store
operations on their existing blocking worker. If Secret Service is already owned
or has an activation entry, it keeps that provider. Otherwise, in KDE sessions
it activates the installed KWallet 5/6 D-Bus service (preferring the desktop's
version) and waits briefly for Secret Service registration. An already running
KWallet is allowed to finish registration without starting another version.
Activation does not open a wallet, bypass its prompt, rewrite service files or
retry credential writes/deletes. Only allowlisted activation failures are logged.
The per-user entry above remains a workaround for older installed clients.
Pure activation-selection regression cases cover existing/configured providers,
KDE versions, absent wallets and other desktops; separate test builds remain
opt-in under the local validation preference.

Use the actual Ubuntu release binary for an isolated activation smoke check:

```sh
python3 tools/packaging/smoke-wallet-activation.py /path/to/bitwarden-desktop-next
```

This requires Xvfb, dbus-daemon, Python dbus and Python GObject bindings. It starts
a private bus with synthetic provider services, uses a temporary application
profile and its own virtual display, and triggers the normal startup orphan-key
cleanup path using a random nonexistent credential reference. It checks delayed
KWallet registration, an already configured Secret Service provider, bounded
failure when KWallet never registers Secret Service, and no KWallet activation
on other desktops. The mock rejects OpenSession without returning any secrets;
the real desktop bus, real wallet and real profile are not used. This verifies
provider activation rather than a successful vault unlock or native wallet prompt.

On 2026-11-16, the Ubuntu 24.04 release build passed all four isolated scenarios
in Webtop2 using its actual app executable. Package metadata and SHA-256 were
verified. No separate Cargo test binaries were compiled. A cold real desktop
session and the native wallet unlock prompt still require acceptance testing.

Title typography uses `ui::typography::TITLE_SIZE` (18 logical pixels) for pages,
panes and standard dialogs. egui native windows supply their own close controls;
labels wrap within the available width. Review long translated titles at narrow
widths in both themes. The former Iced title/close-button spacing patch is
preserved on the recovery branch rather than restoring removed Iced code.

## Duplicate merge and OS credential-store unlock

`cargo test --workspace duplicate_merge` covers multi-record login merge planning,
primary credential/URI preservation, hidden password fields, custom-name
collisions, retry deduplication, strongest reprompt, single-source TOTP/passkey
transfer and multi-source rejection. Real encrypted SDK snapshot tests round-trip
transferred keys, enforce secondary reprompt/revision guards, confirm the primary
upload before trashing two secondaries, and keep both active after a rejected
primary upload.

`cargo test --workspace os_unlock` uses synthetic TLS accounts, the real SDK and
an in-memory KeyStore. It covers explicit enrollment authorization, encrypted
persistence without the master password, orphan pruning, restart, explicit unlock
after manual lock, post-unlock master-password confirmation, disable/removal,
account-binding changes, unavailable data/password fallback, and cleanup of a
cancelled unpublished registration. It does not attest native OS biometric
verification or exercise a real user's credential store. The existing ignored
real OS-store roundtrip test remains the separate backend acceptance check.
