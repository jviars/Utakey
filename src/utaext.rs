//! `.utaext` files: an extension's folder in one file, for passing on. It is an
//! ordinary zip file under another name, so any zip program can make one.
//!
//! These come from strangers. Whatever would write outside its own folder,
//! lead somewhere else, or never stop unpacking is refused as a whole.

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};
use crate::i18n::say;

/// the file itself, and everything in it once unpacked
pub const LARGEST: u64 = 512 * 1024 * 1024;
const MOST_ENTRIES: usize = 4000;
/// a zip file counts no further than this
const MOST_IN_A_BACKUP: usize = u16::MAX as usize - 1;
struct Entry {
    name: String,
    packed: bool,
    check: u32,
    from: usize,
    length: usize,
    /// unix permissions, where the program that made it wrote them down
    mode: Option<u32>,
}

pub fn is_utaext(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("utaext")) && path.is_file()
}

/// Unpack into the empty folder `to`. Returns where in it the extension is:
/// people zip a folder as often as what is in it.
pub fn unpack(file: &Path, to: &Path) -> Result<PathBuf, String> {
    let size = std::fs::metadata(file).map_err(|e| crate::say!("it couldn't be read: {error}", error = e))?.len();
    if size > LARGEST {
        return Err(say("it is too large").into());
    }
    let data = std::fs::read(file).map_err(|e| crate::say!("it couldn't be read: {error}", error = e))?;
    unpack_data(&data, to, LARGEST)
}

/// Unpack any such file into the empty folder `to`, as carefully.
pub fn unpack_all(data: &[u8], to: &Path) -> Result<(), String> {
    open(data, to, LARGEST, MOST_IN_A_BACKUP)
}

fn unpack_data(data: &[u8], to: &Path, largest: u64) -> Result<PathBuf, String> {
    open(data, to, largest, MOST_ENTRIES)?;
    let has_manifest = |folder: &Path| folder.join("extension.toml").is_file();
    if has_manifest(to) {
        return Ok(to.to_path_buf());
    }
    let mut folders = std::fs::read_dir(to).map_err(|e| crate::say!("it couldn't be read: {error}", error = e))?.flatten().map(|e| e.path()).filter(|p| has_manifest(p));
    folders.next().ok_or_else(|| say("there is no extension.toml in it").to_string())
}

fn open(data: &[u8], to: &Path, largest: u64, most: usize) -> Result<(), String> {
    let damaged = || say("it is damaged or isn't a file of this kind").to_string();
    let entries = entries(data, most).ok_or_else(damaged)??;
    let mut room = largest;
    for entry in &entries {
        let Some(place) = place(&entry.name)? else { continue };
        let target = to.join(place);
        if entry.mode.is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err(crate::say!("“{name}” is a link to somewhere else", name = entry.name));
        }
        if entry.name.ends_with('/') {
            std::fs::create_dir_all(&target).map_err(|e| crate::say!("it couldn't be written: {error}", error = e))?;
            continue;
        }
        let raw = data.get(entry.from..entry.from.checked_add(entry.length).ok_or_else(damaged)?).ok_or_else(damaged)?;
        let contents = contents(entry, raw, room)?;
        room -= contents.len() as u64;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| crate::say!("it couldn't be written: {error}", error = e))?;
        }
        std::fs::write(&target, contents).map_err(|e| crate::say!("it couldn't be written: {error}", error = e))?;
        if entry.mode.is_some_and(|m| m & 0o111 != 0) {
            let_run(&target);
        }
    }
    Ok(())
}

/// what one entry holds, no more than `room`
fn contents(entry: &Entry, raw: &[u8], room: u64) -> Result<Vec<u8>, String> {
    let damaged = || say("it is damaged or isn't a file of this kind").to_string();
    // what the file says about its own size is not to be believed
    let mut contents = Vec::new();
    let read = if entry.packed {
        DeflateDecoder::new(raw).take(room + 1).read_to_end(&mut contents)
    } else {
        raw.take(room + 1).read_to_end(&mut contents)
    };
    read.map_err(|_| damaged())?;
    if contents.len() as u64 > room {
        return Err(say("there is too much in it").into());
    }
    let mut check = Crc::new();
    check.update(&contents);
    if check.sum() == entry.check { Ok(contents) } else { Err(damaged()) }
}

