//! Filesystem analysis independent of the GUI, so it can be tested on its own.
#![forbid(unsafe_code)]
use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const MAX_DIRECTORIES: usize = 100_000;
const MAX_RETAINED_PATH_BYTES: usize = 24 * 1024 * 1024;
const MAX_DEPTH: usize = 128;
const MAX_LARGE_FILES: usize = 200;
#[derive(Clone, Copy)]
struct Limits {
    directories: usize,
    depth: usize,
    files: usize,
}

#[derive(Clone, Debug)]
pub struct Drive {
    pub root: PathBuf,
    pub name: String,
    pub total: u64,
    pub free: u64,
    pub available: u64,
}
impl Drive {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.free)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Folders,
    Types,
    Files,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Apps,
    Video,
    Audio,
    Images,
    Documents,
    Archives,
    Development,
    Other,
}
impl Kind {
    pub const ALL: [Self; 8] = [
        Self::Apps,
        Self::Video,
        Self::Audio,
        Self::Images,
        Self::Documents,
        Self::Archives,
        Self::Development,
        Self::Other,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Apps => "Apps & libraries",
            Self::Video => "Video",
            Self::Audio => "Audio",
            Self::Images => "Images",
            Self::Documents => "Documents",
            Self::Archives => "Archives & disk images",
            Self::Development => "Development",
            Self::Other => "Other files",
        }
    }
    fn of(path: &Path) -> Self {
        match path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase()
            .as_str()
        {
            "exe" | "dll" | "msi" | "sys" | "appx" | "msix" => Self::Apps,
            "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "m4v" => Self::Video,
            "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "aiff" => Self::Audio,
            "jpg" | "jpeg" | "png" | "webp" | "heic" | "gif" | "bmp" | "tif" | "tiff" | "svg"
            | "raw" => Self::Images,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "rtf" | "odt"
            | "csv" => Self::Documents,
            "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "iso" | "vhd" | "vhdx" => Self::Archives,
            "rs" | "js" | "ts" | "tsx" | "jsx" | "py" | "cpp" | "c" | "h" | "java" | "cs"
            | "obj" | "pdb" | "rlib" | "lib" | "o" | "json" | "html" | "css" => Self::Development,
            _ => Self::Other,
        }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct TypeTotal {
    pub bytes: u64,
    pub files: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LargeFile {
    pub bytes: u64,
    pub path: PathBuf,
    pub kind: Kind,
}
#[derive(Debug)]
pub struct Directory {
    pub path: PathBuf,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub direct_bytes: u64,
    pub direct_files: u64,
    pub bytes: u64,
    pub files: u64,
}
impl Directory {
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| display_path(&self.path))
    }
}
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    pub unreadable: u64,
    pub skipped: u64,
    pub limited: u64,
}
impl Progress {
    pub fn omissions(&self) -> u64 {
        self.unreadable
            .saturating_add(self.skipped)
            .saturating_add(self.limited)
    }
}
#[derive(Debug)]
pub struct Report {
    pub directories: Vec<Directory>,
    pub largest: Vec<LargeFile>,
    pub types: [TypeTotal; 8],
    pub progress: Progress,
    pub cancelled: bool,
    pub elapsed: Duration,
}
impl Report {
    pub fn partial(&self) -> bool {
        self.cancelled || self.progress.omissions() > 0
    }
    pub fn children(&self, node: usize, query: &str) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        let mut children: Vec<_> = self.directories[node]
            .children
            .iter()
            .copied()
            .filter(|&i| {
                query.is_empty() || self.directories[i].name().to_lowercase().contains(&query)
            })
            .collect();
        children.sort_by(|&a, &b| {
            self.directories[b]
                .bytes
                .cmp(&self.directories[a].bytes)
                .then_with(|| self.directories[a].path.cmp(&self.directories[b].path))
        });
        children
    }
}

pub fn display_path(path: &Path) -> String {
    let value = path.to_string_lossy();
    if let Some(unc) = value.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else {
        value.strip_prefix(r"\\?\").unwrap_or(&value).to_string()
    }
}

fn skip(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let attrs = metadata.file_attributes();
        // Never traverse junctions/mount points, or recall cloud-only data.
        if metadata.is_dir() && attrs & 0x400 != 0 {
            return true;
        }
        if attrs & (0x1000 | 0x40000 | 0x400000) != 0 {
            return true;
        }
    }
    false
}

