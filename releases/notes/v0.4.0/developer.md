## For developers and auditors (Developer Track)

**Build.** Rust, static binaries for Windows x86_64 and Linux x86_64 musl, built in CI from `vendor/` only
(`--offline --locked`) after the tests pass on Windows and Linux for the tagged commit.

**Changes.**
- `recycle` / `copy` / `move`: `*`, `?` and `**` are expanded; a path that exists as written wins. A pattern with no
  match exits 3 with "matched nothing, nothing touched". Empty folders, `copy` and `move` of folders are unchanged.
- `recycle` of a folder holding files exits 3 without `--whole-folder`. Recycling the caller's own working folder is
  refused before acting. Windows errors 32 and 33 are explained.
- `find`: an exact file or empty folder path is returned as a match.

**Doors.** No network code was added. `gorilla-size` still has no permanent delete.

**Verify the download.** `SHA256SUMS` is attached; compare it with `gorilla-size hash <file>`.

**Tests.** `tests/v04_patterns.rs` is new; run on Windows and Linux CI.

**License.** AGPL-3.0-or-later.
