//! copy, move, recycle, undo. Never a permanent delete (agreed 2026-10-16: emptying the bin is a person's click).
//!
//! Every action is verified at the moment it happens and written to a journal before the next one starts:
//!   copy     - every file's bytes compared with its source
//!   move     - same volume: renamed, then the target is there and the source is not; across volumes: verified copy,
//!              then the source is recycled (verified)
//!   recycle  - Windows: refused BEFORE acting when Windows would destroy instead of recycle (no bin on that drive,
//!              NukeOnDelete, bigger than the bin, paths over 259 characters); after acting, the item must be found
//!              in the bin's own records ($Recycle.Bin\<SID>\$I...). Linux: freedesktop trash, verified in it.
//!   undo     - a journal, backwards.
//! Born from 2026-10-16: a folder sent "to the Recycle Bin" with confirmations suppressed was destroyed instead, and
//! the check that said "recycled" only looked at whether the folder had left its place.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::content::same_bytes;

pub fn state_dir() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("gorilla")
}

pub fn stamp() -> String {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("{}-{:03}", t.as_secs(), t.subsec_millis())
}

pub struct Journal {
    pub path: PathBuf,
    f: fs::File,
}

impl Journal {
    pub fn open(op: &str) -> std::io::Result<Journal> {
        let d = state_dir().join("journal");
        fs::create_dir_all(&d)?;
        // milliseconds are not unique on a fast machine (2026-10-16, Linux CI: "File exists"): process id and a
        // counter, and an existing journal is never reused
        for k in 0..1000 {
            let path = d.join(format!("{}-{}-{k}-{op}.jsonl", stamp(), std::process::id()));
            match fs::OpenOptions::new().create_new(true).append(true).open(&path) {
                Ok(f) => return Ok(Journal { path, f }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "no free journal name"))
    }
    pub fn write(&mut self, v: &Value) -> std::io::Result<()> {
        writeln!(self.f, "{v}")?;
        self.f.sync_data()
    }
}

#[derive(Debug)]
pub struct Done {
    pub op: &'static str,
    pub from: String,
    pub to: String,
    pub ok: bool,
    pub why: String,
}

fn done(op: &'static str, from: &Path, to: &Path, ok: bool, why: impl Into<String>) -> Done {
    Done { op, from: from.display().to_string(), to: to.display().to_string(), ok, why: why.into() }
}

/// (files, bytes) under a path, links not followed
pub fn tally(p: &Path) -> (u64, u64) {
    let t = measure(p);
    (t.files, t.bytes)
}

/// What one walk of a path tells every caller in this run: files, bytes, and the longest path under it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tally {
    pub files: u64,
    pub bytes: u64,
    pub longest: usize,
}

type Memo = std::sync::Mutex<std::collections::HashMap<PathBuf, Tally>>;

fn memo() -> &'static Memo {
    static M: std::sync::OnceLock<Memo> = std::sync::OnceLock::new();
    M.get_or_init(Default::default)
}

/// One walk per path per run. 2026-12-13: recycling 1.44 million files walked the tree four times, one file at a
/// time (the whole-folder note, the size threshold, the long-path check, the $I record), and the Recycle Bin once
/// more per item: minutes before a single rename. Now every directory is listed once with fastdir (the size comes
/// with the listing), sub-directories in parallel; links and reparse folders are counted, never entered.
pub fn measure(p: &Path) -> Tally {
    if let Some(t) = memo().lock().unwrap().get(p) {
        return *t;
    }
    let t = match fs::symlink_metadata(p) {
        Err(_) => Tally::default(),
        Ok(md) if !md.is_dir() || md.file_type().is_symlink() || crate::os::is_reparse_dir(&md) => {
            Tally { files: 1, bytes: md.len(), longest: p.as_os_str().len() }
        }
        Ok(_) => walk_dir(p),
    };
    memo().lock().unwrap().insert(p.to_path_buf(), t);
    t
}

/// Forget the walks of a path and everything under it once it has moved: the next question walks again.
pub fn forget(p: &Path) {
    memo().lock().unwrap().retain(|k, _| !k.starts_with(p));
}

/// Add what was just put into a folder to its remembered walk (the Recycle Bin after each item), if it was walked.
fn grow(dir: &Path, by: Tally) {
    if let Some(t) = memo().lock().unwrap().get_mut(dir) {
        t.files += by.files;
        t.bytes += by.bytes;
    }
}

fn walk_dir(dir: &Path) -> Tally {
    use rayon::prelude::*;
    let mut t = Tally { files: 0, bytes: 0, longest: dir.as_os_str().len() };
    let entries = match crate::fastdir::list(dir) {
        Ok(e) => e,
        Err(_) => return t,
    };
    let mut subs = Vec::new();
    for e in entries {
        let path = dir.join(&e.name);
        match e.kind {
            crate::fastdir::EKind::Dir => subs.push(path),
            _ => {
                t.files += 1;
                t.bytes += e.len;
                t.longest = t.longest.max(path.as_os_str().len());
            }
        }
    }
    for s in subs.par_iter().map(|d| walk_dir(d)).collect::<Vec<_>>() {
        t.files += s.files;
        t.bytes += s.bytes;
        t.longest = t.longest.max(s.longest);
    }
    t
}

#[cfg(test)]
mod measure_tests {
    use super::*;

