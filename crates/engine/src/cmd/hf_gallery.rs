//! Saved headers and footers: Insert › Header › Save Selection to Header Gallery (and the
//! footer's), as in Word's Header and Footer galleries.
//!
//! The saved entries belong to the user, not to a document: they are kept in one file in the
//! settings folder (`header-footer-gallery.json`), which the desktop app names at startup with
//! [`set_store_path`]. Without a path (the web, the CLI, tests) they last as long as the process.
//! Each entry is a [`Fragment`]: its blocks with the pictures and text box stories they show, so a
//! logo comes back with its header.
//!
//! The file is read once and cached; every change writes it again whole (to a temporary file
//! that then replaces it). A file that can't be read is left alone and the gallery starts
//! empty, so a damaged file is never overwritten until the user saves something.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wordcraft_doc::edit::Fragment;
use wordcraft_doc::{Paragraph, PartKind, StoryRef, para_block};

use crate::{CmdError, CmdResult, CommandSpec, Selection, Session, p};

/// The file's name in the settings folder.
pub const STORE_FILE: &str = "header-footer-gallery.json";
/// Largest store file read (pictures are inside it).
const MAX_STORE: u64 = 256 << 20;
/// Most entries per gallery.
pub const MAX_ENTRIES: usize = 200;
/// Longest name or category, in characters.
const MAX_NAME: usize = 120;
/// The category an entry gets when none is given, as in Word.
pub const DEFAULT_CATEGORY: &str = "General";

/// One saved header or footer.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub description: String,
    pub content: Fragment,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Store {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    headers: BTreeMap<String, Entry>,
    #[serde(default)]
    footers: BTreeMap<String, Entry>,
}

impl Store {
    fn gallery(&self, header: bool) -> &BTreeMap<String, Entry> {
        if header { &self.headers } else { &self.footers }
    }
    fn gallery_mut(&mut self, header: bool) -> &mut BTreeMap<String, Entry> {
        if header { &mut self.headers } else { &mut self.footers }
    }
}

struct State {
    store: Store,
    /// Bumped on every change, for previews keyed by it.
    revision: u64,
    loaded: bool,
}

static PATH: OnceLock<PathBuf> = OnceLock::new();
static STATE: Mutex<State> = Mutex::new(State { store: Store { version: 0, headers: BTreeMap::new(), footers: BTreeMap::new() }, revision: 0, loaded: false });

/// Keep the galleries in `path` for this process. Fails when a path was already set.
pub fn set_store_path(path: PathBuf) -> Result<(), String> {
    PATH.set(path).map_err(|_| "the header and footer gallery file was already chosen".into())
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut guard = STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !guard.loaded {
        guard.loaded = true;
        if let Some(store) = PATH.get().and_then(|p| read_store(p)) {
            guard.store = store;
        }
    }
    f(&mut guard)
}

#[cfg(not(target_arch = "wasm32"))]
fn read_store(path: &std::path::Path) -> Option<Store> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_STORE {
        log::warn!("{} is larger than {MAX_STORE} bytes; the header and footer galleries start empty", path.display());
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    match serde_json::from_slice(&bytes) {
        Ok(store) => Some(store),
        Err(e) => {
            log::warn!("{} can't be read ({e}); the header and footer galleries start empty", path.display());
            None
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn read_store(_: &std::path::Path) -> Option<Store> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn write_store(store: &Store) -> Result<(), CmdError> {
    let Some(path) = PATH.get() else { return Ok(()) };
    let bytes = serde_json::to_vec(store).map_err(|e| CmdError::Failed(format!("the gallery couldn't be saved: {e}")))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| CmdError::Failed(format!("{}: {e}", dir.display())))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &bytes).map_err(|e| CmdError::Failed(format!("{}: {e}", tmp.display())))?;
    std::fs::rename(&tmp, path).map_err(|e| CmdError::Failed(format!("{}: {e}", path.display())))
}

#[cfg(target_arch = "wasm32")]
fn write_store(_: &Store) -> Result<(), CmdError> {
    Ok(())
}

/// A saved entry as the menus list it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub category: String,
}

