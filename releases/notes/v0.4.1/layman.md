# gorilla-size 0.4.1 — Recycling big folders is fast now

**Date:** 2026-12-13
**Previous version:** 0.4.0

---

## Why this release exists

Sending a big folder to the Recycle Bin took far too long. Before moving anything, the program looked at every file four times, one file at a time, and looked through the whole Recycle Bin again for every item. On 1.55 million files, measuring alone took about 6 minutes, and recycling took far longer. This version looks once, using all processor cores at the same time.

## What you will notice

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

## Deliberately not done

- **Reading the drive's file table directly (the fastest possible scan)** — It needs administrator rights. Recycling must work without them.
- **A permanent delete** — gorilla-size never deletes permanently. Everything stays restorable from the Recycle Bin.

## Privacy and security

No change. The program has no network code, sends nothing anywhere, and still has no permanent delete.

## How to install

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

## If something goes wrong

**The program refuses to recycle a folder and names a path that is too long.**
Windows could not restore that file from the Recycle Bin later, so the program will not send it there.
What to do: Recycle the folders inside it one by one, or shorten the folder names.
Status: by design

## Common questions

**Q: Is it less safe now that it is faster?**
A: No. It measures in one pass instead of four, and every safety check runs as before.

**Q: Does it need administrator rights?**
A: No.

## Bottom line

This release makes recycling big folders fast. It measures each folder once, on all processor cores, instead of four times on one. It measures the Recycle Bin once instead of once per item. On a real 1.55 million file cleanup, planning went from about 6 minutes to 14 seconds, and recycling 52 folders took 9 seconds. Nothing about safety changed: no permanent delete, the same refusals, the same checks.

## Claim sources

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