    #[test]
    fn one_walk_counts_files_bytes_and_the_longest_path_and_forgets_after_a_move() {
        let root = std::env::temp_dir().join(format!("gs-measure-{}", std::process::id()));
        let deep = root.join("a").join("bb").join("ccc");
        fs::create_dir_all(&deep).unwrap();
        fs::create_dir_all(root.join("empty")).unwrap();
        fs::write(root.join("one.txt"), b"12345").unwrap();
        fs::write(deep.join("two.bin"), vec![0u8; 1000]).unwrap();
        let t = measure(&root);
        assert_eq!((t.files, t.bytes), (2, 1005));
        assert_eq!(t.longest, deep.join("two.bin").as_os_str().len());
        assert_eq!(tally(&root), (2, 1005));
        // remembered: a file added now is not seen until the walk is forgotten
        fs::write(root.join("three.txt"), b"x").unwrap();
        assert_eq!(measure(&root).files, 2);
        forget(&root);
        assert_eq!(measure(&root), Tally { files: 3, bytes: 1006, longest: t.longest });
        grow(&root, Tally { files: 2, bytes: 10, longest: 0 });
        assert_eq!((measure(&root).files, measure(&root).bytes), (5, 1016));
        forget(&root);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(measure(&root), Tally::default());
    }
}

// ---------------------------------------------------------------------------------------------------------- copy

fn copy_tree(src: &Path, dst: &Path, out: &mut Vec<(PathBuf, PathBuf)>) -> Result<(), String> {
    let md = fs::symlink_metadata(src).map_err(|e| format!("{}: {e}", src.display()))?;
    if md.file_type().is_symlink() || crate::os::is_reparse_dir(&md) {
        return Err(format!("{}: a link; not copied (copy its target instead)", src.display()));
    }
    if md.is_dir() {
        fs::create_dir_all(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
        let rd = fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))?;
        for e in rd {
            let e = e.map_err(|e| e.to_string())?;
            copy_tree(&e.path(), &dst.join(e.file_name()), out)?;
        }
    } else {
        fs::copy(src, dst).map_err(|e| format!("{} -> {}: {e}", src.display(), dst.display()))?;
        out.push((src.to_path_buf(), dst.to_path_buf()));
    }
    Ok(())
}

/// Copy `src` into the folder `to`. An existing target is refused unless `overwrite`, which first moves the old
/// one aside (`<name>.gorilla-bak-<stamp>`), never destroys it.
pub fn copy(src: &Path, to: &Path, overwrite: bool, j: &mut Journal) -> Done {
    let name = match src.file_name() {
        Some(n) => n,
        None => return done("copy", src, to, false, "no file name"),
    };
    let dst = to.join(name);
    if dst.exists() {
        if !overwrite {
            return done("copy", src, &dst, false, "target exists (use --overwrite: the old one is kept aside)");
        }
        let bak = dst.with_file_name(format!("{}.gorilla-bak-{}", name.to_string_lossy(), stamp()));
        if let Err(e) = fs::rename(&dst, &bak) {
            return done("copy", src, &dst, false, format!("could not move the old target aside: {e}"));
        }
        let _ = j.write(&json!({"op": "aside", "from": dst.display().to_string(), "to": bak.display().to_string()}));
    }
    let mut files = Vec::new();
    // `dst` did not exist before this point (refused above, or moved aside), so anything there now was made here:
    // a failure is journalled with `partial` so that undo can recycle the half-made tree.
    if let Err(e) = copy_tree(src, &dst, &mut files) {
        let _ = j.write(&json!({"op": "copy", "from": src.display().to_string(), "to": dst.display().to_string(),
                                "ok": false, "partial": fs::symlink_metadata(&dst).is_ok(), "why": e}));
        return done("copy", src, &dst, false, e);
    }
    for (a, b) in &files {
        let why = match same_bytes(a, b) {
            Ok(true) => continue,
            Ok(false) => "VERIFY FAILED: the copy differs from its source".to_string(),
            Err(e) => format!("VERIFY FAILED: {e}"),
        };
        let _ = j.write(&json!({"op": "copy", "from": src.display().to_string(), "to": dst.display().to_string(),
                                "ok": false, "partial": true, "why": format!("{}: {why}", b.display())}));
        return done("copy", a, b, false, why);
    }
    let _ = j.write(&json!({"op": "copy", "from": src.display().to_string(), "to": dst.display().to_string(),
                            "ok": true, "files": files.len()}));
    done("copy", src, &dst, true, format!("{} file(s), every byte compared", files.len()))
}

// ---------------------------------------------------------------------------------------------------------- move

fn same_volume(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        let r = |p: &Path| crate::os::win::volume_root(p).map(|v| String::from_utf16_lossy(&v).to_lowercase());
        r(a).is_some() && r(a) == r(b)
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (fs::symlink_metadata(a), fs::metadata(b)) {
            (Ok(x), Ok(y)) => x.dev() == y.dev(),
            _ => false,
        }
    }
}

