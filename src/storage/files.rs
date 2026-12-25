//! The config and language files, and writing a file in one step.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Longest language file read, in bytes.
const MAX_FILE: u64 = 1024 * 1024;

/// Writes a new content so that after a crash the file holds the old or the new one.
pub fn replace(path: &Path, content: impl AsRef<[u8]>) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let next = path.with_extension("tmp");
    // One a crash left behind may not be writable.
    match fs::remove_file(&next) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut file = File::create(&next)?;
    // Whoever could not read the old file cannot read the new one.
    match fs::metadata(path) {
        Ok(old) => file.set_permissions(old.permissions())?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    file.write_all(content.as_ref())?;
    file.sync_all()?;
    fs::rename(&next, path)
}

pub fn read_text(path: &Path) -> io::Result<String> {
    if fs::metadata(path)?.len() > MAX_FILE {
        return Err(io::Error::other("the file is larger than 1 MiB"));
    }
    fs::read_to_string(path)
}

/// What the plugin keeps of the records besides the records: the copies of damaged files, a
/// lockdown's records and files a crash left half written.
pub fn copies(data: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(data) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let copy = |name: &str| {
        name.starts_with("journal.damaged-")
            || name.starts_with("lockdown.")
            || name == "journal.tmp"
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_name().to_str().is_some_and(copy) {
            found.push(entry.path());
        }
    }
    Ok(found)
}

/// Writes the files that do not exist yet.
pub fn write_missing(folder: &Path, files: &[(&str, &str)]) -> io::Result<()> {
    for (name, text) in files {
        let path = folder.join(name);
        if !path.exists() {
            replace(&path, text)?;
        }
    }
    Ok(())
}

/// The language files of a folder as (language, content), and those that cannot be read.
pub fn languages(folder: &Path) -> (Vec<(String, String)>, Vec<String>) {
    let mut found = Vec::new();
    let mut problems = Vec::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|n| n.to_str()) else {
            continue;
        };
        match read_text(&path) {
            Ok(text) => found.push((name.to_owned(), text)),
            Err(e) => problems.push(format!("lang/{name}.json cannot be read: {e}")),
        }
    }
    found.sort();
    (found, problems)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A folder of its own that goes away with the test.
    pub struct Folder(PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!("soulbans-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Folder(path)
        }

        pub fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_replaced_file_keeps_its_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let folder = Folder::new("permissions");
        let file = folder.path().join("config.toml");
        replace(&file, "a").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        replace(&file, "b").unwrap();
        let mode = fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(
            (mode & 0o777, fs::read_to_string(&file).unwrap()),
            (0o600, "b".into())
        );
    }

    #[test]
    fn missing_files_are_written_and_existing_ones_kept() {
        let folder = Folder::new("files");
        let lang = folder.path().join("lang");
        write_missing(&lang, &[("en_us.json", "{}")]).unwrap();
        fs::write(lang.join("en_us.json"), "{\"a\":\"b\"}").unwrap();
        write_missing(&lang, &[("en_us.json", "{}"), ("de_de.json", "{}")]).unwrap();
        let (found, problems) = languages(&lang);
        assert!(problems.is_empty());
        assert_eq!(found[0].0, "de_de");
        assert_eq!(found[1].1, "{\"a\":\"b\"}");
    }
}
