//! rhun command handler for Markdown PDF exports.

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use markdown_pdf::{render, Options, Paper};
use rhun_ext::notify::{Note, ProgressWhere, Severity};
use rhun_ext::quick::{QuickEvent, Step};
use rhun_ext::{run, Doc, Event, Ext, Feature, Handler, Invocation, MenuTarget, Opened, Settings};

#[derive(Clone)]
struct Source {
    key: String,
    path: Option<PathBuf>,
    doc: Option<Doc>,
}

#[derive(Default)]
struct Shell {
    docs: HashMap<Doc, Opened>,
    settings: Settings,
    project: Option<PathBuf>,
    busy: Arc<Mutex<HashSet<String>>>,
    prompts: HashMap<u64, Source>,
}

impl Handler for Shell {
    fn ready(&mut self, _ext: &Ext, project: Option<&str>) {
        self.project = project.map(PathBuf::from);
    }

    fn event(&mut self, _ext: &Ext, ev: &Event) {
        if let Some(opened) = Opened::parse(ev) {
            self.docs.insert(opened.doc, opened);
        } else if ev.name == "closed" {
            self.docs.remove(&ev.num(0));
        }
    }

    fn setting(&mut self, _ext: &Ext, key: &str, value: &str) {
        self.settings.update(key, value);
    }

    fn invoke(&mut self, ext: &Ext, inv: &Invocation) {
        if inv.name != "export" && inv.name != "export_as" {
            return;
        }
        let Some(source) = source_for(inv, &self.docs) else {
            message(
                ext,
                Severity::Warning,
                "Open a Markdown document to export.",
                None,
            );
            return;
        };
        if inv.name == "export_as" {
            let default = source
                .path
                .as_ref()
                .map(|p| default_output(p).display().to_string())
                .unwrap_or_else(|| "Untitled.pdf".to_string());
            if ext.has(Feature::QuickInput) {
                match ext.quick(&Step::input("Export PDF as").value(None, &default)) {
                    Ok(q) => {
                        self.prompts.insert(q, source);
                    }
                    Err(e) => message(
                        ext,
                        Severity::Error,
                        &format!("Cannot ask for output path: {e}"),
                        None,
                    ),
                }
            } else {
                let ext = ext.clone();
                let project = self.project.clone();
                let opts = options_from(&self.settings);
                let busy = self.busy.clone();
                std::thread::spawn(move || {
                    match ext.ask(&format!("PDF output path ({default})")) {
                        Ok(Some(value)) => {
                            let value = if value.trim().is_empty() {
                                default
                            } else {
                                value
                            };
                            start_export(ext, source, Some(value), project, opts, busy);
                        }
                        Ok(None) => {}
                        Err(e) => message(
                            &ext,
                            Severity::Error,
                            &format!("Cannot ask for output path: {e}"),
                            None,
                        ),
                    }
                });
            }
        } else {
            start_export(
                ext.clone(),
                source,
                None,
                self.project.clone(),
                options_from(&self.settings),
                self.busy.clone(),
            );
        }
    }

    fn quick_event(&mut self, ext: &Ext, q: u64, ev: QuickEvent) {
        match ev {
            QuickEvent::Accept { text, .. } => {
                let _ = ext.quick_close(q);
                if let Some(source) = self.prompts.remove(&q) {
                    start_export(
                        ext.clone(),
                        source,
                        Some(text),
                        self.project.clone(),
                        options_from(&self.settings),
                        self.busy.clone(),
                    );
                }
            }
            QuickEvent::Hide => {
                self.prompts.remove(&q);
            }
            _ => {}
        }
    }
}

fn markdown(path: Option<&Path>, lang: &str) -> bool {
    match path {
        Some(path) => path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "md" | "markdown" | "mdown" | "mkd"
                )
            }),
        None => lang.eq_ignore_ascii_case("markdown"),
    }
}

fn menu_source(target: &MenuTarget) -> Option<(Option<Doc>, Option<PathBuf>)> {
    match target.kind.as_str() {
        "file" => Some((None, Some(PathBuf::from(target.path()?)))),
        "tab" if target.fields.first().is_some_and(|s| s == "doc") => {
            let doc = target.fields.get(1)?.parse().ok()?;
            let path = target.path().map(PathBuf::from);
            Some((Some(doc), path))
        }
        _ => None,
    }
}