pub fn mv(src: &Path, to: &Path, j: &mut Journal) -> Done {
    let name = match src.file_name() {
        Some(n) => n,
        None => return done("move", src, to, false, "no file name"),
    };
    let dst = to.join(name);
    if dst.exists() {
        return done("move", src, &dst, false, "target exists; nothing moved");
    }
    let (n, bytes) = tally(src);
    if same_volume(src, to) {
        if let Err(e) = fs::rename(src, &dst) {
            return done("move", src, &dst, false, format!("{e}"));
        }
        forget(src); // it is gone: a later question about this path walks again
        forget(&dst); // the check below must walk the target itself, not remember an older walk
        let (n2, b2) = tally(&dst);
        if src.exists() || n2 != n || b2 != bytes {
            return done("move", src, &dst, false, format!("VERIFY FAILED: after the rename the target holds {n2} \
                         file(s)/{b2} bytes, expected {n}/{bytes}"));
        }
        let _ = j.write(&json!({"op": "move", "from": src.display().to_string(), "to": dst.display().to_string(),
                                "method": "rename", "ok": true}));
        return done("move", src, &dst, true, format!("renamed; {n} file(s) checked"));
    }
    let c = copy(src, to, false, j);
    if !c.ok {
        return done("move", src, &dst, false, format!("copy step: {}", c.why));
    }
    let r = recycle(src, j);
    if !r.ok {
        return done("move", src, &dst, false, format!("copied and verified, but the source could not be recycled: {}",
                                                     r.why));
    }
    let _ = j.write(&json!({"op": "move", "from": src.display().to_string(), "to": dst.display().to_string(),
                            "method": "copy+recycle", "ok": true}));
    done("move", src, &dst, true, format!("copied (every byte compared), source recycled ({})", r.to))
}

// ------------------------------------------------------------------------------------------------------- recycle

pub fn recycle(p: &Path, j: &mut Journal) -> Done {
    let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    if fs::symlink_metadata(&abs).is_err() {
        return done("recycle", &abs, Path::new(""), false, "does not exist");
    }
    if let Some(why) = working_folder_of_this_program(&abs) {
        let _ = j.write(&json!({"op": "recycle", "from": abs.display().to_string(), "ok": false, "refused": why}));
        return done("recycle", &abs, Path::new(""), false, format!("REFUSED, nothing touched: {why}"));
    }
    match bin::check(&abs) {
        Err(why) => {
            let _ = j.write(&json!({"op": "recycle", "from": abs.display().to_string(), "ok": false, "refused": why}));
            done("recycle", &abs, Path::new(""), false, format!("REFUSED, nothing touched: {why}"))
        }
        Ok(()) => match bin::send(&abs) {
            Ok(item) => {
                let _ = j.write(&json!({"op": "recycle", "from": abs.display().to_string(),
                                        "bin_item": item.display().to_string(), "ok": true}));
                done("recycle", &abs, &item, true, "found in the bin's own records")
            }
            Err(why) => {
                let _ = j.write(&json!({"op": "recycle", "from": abs.display().to_string(), "ok": false, "why": why}));
                done("recycle", &abs, Path::new(""), false, why)
            }
        },
    }
}

/// Windows will not move a folder that is a program's current folder (2026-10-25: Gemma 4 12B asked to recycle its
/// own working folder got "os error 32" and nothing that said why). gorilla-size inherits the current folder of
/// whatever started it (the agent, the shell), so when that folder is the item or inside it, say so before acting.
fn working_folder_of_this_program(abs: &Path) -> Option<String> {
    if !cfg!(windows) || !abs.is_dir() {
        return None;
    }
    let cwd = std::env::current_dir().ok()?;
    let fold = |p: &Path| p.to_string_lossy().to_lowercase();
    let (c, a) = (fold(&cwd), fold(abs));
    let inside = format!("{}{}", a.trim_end_matches(std::path::MAIN_SEPARATOR), std::path::MAIN_SEPARATOR);
    if c != a && !c.starts_with(&inside) {
        return None;
    }
    Some(format!("{} is in use: it is the working folder of the program that started gorilla-size ({}). Windows \
                  will not move a folder a program is working in. Recycle its contents instead: {}", abs.display(),
                 cwd.display(), contents_hint(abs)))
}

/// `dir\*` for a folder: what to give instead of the folder itself
pub fn contents_hint(dir: &Path) -> String {
    dir.join("*").display().to_string()
}

/// A plain-words reason for a failed rename. 32 (ERROR_SHARING_VIOLATION) and 33 (ERROR_LOCK_VIOLATION): another
/// program holds the item open, or works inside the folder.
pub fn rename_failure(p: &Path, e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(n @ (32 | 33)) if cfg!(windows) => {
            let hint = if p.is_dir() {
                format!("A folder is in use when a program has it (or a folder inside it) as its working folder - an \
                         agent, a terminal, Explorer - or has a file in it open. Close that, or recycle its contents \
                         instead: {}", contents_hint(p))
            } else {
                "Close the program that has it open, then try again.".to_string()
            };
            format!("could not move it into the Recycle Bin: {} is in use by another program (Windows error {n}). \
                     {hint}. Nothing touched", p.display())
        }
        _ => format!("could not move it into the Recycle Bin ({e}); nothing touched"),
    }
}

// ---------------------------------------------------------------------------------------------------------- undo

/// Rename `a` to `b` only while nothing is at `b`. `std::fs::rename` REPLACES an existing file on Windows
/// (MoveFileExW with MOVEFILE_REPLACE_EXISTING) and on Unix (rename(2)), so an undo built on it silently destroyed a
/// file created at the original path after the move (found 2026-10-18).
/// Windows: MoveFileExW with no flags fails when the target exists, so the check and the rename are one call.
/// Unix: std has no no-replace rename (renameat2 is Linux-only and absent from older musl), so the target is checked
/// first; a file created in the microseconds between the check and the rename is the remaining, stated, window.
fn rename_no_replace(a: &Path, b: &Path) -> Result<(), String> {
    if fs::symlink_metadata(b).is_ok() {
        return Err(format!("REFUSED, nothing moved: {} exists now (move it away, then undo again)", b.display()));
    }
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
        }
        let (wa, wb) = (crate::os::win::wide(a), crate::os::win::wide(b));
        // SAFETY: both buffers are NUL-terminated UTF-16 that outlive the call.
        if unsafe { MoveFileExW(wa.as_ptr(), wb.as_ptr(), 0) } == 0 {
            let e = std::io::Error::last_os_error();
            return Err(if fs::symlink_metadata(b).is_ok() {
                format!("REFUSED, nothing moved: {} appeared during the undo ({e})", b.display())
            } else {
                e.to_string()
            });
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        fs::rename(a, b).map_err(|e| e.to_string())
    }
}

