//! PDF through Typst, embedded as a library (ported from ezwrite).
//!
//! The export tree becomes Typst source in which every string of the document is escaped, and is
//! compiled in a world that holds only what it was handed, against fonts held in memory: no
//! network, no system fonts, no file access, no date.

mod markup;
mod preview;

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::OnceLock;

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;

use crate::ir::Export;
use crate::template::{TypstSrc, DOCUMENT_TYP, FONTS};
use crate::{Assets, Template};

pub use preview::{document, page_texts, Document, Mark, Rendered};

const API: &str = include_str!("../../typst/en.typ");

/// A compile's stack: Typst recurses with the nesting of what it sets.
const STACK: usize = 16 << 20;

struct Shared {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
}

fn shared() -> &'static Shared {
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(|| {
        let fonts: Vec<Font> = FONTS.iter().flat_map(|d| Font::iter(Bytes::new(*d))).collect();
        Shared { library: LazyHash::new(Library::default()), book: LazyHash::new(FontBook::from_fonts(&fonts)), fonts }
    })
}

fn id_of(path: &str) -> Option<FileId> {
    Some(RootedPath::new(VirtualRoot::Project, VirtualPath::new(path).ok()?).intern())
}

/// The files a compile can see: those put here, and no others.
struct MemWorld {
    shared: &'static Shared,
    main: FileId,
    files: HashMap<FileId, Bytes>,
}

impl MemWorld {
    fn new(main: String, template: &Template, images: Vec<(String, &[u8])>) -> Result<MemWorld, String> {
        let mut files = HashMap::new();
        let mut put = |path: &str, bytes: Bytes| {
            if let Some(id) = id_of(path) {
                files.insert(id, bytes);
            }
        };
        let text = |s: &str| Bytes::new(s.as_bytes().to_vec());
        // A user's own files first: none can take the place of a generated one.
        let source = match &template.typst {
            TypstSrc::User { main, files } => {
                for (path, bytes) in files {
                    put(path, Bytes::new(bytes.clone()));
                }
                main.as_str()
            }
            // A built-in without a design of its own yet is set as a Document.
            TypstSrc::Builtin("") => DOCUMENT_TYP,
            TypstSrc::Builtin(source) => source,
        };
        put("template.typ", text(source));
        put("en.typ", text(API));
        for (path, bytes) in images {
            put(&path, Bytes::new(bytes.to_vec()));
        }
        put("main.typ", Bytes::new(main.into_bytes()));
        let main = id_of("main.typ").ok_or("main.typ is not a path")?;
        Ok(MemWorld { shared: shared(), main, files })
    }
}

impl World for MemWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.shared.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        &self.shared.book
    }
    fn main(&self) -> FileId {
        self.main
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        let text = String::from_utf8(self.file(id)?.to_vec()).map_err(|_| FileError::InvalidUtf8)?;
        Ok(Source::new(id, text))
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        // A package's id has a root of its own, so it is never among these.
        self.files.get(&id).cloned().ok_or(FileError::AccessDenied)
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.shared.fonts.get(index).cloned()
    }
    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

/// Forgets what Typst memoised and has not used for `max_age` calls: a long-lived reader's compiles
/// must not pile up.
pub fn evict_cache(max_age: usize) {
    typst::comemo::evict(max_age);
}

/// What `work` gives, with a panic inside it as an error.
fn guarded<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|panic| {
        let message = panic.downcast_ref::<&str>().map(ToString::to_string).or_else(|| panic.downcast_ref::<String>().cloned());
        Err(format!("Typst failed: {}", message.unwrap_or_default()))
    })
}

fn messages(errors: impl IntoIterator<Item = typst::diag::SourceDiagnostic>) -> String {
    errors.into_iter().map(|e| e.message.to_string()).collect::<Vec<_>>().join("; ")
}

/// The pages of `e` set in `t`, and its headings; compiled on a thread of its own.
fn compile(e: &Export, t: &Template, a: &Assets) -> Result<(PagedDocument, Vec<markup::Head>), String> {
    let work = || {
        guarded(|| {
            let generated = markup::generate(e, t, a);
            let world = MemWorld::new(generated.main, t, generated.images)?;
            let pages = typst::compile::<PagedDocument>(&world).output.map_err(messages)?;
            Ok((pages, generated.headings))
        })
    };
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(STACK).spawn_scoped(scope, work);
        let thread = thread.map_err(|error| format!("Typst failed: {error}"))?;
        thread.join().unwrap_or_else(|_| Err("Typst failed: the compile thread died".to_string()))
    })
}
