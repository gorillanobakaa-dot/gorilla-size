# recycle/move: one memoized parallel walk per path, Recycle Bin measured once per run

**Version:** 0.4.1
**Date:** 2026-12-13

---

## Summary

Root cause: before acting, recycle walked each path four times serially (tally, long-path check, $I record size, verification), and walked the whole Recycle Bin folder once per item. Fix: actions::measure() walks a path once per run, listing each directory with fastdir (FindFirstFileExW large fetch on Windows; sizes come with the listing) and sub-directories in parallel with rayon. The result (files, bytes, longest path) is memoized in a process-wide map. The Recycle Bin is walked once and each item sent adds its tally (grow). Moved or recycled paths are forgotten (forget), so later questions walk again.

## Known alternatives considered

Not available in the source material.

## Architecture impact

New invariant: within one run, a path's size is measured at most once until it is moved or recycled. Links and reparse directories are counted as one entry and never entered (unchanged).

## Toolchain

```
Rust stable; cargo build --release --offline --locked (Windows x86_64 MSVC; Linux x86_64-unknown-linux-musl), from vendor/ only
```

## Resource deltas

Planning 1.55 M files / 41.7 GiB: ~6 min -> 14 s. Applying 52 items: 9 s. Binary size: N/A (not measured).

## Code changes

| File | Change | Old Behavior | New Behavior |
|------|--------|--------------|--------------|
| `src/actions.rs` | modified | tally(), bin::longest_path and the $I size each walked the tree serially | all read measure(p): one memoized walk using fastdir::list and rayon par_iter |
| `src/actions.rs` | added | none | forget(p) drops memo entries under p; grow(dir, tally) adds a sent item to the bin's tally |

## Subsystem changes

**STORAGE:** Recycle (bin::send) and move (mv) use the memoized walk; mv forgets source and target before its verification tally.

## Test coverage

- **Added:** actions::measure_tests: counts, longest path, memoization, forgetting after a move
- **Removed:** none
- **Notes:** Run on Windows and Linux CI for the tagged commit.

## Security posture

No changes: no network code, no new permissions, no permanent delete.

## Deployment

**Prerequisites:**
- Windows x86_64 or Linux x86_64

```bash
# fetch
curl -LO https://github.com/gorillanobakaa-dot/gorilla-size/releases/download/v0.4.1/gorilla-size-linux-x86_64
# Expected: the binary downloaded
# verify
curl -LO https://github.com/gorillanobakaa-dot/gorilla-size/releases/download/v0.4.1/SHA256SUMS && sha256sum -c --ignore-missing SHA256SUMS
# Expected: gorilla-size-linux-x86_64: OK
# install
chmod +x gorilla-size-linux-x86_64 && mv gorilla-size-linux-x86_64 ~/.local/bin/gorilla-size
# Expected: no output
# verify_active
gorilla-size --version
# Expected: gorilla-size 0.4.1
```

**Rollback:**
  1. Put the v0.4.0 binary back
     `curl -LO https://github.com/gorillanobakaa-dot/gorilla-size/releases/download/v0.4.0/gorilla-size-linux-x86_64`

## Known issues

**[low]** recycle refuses with a path longer than 259 characters
- Cause: Explorer cannot restore such a path from the bin
- Remedy: recycle the children level by level

## Claim sources

| Claim | Basis | Evidence |
|-------|-------|----------|
| one parallel walk per path per run | 📄 stated in input | one parallel walk per path per run (fastdir listing + rayon on all cores) instead of four serial walks |
| Recycle Bin measured once per run | 📄 stated in input | the Recycle Bin is measured once per run and each item adds its size |
| 14 s vs about 6 min; 9 s for 52 folders | 📄 stated in input | Measuring 1.55 million files: 14 s (was about 6 min); recycling 52 folders / 42 GB: 9 s |


---
**How to verify this document:**
`📄 stated in input` — the model's phrasing of something your source text said.
Find the matching line in the original to verify.
`🤖 model inference` — the model's own judgment or synthesis. Treat as opinion,
not measurement. Re-run on the same input and check whether specific numbers
stay consistent between runs.

*Auto-generated DITA-structured technical release notes.*