/// Why the copy at `dst` may no longer be the copy this tool made, or None. A file is compared byte for byte with its
/// source; a folder by file count and bytes (a same-size edit inside a folder is not seen: stated, not hidden). When
/// the source is gone nothing can be compared; the undo goes ahead because recycling is itself reversible.
fn changed_since_copy(src: &Path, dst: &Path) -> Option<String> {
    let sm = fs::symlink_metadata(src).ok()?;
    if sm.is_file() {
        return match same_bytes(src, dst) {
            Ok(true) => None,
            Ok(false) => Some(format!("{} differs from its source now (edited after the copy?)", dst.display())),
            Err(e) => Some(format!("{} could not be compared with its source: {e}", dst.display())),
        };
    }
    let (sn, sb) = tally(src);
    let (dn, db) = tally(dst);
    if (sn, sb) != (dn, db) {
        return Some(format!("{} holds {dn} file(s)/{db} bytes, its source {sn}/{sb} (changed after the copy?)",
                            dst.display()));
    }
    None
}

/// Reverse a journal, newest entry first. A copy is recycled (never deleted) unless it changed since; a move goes
/// back only to a free original path; a recycled item is restored from the bin (refused onto an occupied path); an
/// "aside" (an old target kept by --overwrite) is put back only to a free path. A copy that failed half way
/// (journalled `partial`) is recycled too, so a failed copy never leaves an unjournalled half tree behind.
pub fn undo(journal: &Path) -> Vec<Done> {
    let text = match fs::read_to_string(journal) {
        Ok(t) => t,
        Err(e) => return vec![done("undo", journal, Path::new(""), false, e.to_string())],
    };
    let mut j = match Journal::open("undo") {
        Ok(j) => j,
        Err(e) => return vec![done("undo", journal, Path::new(""), false, e.to_string())],
    };
    let mut out = Vec::new();
    let entries: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str(l.trim_start_matches('\u{feff}')).ok())
        .collect();
    for e in entries.iter().rev() {
        let from = PathBuf::from(e["from"].as_str().unwrap_or(""));
        let to = PathBuf::from(e["to"].as_str().unwrap_or(""));
        if e["ok"] == false {
            // A failed copy that left part of a tree behind is the one failure undo has something to reverse.
            if e["op"] == "copy" && e["partial"] == true && fs::symlink_metadata(&to).is_ok() {
                let r = recycle(&to, &mut j);
                let d = done("undo partial copy", &to, Path::new(&r.to), r.ok, r.why);
                let _ = j.write(&json!({"op": d.op, "from": d.from, "to": d.to, "ok": d.ok, "why": d.why}));
                out.push(d);
            }
            continue;
        }
        let d = match e["op"].as_str() {
            Some("copy") => match changed_since_copy(&from, &to) {
                Some(why) => done("undo copy", &to, Path::new(""), false, format!("REFUSED, nothing recycled: {why}")),
                None => {
                    let r = recycle(&to, &mut j);
                    done("undo copy", &to, Path::new(&r.to), r.ok, r.why)
                }
            },
            Some("move") if e["method"] == "rename" => match rename_no_replace(&to, &from) {
                Ok(()) => done("undo move", &to, &from, from.exists() && !to.exists(), "renamed back"),
                Err(err) => done("undo move", &to, &from, false, err),
            },
            Some("move") => done("undo move", &to, &from, true,
                                 "across volumes: undone by the copy and recycle entries that follow"),
            Some("recycle") => {
                let item = PathBuf::from(e["bin_item"].as_str().unwrap_or(""));
                match bin::restore(&item, &from) {
                    Ok(()) => done("undo recycle", &item, &from, from.exists(), "restored from the bin"),
                    Err(err) => done("undo recycle", &item, &from, false, err),
                }
            }
            Some("aside") => match rename_no_replace(&to, &from) {
                Ok(()) => done("undo aside", &to, &from, true, "old target put back"),
                Err(err) => done("undo aside", &to, &from, false, err),
            },
            _ => continue,
        };
        let _ = j.write(&json!({"op": d.op, "from": d.from, "to": d.to, "ok": d.ok, "why": d.why}));
        out.push(d);
    }
    out
}

// ------------------------------------------------------------------------------------------- the bin, per system

#[cfg(windows)]
mod bin {
    use std::ffi::c_void;
    use std::fs;
    use std::path::{Path, PathBuf};

