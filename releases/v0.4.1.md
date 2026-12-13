# gorilla-size 0.4.1

## What this is

A small program that shows what fills a folder or drive, biggest first, with a companion that empties the Recycle Bin only after you say yes.

## Should you download it

Yes, if you recycle big folders with it. Nothing else changed.

## Why it matters

Sending a folder with a million files to the Recycle Bin now takes seconds instead of many minutes.

---
# In plain language: everything in this release

This is the complete explanation, not a summary of one. Nothing below is behind a link.

<!-- plain-language track: in full, on this page -->

### Why this release exists

Sending a big folder to the Recycle Bin took far too long. Before moving anything, the program looked at every file four times, one file at a time, and looked through the whole Recycle Bin again for every item. On 1.55 million files, measuring alone took about 6 minutes, and recycling took far longer. This version looks once, using all processor cores at the same time.

### What you will notice

**Measuring a folder before recycling**
- Before: Measuring 1.55 million files took about 6 minutes, using one processor core.
- After:  The same measurement takes 14 seconds, using all processor cores.
- Affects: everyone

**Recycling many folders in one go**
- Before: Each new item was slower, because the program measured the whole Recycle Bin again for every item.
- After:  Recycling 52 folders (42 GB) took 9 seconds. The Recycle Bin is measured once.
- Affects: everyone

**Safety checks**
- Before: The program refused when Windows would destroy a file instead of keeping it in the Recycle Bin.
- After:  Unchanged: the same refusals, and the same check of the Recycle Bin's records after each item.
- Affects: everyone

### Deliberately not done

- **Reading the drive's file table directly (the fastest possible scan)** — It needs administrator rights. Recycling must work without them.
- **A permanent delete** — gorilla-size never deletes permanently. Everything stays restorable from the Recycle Bin.

### Privacy and security

No change. The program has no network code, sends nothing anywhere, and still has no permanent delete.

### How to install

**Before you start:**
- A Windows x86_64 or Linux x86_64 computer
- A terminal (PowerShell on Windows)

**Step 1:** Download the file for your computer from the assets below: gorilla-size-windows-x86_64.exe or gorilla-size-linux-x86_64.
✓ The file is in your Downloads folder.

**Step 2:** Put it in a folder of your choice and check it starts.
```
gorilla-size --version
```
✓ It prints gorilla-size 0.4.1.

**Step 3:** Point it at a folder to see what takes the room.
```
gorilla-size C:\Users\you\Documents
```
✓ A list, biggest first.

**To go back:** Download gorilla-size 0.4.0 from its release page and put it in place of the new file.

### If something goes wrong

**The program refuses to recycle a folder and names a path that is too long.**
Windows could not restore that file from the Recycle Bin later, so the program will not send it there.
What to do: Recycle the folders inside it one by one, or shorten the folder names.
Status: by design

### Common questions

**Q: Is it less safe now that it is faster?**
A: No. It measures in one pass instead of four, and every safety check runs as before.

**Q: Does it need administrator rights?**
A: No.

### Bottom line

This release makes recycling big folders fast. It measures each folder once, on all processor cores, instead of four times on one. It measures the Recycle Bin once instead of once per item. On a real 1.55 million file cleanup, planning went from about 6 minutes to 14 seconds, and recycling 52 folders took 9 seconds. Nothing about safety changed: no permanent delete, the same refusals, the same checks.

### Claim sources

| Claim | Basis | Evidence |
|-------|-------|----------|
| Measuring 1.55 million files took 14 seconds, about 6 minutes before | 📄 stated in input | Measuring 1.55 million files: 14 s (was about 6 min) |
| Recycling 52 folders / 42 GB took 9 seconds | 📄 stated in input | recycling 52 folders / 42 GB: 9 s |
| Safety checks unchanged | 📄 stated in input | All safety checks unchanged. |


---
**How to verify this document:**
`📄 stated in input` — the model's phrasing of something your source text said.
Find the matching line in the original to verify.
`🤖 model inference` — the model's own judgment or synthesis. Treat as opinion,
not measurement. Re-run on the same input and check whether specific numbers
stay consistent between runs.

*Auto-generated plain-language release notes.*

---

# For developers: how it works, and how to check it

Written for someone who will audit, fork or change the code. It covers the same release as the plain-language part above; neither is a summary of the other.

<!-- developer track: in full, on this page -->

### Summary

Root cause: before acting, recycle walked each path four times serially (tally, long-path check, $I record size, verification), and walked the whole Recycle Bin folder once per item. Fix: actions::measure() walks a path once per run, listing each directory with fastdir (FindFirstFileExW large fetch on Windows; sizes come with the listing) and sub-directories in parallel with rayon. The result (files, bytes, longest path) is memoized in a process-wide map. The Recycle Bin is walked once and each item sent adds its tally (grow). Moved or recycled paths are forgotten (forget), so later questions walk again.

### Known alternatives considered

Not available in the source material.

### Architecture impact

New invariant: within one run, a path's size is measured at most once until it is moved or recycled. Links and reparse directories are counted as one entry and never entered (unchanged).

### Toolchain

```
Rust stable; cargo build --release --offline --locked (Windows x86_64 MSVC; Linux x86_64-unknown-linux-musl), from vendor/ only
```

### Resource deltas

Planning 1.55 M files / 41.7 GiB: ~6 min -> 14 s. Applying 52 items: 9 s. Binary size: N/A (not measured).

### Code changes

| File | Change | Old Behavior | New Behavior |
|------|--------|--------------|--------------|
| `src/actions.rs` | modified | tally(), bin::longest_path and the $I size each walked the tree serially | all read measure(p): one memoized walk using fastdir::list and rayon par_iter |
| `src/actions.rs` | added | none | forget(p) drops memo entries under p; grow(dir, tally) adds a sent item to the bin's tally |

### Subsystem changes

**STORAGE:** Recycle (bin::send) and move (mv) use the memoized walk; mv forgets source and target before its verification tally.

### Test coverage

- **Added:** actions::measure_tests: counts, longest path, memoization, forgetting after a move
- **Removed:** none
- **Notes:** Run on Windows and Linux CI for the tagged commit.

### Security posture

No changes: no network code, no new permissions, no permanent delete.

### Deployment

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

### Known issues

**[low]** recycle refuses with a path longer than 259 characters
- Cause: Explorer cannot restore such a path from the bin
- Remedy: recycle the children level by level

### Claim sources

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
