mod crypto;
mod store;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use scrubline_core::{Finding, RectF, ScanOptions, Source};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use store::{Entry, Prefs, Settings, Store};
use tauri::ipc::Request;
use tauri::{Manager, State};

/// OCR language files built into the app, written to the data folder on first run.
const TESSDATA: [(&str, &[u8]); 3] = [
    ("eng", include_bytes!("../tessdata/eng.traineddata")),
    ("ita", include_bytes!("../tessdata/ita.traineddata")),
    ("fra", include_bytes!("../tessdata/fra.traineddata")),
];

/// A document open on the review screen. Lives only in memory.
struct Session {
    pdf: Vec<u8>,
    ocr: bool,
    source: String,
}

struct AppState {
    /// Filled by a background thread at start (key derivation and OCR files
    /// take a moment on phones); commands wait or report "starting".
    store: Mutex<Option<Store>>,
    init_error: Mutex<Option<String>>,
    sessions: Mutex<HashMap<String, Session>>,
    tessdata: PathBuf,
    cache: PathBuf,
}

type CmdResult<T> = Result<T, String>;

struct StoreGuard<'a>(std::sync::MutexGuard<'a, Option<Store>>);

impl std::ops::Deref for StoreGuard<'_> {
    type Target = Store;
    fn deref(&self) -> &Store {
        self.0.as_ref().expect("checked when the guard was made")
    }
}

impl std::ops::DerefMut for StoreGuard<'_> {
    fn deref_mut(&mut self) -> &mut Store {
        self.0.as_mut().expect("checked when the guard was made")
    }
}

impl AppState {
    fn store(&self) -> CmdResult<StoreGuard<'_>> {
        let guard = self.store.lock().unwrap();
        if guard.is_none() {
            return Err(self
                .init_error
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| "starting".into()));
        }
        Ok(StoreGuard(guard))
    }
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn header(request: &Request<'_>, name: &str) -> String {
    request
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(|v| urlencoding_decode(v))
        .unwrap_or_default()
}

/// Header values are sent percent-encoded so names with accents survive.
fn urlencoding_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn body(request: &Request<'_>) -> CmdResult<Vec<u8>> {
    match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => Ok(bytes.clone()),
        _ => Err("expected file bytes".into()),
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Serialize)]
struct AppInfo {
    unlocked: bool,
    prefs: Prefs,
    platform: &'static str,
}

/// First call of the interface: waits until the start-up work is done.
#[tauri::command]
async fn app_info(state: State<'_, AppState>) -> CmdResult<AppInfo> {
    for _ in 0..600 {
        let ready =
            state.store.lock().unwrap().is_some() || state.init_error.lock().unwrap().is_some();
        if ready {
            break;
        }
        tokio_sleep(100).await;
    }
    let store = state.store()?;
    let platform = if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    };
    Ok(AppInfo {
        unlocked: store.is_unlocked(),
        prefs: store.prefs(),
        platform,
    })
}

async fn tokio_sleep(ms: u64) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(std::time::Duration::from_millis(ms))
    })
    .await;
}

#[tauri::command]
fn unlock(state: State<'_, AppState>, pin: String) -> CmdResult<()> {
    state.store()?.unlock(&pin).map_err(err)
}

#[tauri::command]
fn unlock_biometric(state: State<'_, AppState>) -> CmdResult<()> {
    state.store()?.unlock_biometric().map_err(err)
}

#[tauri::command]
fn lock(state: State<'_, AppState>) {
    state.sessions.lock().unwrap().clear();
    if let Ok(mut store) = state.store() {
        store.lock();
    }
}

#[tauri::command]
fn set_pin(state: State<'_, AppState>, pin: String) -> CmdResult<()> {
    state.store()?.set_pin(&pin).map_err(err)
}

#[tauri::command]
fn set_biometric(state: State<'_, AppState>, on: bool) -> CmdResult<()> {
    state.store()?.set_biometric(on).map_err(err)
}