    use crate::os::win::{self, CloseHandle, Handle};

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetVolumeNameForVolumeMountPointW(mount: *const u16, name: *mut u16, len: u32) -> i32;
        fn GetCurrentProcess() -> Handle;
        fn LocalFree(p: *mut c_void) -> *mut c_void;
    }
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(key: isize, sub: *const u16, value: *const u16, flags: u32, typ: *mut u32, data: *mut c_void,
                        len: *mut u32) -> i32;
        fn OpenProcessToken(p: Handle, access: u32, tok: *mut Handle) -> i32;
        fn GetTokenInformation(tok: Handle, class: u32, info: *mut c_void, len: u32, ret: *mut u32) -> i32;
        fn ConvertSidToStringSidW(sid: *mut c_void, out: *mut *mut u16) -> i32;
    }

    const HKCU: isize = 0x8000_0001u32 as i32 as isize;
    const RRF_RT_DWORD: u32 = 0x18;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn root(p: &Path) -> Result<String, String> {
        let v = win::volume_root(p).ok_or("cannot tell which drive it is on")?;
        Ok(String::from_utf16_lossy(&v[..v.len() - 1]))
    }

    fn reg_dword(sub: &str, value: &str) -> Option<u32> {
        let (s, v) = (w(sub), w(value));
        let mut data = 0u32;
        let mut len = 4u32;
        let rc = unsafe {
            RegGetValueW(HKCU, s.as_ptr(), v.as_ptr(), RRF_RT_DWORD, std::ptr::null_mut(),
                         &mut data as *mut u32 as *mut c_void, &mut len)
        };
        (rc == 0).then_some(data)
    }

    fn sid() -> Result<String, String> {
        unsafe {
            let mut tok: Handle = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), 8, &mut tok) == 0 {
                return Err("cannot read this account's identity".into());
            }
            let mut buf = vec![0u8; 256];
            let mut ret = 0u32;
            let ok = GetTokenInformation(tok, 1, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut ret);
            CloseHandle(tok);
            if ok == 0 {
                return Err("cannot read this account's identity".into());
            }
            let sidp = *(buf.as_ptr() as *const *mut c_void);
            let mut s: *mut u16 = std::ptr::null_mut();
            if ConvertSidToStringSidW(sidp, &mut s) == 0 {
                return Err("cannot read this account's identity".into());
            }
            let mut n = 0;
            while *s.add(n) != 0 {
                n += 1;
            }
            let out = String::from_utf16_lossy(std::slice::from_raw_parts(s, n));
            LocalFree(s as *mut c_void);
            Ok(out)
        }
    }

    fn longest_path(p: &Path) -> usize {
        super::measure(p).longest // the same single walk as the size (2026-12-13)
    }

    /// Everything that makes Windows destroy instead of recycle, checked before anything is touched.
    pub fn check(p: &Path) -> Result<(), String> {
        let r = root(p)?;
        let t = unsafe { GetDriveTypeW(w(&r).as_ptr()) };
        if t != 3 {
            return Err(format!("{r} is not a fixed drive (type {t}): Windows has no Recycle Bin there and would \
                                delete permanently"));
        }
        let mut vname = vec![0u16; 64];
        let ok = unsafe { GetVolumeNameForVolumeMountPointW(w(&r).as_ptr(), vname.as_mut_ptr(), vname.len() as u32) };
        if ok == 0 {
            return Err(format!("cannot identify the volume of {r}"));
        }
        let vn = String::from_utf16_lossy(&vname[..vname.iter().position(|&c| c == 0).unwrap_or(0)]);
        let guid = vn.trim_start_matches(r"\\?\Volume").trim_end_matches('\\').to_string();
        let key = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{guid}");
        if reg_dword(&key, "NukeOnDelete") == Some(1) {
            return Err(format!("{r} is set to delete immediately, without the Recycle Bin (NukeOnDelete)"));
        }
        let (_, bytes) = super::tally(p);
        if let Some(mb) = reg_dword(&key, "MaxCapacity") {
            let cap = mb as u64 * 1024 * 1024;
            if bytes > cap {
                return Err(format!("{} bytes is more than the Recycle Bin of {r} holds ({mb} MB): Windows would \
                                    delete it permanently", bytes));
            }
            // 2026-10-16: a full bin makes Windows destroy its OLDEST items, silently, to make room for new ones
            let used = bin_dir(p).map(|d| super::tally(&d).1).unwrap_or(0);
            if used + bytes > cap {
                return Err(format!("the Recycle Bin of {r} already holds {} of {} MB; adding {} would make Windows \
                                    permanently delete its oldest items to make room. Empty the bin first, or move \
                                    a smaller batch", crate::units::human(used), mb, crate::units::human(bytes)));
            }
        }
        // What counts is the length INSIDE the bin, where Explorer must be able to empty or restore the item:
        // C:\$Recycle.Bin\<SID>\$RXXXXXX<ext> replaces the item's own path. 2026-10-16: leak-gate runs with
        // 293-character paths were refused by the old rule (written for SHFileOperation, which may destroy such
        // items); moved by rename they sit at about 240 characters in the bin.
        let in_bin_prefix = bin_dir(p)?.as_os_str().len() + 1 + 8
            + p.extension().map(|e| e.len() + 1).unwrap_or(0);
        let lp = longest_path(p) - p.as_os_str().len() + in_bin_prefix;
        if lp > 259 {
            return Err(format!("a path inside would be {lp} characters long in the Recycle Bin; Explorer cannot \
                                empty or restore paths over 259 there. Move it to a shorter place first"));
        }
        Ok(())
    }

    /// The $I record names the original path: version 2 (Windows 10+) has a length then the name; version 1 a
    /// fixed 260-character name.
    fn original_of(i_file: &Path) -> Option<String> {
        let b = fs::read(i_file).ok()?;
        if b.len() < 28 {
            return None;
        }
        let ver = u64::from_le_bytes(b[0..8].try_into().ok()?);
        let (start, n) = if ver == 2 {
            (28usize, u32::from_le_bytes(b[24..28].try_into().ok()?) as usize)
        } else {
            (24usize, 260usize)
        };
        let chars: Vec<u16> = b.get(start..start + n * 2)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&c| c != 0).collect();
        Some(String::from_utf16_lossy(&chars))
    }

    fn bin_dir(p: &Path) -> Result<PathBuf, String> {
        Ok(PathBuf::from(root(p)?).join("$Recycle.Bin").join(sid()?))
    }

    /// The bin's record of one item, version 2 (Windows 10 and later): header, size, deletion time, path length in
    /// characters including the final NUL, the original path in UTF-16.
    fn i_record(original: &Path, bytes: u64) -> Vec<u8> {
        let ft = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() / 100)
            .unwrap_or(0) as u64 + 116_444_736_000_000_000;
        let wide: Vec<u16> = original.as_os_str().to_string_lossy().encode_utf16().chain(Some(0)).collect();
        let mut v = Vec::with_capacity(28 + wide.len() * 2);
        v.extend(2u64.to_le_bytes());
        v.extend(bytes.to_le_bytes());
        v.extend(ft.to_le_bytes());
        v.extend((wide.len() as u32).to_le_bytes());
        v.extend(wide.iter().flat_map(|c| c.to_le_bytes()));
        v
    }

    fn token(k: u32) -> String {
        use std::hash::{BuildHasher, Hasher};
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        h.write_u32(k);
        h.write_u32(std::process::id());
        let mut x = h.finish();
        (0..6).map(|_| {
            let c = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"[(x % 36) as usize] as char;
            x /= 36;
            c
        }).collect()
    }

    /// Recycle by doing what Explorer does, without asking Windows to: write the item's $I record, then RENAME the
    /// item into $Recycle.Bin\<SID>\ as $R. A rename cannot destroy anything; if it fails the item stays where it
    /// was. 2026-10-16: on GitHub's Windows runner SHFileOperation (FOF_ALLOWUNDO) passed every pre-check and still
    /// deleted three test folders permanently, the same failure that cost 157.0-clean that morning on this laptop.
    pub fn send(p: &Path) -> Result<PathBuf, String> {
        let dir = bin_dir(p)?;
        if !dir.is_dir() {
            return Err(format!("this account has no Recycle Bin folder on that drive ({}); nothing touched",
                               dir.display()));
        }
        let (files, bytes) = super::tally(p);
        let ext = match (p.is_dir(), p.extension()) {
            (false, Some(e)) => format!(".{}", e.to_string_lossy()),
            _ => String::new(),
        };
        for k in 0..100 {
            let id = token(k);
            let (r, i) = (dir.join(format!("$R{id}{ext}")), dir.join(format!("$I{id}{ext}")));
            if r.exists() || i.exists() {
                continue;
            }
            let mut f = match fs::OpenOptions::new().write(true).create_new(true).open(&i) {
                Ok(f) => f,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("cannot write the Recycle Bin's record: {e}; nothing touched")),
            };
            use std::io::Write;
            if let Err(e) = f.write_all(&i_record(p, bytes)).and_then(|_| f.sync_all()) {
                drop(f);
                let _ = fs::remove_file(&i); // our own record, just written: the item was not touched
                return Err(format!("cannot write the Recycle Bin's record: {e}; nothing touched"));
            }
            drop(f);
            return match fs::rename(p, &r) {
                Ok(()) if r.exists() && !p.exists() && original_of(&i).as_deref() == Some(&*p.to_string_lossy()) => {
                    // the bin is walked once per run; each item sent adds its size to that walk (2026-12-13)
                    super::forget(p);
                    super::grow(&dir, super::Tally { files, bytes, longest: 0 });
                    Ok(r)
                }
                Ok(()) => Err(format!("moved to {} but the check after it failed: look there", r.display())),
                Err(e) => {
                    let _ = fs::remove_file(&i);
                    Err(super::rename_failure(p, &e))
                }
            };
        }
        Err("no free name in the Recycle Bin; nothing touched".into())
    }

    /// This account's Recycle Bin folder on every drive that has one.
    pub fn dirs() -> Vec<PathBuf> {
        let Ok(sid) = sid() else { return vec![] };
        (b'A'..=b'Z').map(|l| PathBuf::from(format!("{}:\\$Recycle.Bin\\{sid}", l as char))).filter(|d| d.is_dir())
            .collect()
    }

    /// Everything in this account's Recycle Bin on every drive, from the bin's own $I records.
    pub fn list() -> Vec<super::BinItem> {
        dirs().iter().flat_map(|d| list_dir(d)).collect()
    }

    /// The items of one bin folder ($I records and their $R items).
    pub fn list_dir(dir: &Path) -> Vec<super::BinItem> {
        let mut out = Vec::new();
        {
            let Ok(rd) = fs::read_dir(dir) else { return out };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let Some(rest) = name.strip_prefix("$I") else { continue };
                let Ok(b) = fs::read(e.path()) else { continue };
                if b.len() < 24 {
                    continue;
                }
                let bytes = u64::from_le_bytes(b[8..16].try_into().unwrap());
                let ft = u64::from_le_bytes(b[16..24].try_into().unwrap());
                out.push(super::BinItem {
                    item: dir.join(format!("$R{rest}")),
                    original: original_of(&e.path()).unwrap_or_default(),
                    bytes,
                    deleted: (ft / 10_000_000).checked_sub(11_644_473_600),
                });
            }
        }
        out
    }

    /// $R items with no $I record beside them: Explorer hides them, so nothing ever empties them (2026-12-11: a
    /// folder from November outlived every emptying). Only gorilla-trash takes them, never restore.
    pub fn strays_in(dir: &Path) -> Vec<super::BinItem> {
        let Ok(rd) = fs::read_dir(dir) else { return vec![] };
        rd.flatten().filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let rest = name.strip_prefix("$R")?;
            if dir.join(format!("$I{rest}")).exists() {
                return None;
            }
            Some(super::stray(e.path(), &name))
        }).collect()
    }

    pub fn restore(item: &Path, original: &Path) -> Result<(), String> {
        if original.exists() {
            return Err(format!("{} exists again; restore by hand from the Recycle Bin", original.display()));
        }
        if let Some(parent) = original.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::rename(item, original).map_err(|e| e.to_string())?;
        let name = item.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some(rest) = name.strip_prefix("$R") {
            // the bin's own 500-byte record of the item; Explorer's restore removes it the same way
            let _ = fs::remove_file(item.with_file_name(format!("$I{rest}")));
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_record_we_write_is_the_record_windows_reads() {
            let d = std::env::temp_dir().join(format!("gs-irec-{}", std::process::id()));
            fs::create_dir_all(&d).unwrap();
            let original = Path::new(r"D:\Work\big folder\ünïcode.zip");
            fs::write(d.join("$Itest"), i_record(original, 12345)).unwrap();
            assert_eq!(original_of(&d.join("$Itest")).as_deref(), Some(r"D:\Work\big folder\ünïcode.zip"));
            let b = fs::read(d.join("$Itest")).unwrap();
            assert_eq!(u64::from_le_bytes(b[8..16].try_into().unwrap()), 12345);
            assert_ne!(token(1), token(1), "two names drawn in a row differ");
            fs::remove_dir_all(&d).unwrap();
        }

        #[test]
        fn the_bins_records_are_read_in_both_formats() {
            let d = std::env::temp_dir().join(format!("gs-ifile-{}", std::process::id()));
            fs::create_dir_all(&d).unwrap();
            let path = r"D:\Work\archive\old.zip";
            let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
            let mut v2 = Vec::new();
            v2.extend(2u64.to_le_bytes());
            v2.extend(123u64.to_le_bytes());
            v2.extend(0u64.to_le_bytes());
            v2.extend((wide.len() as u32).to_le_bytes());
            v2.extend(wide.iter().flat_map(|c| c.to_le_bytes()));
            fs::write(d.join("v2"), &v2).unwrap();
            assert_eq!(original_of(&d.join("v2")).as_deref(), Some(path));
            let mut v1 = Vec::new();
            v1.extend(1u64.to_le_bytes());
            v1.extend(123u64.to_le_bytes());
            v1.extend(0u64.to_le_bytes());
            let mut fixed = wide.clone();
            fixed.resize(260, 0);
            v1.extend(fixed.iter().flat_map(|c| c.to_le_bytes()));
            fs::write(d.join("v1"), &v1).unwrap();
            assert_eq!(original_of(&d.join("v1")).as_deref(), Some(path));
            fs::remove_dir_all(&d).unwrap();
        }
    }
}

