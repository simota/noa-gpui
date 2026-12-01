//! Opening and saving files by their contents, the same way on the desktop and the
//! Web ([`FileTransfer`]).
//!
//! The desktop shows the OS's own open and save panels and reads or writes the files
//! itself. The Web has no file paths: an open shows the browser's file chooser and
//! reads the chosen files, and a save hands the contents to the browser as a download
//! (saved to the downloads folder, or where the user says if the browser asks).

use std::path::PathBuf;

/// A file a screen wants opened or saved, by its contents (see
/// [`crate::Screen::take_file_transfers`]). The answer comes back in
/// [`crate::Screen::file_transfer_finished`], one for each transfer, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum FileTransfer {
    /// Choose files and read them.
    Open {
        title: String,
        /// Named groups of extensions without the dot, such as `("CSV", ["csv"])`.
        /// Empty: any file.
        filters: Vec<(String, Vec<String>)>,
        /// Allow choosing more than one file.
        multiple: bool,
    },
    /// Write `contents` to a file the user names (desktop) or download it (Web).
    Save {
        title: String,
        /// The suggested name, such as `figures.csv`.
        file_name: String,
        filters: Vec<(String, Vec<String>)>,
        contents: Vec<u8>,
    },
}

impl FileTransfer {
    /// Choose one file with one of `extensions` (any file when empty).
    pub fn open(title: impl Into<String>, kind: impl Into<String>, extensions: &[&str]) -> Self {
        Self::Open {
            title: title.into(),
            filters: filters(kind.into(), extensions),
            multiple: false,
        }
    }

    /// Save `contents` as `file_name`, offering `extensions` (from the name when
    /// empty).
    pub fn save(
        title: impl Into<String>,
        file_name: impl Into<String>,
        kind: impl Into<String>,
        extensions: &[&str],
        contents: impl Into<Vec<u8>>,
    ) -> Self {
        let file_name = file_name.into();
        let mut extensions: Vec<&str> = extensions.to_vec();
        // As `Path::extension` reads it: a dotfile (`.bashrc`) or a name ending in a
        // dot has none.
        if extensions.is_empty()
            && let Some(extension) = std::path::Path::new(&file_name)
                .extension()
                .and_then(|e| e.to_str())
        {
            extensions.push(extension);
        }
        Self::Save {
            title: title.into(),
            filters: filters(kind.into(), &extensions),
            file_name,
            contents: contents.into(),
        }
    }

    /// Allow choosing more than one file (opens only).
    #[must_use]
    pub fn multiple(mut self, allow: bool) -> Self {
        if let Self::Open { multiple, .. } = &mut self {
            *multiple = allow;
        }
        self
    }

    pub fn is_save(&self) -> bool {
        matches!(self, Self::Save { .. })
    }
}

fn filters(kind: String, extensions: &[&str]) -> Vec<(String, Vec<String>)> {
    let extensions: Vec<String> = extensions
        .iter()
        .map(|e| e.trim_start_matches('.').to_owned())
        .filter(|e| !e.is_empty())
        .collect();
    if extensions.is_empty() {
        return Vec::new();
    }
    vec![(kind, extensions)]
}

/// A file read for [`FileTransfer::Open`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenedFile {
    /// The file's name, without its folder.
    pub name: String,
    /// Where it is (desktop only).
    pub path: Option<PathBuf>,
    pub contents: Vec<u8>,
}

impl OpenedFile {
    /// The contents as UTF-8 text, with a leading byte order mark dropped (spreadsheet
    /// software writes one). `None` when they are not UTF-8.
    pub fn text(&self) -> Option<&str> {
        let text = std::str::from_utf8(&self.contents).ok()?;
        Some(text.strip_prefix('\u{feff}').unwrap_or(text))
    }
}

/// How a [`FileTransfer`] ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileTransferResult {
    /// The files chosen, in the order the user chose them.
    Opened(Vec<OpenedFile>),
    /// The contents were written (desktop) or handed to the browser as a download
    /// (Web; the browser may still ask where to save it, and the user may still
    /// cancel there, which the page is not told).
    Saved {
        name: String,
        /// Where they were written (desktop only).
        path: Option<PathBuf>,
    },
    /// The user closed the panel or chooser without choosing.
    Cancelled,
    /// A chosen file could not be read or written; the reason, for showing.
    Failed(String),
}