/// the first file with a name like that in a zip file, if there is one
pub fn one_file(data: &[u8], largest: u64, wanted: impl Fn(&str) -> bool) -> Result<Option<Vec<u8>>, String> {
    let entries = entries(data, MOST_ENTRIES).ok_or(say("it is damaged or isn't a file of this kind"))??;
    let Some(entry) = entries.iter().find(|e| wanted(&e.name)) else { return Ok(None) };
    let end = entry.from.checked_add(entry.length).ok_or(say("it is damaged"))?;
    contents(entry, data.get(entry.from..end).ok_or(say("it is damaged"))?, largest).map(Some)
}

/// is there a file of exactly this name in a zip file?
pub fn holds(data: &[u8], name: &str) -> bool {
    matches!(entries(data, MOST_IN_A_BACKUP), Some(Ok(all)) if all.iter().any(|e| e.name == name))
}

/// where a file belongs, `None` if it is of no use to us
fn place(name: &str) -> Result<Option<PathBuf>, String> {
    let path = Path::new(name);
    let inside = !name.contains(['\\', ':', '\0']) && path.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !inside || name.is_empty() {
        return Err(crate::say!("“{name}” would land outside its folder", name = name));
    }
    // the Mac's own notes, and whatever was hidden where it was packed
    let hidden = |c: Component| c.as_os_str().to_string_lossy().starts_with('.') && c != Component::CurDir;
    if name.starts_with("__MACOSX/") || path.components().any(hidden) {
        return Ok(None);
    }
    Ok(Some(path.to_path_buf()))
}

/// Pack the extension in `folder` into one file, for passing on. What is
/// hidden, links, and what python leaves behind stay at home.
pub fn pack(folder: &Path, to: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    collect(folder, "", &mut files).map_err(|e| crate::say!("it couldn't be read: {error}", error = e))?;
    pack_files(files, MOST_ENTRIES).and_then(|data| std::fs::write(to, data).map_err(|e| crate::say!("it couldn't be written: {error}", error = e)))
}

/// Pack those of these files and folders that there are in `folder`.
pub fn pack_some(folder: &Path, names: &[&str]) -> Result<Vec<u8>, String> {
    let mut files = Vec::new();
    for name in names {
        let path = folder.join(name);
        if path.is_dir() {
            collect(&path, &format!("{name}/"), &mut files).map_err(|e| crate::say!("it couldn't be read: {error}", error = e))?;
        } else if path.is_file() {
            files.push((name.to_string(), path));
        }
    }
    pack_files(files, MOST_IN_A_BACKUP)
}

fn pack_files(files: Vec<(String, PathBuf)>, most: usize) -> Result<Vec<u8>, String> {
    if files.len() > most {
        return Err(say("there are too many files in it").into());
    }
    let mut whole = 0;
    let mut read = Vec::with_capacity(files.len());
    for (name, file) in files {
        whole += std::fs::metadata(&file).map_or(0, |m| m.len());
        if whole > LARGEST {
            return Err(say("there is too much in it").into());
        }
        let contents = std::fs::read(&file).map_err(|e| crate::say!("“{name}” couldn't be read: {error}", name = name, error = e))?;
        // on unix, files say whether they are programs
        let mode = if is_program(&file) { 0o100755 } else { 0o100644 };
        read.push((name, contents, mode));
    }
    zip(&read).map_err(|e| crate::say!("it couldn't be written: {error}", error = e))
}