fn source_for(inv: &Invocation, docs: &HashMap<Doc, Opened>) -> Option<Source> {
    let (doc, target_path) = inv
        .target()
        .and_then(|(t, _)| menu_source(&t))
        .unwrap_or((Some(inv.doc), None));
    let opened = doc.and_then(|id| docs.get(&id)).or_else(|| {
        target_path
            .as_ref()
            .and_then(|path| docs.values().find(|o| Path::new(&o.path) == path))
    });
    let path = target_path.or_else(|| {
        opened
            .filter(|o| o.path != "-")
            .map(|o| PathBuf::from(&o.path))
    });
    let lang = opened.map_or("", |o| o.lang.as_str());
    if !markdown(path.as_deref(), lang) {
        return None;
    }
    let key = path
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("doc:{}", doc.unwrap_or(0)));
    Some(Source {
        key,
        path,
        doc: opened.map(|o| o.doc),
    })
}

fn default_output(path: &Path) -> PathBuf {
    path.with_extension("pdf")
}

fn as_output(input: &str, source: &Source) -> Result<PathBuf, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Enter a PDF output path.".into());
    }
    let path = PathBuf::from(trimmed);
    let path = if path.is_absolute() {
        path
    } else if let Some(parent) = source.path.as_ref().and_then(|p| p.parent()) {
        parent.join(path)
    } else {
        path
    };
    // Always a .pdf: a name such as "notes.md" must never replace the Markdown source.
    let is_pdf = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if is_pdf {
        return Ok(path);
    }
    let Some(name) = path.file_name() else {
        return Err("Enter a PDF output path.".into());
    };
    let mut name = name.to_os_string();
    name.push(".pdf");
    Ok(path.with_file_name(name))
}

fn options_from(settings: &Settings) -> Options {
    Options {
        paper: Paper::parse(&settings.string("paper", "a4")).unwrap_or(Paper::A4),
        margin_mm: settings.int("margin", 20).clamp(5, 50) as u32,
        font_size_pt: settings.int("font_size", 11).clamp(8, 16) as u32,
        font_family: settings.string("font", ""),
        toc: settings.bool("toc", false),
        page_numbers: settings.bool("page_numbers", true),
    }
}

fn start_export(
    ext: Ext,
    source: Source,
    output: Option<String>,
    project: Option<PathBuf>,
    opts: Options,
    busy: Arc<Mutex<HashSet<String>>>,
) {
    let requested = match output {
        Some(path) => match as_output(&path, &source) {
            Ok(path) => Some(path),
            Err(e) => {
                message(&ext, Severity::Warning, &e, None);
                return;
            }
        },
        None => source.path.as_ref().map(|p| default_output(p)),
    };
    {
        let mut active = busy.lock().unwrap();
        if !active.insert(source.key.clone()) {
            message(
                &ext,
                Severity::Warning,
                "A PDF export for this document is already running.",
                None,
            );
            return;
        }
    }
    std::thread::spawn(move || {
        let filename = requested
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled.pdf".into());
        let progress = if ext.has(Feature::Progress) {
            ext.progress(
                ProgressWhere::Status,
                false,
                &format!("Exporting {filename}…"),
            )
            .ok()
        } else {
            None
        };
        let result = export(
            &ext,
            &source,
            requested.as_deref(),
            project.as_deref(),
            &opts,
        );
        if let Some(p) = progress {
            let _ = ext.progress_end(p);
        }
        match result {
            Ok((path, fallback)) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let folder = path
                    .parent()
                    .unwrap_or(Path::new("."))
                    .display()
                    .to_string();
                let detail = if fallback {
                    format!("Saved in {folder} (project write unavailable)")
                } else {
                    folder
                };
                message(
                    &ext,
                    Severity::Info,
                    &format!("Exported {name}"),
                    Some(&detail),
                );
            }
            Err(e) => message(&ext, Severity::Error, &short_error(&e), None),
        }
        busy.lock().unwrap().remove(&source.key);
    });
}

fn export(
    ext: &Ext,
    source: &Source,
    requested: Option<&Path>,
    project: Option<&Path>,
    opts: &Options,
) -> Result<(PathBuf, bool), String> {
    let markdown = if let Some(doc) = source.doc {
        let (text, _) = ext
            .text(doc)
            .map_err(|e| format!("Cannot read document: {e}"))?;
        String::from_utf8(text).map_err(|e| format!("Document is not UTF-8: {e}"))?
    } else {
        fs::read_to_string(source.path.as_ref().ok_or("No source file")?)
            .map_err(|e| format!("Cannot read Markdown file: {e}"))?
    };
    let pdf = render(
        &markdown,
        source.path.as_ref().and_then(|p| p.parent()),
        opts,
    )?;
    if let Some(path) = requested {
        if inside_project(path, project) && atomic_write(path, &pdf).is_ok() {
            return Ok((path.to_path_buf(), false));
        }
    }
    let state = std::env::var_os("RHUN_STATE")
        .map(PathBuf::from)
        .ok_or("RHUN_STATE is unavailable")?;
    let fallback = state.join("exports").join(
        requested
            .and_then(|p| p.file_name())
            .unwrap_or_else(|| std::ffi::OsStr::new("Untitled.pdf")),
    );
    fs::create_dir_all(fallback.parent().unwrap())
        .map_err(|e| format!("Cannot create exports folder: {e}"))?;
    atomic_write(&fallback, &pdf).map_err(|e| format!("Cannot write PDF: {e}"))?;
    Ok((fallback, true))
}

