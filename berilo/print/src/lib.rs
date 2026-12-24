//! Print to PDF: the DevTools result decoded, written to a private temp file and handed to `calcita`.

use std::{
    ffi::OsString,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime},
};

/// Largest PDF kept; a bigger page prints nothing.
pub const MAX_PDF_BYTES: usize = 64 * 1024 * 1024;
/// Printed files older than this are removed before a new one is written.
const KEEP_FOR: Duration = Duration::from_secs(24 * 60 * 60);
const PREFIX: &str = "print-";

/// The PDF inside a `Page.printToPDF` result (`{"data":"<base64>"}`), `None`
/// when it is malformed, over the cap or not a PDF.
pub fn pdf_from_result(result: &[u8]) -> Option<Vec<u8>> {
    // Base64 is 4 bytes per 3, plus the JSON around it.
    if result.len() > MAX_PDF_BYTES / 3 * 4 + 1024 {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(result).ok()?;
    let bytes = decode_base64(value.get("data")?.as_str()?, MAX_PDF_BYTES)?;
    bytes.starts_with(b"%PDF-").then_some(bytes)
}

/// Standard base64 (padding optional); `None` on any other byte or when the
/// output would pass `cap`.
pub fn decode_base64(text: &str, cap: usize) -> Option<Vec<u8>> {
    let digits = text.trim_end_matches('=').as_bytes();
    if digits.len() / 4 * 3 > cap + 3 {
        return None;
    }
    let mut out = Vec::with_capacity(digits.len() / 4 * 3 + 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &byte in digits {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    // A lone leftover digit cannot come from any input.
    (digits.len() % 4 != 1 && out.len() <= cap).then_some(out)
}

/// `$XDG_RUNTIME_DIR/berilo`, the place a printed file goes.
pub fn print_dir(runtime: &Path) -> PathBuf {
    runtime.join("berilo")
}

/// `calcita`'s absolute path: the installed one, else the user's `~/.local/bin`.
pub fn calcita_path(home: Option<&Path>, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let system = PathBuf::from("/usr/bin/calcita");
    if exists(&system) {
        return Some(system);
    }
    let local = home?.join(".local/bin/calcita");
    exists(&local).then_some(local)
}

/// The command line that opens `file`: the program, then the file.
pub fn argv(program: &Path, file: &Path) -> Vec<OsString> {
    vec![program.as_os_str().to_owned(), file.as_os_str().to_owned()]
}

/// Writes `pdf` as a new 0600 file in `dir` (0700), temp name then rename,
/// and drops older printed files. Blocking: workers only.
pub fn write_pdf(dir: &Path, pdf: &[u8]) -> std::io::Result<PathBuf> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    prune(dir);
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let name = format!(
        "{PREFIX}{}-{stamp}-{}.pdf",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let path = dir.join(&name);
    berilo_core::store::write_private(&path, pdf).map(|()| path)
}

fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten().take(1000) {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > KEEP_FOR);
        if name.starts_with(PREFIX) && name.ends_with(".pdf") && old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Writes the PDF, then hands its path to `launch`.
pub fn open_pdf(
    dir: &Path,
    pdf: &[u8],
    launch: impl FnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<PathBuf> {
    let path = write_pdf(dir, pdf)?;
    launch(&path)?;
    Ok(path)
}

/// Starts `program file` detached: its own process group, no stdin or
/// output, the environment as it is. A thread reaps it.
pub fn spawn_detached(program: &Path, file: &Path) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    let mut args = argv(program, file).into_iter();
    let first = args.next().unwrap_or_default();
    let mut child = std::process::Command::new(first)
        .args(args)
        .process_group(0)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    std::thread::Builder::new()
        .name("berilo-print-reap".to_owned())
        .spawn(move || {
            let _ = child.wait();
        })
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("berilo-print-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn base64_decodes_the_standard_alphabet() {
        assert_eq!(decode_base64("", 10), Some(Vec::new()));
        assert_eq!(decode_base64("Zg==", 10), Some(b"f".to_vec()));
        assert_eq!(decode_base64("Zm8", 10), Some(b"fo".to_vec()));
        assert_eq!(decode_base64("Zm9vYmFy", 10), Some(b"foobar".to_vec()));
        assert_eq!(decode_base64("Zm9v YmFy", 10), None, "no spaces");
        assert_eq!(decode_base64("Z", 10), None);
        assert_eq!(decode_base64("Zm9vYmFy", 4), None, "over the cap");
    }

    #[test]
    fn a_result_must_hold_a_pdf() {
        assert_eq!(
            pdf_from_result(br#"{"data":"JVBERi0xLjQ="}"#),
            Some(b"%PDF-1.4".to_vec())
        );
        assert_eq!(
            pdf_from_result(br#"{"data":"Zm9vYmFy"}"#),
            None,
            "not a PDF"
        );
        assert_eq!(pdf_from_result(br#"{"data":7}"#), None);
        assert_eq!(pdf_from_result(b"nope"), None);
    }

    #[test]
    fn calcita_is_found_by_absolute_path() {
        let home = Path::new("/home/x");
        let both = |p: &Path| {
            p == Path::new("/usr/bin/calcita") || p == Path::new("/home/x/.local/bin/calcita")
        };
        assert_eq!(
            calcita_path(Some(home), both),
            Some(PathBuf::from("/usr/bin/calcita"))
        );
        let local = |p: &Path| p == Path::new("/home/x/.local/bin/calcita");
        assert_eq!(
            calcita_path(Some(home), local),
            Some(PathBuf::from("/home/x/.local/bin/calcita"))
        );
        assert_eq!(calcita_path(None, local), None);
        assert_eq!(
            argv(Path::new("/usr/bin/calcita"), Path::new("/run/a.pdf")),
            [
                OsString::from("/usr/bin/calcita"),
                OsString::from("/run/a.pdf")
            ]
        );
    }

    #[test]
    fn print_writes_pdf_then_opens_calcita() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir("open").join("berilo");
        let launched = RefCell::new(Vec::new());
        let opened = open_pdf(&dir, b"%PDF-1.4 body", |file| {
            launched
                .borrow_mut()
                .push(argv(Path::new("/usr/bin/calcita"), file));
            Ok(())
        });
        let Ok(path) = opened else {
            return Err(format!("print failed: {opened:?}").into());
        };
        assert_eq!(
            std::fs::read(&path).ok().as_deref(),
            Some(&b"%PDF-1.4 body"[..])
        );
        let mode = |p: &Path| {
            std::fs::metadata(p)
                .map(|m| std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o777)
                .ok()
        };
        assert_eq!(mode(&path), Some(0o600));
        assert_eq!(mode(&dir), Some(0o700));
        assert_eq!(launched.borrow().len(), 1);
        assert_eq!(launched.borrow()[0][1], path.as_os_str());
        let names: Vec<_> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(names.len(), 1, "no temp file is left: {names:?}");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap_or(&dir));
        Ok(())
    }
}