/// a zip file of these names, contents and unix permissions
fn zip<N: AsRef<str>, C: AsRef<[u8]>>(files: &[(N, C, u32)]) -> std::io::Result<Vec<u8>> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, contents, mode) in files {
        let (name, contents) = (name.as_ref(), contents.as_ref());
        let mut check = Crc::new();
        check.update(contents);
        let mut packer = DeflateEncoder::new(Vec::new(), Compression::best());
        packer.write_all(contents)?;
        let packed = packer.finish()?;
        // the same in both places: version 2.0, names in UTF-8, deflated, and
        // the first day a zip file can name
        let mut about: Vec<u8> = [20u16, 1 << 11, 8, 0, 0x21].iter().flat_map(|n| n.to_le_bytes()).collect();
        about.extend([check.sum(), packed.len() as u32, contents.len() as u32].iter().flat_map(|n| n.to_le_bytes()));
        about.extend([name.len() as u16, 0].iter().flat_map(|n| n.to_le_bytes()));
        let at = out.len() as u32;
        out.extend(0x0403_4B50u32.to_le_bytes());
        out.extend(&about);
        out.extend(name.as_bytes());
        out.extend(packed);
        list.extend(0x0201_4B50u32.to_le_bytes());
        // made on unix, so that the permissions count
        list.extend((3u16 << 8 | 20).to_le_bytes());
        list.extend(&about);
        list.extend([0u8; 6]);
        list.extend((mode << 16).to_le_bytes());
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let (count, start, length) = (files.len() as u16, out.len() as u32, list.len() as u32);
    out.extend(list);
    out.extend(0x0605_4B50u32.to_le_bytes());
    out.extend([0, 0, count, count].iter().flat_map(|n| n.to_le_bytes()));
    out.extend([length, start].iter().flat_map(|n| n.to_le_bytes()));
    out.extend([0, 0]);
    Ok(out)
}

fn collect(folder: &Path, within: &str, files: &mut Vec<(String, PathBuf)>) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(folder)?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = entry.file_type()?;
        if name.starts_with('.') || name == "__pycache__" || name.ends_with(".pyc") || name.ends_with(".utaext") || kind.is_symlink() {
            continue;
        }
        let path = format!("{within}{name}");
        if kind.is_dir() {
            collect(&entry.path(), &format!("{path}/"), files)?;
        } else {
            files.push((path, entry.path()));
        }
    }
    Ok(())
}

#[cfg(unix)]
fn is_program(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(file).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

/// there it is told by the name, and `install` sees to the rest
#[cfg(not(unix))]
fn is_program(_: &Path) -> bool {
    false
}

/// The list at the end of the file. `None` if there isn't a sensible one.
fn entries(data: &[u8], most: usize) -> Option<Result<Vec<Entry>, String>> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    // the end record is 22 bytes and may be followed by a remark
    let last = data.len().checked_sub(22)?;
    let end = (last.saturating_sub(u16::MAX as usize)..=last).rev().find(|&at| u32_at(at) == Some(0x0605_4B50))?;
    let count = u16_at(end + 10)? as usize;
    let mut at = u32_at(end + 16)? as usize;
    if count > most {
        return Some(Err(say("there are too many files in it").into()));
    }
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if u32_at(at)? != 0x0201_4B50 {
            return None;
        }
        let (made_by, flags, method) = (u16_at(at + 4)? >> 8, u16_at(at + 8)?, u16_at(at + 10)?);
        let (check, length) = (u32_at(at + 16)?, u32_at(at + 20)? as usize);
        let (name_length, extra, remark) = (u16_at(at + 28)? as usize, u16_at(at + 30)? as usize, u16_at(at + 32)? as usize);
        let (attributes, header) = (u32_at(at + 38)?, u32_at(at + 42)? as usize);
        let name = std::str::from_utf8(data.get(at + 46..at + 46 + name_length)?).ok()?.to_string();
        if flags & 1 != 0 {
            return Some(Err(say("it is locked with a password").into()));
        }
        if method != 0 && method != 8 {
            return Some(Err(say("it is packed in a way this app can't open. Use an ordinary zip program").into()));
        }
        if u32_at(header)? != 0x0403_4B50 {
            return None;
        }
        // the lengths in front of the file itself may differ from those here
        let from = header + 30 + u16_at(header + 26)? as usize + u16_at(header + 28)? as usize;
        out.push(Entry { name, packed: method == 8, check, from, length, mode: [3, 19].contains(&made_by).then_some(attributes >> 16) });
        at += 46 + name_length + extra + remark;
    }
    Some(Ok(out))
}

/// Mark a file as a program. Zip files made on Windows can't say which are.
#[cfg(unix)]
pub fn let_run(file: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755));
}

