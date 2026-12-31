//! Open Lenovo's own controls only on an explicit request from Home.

#[cfg(any(windows, test))]
use std::path::{Path, PathBuf};

#[cfg(windows)]
const PROGRAM_FILES: &str = r"C:\Program Files";

#[cfg(any(windows, test))]
fn version(name: &str) -> Option<Vec<u32>> {
    name.split('.')
        .map(|part| {
            if part.bytes().all(|b| b.is_ascii_digit()) {
                part.parse().ok()
            } else {
                None
            }
        })
        .collect()
}

#[cfg(any(windows, test))]
fn installation(program_files: &Path) -> Option<PathBuf> {
    use cometa_core::file_set::check_path;

    // Check each component before descending. On Windows this also excludes
    // junctions and other reparse points, even when they look like folders.
    check_path(program_files, true).ok()?;
    let lenovo = program_files.join("Lenovo");
    check_path(&lenovo, true).ok()?;
    let space = lenovo.join("LegionSpace");
    check_path(&space, true).ok()?;
    std::fs::read_dir(space)
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let number = version(entry.file_name().to_str()?)?;
            check_path(&entry.path(), true).ok()?;
            let exe = entry.path().join("LegionSpace.exe");
            check_path(&exe, false).ok()?;
            Some((number, exe))
        })
        .max()
        .map(|(_, exe)| exe)
}

#[cfg(windows)]
pub(super) fn available() -> bool {
    installation(Path::new(PROGRAM_FILES)).is_some()
}

#[cfg(windows)]
pub(super) fn open() -> bool {
    // Recheck at launch. Never accept a command, path or arguments from the UI.
    let Some(exe) = installation(Path::new(PROGRAM_FILES)) else {
        return false;
    };
    let Some(directory) = exe.parent() else {
        return false;
    };
    cometa_core::proc::command(&exe)
        .current_dir(directory)
        .spawn()
        .is_ok()
}

#[cfg(not(windows))]
pub(super) fn available() -> bool {
    false
}

#[cfg(not(windows))]
pub(super) fn open() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[cfg(windows)]
    #[test]
    #[ignore = "requires Lenovo Legion Space installed, no launch"]
    fn legion_space_found_without_starting_it() {
        assert!(available());
    }

    #[cfg(not(windows))]
    #[test]
    fn unavailable_outside_windows() {
        assert!(!available());
        assert!(!open());
    }

    #[test]
    fn only_dotted_decimal_versions() {
        assert_eq!(version("1.2.10.0"), Some(vec![1, 2, 10, 0]));
        for name in [
            "", ".", "..", ".1", "1.", "1..2", "+2", "2 beta", "1/2", "１",
        ] {
            assert_eq!(version(name), None, "{name}");
        }
    }

    #[test]
    fn selects_latest_complete_installation_numerically() {
        let root = tempfile::tempdir().unwrap();
        let space = root.path().join("Lenovo").join("LegionSpace");
        assert_eq!(installation(root.path()), None);
        for name in ["1.9", "1.10", "9-beta"] {
            let dir = space.join(name);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("LegionSpace.exe"), []).unwrap();
        }
        fs::create_dir_all(space.join("2.0").join("LegionSpace.exe")).unwrap();
        fs::write(space.join("LegionSpace.exe"), []).unwrap();
        assert_eq!(
            installation(root.path()),
            Some(space.join("1.10").join("LegionSpace.exe"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn rejects_links_in_folders_and_executable() {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir().unwrap();
        let space = root.path().join("Lenovo").join("LegionSpace");
        let other = root.path().join("other");
        fs::create_dir_all(other.join("1.0")).unwrap();
        let exe = other.join("1.0").join("LegionSpace.exe");
        fs::write(&exe, []).unwrap();
        fs::create_dir(space.parent().unwrap()).unwrap();
        symlink(&other, &space).unwrap();
        assert_eq!(installation(root.path()), None);
        fs::remove_file(&space).unwrap();
        fs::create_dir_all(space.join("2.0")).unwrap();
        symlink(other.join("1.0"), space.join("1.0")).unwrap();
        symlink(&exe, space.join("2.0").join("LegionSpace.exe")).unwrap();
        assert_eq!(installation(root.path()), None);
    }
}