pub fn scan(
    root: &Path,
    cancel: &AtomicBool,
    progress: impl FnMut(&Progress),
) -> Result<Report, String> {
    scan_with_limits(
        root,
        cancel,
        progress,
        Limits {
            directories: MAX_DIRECTORIES,
            depth: MAX_DEPTH,
            files: MAX_LARGE_FILES,
        },
    )
}
fn scan_with_limits(
    root: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(&Progress),
    limits: Limits,
) -> Result<Report, String> {
    let started = Instant::now();
    let metadata =
        fs::symlink_metadata(root).map_err(|e| format!("Cannot read that folder: {e}"))?;
    if !metadata.is_dir() || skip(&metadata) {
        return Err(
            "Choose a local folder; directory links and offline cloud folders are not followed."
                .into(),
        );
    }
    let root = fs::canonicalize(root).map_err(|e| e.to_string())?;
    let mut report = Report {
        directories: vec![Directory {
            path: root,
            parent: None,
            children: Vec::new(),
            direct_bytes: 0,
            direct_files: 0,
            bytes: 0,
            files: 0,
        }],
        largest: Vec::new(),
        types: [TypeTotal::default(); 8],
        progress: Progress::default(),
        cancelled: false,
        elapsed: Duration::ZERO,
    };
    let mut pending = vec![(0, 0)];
    let mut retained_path_bytes = report.directories[0].path.as_os_str().len();
    let mut largest: BinaryHeap<Reverse<LargeFile>> = BinaryHeap::new();
    let mut last_progress = Instant::now();
    while let Some((node, depth)) = pending.pop() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        report.progress.folders += 1;
        let entries = match fs::read_dir(&report.directories[node].path) {
            Ok(entries) => entries,
            Err(e) => {
                if node == 0 {
                    return Err(format!("Cannot scan that folder: {e}"));
                }
                report.progress.unreadable += 1;
                continue;
            }
        };
        for entry in entries {
            if cancel.load(Ordering::Relaxed) {
                report.cancelled = true;
                break;
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    report.progress.unreadable += 1;
                    continue;
                }
            };
            let path = entry.path();
            // DirEntry metadata does not follow links. On Windows it reuses
            // enumeration metadata rather than opening each file individually.
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(_) => {
                    report.progress.unreadable += 1;
                    continue;
                }
            };
            if skip(&metadata) {
                report.progress.skipped += 1;
                continue;
            }
            if metadata.is_dir() {
                if report.directories.len() >= limits.directories
                    || depth >= limits.depth
                    || retained_path_bytes.saturating_add(path.as_os_str().len())
                        > MAX_RETAINED_PATH_BYTES
                {
                    report.progress.limited += 1;
                    continue;
                }
                let child = report.directories.len();
                retained_path_bytes = retained_path_bytes.saturating_add(path.as_os_str().len());
                report.directories.push(Directory {
                    path,
                    parent: Some(node),
                    children: Vec::new(),
                    direct_bytes: 0,
                    direct_files: 0,
                    bytes: 0,
                    files: 0,
                });
                report.directories[node].children.push(child);
                pending.push((child, depth + 1));
            } else if metadata.is_file() {
                let bytes = metadata.len();
                let kind = Kind::of(&path);
                report.progress.files += 1;
                report.progress.bytes = report.progress.bytes.saturating_add(bytes);
                let directory = &mut report.directories[node];
                directory.direct_files += 1;
                directory.direct_bytes = directory.direct_bytes.saturating_add(bytes);
                let total = &mut report.types[kind as usize];
                total.files += 1;
                total.bytes = total.bytes.saturating_add(bytes);
                if largest.len() < limits.files
                    || largest.peek().is_some_and(|entry| bytes > entry.0.bytes)
                {
                    largest.push(Reverse(LargeFile { bytes, path, kind }));
                    if largest.len() > limits.files {
                        largest.pop();
                    }
                }
            }
            if last_progress.elapsed() >= Duration::from_millis(250) {
                progress(&report.progress);
                last_progress = Instant::now();
            }
        }
    }
    // Parents are always allocated before children, so one reverse pass totals
    // the tree without recursion or a second walk of the filesystem.
    for node in (0..report.directories.len()).rev() {
        let directory = &mut report.directories[node];
        directory.bytes = directory.bytes.saturating_add(directory.direct_bytes);
        directory.files += directory.direct_files;
        if let Some(parent) = directory.parent {
            let (bytes, files) = (directory.bytes, directory.files);
            report.directories[parent].bytes =
                report.directories[parent].bytes.saturating_add(bytes);
            report.directories[parent].files += files;
        }
    }
    report.largest = largest.into_iter().map(|Reverse(file)| file).collect();
    report
        .largest
        .sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    report.elapsed = started.elapsed();
    Ok(report)
}