/// The saved headers (or footers), by category then name.
pub fn list(header: bool) -> Vec<Listed> {
    with_state(|st| {
        let mut v: Vec<Listed> = st.store.gallery(header).iter().map(|(n, e)| Listed { name: n.clone(), category: category_of(e) }).collect();
        v.sort_by(|a, b| a.category.to_lowercase().cmp(&b.category.to_lowercase()).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        v
    })
}

/// The saved entry `name`, for a preview.
pub fn entry(header: bool, name: &str) -> Option<Entry> {
    with_state(|st| st.store.gallery(header).get(name).cloned())
}

/// Changes with every save or delete.
pub fn revision() -> u64 {
    with_state(|st| st.revision)
}

fn category_of(e: &Entry) -> String {
    if e.category.trim().is_empty() { DEFAULT_CATEGORY.to_string() } else { e.category.clone() }
}

fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect::<String>().trim().to_string()
}

fn label(header: bool) -> &'static str {
    if header { "header" } else { "footer" }
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("insert.saveHeaderToGallery", "Save Selection to Header Gallery", "Insert › Header & Footer › Header", |s, v| save(s, v, true))
            .params(r#"{"name": string, "category"?: string (default "General"), "description"?: string, "replace"?: bool} (the selection; with none, the whole header the caret is in or its page shows) → {"saved", "entries"}; kept for every document"#)
            .pure(),
        CommandSpec::new("insert.saveFooterToGallery", "Save Selection to Footer Gallery", "Insert › Header & Footer › Footer", |s, v| save(s, v, false))
            .params(r#"{"name": string, "category"?: string (default "General"), "description"?: string, "replace"?: bool} (the selection; with none, the whole footer the caret is in or its page shows) → {"saved", "entries"}; kept for every document"#)
            .pure(),
        CommandSpec::new("insert.deleteHeaderFromGallery", "Delete Saved Header", "Insert › Header & Footer › Header", |s, v| delete(s, v, true))
            .params(r#"{"name": string}"#)
            .pure(),
        CommandSpec::new("insert.deleteFooterFromGallery", "Delete Saved Footer", "Insert › Header & Footer › Footer", |s, v| delete(s, v, false))
            .params(r#"{"name": string}"#)
            .pure(),
        CommandSpec::new("insert.headerGallery", "Header Gallery", "Insert › Header & Footer › Header", |_, _| Ok(listing(true)))
            .params(r#"{} → {"entries": [{"name", "category"}]} (insert one with insert.header {"gallery": name})"#)
            .pure(),
        CommandSpec::new("insert.footerGallery", "Footer Gallery", "Insert › Header & Footer › Footer", |_, _| Ok(listing(false)))
            .params(r#"{} → {"entries": [{"name", "category"}]} (insert one with insert.footer {"gallery": name})"#)
            .pure(),
    ]
}

fn listing(header: bool) -> Value {
    let entries: Vec<Value> = list(header).into_iter().map(|l| json!({"name": l.name, "category": l.category})).collect();
    json!({"entries": entries})
}

/// The header (footer) to save whole when nothing is selected: the one the caret is in, else
/// the one the caret's page shows.
fn whole_story(s: &mut Session, header: bool) -> Option<u32> {
    let kind = if header { PartKind::Header } else { PartKind::Footer };
    if let StoryRef::Part(id) = s.sel.focus.story {
        return s.doc.parts.get(&id).filter(|p| p.kind == kind).map(|_| id);
    }
    super::insert::shown_hf_part(s, header)
}

fn save(s: &mut Session, v: &Value, header: bool) -> CmdResult {
    let name = clean(p::str(v, "name").unwrap_or(""));
    if name.is_empty() {
        return Err(CmdError::Params(format!("a saved {} needs a name", label(header))));
    }
    let (a, b) = s.sel.ordered();
    let content = if a != b {
        s.doc.copy_range(&a, &b)
    } else {
        let id = whole_story(s, header).ok_or_else(|| CmdError::Params(format!("select the {0} to save, or click in a {0}", label(header))))?;
        let story = StoryRef::Part(id);
        s.doc.copy_range(&s.doc.start_of(story), &s.doc.end_of(story))
    };
    if content.blocks.is_empty() {
        return Err(CmdError::Params(format!("there is nothing in the {} to save", label(header))));
    }
    let category = clean(p::str(v, "category").unwrap_or(""));
    let entry = Entry {
        category: if category.is_empty() { DEFAULT_CATEGORY.into() } else { category },
        description: clean(p::str(v, "description").unwrap_or("")),
        content,
    };
    let replace = v.get("replace").and_then(Value::as_bool).unwrap_or(true);
    with_state(|st| {
        let gallery = st.store.gallery_mut(header);
        if gallery.contains_key(&name) && !replace {
            return Err(CmdError::Params(format!("a saved {} named `{name}` already exists", label(header))));
        }
        if !gallery.contains_key(&name) && gallery.len() >= MAX_ENTRIES {
            return Err(CmdError::Params(format!("the {} gallery holds at most {MAX_ENTRIES} entries", label(header))));
        }
        let mut next = st.store.clone();
        next.version = 1;
        next.gallery_mut(header).insert(name.clone(), entry);
        write_store(&next)?;
        st.store = next;
        st.revision += 1;
        Ok(())
    })?;
    let mut out = listing(header);
    out["saved"] = json!(name);
    Ok(out)
}

fn delete(_: &mut Session, v: &Value, header: bool) -> CmdResult {
    let name = p::str(v, "name").unwrap_or("").to_string();
    with_state(|st| {
        if !st.store.gallery(header).contains_key(&name) {
            return Err(CmdError::Params(format!("no saved {} named `{name}`", label(header))));
        }
        let mut next = st.store.clone();
        next.gallery_mut(header).remove(&name);
        write_store(&next)?;
        st.store = next;
        st.revision += 1;
        Ok(())
    })?;
    Ok(listing(header))
}

/// Replace header/footer part `id`'s content with the saved entry `name`.
pub(crate) fn fill_from_gallery(s: &mut Session, id: u32, header: bool, name: &str) -> Result<(), CmdError> {
    let entry = entry(header, name).ok_or_else(|| CmdError::Params(format!("no saved {} named `{name}`", label(header))))?;
    let frag = entry.content;
    let style = if header { "Header" } else { "Footer" };
    let story = StoryRef::Part(id);
    s.doc.set_story(story, vec![para_block(Paragraph::new().styled(style))])?;
    let end = s.doc.insert_fragment(&s.doc.start_of(story), &frag)?;
    s.sel = Selection::caret(end);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_insert_and_delete_a_header() {
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("insert.header", &json!({"text": "MRK Advocacy LLC"})).unwrap();
        let saved = s.run("insert.saveHeaderToGallery", &json!({"name": "MRK Advocacy"})).unwrap();
        assert_eq!(saved["saved"], "MRK Advocacy");
        assert!(list(true).iter().any(|l| l.name == "MRK Advocacy" && l.category == DEFAULT_CATEGORY));

        let mut other = Session::new(wordcraft_doc::Document::new());
        let out = other.run("insert.header", &json!({"gallery": "MRK Advocacy"})).unwrap();
        let id = out["story"].as_u64().unwrap() as u32;
        let text = other.doc.plain_text(StoryRef::Part(id));
        assert!(text.contains("MRK Advocacy LLC"), "{text:?}");
        assert_eq!(text.trim_end_matches(['\n', '\r']).matches('\n').count(), 0, "no extra paragraph: {text:?}");

        s.run("insert.deleteHeaderFromGallery", &json!({"name": "MRK Advocacy"})).unwrap();
        assert!(!list(true).iter().any(|l| l.name == "MRK Advocacy"));
        assert!(s.run("insert.saveHeaderToGallery", &json!({"name": " "})).is_err());
    }

    #[test]
    fn a_header_with_a_picture_survives_the_file() {
        // A 1×1 PNG.
        const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("insert.header", &json!({"text": "Logo "})).unwrap();
        s.run("insert.picture", &json!({"data": PNG, "width": 20})).unwrap();
        s.sel = Selection::caret(s.sel.focus.clone());
        s.run("insert.saveHeaderToGallery", &json!({"name": "With logo", "category": "Letterhead"})).unwrap();
        let stored = with_state(|st| st.store.clone());
        let bytes = serde_json::to_vec(&stored).unwrap();
        let back: Store = serde_json::from_slice(&bytes).unwrap();
        let entry = back.headers.get("With logo").unwrap();
        assert_eq!(entry.category, "Letterhead");
        assert_eq!(entry.content.media.len(), 1, "the picture is kept");

        with_state(|st| st.store = back);
        let mut other = Session::new(wordcraft_doc::Document::new());
        other.run("insert.header", &json!({"gallery": "With logo"})).unwrap();
        assert!(!other.doc.media.is_empty(), "the picture comes back");
        s.run("insert.deleteHeaderFromGallery", &json!({"name": "With logo"})).unwrap();
    }
}