#[cfg(not(unix))]
pub fn let_run(_: &Path) {}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// a zip file of these names, contents and permissions
    pub fn zip(files: &[(&str, &[u8], u32)]) -> Vec<u8> {
        super::zip(files).unwrap()
    }

    fn try_it(name: &str, data: &[u8], largest: u64) -> (Result<PathBuf, String>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("utakey-utaext-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("in")).unwrap();
        (unpack_data(data, &dir.join("in"), largest), dir)
    }

    #[test]
    fn a_folder_or_its_contents_both_open() {
        for inside in ["", "My pack/"] {
            let names = [format!("{inside}extension.toml"), format!("{inside}art/a.txt"), format!("{inside}.DS_Store")];
            let data = zip(&[(&names[0], b"hello", 0o100644), (&names[1], &[b'a'; 5000], 0o100755), (&names[2], b"x", 0o100644), ("__MACOSX/._x", b"x", 0o100644)]);
            let (found, dir) = try_it(if inside.is_empty() { "flat" } else { "folder" }, &data, LARGEST);
            let found = found.unwrap();
            assert_eq!(std::fs::read(found.join("extension.toml")).unwrap(), b"hello");
            assert_eq!(std::fs::read(found.join("art/a.txt")).unwrap().len(), 5000);
            assert!(!found.join(".DS_Store").exists() && !dir.join("in/__MACOSX").exists());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = |f: &str| std::fs::metadata(found.join(f)).unwrap().permissions().mode() & 0o111;
                assert!(mode("art/a.txt") != 0 && mode("extension.toml") == 0);
            }
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn nothing_gets_out_of_its_folder() {
        for (i, name) in ["../out.txt", "/tmp/out.txt", "a/../../out.txt", "..\\out.txt", "C:\\out.txt"].into_iter().enumerate() {
            let (found, dir) = try_it(&format!("out{i}"), &zip(&[("extension.toml", b"x", 0o100644), (name, b"x", 0o100644)]), LARGEST);
            assert!(found.unwrap_err().contains("outside"), "{name}");
            assert!(!dir.join("out.txt").exists());
            std::fs::remove_dir_all(dir).unwrap();
        }
        let (found, dir) = try_it("link", &zip(&[("extension.toml", b"/etc/passwd", 0o120777)]), LARGEST);
        assert!(found.unwrap_err().contains("link"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_that_swells_is_stopped() {
        let (found, dir) = try_it("bomb", &zip(&[("extension.toml", &vec![0u8; 200_000], 0o100644)]), 50_000);
        assert!(found.unwrap_err().contains("too much"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rubbish_is_refused_and_never_panics() {
        let good = zip(&[("extension.toml", b"hello hello hello", 0o100644), ("b", b"bbbb", 0o100644)]);
        let dir = std::env::temp_dir().join(format!("utakey-utaext-rubbish-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(unpack_data(b"not a zip", &dir, LARGEST).is_err());
        assert!(unpack_data(&[], &dir, LARGEST).is_err());
        for cut in 0..good.len() {
            let _ = unpack_data(&good[..cut], &dir, LARGEST);
            let mut bent = good.clone();
            bent[cut] ^= 0xFF;
            let _ = unpack_data(&bent, &dir, LARGEST);
        }
        assert!(unpack_data(&zip(&[("readme.txt", b"x", 0o100644)]), &dir.join("none"), LARGEST).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_is_packed_unpacks() {
        let dir = std::env::temp_dir().join(format!("utakey-pack-{}", std::process::id()));
        let (from, to) = (dir.join("from"), dir.join("to"));
        std::fs::create_dir_all(from.join("sounds")).unwrap();
        std::fs::create_dir_all(from.join("__pycache__")).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        for (name, words) in [("extension.toml", "[extension]"), ("sounds/höher.txt", "la la la"), ("run.sh", "#!/bin/sh"), (".secret", "x"), ("__pycache__/a.pyc", "x"), ("old.utaext", "x")] {
            std::fs::write(from.join(name), words).unwrap();
        }
        let_run(&from.join("run.sh"));
        let file = dir.join("it.utaext");
        pack(&from, &file).unwrap();
        assert_eq!(unpack(&file, &to).unwrap(), to);
        assert_eq!(std::fs::read_to_string(to.join("sounds/höher.txt")).unwrap(), "la la la");
        assert!(!to.join(".secret").exists() && !to.join("__pycache__").exists() && !to.join("old.utaext").exists());
        #[cfg(unix)]
        assert!(is_program(&to.join("run.sh")) && !is_program(&to.join("extension.toml")));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
