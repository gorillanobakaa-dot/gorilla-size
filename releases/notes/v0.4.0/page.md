# gorilla-size 0.4.0

## What this is

A small program that shows what fills a folder or drive, biggest first, with a companion that empties the Recycle Bin only after you say yes.

## Should you download it

Yes, if you recycle, copy or move files with it. Scripts that recycle a folder holding files now need `--whole-folder`.

## Why it matters

A folder with files in it is no longer recycled by accident.

---
# In plain language: everything in this release

This is the complete explanation, not a summary of one. Nothing below is behind a link.

<!-- plain-language track: in full, on this page -->

### For everyone (Layman Track)

**What it is.** One small program, one file, nothing to install. You point it at a folder (or a whole drive) and it
tells you, biggest first, what is inside and how much room each part takes. A second small program,
`gorilla-trash`, empties the Recycle Bin only after you say yes.

**What is new for you.**
- **Recycle, copy or move many files with one pattern.** `DIR\*.png` means the pictures directly in that folder,
  `DIR\**` means every file under it. Patterns pick files only, never folders, and every file touched is listed. A
  pattern that matches nothing stops the whole command and nothing is touched.
- **A folder with files in it is not recycled by accident.** `recycle` now refuses and names the files. Add
  `--whole-folder` if you really mean all of it.
- **Clearer words when Windows says a file is in use**, and a refusal to recycle the folder you are standing in.
- **Search finds an exact file or an empty folder** when you give its exact path.

**One thing to change if you use it from scripts.** Recycling a folder that holds files now needs `--whole-folder`.

**How to start.** Download the file for your computer below, put it in a folder, and run it in a terminal:
`gorilla-size C:\Users\you\Documents` (Windows) or `gorilla-size ~/Documents` (Linux). `gorilla-size --help` lists
everything.

---

# For developers: how it works, and how to check it

Written for someone who will audit, fork or change the code. It covers the same release as the plain-language part above; neither is a summary of the other.

<!-- developer track: in full, on this page -->

### For developers and auditors (Developer Track)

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