/// The `accept` attribute of a file input for `filters`: each extension with its dot,
/// comma-separated (`.csv,.tsv`). Empty for any file.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn accept(filters: &[(String, Vec<String>)]) -> String {
    let mut accept: Vec<String> = Vec::new();
    for extension in filters.iter().flat_map(|(_, e)| e) {
        let extension = extension.trim_start_matches('.');
        if extension.is_empty() || extension == "*" {
            // A filter for any file: the chooser must not narrow.
            return String::new();
        }
        let extension = format!(".{}", extension.to_lowercase());
        if !accept.contains(&extension) {
            accept.push(extension);
        }
    }
    accept.join(",")
}

/// The media type a download of `file_name` is given, from its extension.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn media_type(file_name: &str) -> &'static str {
    let extension = file_name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "txt" | "log" => "text/plain",
        "json" => "application/json",
        "css" => "text/css",
        "html" | "htm" => "text/html",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// Results handed out in the order their transfers were started, whatever order
/// they end in (a save on the Web ends at once, an open when the user has chosen).
#[cfg(any(target_arch = "wasm32", test))]
#[derive(Debug)]
pub(crate) struct InOrder<T> {
    /// The ticket of the first slot.
    first: u64,
    slots: std::collections::VecDeque<Option<T>>,
}

#[cfg(any(target_arch = "wasm32", test))]
impl<T> Default for InOrder<T> {
    fn default() -> Self {
        Self {
            first: 0,
            slots: std::collections::VecDeque::new(),
        }
    }
}

#[cfg(any(target_arch = "wasm32", test))]
impl<T> InOrder<T> {
    /// A place for the next transfer's result; give its ticket to [`InOrder::fill`].
    pub(crate) fn reserve(&mut self) -> u64 {
        self.slots.push_back(None);
        self.first + self.slots.len() as u64 - 1
    }

    /// Put the result of `ticket`, unless it has one already (the first answer
    /// counts). Returns whether it was put.
    pub(crate) fn fill(&mut self, ticket: u64, result: T) -> bool {
        let Some(slot) = ticket
            .checked_sub(self.first)
            .and_then(|i| self.slots.get_mut(i as usize))
        else {
            return false;
        };
        if slot.is_some() {
            return false;
        }
        *slot = Some(result);
        true
    }

    pub(crate) fn is_filled(&self, ticket: u64) -> bool {
        ticket < self.first
            || self
                .slots
                .get((ticket - self.first) as usize)
                .is_some_and(Option::is_some)
    }

    /// The results ready to hand out: those at the front, up to the first that has
    /// not ended.
    pub(crate) fn take_ready(&mut self) -> Vec<T> {
        let mut ready = Vec::new();
        while let Some(Some(_)) = self.slots.front() {
            ready.extend(self.slots.pop_front().flatten());
            self.first += 1;
        }
        ready
    }
}

/// Read the files at `paths` (desktop). Fails on the first that cannot be read.
#[cfg(any(feature = "native", test))]
pub(crate) fn read_files(paths: &[PathBuf]) -> FileTransferResult {
    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        match std::fs::read(path) {
            Ok(contents) => files.push(OpenedFile {
                name: file_name(path),
                path: Some(path.clone()),
                contents,
            }),
            Err(e) => return FileTransferResult::Failed(format!("{}: {e}", file_name(path))),
        }
    }
    FileTransferResult::Opened(files)
}

/// Write `contents` to `path` (desktop).
#[cfg(any(feature = "native", test))]
pub(crate) fn write_file(path: PathBuf, contents: &[u8]) -> FileTransferResult {
    match std::fs::write(&path, contents) {
        Ok(()) => FileTransferResult::Saved {
            name: file_name(&path),
            path: Some(path),
        },
        Err(e) => FileTransferResult::Failed(format!("{}: {e}", file_name(&path))),
    }
}

