//! Writing the output files: every file is opened and locked first and written only when all of them could be opened.
//! 出力ファイルの書き出し:全部を先に開いてロックし、全部を開けた時だけ書く。
//!
//! 目次: hooks(自己検査用の差し込み口) / sys(OS ごとの違い) / open_output / write_files
//!
//! Rules (same as the Python version): a symbolic link, a directory and anything that is not a regular file is refused; the folder
//! must exist; a NEW file is created exclusively; an EXISTING file is opened in place (permissions, owner, ACL and hard links stay) and
//! must still be the file that was checked and not an input file (also through a hard link); a lock makes a second run that writes the
//! same file stop (flock on Unix; on Windows the file is opened so that nobody else can write to it, rename it or delete it while it is
//! open); where there are no locks an existing file is NOT touched (exit 2). Two outputs that turn out to be the same file are refused.

use crate::error::{input, io_name, Error, Res};
use std::cell::RefCell;
use std::fs::{File, Metadata};
use std::io::{self, Write};

// ── hooks ─────────────────────────────────────────────
/// Places where the self test can make the operating system "misbehave" (a full disk, a file that appears in between, a lock that is
/// held by someone else). They do nothing unless the self test sets them. / 自己検査が OS の不調を真似る差し込み口。普段は何もしない。
#[derive(Default)]
pub struct Hooks {
    /// every write fails with "No space left on device"
    pub fail_write: bool,
    /// the first look at this path finds nothing (as if the file appeared a moment later)
    pub hide_lstat: Option<String>,
    /// replaces the lock: `Some(result)` is used instead of the real lock, `None` goes on to the real lock
    #[allow(clippy::type_complexity)]
    pub flock: Option<Box<dyn FnMut(&File) -> Option<io::Result<()>>>>,
}

thread_local! {
    pub static HOOKS: RefCell<Hooks> = RefCell::new(Hooks::default());
}

/// the self test hides this path from the first look (as if the file appeared a moment later)
fn hidden(path: &str) -> bool {
    HOOKS.with(|h| h.borrow().hide_lstat.as_deref() == Some(path))
}

fn lstat(path: &str) -> io::Result<Option<Metadata>> {
    if hidden(path) {
        return Ok(None);
    }
    match std::fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn lock(f: &File) -> io::Result<()> {
    // the hook is taken out while it runs, so that it may use the file system itself
    let taken = HOOKS.with(|h| h.borrow_mut().flock.take());
    if let Some(mut hook) = taken {
        let r = hook(f);
        HOOKS.with(|h| h.borrow_mut().flock = Some(hook));
        if let Some(r) = r {
            return r;
        }
    }
    sys::flock_nb(f)
}

fn write_data(f: &mut File, data: &[u8]) -> io::Result<()> {
    if HOOKS.with(|h| h.borrow().fail_write) {
        return Err(io::Error::from_raw_os_error(28));
    }
    f.write_all(data)
}

// ── sys ───────────────────────────────────────────────
#[cfg(unix)]
mod sys {
    use super::*;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    use std::os::unix::io::AsRawFd;

    pub fn open_new(path: &str) -> io::Result<File> {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o666)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)
    }
    pub fn open_existing(path: &str) -> io::Result<File> {
        std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
    }
    pub fn flock_nb(f: &File) -> io::Result<()> {
        // SAFETY: flock on a file descriptor that this File owns
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
    pub fn is_busy(e: &io::Error) -> bool {
        matches!(e.raw_os_error(), Some(c) if c == libc::EAGAIN || c == libc::EACCES || c == libc::EWOULDBLOCK)
    }
    /// the open itself is never refused because of a lock on Unix (a refused open is a permission or other error)
    pub fn open_busy(_e: &io::Error) -> bool {
        false
    }
    /// a path of the device namespace (never on Unix)
    pub fn is_device_path(_path: &str) -> bool {
        false
    }
    /// does the file that was opened have to be the one that the earlier look (lstat) saw? On Unix yes (device and inode)
    pub const CHECK_BEFORE: bool = true;
    /// who a file is: the same value means the same file (also through a hard link)
    pub type Ident = (u64, u64);
    /// the identity of the file that the check (lstat) saw
    pub fn ident_before(_path: &str, st: &Metadata) -> Option<Ident> {
        Some((st.dev(), st.ino()))
    }
    /// the identity of the file that was opened
    pub fn ident_of_open(f: &File) -> Option<Ident> {
        f.metadata().ok().map(|m| (m.dev(), m.ino()))
    }
    /// is the output file (opened) the same file as the input at `other` (also through a hard link)?
    pub fn is_input(_path: &str, other: &str, opened: &File) -> bool {
        match (std::fs::metadata(other), opened.metadata()) {
            (Ok(o), Ok(f)) => (o.dev(), o.ino()) == (f.dev(), f.ino()),
            _ => false,
        }
    }
    /// a link that the open did not follow (on Unix O_NOFOLLOW refuses it, so this is never true)
    pub fn is_link_like(_m: &Metadata) -> bool {
        false
    }
}

