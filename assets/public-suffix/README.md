# Windows public suffix rule data

`rules-2.1.249.txt.gz` contains the Public Suffix List snapshot from
[`psl` 2.1.249](https://crates.io/crates/psl/2.1.249), sorted for lookup. The
generated file retains wildcard rules, exceptions and private suffixes, and
adds the ASCII forms used by the URL parser for internationalized names.
Rows prefixed with `+` preserve the reference matcher's precedence for named
branches beneath a wildcard.

The upstream `data/rules.txt` SHA-256 is
`961c657f39a80c7c3efdb7c4dccb44412ce7e24fe409fd474d28c26fafcf967b`.
The list is from [publicsuffix.org](https://publicsuffix.org/) under MPL 2.0.
The source snapshot is also available through the linked crate. See the
included license notices.

To update the table, update the pinned `psl` version for the other platforms,
then regenerate from that crate's `data/rules.txt` with Python and `idna`:

```sh
python3 tools/windows-dev/generate-public-suffix.py /path/to/psl/data/rules.txt assets/public-suffix/rules-2.1.249.txt.gz
```

Update the snapshot filename, the Rust include path, and the source hash above.
Compare registrable-domain lookups against the updated `psl` crate before release.
