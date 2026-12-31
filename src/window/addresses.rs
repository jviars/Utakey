//! A list of files as Linux programs hand it to one another: addresses like
//! those of web pages, one to a line.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

/// The files and folders in such a list. Plain paths are fine as well; what is
/// somewhere on the internet is left out.
pub fn files(list: &[u8]) -> Vec<PathBuf> {
    list.split(|b| matches!(b, b'\n' | b'\r' | 0)).filter_map(file).collect()
}

fn file(line: &[u8]) -> Option<PathBuf> {
    if line.starts_with(b"/") {
        return Some(OsString::from_vec(line.to_vec()).into());
    }
    let place = line.strip_prefix(b"file:")?;
    let path = match place.strip_prefix(b"//") {
        // the name of a computer may come first, and it is this one
        Some(named) => &named[named.iter().position(|b| *b == b'/')?..],
        None => place,
    };
    path.starts_with(b"/").then(|| OsString::from_vec(plain(path)).into())
}

/// with the letters that stand for %20 and the like
fn plain(path: &[u8]) -> Vec<u8> {
    let digit = |at: usize| path.get(at).and_then(|b| (*b as char).to_digit(16));
    let (mut plain, mut at) = (Vec::with_capacity(path.len()), 0);
    while at < path.len() {
        match (path[at], digit(at + 1), digit(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                plain.push((high * 16 + low) as u8);
                at += 3;
            }
            (letter, ..) => {
                plain.push(letter);
                at += 1;
            }
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_become_paths() {
        let list = b"file:///home/ana/F%C3%BCr%20Elise.mid\r\nfile://my-computer/tmp/100%25.sf2\r\nfile:/opt/a%2fb\r\n\0";
        assert_eq!(files(list), ["/home/ana/Für Elise.mid", "/tmp/100%.sf2", "/opt/a/b"].map(PathBuf::from));
    }

    #[test]
    fn plain_paths_are_fine_and_web_pages_are_left_out() {
        let list = b"# a remark\n/home/ana/50% off.mid\nhttps://example.org/a.mid\nfile://nowhere\nfile:near.mid\n";
        assert_eq!(files(list), [PathBuf::from("/home/ana/50% off.mid")]);
    }
}