#[cfg(unix)]
mod bin {
    //! freedesktop.org Trash specification: $XDG_DATA_HOME/Trash/{files,info}, same file system only.
    use std::fs;
    use std::io::Write;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};

    fn trash() -> Option<PathBuf> {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .map(|d| d.join("Trash"))
    }

    pub fn check(p: &Path) -> Result<(), String> {
        let t = trash().ok_or("no home folder: no trash")?;
        fs::create_dir_all(t.join("files")).map_err(|e| e.to_string())?;
        fs::create_dir_all(t.join("info")).map_err(|e| e.to_string())?;
        let a = fs::symlink_metadata(p).map_err(|e| e.to_string())?.dev();
        let b = fs::metadata(t.join("files")).map_err(|e| e.to_string())?.dev();
        if a != b {
            return Err("on another file system than the trash; moving it there would be a copy (not done)".into());
        }
        Ok(())
    }

    fn date() -> String {
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let day = crate::output::date(Some(s));
        let r = s % 86400;
        format!("{day}T{:02}:{:02}:{:02}", r / 3600, r % 3600 / 60, r % 60)
    }

    pub fn send(p: &Path) -> Result<PathBuf, String> {
        let t = trash().ok_or("no trash")?;
        let base = p.file_name().ok_or("no name")?.to_string_lossy().into_owned();
        for k in 0..10_000 {
            let name = if k == 0 { base.clone() } else { format!("{base}.{k}") };
            let info = t.join("info").join(format!("{name}.trashinfo"));
            let mut f = match fs::OpenOptions::new().write(true).create_new(true).open(&info) {
                Ok(f) => f,
                Err(_) => continue,
            };
            let path = p.display().to_string();
            let enc: String = path.bytes().map(|b| if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
                (b as char).to_string() } else { format!("%{b:02X}") }).collect();
            writeln!(f, "[Trash Info]\nPath={enc}\nDeletionDate={}", date()).map_err(|e| e.to_string())?;
            let dst = t.join("files").join(&name);
            fs::rename(p, &dst).map_err(|e| {
                let _ = fs::remove_file(&info);
                e.to_string()
            })?;
            if dst.exists() && !p.exists() {
                return Ok(dst);
            }
            return Err("moved, but not found in the trash afterwards".into());
        }
        Err("no free name in the trash".into())
    }

    pub fn restore(item: &Path, original: &Path) -> Result<(), String> {
        if original.exists() {
            return Err(format!("{} exists again", original.display()));
        }
        fs::rename(item, original).map_err(|e| e.to_string())?;
        if let (Some(t), Some(n)) = (trash(), item.file_name()) {
            let _ = fs::remove_file(t.join("info").join(format!("{}.trashinfo", n.to_string_lossy())));
        }
        Ok(())
    }

    fn unescape(s: &str) -> String {
        let b = s.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' && i + 2 < b.len() {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
            out.push(b[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    pub fn dirs() -> Vec<PathBuf> {
        trash().filter(|t| t.is_dir()).into_iter().collect()
    }

    /// Everything in the freedesktop trash, from its .trashinfo records.
    pub fn list() -> Vec<super::BinItem> {
        dirs().iter().flat_map(|d| list_dir(d)).collect()
    }

    /// The items of one trash folder (its info/*.trashinfo records and files/).
    pub fn list_dir(t: &Path) -> Vec<super::BinItem> {
        let Ok(rd) = fs::read_dir(t.join("info")) else { return vec![] };
        let mut out = Vec::new();
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(base) = name.strip_suffix(".trashinfo") else { continue };
            let text = fs::read_to_string(e.path()).unwrap_or_default();
            let original = text.lines().find_map(|l| l.strip_prefix("Path=")).map(unescape).unwrap_or_default();
            let item = t.join("files").join(base);
            let deleted = fs::metadata(e.path()).and_then(|m| m.modified()).ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
            out.push(super::BinItem { bytes: super::tally(&item).1, item, original, deleted });
        }
        out
    }

    /// files/NAME with no info/NAME.trashinfo record: no file manager shows them, so nothing ever empties them.
    pub fn strays_in(t: &Path) -> Vec<super::BinItem> {
        let Ok(rd) = fs::read_dir(t.join("files")) else { return vec![] };
        rd.flatten().filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if t.join("info").join(format!("{name}.trashinfo")).exists() {
                return None;
            }
            Some(super::stray(e.path(), &name))
        }).collect()
    }
}

