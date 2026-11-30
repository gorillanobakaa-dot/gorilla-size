## For everyone (Layman Track)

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