fn inside_project(path: &Path, project: Option<&Path>) -> bool {
    let Some(project) = project else {
        return false;
    };
    let Some(parent) = path.parent() else {
        return false;
    };
    let (Ok(root), Ok(parent)) = (project.canonicalize(), parent.canonicalize()) else {
        return false;
    };
    parent.starts_with(root)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::other("no output folder"))?;
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::other("no output name"))?;
    let mut count = 0u32;
    loop {
        let temp = parent.join(format!(
            ".{}.{}.{}.tmp",
            name.to_string_lossy(),
            std::process::id(),
            count
        ));
        count += 1;
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(mut file) => {
                let result = (|| {
                    file.write_all(bytes)?;
                    file.sync_all()?;
                    drop(file);
                    replace(&temp, path)
                })();
                if result.is_err() {
                    let _ = fs::remove_file(&temp);
                }
                return result;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && count < 100 => continue,
            Err(e) => return Err(e),
        }
    }
}

#[cfg(not(windows))]
fn replace(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::rename(from, to)
}

#[cfg(windows)]
fn replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        #[link_name = "MoveFileExW"]
        fn move_file_ex_w(from: *const u16, to: *const u16, flags: u32) -> i32;
    }
    let from: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
    let to: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
    // MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH
    if unsafe { move_file_ex_w(from.as_ptr(), to.as_ptr(), 0x9) } == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn short_error(error: &str) -> String {
    let mut out = error.lines().take(6).collect::<Vec<_>>().join("\n");
    if out.len() > 1800 {
        out.truncate(out.floor_char_boundary(1800));
    }
    out
}

fn message(ext: &Ext, severity: Severity, text: &str, detail: Option<&str>) {
    if ext.has(Feature::Notify) {
        let mut note = Note::new(text);
        if let Some(detail) = detail {
            note = note.detail(detail);
        }
        if ext.notify(severity, &note).is_ok() {
            return;
        }
    }
    let fallback = detail.map_or_else(|| text.to_string(), |d| format!("{text}: {d}"));
    let _ = ext.toast(&fallback);
}

fn main() {
    if let Err(e) = run(
        &[
            Feature::CommandArgs,
            Feature::Notify,
            Feature::Progress,
            Feature::QuickInput,
        ],
        Shell::default(),
    ) {
        eprintln!("markdown-pdf: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_and_markdown() {
        assert!(markdown(Some(Path::new("note.MD")), "-"));
        assert!(markdown(None, "Markdown"));
        assert!(!markdown(Some(Path::new("note.txt")), "Markdown"));
        assert_eq!(
            default_output(Path::new("/tmp/note.md")),
            Path::new("/tmp/note.pdf")
        );
        let source = Source {
            key: "x".into(),
            path: Some("/tmp/note.md".into()),
            doc: None,
        };
        assert_eq!(
            as_output("other", &source).unwrap(),
            Path::new("/tmp/other.pdf")
        );
        assert_eq!(
            as_output("sub/other.PDF", &source).unwrap(),
            Path::new("/tmp/sub/other.PDF")
        );
        assert_eq!(
            as_output("note.md", &source).unwrap(),
            Path::new("/tmp/note.md.pdf")
        );
        assert_eq!(
            as_output("v1.2", &source).unwrap(),
            Path::new("/tmp/v1.2.pdf")
        );
        assert!(as_output("", &source).is_err());
    }

    #[test]
    fn settings_are_mapped() {
        let mut settings = Settings::default();
        settings.update("paper", "letter");
        settings.update("margin", "50");
        settings.update("font_size", "9");
        settings.update("font", "Example");
        settings.update("toc", "yes");
        settings.update("page_numbers", "no");
        assert_eq!(
            options_from(&settings),
            Options {
                paper: Paper::Letter,
                margin_mm: 50,
                font_size_pt: 9,
                font_family: "Example".into(),
                toc: true,
                page_numbers: false
            }
        );
    }

    #[test]
    fn menu_targets() {
        let t = MenuTarget::parse("file /tmp/a b.md");
        assert_eq!(menu_source(&t), Some((None, Some("/tmp/a b.md".into()))));
        let t = MenuTarget::parse("tab doc 4 /tmp/a b.md");
        assert_eq!(menu_source(&t), Some((Some(4), Some("/tmp/a b.md".into()))));
        assert_eq!(menu_source(&MenuTarget::parse("editor 1 1 1 1 1")), None);
    }
}