/// Largest-remainder apportionment: every block belongs to exactly one segment.
pub fn pool_counts(weights: &[u64], cells: usize) -> Vec<usize> {
    let total: u128 = weights.iter().map(|&n| n as u128).sum();
    if total == 0 {
        return vec![0; weights.len()];
    }
    let mut counts: Vec<_> = weights
        .iter()
        .map(|&n| (n as u128 * cells as u128 / total) as usize)
        .collect();
    let mut order: Vec<_> = (0..weights.len()).collect();
    order.sort_by_key(|&i| Reverse(weights[i] as u128 * cells as u128 % total));
    let remainder = cells - counts.iter().sum::<usize>();
    for &i in order.iter().take(remainder) {
        counts[i] += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "DriverDoc-storage-test-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn file(&self, path: &str, bytes: usize) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![b'x'; bytes]).unwrap();
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            // Delete only the explicitly created, unique test directory. Resolve
            // both paths first, and reject any target outside the temp root.
            if let (Ok(target), Ok(temp)) = (
                fs::canonicalize(&self.0),
                fs::canonicalize(std::env::temp_dir()),
            ) {
                if target.starts_with(&temp)
                    && target
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("DriverDoc-storage-test-"))
                {
                    let _ = fs::remove_dir_all(target);
                }
            }
        }
    }
    #[test]
    fn scan_totals_types_and_navigation_match_files_without_modifying_them() {
        let fixture = Fixture::new();
        fixture.file("a.bin", 4);
        fixture.file("Movie/clip.MP4", 17);
        fixture.file("Docs/note.txt", 9);
        fixture.file("Docs/sub/code.rs", 3);
        let report = scan(&fixture.0, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(report.directories[0].bytes, 33);
        assert_eq!(report.progress.bytes, 33);
        assert_eq!(report.progress.files, 4);
        assert_eq!(report.types[Kind::Video as usize].bytes, 17);
        assert_eq!(report.types[Kind::Documents as usize].bytes, 9);
        assert_eq!(
            report
                .children(0, "")
                .iter()
                .map(|&i| report.directories[i].bytes)
                .collect::<Vec<_>>(),
            vec![17, 12]
        );
        assert_eq!(report.children(0, "DOC").len(), 1);
        assert_eq!(report.largest[0].bytes, 17);
        assert!(!report.partial());
        assert_eq!(
            fs::read(fixture.0.join("Docs/sub/code.rs")).unwrap(),
            vec![b'x'; 3]
        );
    }
    #[test]
    fn cancellation_limits_and_invalid_roots_are_explicit() {
        let fixture = Fixture::new();
        fixture.file("one/two/data.txt", 3);
        fixture.file("other/data.bin", 4);
        let cancelled = scan(&fixture.0, &AtomicBool::new(true), |_| {}).unwrap();
        assert!(cancelled.cancelled && cancelled.partial());
        let limited = scan_with_limits(
            &fixture.0,
            &AtomicBool::new(false),
            |_| {},
            Limits {
                directories: 1,
                depth: 128,
                files: 200,
            },
        )
        .unwrap();
        assert_eq!(limited.directories.len(), 1);
        assert_eq!(limited.progress.limited, 2);
        assert!(limited.partial());
        assert!(scan(&fixture.0.join("missing"), &AtomicBool::new(false), |_| {}).is_err());
        assert!(
            scan(
                &fixture.0.join("one/two/data.txt"),
                &AtomicBool::new(false),
                |_| {}
            )
            .is_err()
        );
    }
    #[test]
    fn largest_file_retention_is_bounded_but_all_files_are_counted() {
        let fixture = Fixture::new();
        for i in 0..205 {
            fixture.file(&format!("file-{i}.bin"), i);
        }
        let report = scan(&fixture.0, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(report.progress.files, 205);
        assert_eq!(report.progress.bytes, (0..205).sum::<u64>());
        assert_eq!(report.largest.len(), 200);
        assert_eq!(report.largest[0].bytes, 204);
        assert_eq!(report.largest.last().unwrap().bytes, 5);
    }
    #[test]
    fn pixel_pool_conserves_area_and_handles_empty_and_large_values() {
        assert_eq!(pool_counts(&[1, 1, 1], 480), vec![160, 160, 160]);
        assert_eq!(pool_counts(&[0, 0], 480), vec![0, 0]);
        let counts = pool_counts(&[u64::MAX, u64::MAX, 0, 1], 480);
        assert_eq!(counts.iter().sum::<usize>(), 480);
        assert_eq!(counts[2], 0);
        assert!(counts[0].abs_diff(counts[1]) <= 1);
    }
}