#[tauri::command]
fn set_language(state: State<'_, AppState>, language: String) -> CmdResult<()> {
    let store = state.store()?;
    let mut prefs = store.prefs();
    prefs.language = language;
    store.save_prefs(&prefs).map_err(err)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> CmdResult<Settings> {
    state.store()?.settings().map_err(err)
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: Settings) -> CmdResult<()> {
    state.store()?.save_settings(&settings).map_err(err)
}

#[derive(Serialize)]
struct Opened {
    session: String,
    name: String,
    pages: u32,
    ocr: bool,
    findings: Vec<Finding>,
}

fn scan_options(state: &AppState) -> CmdResult<ScanOptions> {
    let settings = state.store()?.settings().map_err(err)?;
    Ok(ScanOptions {
        rules: settings.rules,
        auto: settings.auto,
        tessdata_dir: Some(state.tessdata.clone()),
        ..Default::default()
    })
}

/// Receives the file bytes (header `x-file-name`), prepares the working PDF
/// and finds what to redact.
#[tauri::command]
async fn open_document(state: State<'_, AppState>, request: Request<'_>) -> CmdResult<Opened> {
    let name = header(&request, "x-file-name");
    let bytes = body(&request)?;
    open_bytes(&state, bytes, name).await
}

/// Pages photographed with the camera: all photos in one body, their sizes
/// in the `x-sizes` header (comma separated). They become one document.
#[tauri::command]
async fn open_scan(state: State<'_, AppState>, request: Request<'_>) -> CmdResult<Opened> {
    let sizes: Vec<usize> = header(&request, "x-sizes")
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    let bytes = body(&request)?;
    if sizes.is_empty() || sizes.iter().sum::<usize>() != bytes.len() {
        return Err("no pages".into());
    }
    let mut pages = Vec::with_capacity(sizes.len());
    let mut at = 0;
    for n in sizes {
        pages.push(bytes[at..at + n].to_vec());
        at += n;
    }
    let opts = scan_options(&state)?;
    let (prepared, findings) = tauri::async_runtime::spawn_blocking(move || {
        let named: Vec<(&[u8], &str)> = pages.iter().map(|p| (p.as_slice(), "page.jpg")).collect();
        let prepared = scrubline_core::prepare_images(&named, &opts)?;
        let findings = scrubline_core::scan(&prepared.pdf, &opts, true)?;
        Ok::<_, scrubline_core::Error>((prepared, findings))
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    let id = uuid::Uuid::new_v4().to_string();
    let pages = prepared.page_count;
    state.sessions.lock().unwrap().insert(
        id.clone(),
        Session {
            pdf: prepared.pdf,
            ocr: true,
            source: "scan".into(),
        },
    );
    Ok(Opened {
        session: id,
        name: "Scan".into(),
        pages,
        ocr: true,
        findings,
    })
}

/// Desktop: the file is picked with the system dialog and read here.
#[tauri::command]
async fn open_document_path(state: State<'_, AppState>, path: String) -> CmdResult<Opened> {
    let bytes = std::fs::read(&path).map_err(err)?;
    let name = std::path::Path::new(&path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Document.pdf")
        .to_owned();
    open_bytes(&state, bytes, name).await
}

async fn open_bytes(state: &AppState, bytes: Vec<u8>, name: String) -> CmdResult<Opened> {
    let opts = scan_options(state)?;
    let file_name = name.clone();
    let (prepared, findings) = tauri::async_runtime::spawn_blocking(move || {
        let prepared = scrubline_core::prepare(&bytes, &file_name, &opts)?;
        let findings = scrubline_core::scan(&prepared.pdf, &opts, prepared.ocr_used)?;
        Ok::<_, scrubline_core::Error>((prepared, findings))
    })
    .await
    .map_err(err)?
    .map_err(err)?;

    let source = match scrubline_core::InputKind::from_name(&name) {
        Some(scrubline_core::InputKind::Docx) => "word",
        Some(scrubline_core::InputKind::Image) => "image",
        _ if prepared.ocr_used => "scan",
        _ => "pdf",
    }
    .to_owned();
    let id = uuid::Uuid::new_v4().to_string();
    let pages = prepared.page_count;
    let ocr = prepared.ocr_used;
    state.sessions.lock().unwrap().insert(
        id.clone(),
        Session {
            pdf: prepared.pdf,
            ocr,
            source,
        },
    );
    let stem = std::path::Path::new(&name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Document")
        .to_owned();
    Ok(Opened {
        session: id,
        name: stem,
        pages,
        ocr,
        findings,
    })
}

#[derive(Serialize)]
struct RenderedPage {
    png: String,
    width: f32,
    height: f32,
}

#[tauri::command]
async fn render_page(
    state: State<'_, AppState>,
    session: String,
    page: u32,
    scale: f32,
) -> CmdResult<RenderedPage> {
    let pdf = {
        let sessions = state.sessions.lock().unwrap();
        sessions.get(&session).ok_or("session closed")?.pdf.clone()
    };
    let (png, width, height) = tauri::async_runtime::spawn_blocking(move || {
        scrubline_core::render_page_png(&pdf, page, scale.clamp(0.5, 4.0))
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    Ok(RenderedPage {
        png: B64.encode(png),
        width,
        height,
    })
}

/// Next free number for a label kind, looking at what is already on screen.
fn next_number(existing: &[Finding], kind: &str) -> u32 {
    existing
        .iter()
        .filter(|f| f.kind == kind)
        .filter_map(|f| f.label.rsplit('_').next()?.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
        + 1
}

/// "Add a word" on the review screen: every place it appears, one shared label.
#[tauri::command]
fn add_text(
    state: State<'_, AppState>,
    session: String,
    text: String,
    kind: String,
    existing: Vec<Finding>,
) -> CmdResult<Vec<Finding>> {
    let sessions = state.sessions.lock().unwrap();
    let s = sessions.get(&session).ok_or("session closed")?;
    let kind = scrubline_core::detect::sanitize_label(&kind);
    let n = next_number(&existing, &kind);
    let hits = scrubline_core::find_text(&s.pdf, &text, s.ocr).map_err(err)?;
    let stamp = now();
    Ok(hits
        .into_iter()
        .enumerate()
        .map(|(i, (page, found, rects))| Finding {
            id: format!("m{stamp}-{i}"),
            page,
            text: found,
            kind: kind.clone(),
            label: format!("{kind}_{n}"),
            source: Source::Manual,
            rects,
            enabled: true,
        })
        .collect())
}

/// A box drawn by hand (pictures, signatures, anything the text search misses).
#[tauri::command]
fn add_area(page: u32, rect: RectF, kind: String, existing: Vec<Finding>) -> Finding {
    let kind = scrubline_core::detect::sanitize_label(&kind);
    let n = next_number(&existing, &kind);
    Finding {
        id: format!("a{}-{page}", now()),
        page,
        text: String::new(),
        label: format!("{kind}_{n}"),
        kind,
        source: Source::Manual,
        rects: vec![rect],
        enabled: true,
    }
}

#[derive(Serialize)]
struct Finalized {
    entry: Option<Entry>,
    leftovers: Vec<String>,
}

/// Redacts, checks the result and stores it in the library. If anything
/// redacted can still be read, nothing is saved and the texts are returned.
#[tauri::command]
async fn finalize(
    state: State<'_, AppState>,
    session: String,
    findings: Vec<Finding>,
    name: String,
) -> CmdResult<Finalized> {
    let (pdf, source) = {
        let sessions = state.sessions.lock().unwrap();
        let s = sessions.get(&session).ok_or("session closed")?;
        (s.pdf.clone(), s.source.clone())
    };
    let pages = scrubline_core::page_count(&pdf).unwrap_or(0);
    let redactions = findings.iter().filter(|f| f.enabled).count() as u32;
    let out = tauri::async_runtime::spawn_blocking(move || scrubline_core::redact(&pdf, &findings))
        .await
        .map_err(err)?
        .map_err(err)?;
    if !out.leftovers.is_empty() {
        return Ok(Finalized {
            entry: None,
            leftovers: out.leftovers,
        });
    }
    let name = if name.trim().is_empty() {
        "Document".to_owned()
    } else {
        name.trim().to_owned()
    };
    let entry = Entry {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        created: now(),
        pages,
        redactions,
        source,
        size: 0,
    };
    let entry = state.store()?.add_document(entry, &out.pdf).map_err(err)?;
    state.sessions.lock().unwrap().remove(&session);
    Ok(Finalized {
        entry: Some(entry),
        leftovers: Vec::new(),
    })
}

#[tauri::command]
fn close_session(state: State<'_, AppState>, session: String) {
    state.sessions.lock().unwrap().remove(&session);
}

#[tauri::command]
fn library_list(state: State<'_, AppState>) -> CmdResult<Vec<Entry>> {
    state.store()?.index().map_err(err)
}

#[tauri::command]
fn library_rename(state: State<'_, AppState>, id: String, name: String) -> CmdResult<()> {
    state.store()?.rename(&id, &name).map_err(err)
}

#[tauri::command]
fn library_delete(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.store()?.delete(&id).map_err(err)
}

/// File names written for sharing: letters, digits, spaces and `._-` only.
fn safe_file_name(name: &str, ext: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.');
    format!(
        "{}.{ext}",
        if cleaned.is_empty() {
            "Document"
        } else {
            cleaned
        }
    )
}

/// Writes `bytes` to `dest` (a path chosen in a save dialog), or to the share
/// folder in the cache when `dest` is empty. Returns the path written.
fn write_out(
    state: &AppState,
    dest: Option<String>,
    file_name: &str,
    bytes: &[u8],
) -> CmdResult<String> {
    let path = match dest.filter(|d| !d.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => {
            let dir = state.cache.join("share");
            std::fs::create_dir_all(&dir).map_err(err)?;
            dir.join(file_name)
        }
    };
    std::fs::write(&path, bytes).map_err(err)?;
    Ok(path.to_string_lossy().into_owned())
}

/// Decrypts a document to share or save it.
#[tauri::command]
fn export_document(
    state: State<'_, AppState>,
    id: String,
    dest: Option<String>,
) -> CmdResult<String> {
    let (entry, pdf) = {
        let store = state.store()?;
        let entry = store
            .index()
            .map_err(err)?
            .into_iter()
            .find(|e| e.id == id)
            .ok_or("not found")?;
        (entry, store.document(&id).map_err(err)?)
    };
    write_out(&state, dest, &safe_file_name(&entry.name, "pdf"), &pdf)
}

#[tauri::command]
fn backup_export(
    state: State<'_, AppState>,
    password: String,
    dest: Option<String>,
) -> CmdResult<String> {
    let bytes = state.store()?.export_backup(&password).map_err(err)?;
    write_out(&state, dest, "Scrubline backup.scrubline", &bytes)
}

#[tauri::command]
fn backup_import(state: State<'_, AppState>, request: Request<'_>) -> CmdResult<usize> {
    let password = header(&request, "x-password");
    let bytes = body(&request)?;
    state.store()?.import_backup(&bytes, &password).map_err(err)
}

#[tauri::command]
fn settings_export(
    state: State<'_, AppState>,
    password: String,
    dest: Option<String>,
) -> CmdResult<String> {
    let bytes = state.store()?.export_settings(&password).map_err(err)?;
    write_out(&state, dest, "Scrubline word list.scrubline-words", &bytes)
}

#[tauri::command]
fn settings_import(state: State<'_, AppState>, request: Request<'_>) -> CmdResult<()> {
    let password = header(&request, "x-password");
    let bytes = body(&request)?;
    state
        .store()?
        .import_settings(&bytes, &password)
        .map_err(err)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_sharekit::init());
    #[cfg(target_os = "android")]
    {
        builder = builder.plugin(tauri_plugin_biometric::init());
    }
    builder
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            let cache = app.path().app_cache_dir()?;
            // Copies made for sharing are only needed for a moment: clear them at start.
            // The Android share sheet also leaves a copy in the cache root.
            let _ = std::fs::remove_dir_all(cache.join("share"));
            if let Ok(entries) = std::fs::read_dir(&cache) {
                for e in entries.flatten() {
                    let p = e.path();
                    let ext = p
                        .extension()
                        .and_then(|x| x.to_str())
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    if p.is_file()
                        && matches!(ext.as_str(), "pdf" | "scrubline" | "scrubline-words")
                    {
                        let _ = std::fs::remove_file(p);
                    }
                }
            }
            let tessdata = data.join("tessdata");
            app.manage(AppState {
                store: Mutex::new(None),
                init_error: Mutex::new(None),
                sessions: Mutex::new(HashMap::new()),
                tessdata: tessdata.clone(),
                cache,
            });
            // Slow start-up work off the main thread, so the window shows at once.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let state = handle.state::<AppState>();
                let result = (|| -> Result<Store, Box<dyn std::error::Error>> {
                    std::fs::create_dir_all(&tessdata)?;
                    for (lang, bytes) in TESSDATA {
                        let path = tessdata.join(format!("{lang}.traineddata"));
                        if std::fs::metadata(&path).map(|m| m.len() as usize).ok()
                            != Some(bytes.len())
                        {
                            std::fs::write(&path, bytes)?;
                        }
                    }
                    Ok(Store::open(data.join("vault"))?)
                })();
                match result {
                    Ok(store) => *state.store.lock().unwrap() = Some(store),
                    Err(e) => {
                        *state.init_error.lock().unwrap() = Some(format!("start-up failed: {e}"))
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            unlock,
            unlock_biometric,
            lock,
            set_pin,
            set_biometric,
            set_language,
            get_settings,
            save_settings,
            open_document,
            open_document_path,
            open_scan,
            render_page,
            add_text,
            add_area,
            finalize,
            close_session,
            library_list,
            library_rename,
            library_delete,
            export_document,
            backup_export,
            backup_import,
            settings_export,
            settings_import,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Scrubline");
}