/// One item in the Recycle Bin / trash.
#[derive(Debug, Clone)]
pub struct BinItem {
    /// where it is now (the $R... file or folder, or Trash/files/NAME)
    pub item: PathBuf,
    pub original: String,
    pub bytes: u64,
    pub deleted: Option<u64>,
}

impl BinItem {
    /// a record whose item is gone (2026-10-16: a $I file from September outlived an emptied bin; Explorer hides
    /// such records, so they are listed apart and never counted)
    pub fn orphan(&self) -> bool {
        std::fs::symlink_metadata(&self.item).is_err()
    }

    /// the bin's record of this item: $I... beside $R... (Windows), info/NAME.trashinfo (freedesktop)
    pub fn record(&self) -> PathBuf {
        let name = self.item.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match name.strip_prefix("$R") {
            Some(rest) => self.item.with_file_name(format!("$I{rest}")),
            None => self.item.parent().and_then(|f| f.parent()).unwrap_or(Path::new(""))
                .join("info").join(format!("{name}.trashinfo")),
        }
    }
}

/// The Recycle Bin folders of this account (Windows: one per drive) or the trash folder (freedesktop).
pub fn bin_dirs() -> Vec<PathBuf> {
    bin::dirs()
}

/// The items of one bin folder given by path (used by gorilla-trash, and by its tests on a made-up bin).
/// An item in the bin folder that has no record of where it came from (see `bin_strays_in`).
fn stray(item: PathBuf, name: &str) -> BinItem {
    let deleted = fs::symlink_metadata(&item).and_then(|m| m.modified()).ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
    BinItem { bytes: tally(&item).1, original: format!("(no record of where it came from) {name}"), item, deleted }
}

