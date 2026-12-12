//! Scrubline core: finds sensitive text in documents and removes it from the
//! PDF for real, writing a numbered label (PERSON_1, IBAN_1...) in its place.
//!
//! Flow used by the app:
//! 1. [`prepare`] turns a PDF, DOCX, scan or photo into a working PDF (OCR when needed).
//! 2. [`scan`] lists what will be removed, from the word list and automatic detection.
//! 3. The user reviews the list, switches items off or adds new ones ([`find_text`]).
//! 4. [`redact`] writes the final PDF and checks that nothing removed can still be read.

pub mod detect;
mod pdf;

pub use detect::{AutoKind, Rule, Source};
pub use pdf::{
    find_text, page_count, prepare, prepare_images, prepare_images_rotated, redact, render_page_png, scan, to_markdown,
    InputKind,
};

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unsupported file type: {0}")]
    Unsupported(String),
    #[error("the PDF is password protected")]
    PasswordProtected,
    #[error("PDF engine error: {0}")]
    Engine(#[from] mupdf::Error),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
}

/// A rectangle on the page in PDF points, origin top-left (as MuPDF reports it).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RectF {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl From<mupdf::Rect> for RectF {
    fn from(r: mupdf::Rect) -> Self {
        Self {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
        }
    }
}

impl From<RectF> for mupdf::Rect {
    fn from(r: RectF) -> Self {
        mupdf::Rect::new(r.x0, r.y0, r.x1, r.y1)
    }
}

/// One thing that will be removed. The review screen shows these and lets the
/// user switch each one off (`enabled`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub page: u32,
    /// The text as found (empty for a box drawn by hand over a picture).
    pub text: String,
    /// Kind without number, e.g. `PERSON`.
    pub kind: String,
    /// What is written in the document, e.g. `PERSON_2`.
    pub label: String,
    pub source: Source,
    pub rects: Vec<RectF>,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanOptions {
    pub rules: Vec<Rule>,
    pub auto: Vec<AutoKind>,
    /// Tesseract languages joined with `+`, e.g. `eng+ita+fra`.
    pub ocr_languages: String,
    pub ocr_dpi: u32,
    /// Folder with the `.traineddata` files shipped with the app.
    pub tessdata_dir: Option<PathBuf>,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            rules: Vec::new(),
            auto: AutoKind::ALL.to_vec(),
            ocr_languages: "eng+ita+fra".to_owned(),
            ocr_dpi: 300,
            tessdata_dir: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Prepared {
    pub pdf: Vec<u8>,
    pub page_count: u32,
    /// True when the text comes from OCR (scans and photos).
    pub ocr_used: bool,
}

#[derive(Debug, Clone)]
pub struct RedactOutput {
    pub pdf: Vec<u8>,
    /// Redacted texts that could still be read in the output. Expected empty;
    /// anything here means the file must not be shared.
    pub leftovers: Vec<String>,
}