#[cfg(windows)]
mod sys {
    use super::*;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};

    // Windows has no flock. Instead the output file is opened with a share mode that lets others only READ it (no FILE_SHARE_WRITE, no
    // FILE_SHARE_DELETE): while this program holds it, no other process can open it for writing, rename it, replace it or delete it.
    // That is also the check that the file we write is the file we looked at: it is written in place through the handle that was
    // compared, so its access list (ACL), owner and hard links stay as they were. A link is not followed (FILE_FLAG_OPEN_REPARSE_POINT).
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    const ERROR_LOCK_VIOLATION: i32 = 33;

    pub fn open_new(path: &str) -> io::Result<File> {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
    }
    pub fn open_existing(path: &str) -> io::Result<File> {
        std::fs::OpenOptions::new()
            .write(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
    }
    /// the share mode of the open is the lock: nothing more to do here
    pub fn flock_nb(_f: &File) -> io::Result<()> {
        Ok(())
    }
    pub fn is_busy(_e: &io::Error) -> bool {
        false
    }
    /// the open itself was refused because another process holds the file (or an outside program such as a virus scanner has it open)
    pub fn open_busy(e: &io::Error) -> bool {
        matches!(e.raw_os_error(), Some(ERROR_SHARING_VIOLATION) | Some(ERROR_LOCK_VIOLATION))
    }
    /// On Windows there is no earlier look at the name (it would only be a second look with a gap before the open). Everything is decided
    /// on the opened handle itself (a link shows up as a reparse point, it must be a regular file, the identity is used for the input and
    /// duplicate checks), and the share mode of that handle keeps others from writing, renaming or deleting it from then on.
    /// A path of the device namespace (`\\.\pipe\x`, `\\.\PhysicalDrive0`) is refused, because a handle there is not a file.
    pub fn is_device_path(path: &str) -> bool {
        path.starts_with(r"\\.\") || path.starts_with("//./")
    }
    pub const CHECK_BEFORE: bool = false;
    /// who a file is (volume and file index): the same value means the same file (also through a hard link or another spelling of the path)
    pub type Ident = same_file::Handle;
    pub fn ident_before(_path: &str, _st: &Metadata) -> Option<Ident> {
        None
    }
    pub fn ident_of_open(f: &File) -> Option<Ident> {
        f.try_clone().ok().and_then(|c| same_file::Handle::from_file(c).ok())
    }
    /// is the output file (opened) the same file as the input at `other` (also through a hard link)? Decided by the file identity.
    pub fn is_input(_path: &str, other: &str, opened: &File) -> bool {
        match (same_file::Handle::from_path(other), ident_of_open(opened)) {
            (Ok(a), Some(b)) => a == b,
            _ => false,
        }
    }
    /// the open did not follow a link (FILE_FLAG_OPEN_REPARSE_POINT), so a link shows up here as a reparse point
    pub fn is_link_like(m: &Metadata) -> bool {
        m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
}

/// The folder an output file goes in, by the standard path rules of this system ("." when the name has no folder part)
fn folder_of(path: &str) -> String {
    std::path::Path::new(path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| ".".to_string())
}

// ── open_output ───────────────────────────────────────
struct Opened {
    file: File,
    is_new: bool,
    path: String,
    data: Vec<u8>,
    ident: Option<sys::Ident>,
}

/// Open one output file for writing and lock it, but do not cut or write anything yet.
fn open_output(path: &str, avoid: &[String]) -> Res<(File, bool)> {
    if sys::is_device_path(path) {
        return input(format!("output is a device path, not a file: {path}"));
    }
    // On Unix the name is looked at first and the opened file is compared with that look. On Windows there is no look at the name at
    // all: the file is opened first (a new one exclusively, else the existing one) and everything is decided on the opened handle.
    let st = if sys::CHECK_BEFORE {
        match lstat(path) {
            Ok(s) => s,
            Err(e) => return input(format!("cannot write {path}: {}", io_name(&e))),
        }
    } else {
        None
    };
    if let Some(st) = &st {
        let ft = st.file_type();
        if ft.is_symlink() {
            return input(format!("refusing to write through a symbolic link: {path}"));
        }
        if ft.is_dir() {
            return input(format!("output is a directory: {path}"));
        }
        if !ft.is_file() {
            return input(format!("output exists and is not a regular file (named pipe, device ...): {path}"));
        }
    }
    let folder = folder_of(path);
    if !std::path::Path::new(&folder).is_dir() {
        return input(format!("output folder does not exist: {folder}"));
    }
    let before = st.as_ref().and_then(|s| sys::ident_before(path, s));
    let mut existing = st.is_some();
    let opened = if existing {
        sys::open_existing(path)
    } else if sys::CHECK_BEFORE {
        sys::open_new(path)
    } else {
        // Windows: try the existing file first (its handle is what gets checked); only when there is none, create a new one exclusively.
        // A file that appears between the two is not replaced: the exclusive create then fails (exit 2).
        let first = if hidden(path) {
            Err(io::Error::from(io::ErrorKind::NotFound))
        } else {
            sys::open_existing(path)
        };
        match first {
            Ok(f) => {
                existing = true;
                Ok(f)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => sys::open_new(path),
            Err(e) => Err(e),
        }
    };
    let file = match opened {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            return input(format!("{path} appeared while writing; it was not replaced (run again)"));
        }
        Err(e) if sys::open_busy(&e) => return input(format!("another process is writing {path} right now; try again")),
        Err(e) => return input(format!("cannot write {path}: {}", io_name(&e))),
    };
    if existing {
        let fst = file.metadata().map_err(|e| Error::Input(format!("cannot write {path}: {}", io_name(&e))))?;
        if sys::is_link_like(&fst) {
            return input(format!("refusing to write through a symbolic link: {path}"));
        }
        if !fst.is_file() {
            return input(format!("output exists and is not a regular file: {path}"));
        }
        let now_id = sys::ident_of_open(&file);
        if now_id.is_none() || (sys::CHECK_BEFORE && before.is_none()) {
            return input(format!("cannot confirm that {path} is the file that was checked; nothing was written"));
        }
        if sys::CHECK_BEFORE && before != now_id {
            return input(format!("{path} was replaced by another file while it was being opened; nothing was written"));
        }
        for other in avoid {
            // an input file (also through a hard link) is never overwritten
            if sys::is_input(path, other, &file) {
                return input(format!("{path} is the same file as the input {other}; nothing was written"));
            }
        }
    }
    match lock(&file) {
        Ok(()) => {}
        Err(e) if sys::is_busy(&e) => return input(format!("another process is writing {path} right now; try again")),
        Err(_) => {
            // any other error: this file system has no locks. A NEW file was just created by us exclusively and is written anyway; an
            // EXISTING file is not touched, because nothing would stop a second writer or a swap of the name while we write
            if st.is_some() {
                return input(format!(
                    "cannot lock {path} (this file system has no file locks), so the existing file is not updated safely; \
                     nothing was written. Write to a new file name instead"
                ));
            }
        }
    }
    Ok((file, !existing))
}

// ── write_files ───────────────────────────────────────
/// Write several output files `[(path, text), ...]`. All of them are opened and locked first, and stay locked until all are written,
/// so a second run cannot mix its files with these. If a write fails halfway nothing is deleted: the error names the file that
/// may be incomplete.
pub fn write_files(outs: &[(String, String)], avoid: &[String]) -> Res<()> {
    let mut opened: Vec<Opened> = Vec::new();
    for (path, text) in outs {
        let res = open_output(path, avoid).and_then(|(file, is_new)| {
            let ident = sys::ident_of_open(&file);
            // two names for one file (a hard link, another spelling of the path, `\\?\` on Windows): one write would undo the other
            if let Some(id) = &ident {
                if let Some(prev) = opened.iter().find(|o| o.ident.as_ref() == Some(id)) {
                    return input(format!("{path} is the same file as {}; nothing was written", prev.path));
                }
            }
            Ok(Opened {
                file,
                is_new,
                path: path.clone(),
                data: text.as_bytes().to_vec(),
                ident,
            })
        });
        match res {
            Ok(o) => opened.push(o),
            Err(Error::Input(e)) => {
                let made: Vec<&str> = opened.iter().filter(|o| o.is_new).map(|o| o.path.as_str()).collect();
                if made.is_empty() {
                    return input(e);
                }
                return input(format!("{e} (new file(s) already created stay empty: {})", made.join(", ")));
            }
            Err(e) => return Err(e),
        }
    }
    for o in opened.iter_mut() {
        // also for a new file: another run may have written into it between the create and the lock
        let r: io::Result<()> = o.file.set_len(0).and_then(|_| write_data(&mut o.file, &o.data));
        if let Err(e) = r {
            return input(format!(
                "cannot finish writing {} ({}); an incomplete file may remain there",
                o.path,
                io_name(&e)
            ));
        }
    }
    Ok(())
}

/// One output file (see write_files).
pub fn write_file(path: &str, text: &str, avoid: &[String]) -> Res<()> {
    write_files(&[(path.to_string(), text.to_string())], avoid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("star_rank_output_{}_{}", std::process::id(), name));
        std::fs::create_dir_all(&d).expect("tmp dir");
        d
    }

    fn no_locks_but_run(f: impl FnMut(&File) + 'static) {
        let mut f = f;
        HOOKS.with(|h| {
            h.borrow_mut().flock = Some(Box::new(move |file| {
                f(file);
                Some(Err(io::Error::from(io::ErrorKind::Unsupported)))
            }))
        });
    }

    /// Two names for one file are refused before anything is written, also when the lock does not catch it (here the lock is faked to succeed).
    #[cfg(unix)]
    #[test]
    fn two_outputs_that_are_one_file_are_refused() {
        let d = dir("dup");
        let (a, b) = (d.join("a.json"), d.join("b.html"));
        std::fs::write(&a, "old").expect("write");
        std::fs::hard_link(&a, &b).expect("link");
        HOOKS.with(|h| h.borrow_mut().flock = Some(Box::new(|_| Some(Ok(())))));
        let r = write_files(
            &[(a.to_string_lossy().into_owned(), "A".into()), (b.to_string_lossy().into_owned(), "B".into())],
            &[],
        );
        HOOKS.with(|h| *h.borrow_mut() = Hooks::default());
        match r {
            Err(Error::Input(m)) => assert!(m.contains("is the same file as") && m.contains("nothing was written"), "{m}"),
            other => panic!("expected an input error, got {other:?}"),
        }
        assert_eq!(std::fs::read_to_string(&a).expect("read"), "old");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Where there are no locks an existing file is not touched at all (no write, no rename, no leftovers).
    #[cfg(unix)]
    #[test]
    fn an_existing_file_without_locks_is_refused() {
        let d = dir("nolock");
        let p = d.join("rank.json");
        std::fs::write(&p, "old").expect("write");
        no_locks_but_run(|_| {});
        let r = write_file(&p.to_string_lossy(), "NEW", &[]);
        HOOKS.with(|h| *h.borrow_mut() = Hooks::default());
        match r {
            Err(Error::Input(m)) => assert!(m.contains("no file locks") && m.contains("nothing was written"), "{m}"),
            other => panic!("expected an input error, got {other:?}"),
        }
        assert_eq!(std::fs::read_to_string(&p).expect("read"), "old");
        assert_eq!(std::fs::read_dir(&d).expect("dir").count(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn folder_of_uses_the_standard_path_rules() {
        assert_eq!(folder_of("a/b.json"), "a");
        assert_eq!(folder_of("b.json"), ".");
        assert_eq!(folder_of("/b.json"), "/");
        assert_eq!(folder_of("link/../out/r.html"), "link/../out");
    }
}