/// Items in one bin folder that have no record: left behind by a crash or another tool. They take space, no file
/// manager shows them and they can never be restored, so gorilla-trash empties them with the rest.
pub fn bin_strays_in(dir: &Path) -> Vec<BinItem> {
    bin::strays_in(dir)
}

pub fn bin_list_in(dir: &Path) -> Vec<BinItem> {
    bin::list_dir(dir)
}

pub fn bin_list() -> Vec<BinItem> {
    let mut v = bin::list();
    v.sort_by(|a, b| b.deleted.cmp(&a.deleted).then_with(|| a.original.cmp(&b.original)));
    v
}

/// Put items back by original path, or by name when only one item has that name. Journalled, like every action.
pub fn bin_restore(wanted: &[String]) -> Vec<Done> {
    let items = bin_list();
    let mut j = match Journal::open("restore") {
        Ok(j) => j,
        Err(e) => return vec![done("restore", Path::new(""), Path::new(""), false, e.to_string())],
    };
    let mut out = Vec::new();
    for w in wanted {
        let wl = w.to_lowercase();
        let hits: Vec<&BinItem> = items.iter().filter(|i| {
            let o = i.original.to_lowercase();
            o == wl || Path::new(&o).file_name().map(|n| n.to_string_lossy() == wl).unwrap_or(false)
        }).collect();
        let d = match hits.as_slice() {
            [one] => match bin::restore(&one.item, Path::new(&one.original)) {
                Ok(()) => done("restore", &one.item, Path::new(&one.original), Path::new(&one.original).exists(),
                               "put back from the bin"),
                Err(e) => done("restore", &one.item, Path::new(&one.original), false, e),
            },
            [] => done("restore", Path::new(w), Path::new(""), false, "nothing in the bin by that name"),
            many => done("restore", Path::new(w), Path::new(""), false,
                         format!("{} items in the bin have that name; give the full original path", many.len())),
        };
        let _ = j.write(&json!({"op": "restore", "from": d.from, "to": d.to, "ok": d.ok, "why": d.why}));
        out.push(d);
    }
    out
}
