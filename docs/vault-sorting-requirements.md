# Native vault sorting requirements from iOS

Status: locale-aware header sorting implemented, 2026-12-21.
Cross-platform acceptance remains open. Sorting must not
change the [mTLS credential destination rules](mtls-requirements.md).

## iOS reference

Use branch `codex/ios-login-sort-options` at
[commit 3e5e9e6](https://github.com/Der-Jan/bitwarden-ios/commit/3e5e9e6afb7b447848153673ca9e56559274db1f).
It adds persistent sorting to detailed vault lists to compare multiple imported
logins for the same service. It is separate from the mTLS branch, and was ahead
of `main` at review time.

The behavior is defined in
[VaultListSortOrder](https://github.com/Der-Jan/bitwarden-ios/blob/3e5e9e6afb7b447848153673ca9e56559274db1f/BitwardenShared/UI/Vault/Vault/VaultList/VaultListSortOrder.swift),
its [tests](https://github.com/Der-Jan/bitwarden-ios/blob/3e5e9e6afb7b447848153673ca9e56559274db1f/BitwardenShared/UI/Vault/Vault/VaultList/VaultListSortOrderTests.swift),
and [AppSettingsStore](https://github.com/Der-Jan/bitwarden-ios/blob/3e5e9e6afb7b447848153673ca9e56559274db1f/BitwardenShared/Core/Platform/Services/Stores/AppSettingsStore.swift).

## Implemented desktop columns

The Name, Username, Last changed and URL headers select sorting and toggle ascending /
descending on another click. A newly selected date column starts newest first; the
others start ascending. The active column shows its direction. The application saves
column and direction in `settings.json` and restores them after restart. Unknown enum
values fall back to Name / ascending without discarding other preferences.

The URL header menu offers displayed Base URL, full saved URL and registrable
base domain. The active URL mode and direction appear in the header. ICU uses the selected application language,
case-insensitive comparisons and numeric runs, without installed OS locale data.
Changing language re-sorts immediately. Raw URL uses the first nonempty saved URI
in full; Base domain independently derives its registrable domain using the public
suffix list, with local-host/IP fallback. Displayed Base URL remains match-aware.
Missing values sort last in both directions. Ties compare name ascending and then
stable cipher ID, including when the primary order descends.

The list prepares transient name/URL keys when loading account data, retains filters
and search, reselects the same cipher by ID, and resets vertical scroll after reorder.
Lock/logout removes these keys with the account's item cache. Sorting never fetches
websites, DNS records, or full password-bearing cipher details. Magnify is unchanged.

## Required native behavior

| Mode | Ordering |
| --- | --- |
| Name | Natural, case-insensitive localized name ordering; initial default |
| URL | First nonempty login URI in lexical/natural localized order, retaining its full value; missing URI last |
| Base domain | Registrable domain ascending, ignoring scheme/subdomain; missing or invalid domain last |
| Last updated | Server revision date descending, most recently modified first |

For ties, compare name and then stable cipher ID. Base domains use a maintained
public suffix implementation, including multipart suffixes such as `co.uk`;
never take just the last two labels. Match the iOS helper's host fallback for
bare hosts, localhost, IPv4 and IPv6, with explicit test vectors. URL mode uses
the raw first nonempty URI; it does not silently adopt base-domain normalization.

Persist the selected mode as an application-level enum, matching the iOS setting
scope, with unknown values falling back to Name. Store only the enum in ordinary
settings. Sorting keys derived from decrypted names/URLs remain transient account
data and are purged on lock/logout. Do not resolve DNS or contact sites to sort.

Place a sort picker on detailed cipher lists. Sort only cipher rows within each
section; preserve section order, headers, group/navigation rows and verification
code rows. Retain filters/search; recompute after sync without resetting the
chosen mode. Preserve selection by cipher ID, not the previous row index, so
copy/edit cannot act on a different login after reorder. Reconcile virtualization
and scroll state when the visible order changes. Magnify ranking remains a
separate feature unless explicitly brought into scope.

## Implementation and acceptance

Add a pure comparator/key builder in the search/vault domain service, persist the
enum through settings, and apply it to the filtered list in
`services/vault_sort.rs` and `core/vault.rs`. Avoid repeated URL parsing inside every comparator
call; compute transient per-account keys when the snapshot changes. Current
SDK list projections must be checked for URI/revision availability before choosing
the projection or fetching additional data. Never require full password-bearing
decryption just to sort if a safe list projection provides these fields.

Port the iOS fixtures for natural names (`account 2`, `Account 10`), equal-key ID
ties, same base domain with different subdomains, multipart suffixes, bare hosts,
ports, IPs, malformed and empty URIs, first nonempty URI and descending dates.
Add Unicode/IDNA, locale and unknown-setting cases on Rust. Assert section/group
positions, selection after reorder, preference after restart and refresh, and
clearing derived keys on lock. Exact locale collation across operating systems
may differ; deterministic ties and domain extraction must remain consistent.

## Merge selected duplicate logins

In Duplicates, check two or more login rows and choose **Merge selected…**.
The review dialog selects one primary (the first checked by default). Its ID,
username, password and URI rules remain in place. Alternate usernames (including
email-style logins), passwords, names, notes, URI rules and password history are
retained as custom fields; passwords, notes and password history use hidden
fields. Existing custom field types/values are retained; colliding names get a
source-ID suffix instead of overwriting a field. Equal preserved values are not
added repeatedly. Primary ownership, placement and attachments remain unchanged.

TOTP and passkeys stay usable in the normal login schema. If exactly one selected
entry contains TOTP, or exactly one contains passkeys, that value/list is carried
to the primary. Two or more source entries containing either kind block merging,
even if the values happen to match. Multiple passkeys already belonging to the
single source entry stay together. The strongest master-password reprompt among
the selected entries is retained. Each protected read, primary write and secondary
trash operation still uses its own existing scoped authorization.

Only complete active editable logins in the same vault are accepted. Secondary
attachments and linked custom fields currently block merging; files need a
separate transfer, and linked fields must first be converted to explicit values.
Selected entries with pending local edits must synchronize first.

The primary is saved before any trash operation. For server accounts its upload
must be confirmed before cleanup begins. Secondary entries are then moved to
Trash individually, with fresh permissions and revision checks for both the
primary and the secondary. Save/upload/conflict failures keep the secondaries;
unconfirmed trash operations stop cleanup rather than replaying writes. A later
failure or cancellation may leave some secondaries already in Trash and the
others active. No permanent delete is performed. Canceling the dialog, locking or switching
accounts cancels the transient merge workflow; restart does not silently resume
trashing. Existing encrypted drafts and lifecycle-intent recovery remain in use.

## Match-aware URL column and selected duplicate deletion (2026-11-13)

The URL column and its sorting key now use the first nonempty displayable URI's
saved matching rule, falling back to the account policy default and then Base
domain. Base domain shows the registrable domain (using the public suffix list,
with host fallback for local names/IPs), without subdomains, scheme or port.
Host shows the full hostname and non-default port. Starts with and Exact retain
the saved prefix/URL, including paths and queries, but strip URL credentials.
Regular expression displays the saved expression; Never displays “Never”.
The account caches these display values and sorts by them rather than parsing
URLs while drawing rows. Multiple URIs retain their saved ordering.

Duplicates now offers **Delete selected…** beside **Merge selected…**, enabled
for one or more checked entries. Confirmation explicitly states that all checked
entries will move to Trash, including a selected primary. Each entry uses its
normal Delete permission, master-password reprompt, and revision checks. Server
requests run sequentially and require a confirmed outcome before continuing.
The batch stops on changed data, denied access, failure or uncertain outcome;
previously trashed entries remain recoverable. Cancel/lock/account switch stops
remaining work; a request already sent may complete. No permanent deletion or
automatic resume is performed.

## Bulk archive, matching changes, selection and local default (2026-11-13)

Active and duplicate lists share checkboxes, **Select all**, **Clear selection**,
**Delete selected…**, **Archive selected…**, and **Change matching…**. Merge remains
available only in Duplicates. Select all uses the whole current filtered list,
including offscreen rows; changing the search or navigation clears selection.
Archive requires a server account and uses the normal revision-bound archive
flow. Both lifecycle actions run sequentially, retaining per-entry authorization
and stopping on denied permissions, changed revisions, or unconfirmed outcomes.

Change matching edits only the matching mode on existing login URLs. Its optional
domain scope includes that exact host and subdomains, with hostname boundaries;
it does not match unrelated suffixes. By default only currently effective Base
domain rules are changed, and Host is the proposed new mode. Default and all six
explicit modes are available. Selecting Regular expression interprets the saved
URL as the pattern and rejects invalid patterns; it does not synthesize a regex.
Entries without applicable rules are skipped before confirmation starts the batch.
The existing encrypted local draft/upload flow confirms each server write before
continuing. Cancel or lock stops remaining work; an in-flight change may finish.
Failed or uncertain writes leave the remaining entries unchanged and can retain
a local draft for normal synchronization recovery. No URLs, credentials or other
fields are rewritten by the batch.

Settings / Appearance includes **Default URL matching**. For URL rules without
an explicit mode, local display and duplicate analysis use the organization
policy default, then this app preference, then Base domain. Explicit rules are
unchanged. The preference is local to this app; other clients use their own
defaults. Use the bulk action to persist explicit matching rules across clients.
Changing this preference rebuilds URL display/sort keys and duplicate analysis.

## Bulk matching upload efficiency and wallet recovery (2026-11-13)

Matching updates now prepare all approved edits as encrypted local drafts, then
run one upload/reconciliation pass for the batch. Per-entry Write authorization
and revision checks remain in place. Vaultwarden's current cipher routes provide
bulk lifecycle/move actions, but general content edits still use individual
`PUT /ciphers/{id}` requests; these requests reuse authorization and transport
within an upload pass until credentials approach expiry. Session/profile
revocation and every item's conflict/permission checks are retained. This is not
an atomic server transaction. A partial failure leaves unconfirmed drafts for
normal reconciliation, without blindly replaying uncertain writes.

Webtop's KWallet Secret Service reproduced encrypted-session decode and DH
handshake failures against a temporary synthetic item, which was removed.
Credential reads retry at most twice with fresh encrypted sessions only for
these classified failures. Writes, deletes, invalid local keys and AEAD envelope
failures are not retried by this change; no plaintext transport fallback is used.
Bulk errors now retain the original synchronization error and stop the spinner.