#[cfg(any(feature = "native", test))]
fn file_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("noa-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn results_come_out_in_the_order_their_transfers_started() {
        let mut queue = InOrder::default();
        let open = queue.reserve();
        let save = queue.reserve();
        assert!(queue.fill(save, "saved"));
        assert!(
            queue.take_ready().is_empty(),
            "the open has not answered yet"
        );
        assert!(!queue.is_filled(open));
        assert!(queue.fill(open, "opened"));
        assert!(!queue.fill(open, "cancelled"), "the first answer counts");
        assert_eq!(queue.take_ready(), ["opened", "saved"]);
        assert!(queue.is_filled(open), "handed out");
        assert!(
            !queue.fill(save, "late"),
            "an answer after it was handed out"
        );
        let next = queue.reserve();
        assert_eq!(next, 2);
        assert!(queue.fill(next, "third"));
        assert_eq!(queue.take_ready(), ["third"]);
        assert!(queue.take_ready().is_empty());
    }

    #[test]
    fn the_constructors_build_filters_from_extensions() {
        let open = FileTransfer::open("Import", "CSV", &["csv", ".tsv"]);
        assert_eq!(
            open,
            FileTransfer::Open {
                title: "Import".into(),
                filters: vec![("CSV".into(), vec!["csv".into(), "tsv".into()])],
                multiple: false,
            }
        );
        assert!(!open.is_save());
        let any = FileTransfer::open("Choose", "Any", &[]).multiple(true);
        assert_eq!(
            any,
            FileTransfer::Open {
                title: "Choose".into(),
                filters: vec![],
                multiple: true,
            }
        );
        // From the suggested name when no extensions are given.
        let save = FileTransfer::save("Export", "figures.csv", "CSV", &[], "a,b");
        assert!(save.is_save());
        assert_eq!(
            save,
            FileTransfer::Save {
                title: "Export".into(),
                file_name: "figures.csv".into(),
                filters: vec![("CSV".into(), vec!["csv".into()])],
                contents: b"a,b".to_vec(),
            }
        );
        assert_eq!(save.clone().multiple(true), save, "saves stay single");
        // A dotfile or a name ending in a dot has no extension: any file goes.
        for name in [".bashrc", "archive.", "README"] {
            let FileTransfer::Save { filters, .. } = FileTransfer::save("E", name, "Any", &[], "")
            else {
                unreachable!()
            };
            assert_eq!(filters, Vec::<(String, Vec<String>)>::new(), "{name}");
        }
        let FileTransfer::Open { filters, .. } = FileTransfer::open("I", "Any", &["", "."]) else {
            unreachable!()
        };
        assert!(filters.is_empty(), "no empty extension is offered");
    }

    #[test]
    fn the_accept_attribute_lists_each_extension_once_with_its_dot() {
        let filters = vec![
            ("CSV".to_owned(), vec!["csv".to_owned(), ".TSV".to_owned()]),
            ("Text".to_owned(), vec!["txt".to_owned(), "csv".to_owned()]),
        ];
        assert_eq!(accept(&filters), ".csv,.tsv,.txt");
        assert_eq!(accept(&[]), "");
        let any = vec![("All".to_owned(), vec!["*".to_owned()])];
        assert_eq!(accept(&any), "", "a wildcard filter allows any file");
    }

    #[test]
    fn downloads_get_a_media_type_from_the_extension() {
        assert_eq!(media_type("figures.csv"), "text/csv");
        assert_eq!(media_type("REPORT.PDF"), "application/pdf");
        assert_eq!(media_type("notes"), "application/octet-stream");
        assert_eq!(media_type("archive.tar.zst"), "application/octet-stream");
    }

    #[test]
    fn text_drops_the_byte_order_mark_and_refuses_other_encodings() {
        let file = |contents: &[u8]| OpenedFile {
            name: "a.csv".into(),
            path: None,
            contents: contents.to_vec(),
        };
        assert_eq!(file(b"\xef\xbb\xbfRegion,Jan").text(), Some("Region,Jan"));
        assert_eq!(file("北,1".as_bytes()).text(), Some("北,1"));
        assert_eq!(file(b"\xff\xfeR\0").text(), None);
    }

    #[test]
    fn files_are_read_and_written_with_their_names() {
        let dir = temp_dir("rw");
        let path = dir.join("figures.csv");
        assert_eq!(
            write_file(path.clone(), b"Region,Jan\nNorth,1\n"),
            FileTransferResult::Saved {
                name: "figures.csv".into(),
                path: Some(path.clone()),
            }
        );
        let other = dir.join("more.csv");
        std::fs::write(&other, "x").unwrap();
        assert_eq!(
            read_files(&[path.clone(), other.clone()]),
            FileTransferResult::Opened(vec![
                OpenedFile {
                    name: "figures.csv".into(),
                    path: Some(path.clone()),
                    contents: b"Region,Jan\nNorth,1\n".to_vec(),
                },
                OpenedFile {
                    name: "more.csv".into(),
                    path: Some(other),
                    contents: b"x".to_vec(),
                },
            ])
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_cannot_be_read_or_written_fails_with_its_name() {
        let dir = temp_dir("fail");
        let missing = dir.join("missing.csv");
        let FileTransferResult::Failed(reason) = read_files(&[missing]) else {
            panic!("reading a missing file must fail");
        };
        assert!(reason.starts_with("missing.csv: "), "{reason}");
        let FileTransferResult::Failed(reason) = write_file(dir.join("no/such/dir.csv"), b"")
        else {
            panic!("writing into a missing folder must fail");
        };
        assert!(reason.starts_with("dir.csv: "), "{reason}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
