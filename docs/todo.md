# TODO and implementation status

Audited against the current working tree on **2026-11-13**, including changes
not yet committed. Production uses egui/eframe; the former Iced frontend is
preserved in commit `0945673`.

- `[x]` means implemented **within the stated scope**, not that every platform or
  acceptance scenario has passed. Outstanding validation is listed separately.
- `[ ]` means work remains. Partial features have completed and open subtasks.
- **Superseded** means the original implementation-specific task no longer applies;
  it is not counted as an implemented feature.
- `[S]`, `[M]`, `[L]` are rough sizes; `[plan]`, `[deferred]`, and `[blocked]` explain
  work that needs design or another prerequisite.

Keep this file in sync with feature changes. Retain checked entries so completed
work can be distinguished from missing features. See [architecture](architecture.md),
[migration](egui-migration.md), and [decisions](decisions.md) for context.

## Contents

- [Implemented](#implemented)
- [Remaining features](#remaining-features)
- [Validation and hardening still open](#validation-and-hardening-still-open)
- [Deferred design and performance work](#deferred-design-and-performance-work)
- [Superseded Iced tasks](#superseded-iced-tasks)

## Implemented

### Authentication, storage and authorization

- [x] **Password login and stored-account unlock.** Real server login/session
  creation replaces the old synthetic-only login stub. TOTP and email 2FA are
  implemented; other challenges remain open below.
  Sources: [login service](../crates/desktop/src/services/accounts/login.rs),
  [account flow](../crates/desktop/src/core/account.rs).
- [x] **Protected local credential persistence.** AEAD-encrypted objects with
  OS credential-store wrapping keys, private Unix storage, pending-login recovery,
  orphan cleanup and durable local logout. Broader platform validation remains open.
- [x] **Scoped protected actions.** Account/session/revision/action-bound,
  single-use authorization for protected reads, copies, edits, saves, lifecycle
  changes and exports; stale asynchronous results are rejected.
- [x] **Supported policy enforcement.** Generator, item-type, personal-ownership,
  URI-default and login master-password rules from the pinned integration.
  Selective display for restricted fields remains open.
- [x] **Optional OS credential-store unlock.** Startup unlock for the selected
  enrolled account, explicit Unlock after subsequent locks, and master-password
  confirmation for enrollment. On Windows, vault unlock requires a fresh Windows
  Hello prompt for the enrolled account.
- [x] **Classified credential-store diagnostics and transient read recovery.**
  Allowlisted causes without logging secret payloads; bounded fresh encrypted
  session retries for the reproduced session-decode/handshake failures. The
  general redaction and platform audits remain open. KDE sessions can activate
  the installed KWallet through D-Bus when no Secret Service provider is already
  running or registered for activation; normal wallet prompts remain required.

### Synchronization and vault operations

- [x] **Real account-scoped synchronization.** Full encrypted snapshots, manual
  synchronization, WebSocket notifications and focus/reconnect revision checks.
  The former no-op `ClientManager::sync` task is complete; sync is not blocked on
  adding an SDK entry point. See [login/sync requirements](login-sync-requirements.md).
- [x] **Server item creation and existing-item updates.** Server-ID reconciliation,
  encrypted local drafts, automatic upload after Save, revision conflict handling,
  durable per-item outcomes and read-after-write reconciliation.
- [x] **Trash and restore.** Online lifecycle requests with fresh permissions,
  durable intent and recovery for uncertain outcomes. Permanent deletion remains open.
- [x] **Archive and unarchive.** Online lifecycle changes with outcome confirmation.
- [x] **Folder create, rename and delete.** Account-scoped encrypted requests,
  retained entries/drafts and read-after-write reconciliation.
- [x] **Personal-to-organization moves and collection assignments.** Separate
  online flow with re-encryption, explicit ownership-transfer confirmation,
  fresh permissions and durable outcome recovery. Moves between organizations
  and broader administration remain open.
- [x] **File attachments.** SDK encryption and bounded upload/download/delete
  through trusted account endpoints. Resumable/offline transfers remain open.
- [x] **Duplicate analysis and merge.** Compare saved URL matching rules; merge
  two or more selected logins into a chosen primary, preserving differing fields.
  Transfer single-source TOTP/passkeys; block multiple source entries containing
  either. Trash secondaries only after primary-save confirmation.
- [x] **Bulk selection and actions.** Select all in the current filtered list,
  including offscreen rows; Clear selection; selected trash/archive and URL-rule
  changes, with confirmation and per-entry authorization/revision checks.
- [x] **Bulk URL matching updates.** Optional domain/subdomain scope, Base-domain-only
  filtering and explicit matching modes or Default. Prepare encrypted drafts,
  upload in one synchronization pass, reuse expiring credentials/transport during
  that pass and surface the original failure on pause. Content requests remain
  per item; this is not an atomic server transaction.
- [x] **Default URL matching setting.** Local preference for implicit rules, with
  organization defaults taking precedence. Explicit rules stay unchanged.
- [x] **Persistent list sorting and match-aware URL display.** Name, username,
  last changed and displayed URL sorting; URL text reflects the effective saved
  matching rule. The sort picker also offers independent raw-URI and registrable
  base-domain modes, with case-insensitive locale-aware numeric collation. See [sorting requirements](vault-sorting-requirements.md).
- [x] **Precomputed main-vault search keys.** Lowercase name/subtitle/URI keys are
  built on load and reused during filtering. This does not cover Magnify's own
  search loop. Sources: [cache loading](../crates/desktop/src/core/account.rs),
  [filtering](../crates/desktop/src/core/vault.rs).

### Desktop and integrations

- [x] **Production egui migration.** Native panels/dialogs, virtualized vault
  table, system typography, theme/appearance updates, stable list selection and
  plaintext UI cleanup on lock.
- [x] **Website icons for server accounts.** Account TLS/mTLS transport, encrypted
  persistent and memory caches, bounded SVG/image decoding, visible-row retries,
  status and manual retry. Existing saved opt-outs are preserved. Adoption of a
  separate advertised/cloud icon origin remains deferred pending explicit permission.
- [x] **Embedded sort/navigation symbols.** SVG arrows and sidebar/group controls
  no longer depend on a system font containing those Unicode glyphs. Embedded SVG
  icons also identify each item type, with theme/selection tint and tooltips.
- [x] **Edit-menu dispatch and text-input context menus.** Undo/Redo/Cut/Copy/Paste/
  Select all target the focused input. Clipboard output retains ownership/expiry
  and protected-item authorization; delayed OS paste replies are tied to the
  originating widget, viewport and presentation epoch. Vault and secret editors
  retain no undo history; masked values cannot be copied/cut through these menus.
- [x] **Graphical per-type item-list icons.** Embedded SVGs replace type letters,
  including login fallback icons, without requiring installed icon fonts.
- [x] **Locale collation and distinct raw-URI/base-domain sorting.** Persistent
  sort picker, locale-aware case-insensitive numeric text ordering, stable ties
  and missing values last in either direction. Language changes re-sort the list.
- [x] **Linux XDG autostart.** Runtime Settings toggle, external entry-state
  detection, executable quoting and startup locking against session-restore races.
  Windows/macOS autostart remains open.
- [x] **Tray lifecycle and single-instance wake.** Linux symbolic icon and native
  surface destruction/recreation for hide/restore, retaining Core rather than an
  invisible helper window. The broader desktop matrix remains open.
- [x] **Browser native-messaging integration.** Linux and Windows registration,
  account-bound approvals/pairing and key release. The extension's biometric-unlock setting
  currently invokes desktop approval, not fresh OS biometric verification.
  See [browser integration](browser-integration.md).
- [x] **Browser approval and collection-dialog GLX workarounds.** These dialogs
  render inside the existing window. Reliable foreground approval attention and
  other native auxiliary-window lifecycle issues remain open.
- [x] **Unix SSH agent and Git signing.** Active unlocked account, fixed socket,
  verified host/session binding, approvals and revocation; Git-namespaced SSHSIG
  signing is implemented. Windows support and protected-key reprompt remain open.
  See [SSH requirements](ssh-agent-requirements.md).
- [x] **Native mTLS foundation.** Account-bound profiles and endpoint isolation,
  PKCS#12 import/validation, protected key storage, expiry checks and offline
  replacement. Separate private-CA trust, environment proxy display, interactive
  memory-only Basic proxy authentication, CONNECT/WSS and account HTTP operations
  are wired. Remaining acceptance gates are listed below.
- [x] **Linux build packages.** Ubuntu 24.04 DEB and native Fedora/Nobara 44 x86-64
  RPM builds, with app/helper, launcher, icons, licenses, generated dependencies,
  checksums and build metadata. This is build evidence, not full runtime acceptance.
  See [packaging](../tools/packaging/README.md).

## Remaining features

### Authentication and account onboarding

- [ ] **Remaining login challenges** `[L]`: CAPTCHA/new-device verification,
  WebAuthn/FIDO2 2FA, YubiKey OTP, Duo and device approval, where supported by the
  configured server. Keep unsupported challenges explicit and fail closed.
  Passwordless vault login is outside the audited compatibility scope.
- [ ] **Registration** `[M]`: real account creation UI and server flow.
- [ ] **Master-password hint request** `[S]`: login action with a server request
  and sanitized success/error feedback.
- [ ] **Vaultwarden OIDC SSO** `[L]`: server-enabled browser authorization with
  bound state/nonce, PKCE and callbacks; not a direct SAML flow.
- [ ] **PIN unlock** `[M]`: scoped wrapping and policy-aware enrollment/unlock.
- [ ] **OS verification beyond Windows desktop vault unlock** `[L / plan]`:
  Touch ID, Linux authentication, and OS verification for browser approvals.

### Vault, sharing and certificates

- [ ] **Import** `[L / integration missing]`: parsing, destination selection and
  guarded persistence/upload. The native Import menu remains disabled. SDK/parser
  availability needs reassessment before choosing an implementation; the old
  Iced import modal is not the current UI.
- [ ] **Exports from server accounts** `[M / integration missing]`: the current
  request dispatcher explicitly blocks export for remote accounts, including
  personal vaults. Local/demo personal-vault export code exists; it does not
  complete server-backed export support.
- [ ] **Organization-vault export** `[blocked: pinned integration]`: the current
  organization adapter explicitly returns an unsupported error. Do not infer the
  status of newer upstream SDK versions from this pinned adapter.
- [ ] **Real server-backed Send** `[L]`: text/file publication, metadata, access
  links, repository/sync integration and deletion. Local/demo scaffolding is not
  a completed server feature.
- [ ] **Send file picker/encryption flow** `[M]` and **embedded generator picker**
  `[M]`: finish when real Send is enabled, adapting the former Iced design to egui.
- [ ] **Permanent item deletion/purge**, **broader organization/collection
  administration**, **moves between organizations**, and **complete key migrations**
  `[L]`: retain revision, permission and recovery requirements.
- [ ] **Recover inaccessible/deleted-source drafts into new items** `[M]`.
- [ ] **Resumable/offline attachment transfers** `[L]`; current transfers are bounded
  in-memory operations with durable outcome handling.
- [ ] **Certificate items and optional Vault PKI renewal** `[future / L]`: locally
  parsed PFX/P12 identity/expiry information, warnings, manual renewal, then optional
  automation for client/mTLS certificates. Start with the Community-compatible
  PKI signing API; HashiCorp's EST implementation requires Enterprise.
  See [certificate proposal](mtls-requirements.md#future-idea-certificate-vault-items-and-vault-pki-renewal).

### Desktop, editing and launcher

- [ ] **Reliable browser approval foreground attention** `[M]`: surface requests
  when Chrome covers the vault, while retaining the stable modal and scoped approval.
- [ ] **Remaining native auxiliary-window lifecycle/GLX failures** `[M]`: the
  browser/collection workarounds do not cover every immediate native viewport.
- [ ] **Magnify enable/disable and configurable global hotkey** `[M]`: registration
  is still fixed; include safe re-registration and shortcut-label updates.
- [ ] **Magnify action choices, shortcuts and failure notifications** `[M]`: the
  egui launcher currently offers open/username/password actions. The former Iced
  footer's precise “More” layout and shortcut parity must be redesigned for this UI.
- [ ] **Magnify recent/favorite ranking and multi-account search** `[M]`.
- [ ] **Magnify cursor-monitor positioning** `[M]`: finish Linux positioning and
  verify the egui surface actually uses the platform lookup helpers. Helper code
  alone does not complete the runtime feature; Wayland needs a supported approach.
- [ ] **Autotype engine and launcher handoff** `[L / plan]`.
- [ ] **Windows/macOS autostart** `[M]`. Linux is complete.
  [Windows 11 design](windows-autostart-design.md).
- [ ] **Always show dock on macOS** `[S]`.
- [ ] **Branded screenshot-protection decoy** `[M / deferred]`: native protection
  is wired on Windows/macOS; Linux capture exclusion is unsupported. The proposed
  extra decoy window is not implemented. Reassess the design against current
  window-lifecycle issues before adding surfaces.

## Validation and hardening still open

- [ ] **Editing/icon/sorting UI acceptance**: exercise native menu clicks, context
  menus, keyboard shortcuts, delayed paste with closed dialogs/lock/account switch,
  protected-copy reprompt, item icons in both themes, locale changes and restored
  sort choices on the supported desktops. No separate test profile was built.


- [ ] **Production storage/platform durability** `[M / L]`: Windows ACLs,
  Windows/macOS key stores, crash durability and actual platform behavior. Do not
  equate completed Unix storage code or successful package builds with these gates.
- [ ] **Selective display under restricted permissions** `[M]`: protected actions
  are gated, but full details currently fail closed for `view_password=false`.
- [ ] **General secret-safe diagnostics audit** `[M]`: classified errors and favicon
  redaction are implemented; broader audit remains open.
- [ ] **Native mTLS acceptance matrix** `[L]`: remaining platform/proxy/WSS,
  endpoint isolation, expiry/replacement and crash-recovery gates in
  [mTLS requirements](mtls-requirements.md). Keep ordinary cached-vault recovery.
- [ ] **Linux tray/Wayland desktop matrix** `[S / M]`: GNOME/AppIndicator, KDE and
  sway/waybar, focus, hide/restore and multi-monitor behavior. Webtop observations
  and individual checks are not coverage of every desktop.
- [ ] **Biometric hardware acceptance** `[L]`: required before claiming actual
  biometric verification, not a substitute for implementing it.
- [ ] **SSH platform completion** `[M]`: Windows named pipes, protected-item
  master-password reprompt and broader macOS validation. Arbitrary signing remains
  unsupported; Git signing is already implemented.
- [ ] **Targeted server-session revocation** `[blocked: audited server API]`: the
  previous Vaultwarden audit did not provide a suitable per-session revoke API.
  Recheck compatibility before implementation; do not substitute a global security-
  stamp reset. Offline-safe local logout is complete.

## Deferred design and performance work

- [ ] **Form validation surface** `[M / deferred]`: richer per-field errors as
  forms grow; retain current backend validation and secret-safe errors.
- [ ] **Shared immutable vault rows / index-based projections** `[M / blocked: bench]`:
  benchmark before replacing `Vec<Arc<CipherListView>>`. Main-list lowercase search
  caching is already implemented and should not remain part of this open task.
- [ ] **Shared list state and vault/Send handler deduplication** `[L / deferred]`:
  revisit after real Send/another list screen exposes a concrete reusable pattern.
  The former Iced type names and event recipes are obsolete.
- [ ] **Current notification API review** `[plan]`: assess actionable/sticky notices,
  severity and title/body needs against `Core::Notice`/`notify`; the former Iced
  `Toast`/`Outcome` implementation is not present.
- [ ] **Desktop-native biometric integration study** `[plan]`: API, platform,
  allocator/dependency and licensing investigation for a concrete biometric design.
  The Unix SSH agent no longer depends on completing this study. Check the actual
  pinned upstream code when starting; old platform-module descriptions may be stale.
- [ ] **Theme/platform coverage** `[M]`: validate appearance updates across supported
  desktops. The current `system-theme`/portal service is real; swapping it for an
  Iced subscription is not a current task.

## Superseded Iced tasks

These are retired implementation recipes, not unchecked work for the production
frontend and not claims that an equivalent user-facing feature was completed.
See checkpoint `0945673` and Git history for the original context.

| Former task | Current disposition |
| --- | --- |
| Refactor `LoginView` / `AuthPage` fields | Those Iced types were removed. Reassess egui/Core state only when needed. |
| Encapsulate `MagnifyView` | The old view type was removed; launcher feature gaps are listed above. |
| `UpdateCtx` sidebar-filter leak | The Iced `UpdateCtx` architecture no longer exists. |
| Bootstrap-to-BWI font migration/codepoint generation | The parallel production icon-font design was removed; use embedded graphics and finish per-type icons. |
| Replace `system_theme` with `iced::system::theme_changes()` | Iced is no longer a production dependency; the current appearance service is retained. |
| Drop `ShellScope` after an Iced `Stack` fix | The workaround and affected production widget stack were removed. |
| Wait for Iced-native virtualization | The egui vault table is already virtualized; there is no need to wait on Iced. |
| Patch Iced's minimum scrollbar thumb | The specific Iced widget is no longer used; assess egui scrollbar usability on its own evidence. |
| Wait for Iced-native tray support | A standalone tray service is already integrated; platform validation remains open. |
| Iced `cargo-hot` / `subsecond` experiment | Historical development experiment; no production feature commitment. |
| Iced SVG logo antialiasing workaround | The old renderer-specific recipe is retired; production uses an outlined SVG wordmark. |
