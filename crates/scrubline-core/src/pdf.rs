//! Everything that touches the PDF: preparing the input, reading page text with
//! positions, removing the redacted content and cleaning the file.

use crate::detect::{find_hits, rule_regex, sanitize_label, Source};
use crate::{Error, Finding, Prepared, RectF, RedactOutput, ScanOptions};
use mupdf::pdf::annotation::{PdfRedactImageMethod, PdfRedactLineArtMethod, PdfRedactTextMethod};
use mupdf::pdf::{PdfDocument, PdfRedactOptions, PdfWriteOptions};
use mupdf::shape::{FinishOptions, PdfColor, Shape, TextOptions};
use mupdf::{
    Colorspace, Document, DocumentWriter, ImageFormat, Matrix, Point, Quad, Rect, TextPageFlags,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Below this many characters per page on average, a PDF is treated as a scan.
const SCAN_CHARS_PER_PAGE: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    Pdf,
    Docx,
    Image,
}

impl InputKind {
    pub fn from_name(name: &str) -> Option<Self> {
        let ext = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "pdf" => Some(Self::Pdf),
            "docx" => Some(Self::Docx),
            "png" | "jpg" | "jpeg" | "tif" | "tiff" | "bmp" | "gif" | "webp" => Some(Self::Image),
            _ => None,
        }
    }
}

fn temp_path(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "scrubline-{tag}-{}-{nanos}.pdf",
        std::process::id()
    ))
}

/// Removes a temporary file when it goes out of scope, so intermediate copies
/// of the user's document never linger on disk.
struct TempFile(PathBuf);
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn pdf_to_bytes(doc: &PdfDocument) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    doc.write_to(&mut out)?;
    Ok(out)
}

/// Turns any supported input into the working PDF used by the review screen.
/// The original file is only read, never written.
pub fn prepare(bytes: &[u8], file_name: &str, opts: &ScanOptions) -> Result<Prepared, Error> {
    let kind =
        InputKind::from_name(file_name).ok_or_else(|| Error::Unsupported(file_name.to_owned()))?;
    match kind {
        InputKind::Pdf => {
            let doc = PdfDocument::from_bytes(bytes)?;
            if doc.needs_password()? {
                return Err(Error::PasswordProtected);
            }
            let mut doc = doc;
            // Form fields and visible annotations become page content, so their
            // text is found and removed like everything else.
            doc.bake(true, true)?;
            let baked = pdf_to_bytes(&doc)?;
            if looks_scanned(&baked)? {
                let ocr = ocr_document(&Document::from_bytes(&baked, "pdf")?, opts)?;
                finish_prepared(ocr, true)
            } else {
                finish_prepared(baked, false)
            }
        }
        InputKind::Docx => {
            let mut doc = Document::from_bytes(bytes, "docx")?;
            if doc.is_reflowable()? {
                doc.layout(595.0, 842.0, 11.0)?;
            }
            let pdf = doc.convert_to_pdf(0, -1, 0)?;
            finish_prepared(pdf_to_bytes(&pdf)?, false)
        }
        InputKind::Image => prepare_images(&[(bytes, file_name)], opts),
    }
}

/// Several photos (for example pages scanned with the phone camera) become
/// one PDF, one page per photo, read with OCR.
pub fn prepare_images(images: &[(&[u8], &str)], opts: &ScanOptions) -> Result<Prepared, Error> {
    prepare_images_rotated(images, &[], opts)
}

/// Like [`prepare_images`], turning each photo clockwise by the given degrees
/// (0, 90, 180 or 270; photo `i` uses `rotations[i]`, missing entries mean 0)
/// before the OCR reads it, so a sideways photo is read the right way up.
pub fn prepare_images_rotated(
    images: &[(&[u8], &str)],
    rotations: &[i32],
    opts: &ScanOptions,
) -> Result<Prepared, Error> {
    let mut docs = Vec::with_capacity(images.len());
    for (bytes, name) in images {
        let magic = Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("jpg")
            .to_ascii_lowercase();
        docs.push(Document::from_bytes(bytes, &magic)?);
    }
    let ocr = ocr_documents(&docs, rotations, opts)?;
    finish_prepared(ocr, true)
}

fn finish_prepared(pdf: Vec<u8>, ocr_used: bool) -> Result<Prepared, Error> {
    let doc = PdfDocument::from_bytes(&pdf)?;
    let page_count = doc.page_count()? as u32;
    Ok(Prepared {
        pdf,
        page_count,
        ocr_used,
    })
}

fn looks_scanned(pdf: &[u8]) -> Result<bool, Error> {
    let doc = Document::from_bytes(pdf, "pdf")?;
    let pages = doc.page_count()?.max(1) as usize;
    let mut chars = 0usize;
    for page in doc.pages()? {
        let page = page?;
        chars += page_text(&page)?
            .0
            .chars()
            .filter(|c| !c.is_whitespace())
            .count();
    }
    Ok(chars < SCAN_CHARS_PER_PAGE * pages)
}

/// Renders every page and runs OCR on it. The result is an image per page with
/// an invisible text layer on top, so the text can be found, removed and read.
fn ocr_document(doc: &Document, opts: &ScanOptions) -> Result<Vec<u8>, Error> {
    ocr_documents(std::slice::from_ref(doc), &[], opts)
}

/// Longest side of a page after scaling, in points (A4 is 842). Phone photos
/// report huge page sizes; rendering them at OCR resolution would need
/// gigabytes, and the text would not be read any better.
const MAX_PAGE_SIDE: f32 = 842.0;

/// `rotations[i]` turns every page of `docs[i]` clockwise by that many degrees.
fn ocr_documents(docs: &[Document], rotations: &[i32], opts: &ScanOptions) -> Result<Vec<u8>, Error> {
    // Leptonica (used by the OCR) refuses to run on two threads at once.
    static OCR_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = OCR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let out = TempFile(temp_path("ocr"));
    let mut options = format!(
        "compression=flate,resolution={},ocr-language={}",
        opts.ocr_dpi, opts.ocr_languages
    );
    if let Some(dir) = &opts.tessdata_dir {
        options.push_str(&format!(",ocr-datadir={}", dir.display()));
    }
    {
        let mut writer = DocumentWriter::with_ocr(out.0.to_str().unwrap_or_default(), &options)?;
        for (i, doc) in docs.iter().enumerate() {
            let rotation = rotations.get(i).copied().unwrap_or(0).rem_euclid(360);
            for page in doc.pages()? {
                let page = page?;
                let b = page.bounds()?;
                let longest = b.width().max(b.height());
                let s = if longest > MAX_PAGE_SIDE {
                    MAX_PAGE_SIDE / longest
                } else {
                    1.0
                };
                // Size of the new page and the matrix that moves the old page into it.
                let (w, h, ctm) = match rotation {
                    90 => (
                        b.height() * s,
                        b.width() * s,
                        Matrix::new(0.0, s, -s, 0.0, s * b.y1, -s * b.x0),
                    ),
                    180 => (
                        b.width() * s,
                        b.height() * s,
                        Matrix::new(-s, 0.0, 0.0, -s, s * b.x1, s * b.y1),
                    ),
                    270 => (
                        b.height() * s,
                        b.width() * s,
                        Matrix::new(0.0, -s, s, 0.0, -s * b.y0, s * b.x1),
                    ),
                    _ => (
                        b.width() * s,
                        b.height() * s,
                        Matrix::new(s, 0.0, 0.0, s, -b.x0 * s, -b.y0 * s),
                    ),
                };
                let device = writer.begin_page(Rect::new(0.0, 0.0, w, h))?;
                page.run(&device, &ctm)?;
                writer.end_page(device)?;
            }
        }
        // Dropping the writer closes it and flushes the file.
    }
    Ok(std::fs::read(&out.0)?)
}

/// Page text plus, for every char, its position (None for line breaks we add).
fn page_text(page: &mupdf::Page) -> Result<(String, Vec<Option<(Quad, usize)>>), Error> {
    let tp =
        page.to_text_page(TextPageFlags::PRESERVE_WHITESPACE | TextPageFlags::PRESERVE_LIGATURES)?;
    let mut text = String::new();
    let mut boxes = Vec::new();
    let mut line_no = 0usize;
    for block in tp.blocks() {
        if block.r#type() != mupdf::text_page::TextBlockType::Text {
            continue;
        }
        for line in block.lines() {
            for ch in line.chars() {
                if let Some(c) = ch.char() {
                    text.push(c);
                    boxes.push(Some((ch.quad(), line_no)));
                }
            }
            text.push('\n');
            boxes.push(None);
            line_no += 1;
        }
    }
    Ok((text, boxes))
}

fn quad_rect(q: &Quad) -> Rect {
    let xs = [q.ul.x, q.ur.x, q.ll.x, q.lr.x];
    let ys = [q.ul.y, q.ur.y, q.ll.y, q.lr.y];
    Rect::new(
        xs.iter().cloned().fold(f32::MAX, f32::min),
        ys.iter().cloned().fold(f32::MAX, f32::min),
        xs.iter().cloned().fold(f32::MIN, f32::max),
        ys.iter().cloned().fold(f32::MIN, f32::max),
    )
}

/// One rectangle per text line covered by the char range.
/// `ocr` adds a margin: OCR boxes are often a few pixels short, and on a scan
/// the edge of a letter would otherwise stay visible. On normal PDFs the box
/// stays tight so nearby punctuation is kept.
fn rects_for_range(
    boxes: &[Option<(Quad, usize)>],
    start: usize,
    end: usize,
    ocr: bool,
) -> Vec<RectF> {
    let (mx, my) = if ocr { (0.2, 0.1) } else { (0.0, 0.05) };
    let mut by_line: Vec<(usize, Rect)> = Vec::new();
    for (quad, line) in boxes[start..end].iter().flatten() {
        let r = quad_rect(quad);
        match by_line.iter_mut().find(|(l, _)| l == line) {
            Some((_, acc)) => *acc = acc.union(&r),
            None => by_line.push((*line, r)),
        }
    }
    by_line
        .into_iter()
        .map(|(_, r)| {
            let h = r.height();
            RectF::from(Rect::new(
                r.x0 - h * mx,
                r.y0 - h * my,
                r.x1 + h * mx,
                r.y1 + h * my,
            ))
        })
        .collect()
}

/// Finds everything to redact. Numbers are given per label in reading order:
/// the same rule (or the same automatic value) always gets the same number.
pub fn scan(pdf: &[u8], opts: &ScanOptions, ocr: bool) -> Result<Vec<Finding>, Error> {
    let doc = Document::from_bytes(pdf, "pdf")?;
    let mut findings = Vec::new();
    let mut numbers: HashMap<(String, String), u32> = HashMap::new();
    let mut next: HashMap<String, u32> = HashMap::new();

    for (page_no, page) in doc.pages()?.enumerate() {
        let page = page?;
        let (text, boxes) = page_text(&page)?;
        for hit in find_hits(&text, &opts.rules, &opts.auto, ocr) {
            let rects = rects_for_range(&boxes, hit.start, hit.end, ocr);
            if rects.is_empty() {
                continue;
            }
            let identity = match &hit.source {
                Source::Rule { rule_id } => format!("rule:{rule_id}"),
                _ => format!("value:{}", normalize_value(&hit.text)),
            };
            let n = *numbers
                .entry((hit.kind.clone(), identity))
                .or_insert_with(|| {
                    let counter = next.entry(hit.kind.clone()).or_insert(0);
                    *counter += 1;
                    *counter
                });
            findings.push(Finding {
                id: format!("p{page_no}-{}", findings.len()),
                page: page_no as u32,
                text: hit.text.replace('\n', " "),
                label: format!("{}_{n}", hit.kind),
                kind: hit.kind,
                source: hit.source,
                rects,
                enabled: true,
            });
        }
    }
    Ok(findings)
}

fn normalize_value(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Finds every place a piece of text appears, for the "add a word" button on
/// the review screen. The caller decides the label.
pub fn find_text(
    pdf: &[u8],
    needle: &str,
    ocr: bool,
) -> Result<Vec<(u32, String, Vec<RectF>)>, Error> {
    let doc = Document::from_bytes(pdf, "pdf")?;
    let mut out = Vec::new();
    for (page_no, page) in doc.pages()?.enumerate() {
        let page = page?;
        let (text, boxes) = page_text(&page)?;
        let chars: Vec<char> = text.chars().collect();
        for (start, end) in crate::detect::find_spans(&text, needle, ocr) {
            let rects = rects_for_range(&boxes, start, end, ocr);
            if !rects.is_empty() {
                let found: String = chars[start..end].iter().collect();
                out.push((page_no as u32, found.replace('\n', " "), rects));
            }
        }
    }
    Ok(out)
}

pub fn page_count(pdf: &[u8]) -> Result<u32, Error> {
    Ok(Document::from_bytes(pdf, "pdf")?.page_count()? as u32)
}

/// The text of a PDF as Markdown, to paste into an AI chat: one paragraph per
/// text block and, when there are several pages, a `## Page N` heading before each.
/// Much smaller for an AI than the PDF itself, which it reads as text plus page images.
pub fn to_markdown(pdf: &[u8]) -> Result<String, Error> {
    let doc = Document::from_bytes(pdf, "pdf")?;
    let several = doc.page_count()? > 1;
    let mut out = String::new();
    for (page_no, page) in doc.pages()?.enumerate() {
        let tp = page?.to_text_page(TextPageFlags::PRESERVE_LIGATURES)?;
        if several {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("## Page {}\n\n", page_no + 1));
        }
        for block in tp.blocks() {
            if block.r#type() != mupdf::text_page::TextBlockType::Text {
                continue;
            }
            let lines: Vec<String> = block
                .lines()
                .map(|line| line.chars().filter_map(|ch| ch.char()).collect::<String>())
                .map(|l| l.trim().to_owned())
                .filter(|l| !l.is_empty())
                .collect();
            if !lines.is_empty() {
                out.push_str(&lines.join(" "));
                out.push_str("\n\n");
            }
        }
    }
    Ok(out.trim_end().to_owned() + "\n")
}

/// Renders one page as PNG for the review screen. `scale` 1.0 = 72 dpi.
pub fn render_page_png(pdf: &[u8], page_no: u32, scale: f32) -> Result<(Vec<u8>, f32, f32), Error> {
    let doc = Document::from_bytes(pdf, "pdf")?;
    let page = doc.load_page(page_no as i32)?;
    let bounds = page.bounds()?;
    let pix = page.to_pixmap(
        &Matrix::new_scale(scale, scale),
        &Colorspace::device_rgb(),
        false,
        true,
    )?;
    let tmp = TempFile(temp_path("render").with_extension("png"));
    pix.save_as(tmp.0.to_str().unwrap_or_default(), ImageFormat::PNG)?;
    let png = std::fs::read(&tmp.0)?;
    Ok((png, bounds.width(), bounds.height()))
}

/// Removes every enabled finding for real, writes its label in its place and
/// strips everything else that could leak data (metadata, comments, links,
/// attachments, bookmarks, thumbnails, scripts).
pub fn redact(pdf: &[u8], findings: &[Finding]) -> Result<RedactOutput, Error> {
    let mut doc = PdfDocument::from_bytes(pdf)?;
    let active: Vec<&Finding> = findings
        .iter()
        .filter(|f| f.enabled && !f.rects.is_empty())
        .collect();
    let page_count = doc.page_count()?;

    for page_no in 0..page_count {
        let on_page: Vec<&&Finding> = active.iter().filter(|f| f.page == page_no as u32).collect();
        let mut page = doc.load_pdf_page(page_no)?;

        if !on_page.is_empty() {
            for f in &on_page {
                for r in &f.rects {
                    page.add_redact_annotation(Rect::from(*r))?;
                }
            }
            page.apply_redactions_with_options(PdfRedactOptions {
                black_boxes: false,
                image_method: PdfRedactImageMethod::Pixels,
                line_art: PdfRedactLineArtMethod::RemoveIfCovered,
                text: PdfRedactTextMethod::Remove,
            })?;

            let mut shape = Shape::new(&mut page)?;
            for f in &on_page {
                for r in &f.rects {
                    shape.draw_rect(&Rect::from(*r))?;
                }
                shape.finish(&FinishOptions {
                    color: None,
                    fill: Some(PdfColor::Rgb([0.0, 0.0, 0.0])),
                    ..Default::default()
                })?;
                let label = sanitize_label(&f.label);
                let first = Rect::from(f.rects[0]);
                let (w, h) = (first.width(), first.height());
                let size = (h * 0.8)
                    .min((w - 1.0).max(1.0) / (label.len() as f32 * 0.72))
                    .max(2.0);
                shape.insert_text(
                    Point::new(first.x0 + 0.5, first.y1 - (h - size) / 2.0 - size * 0.18),
                    &label,
                    &TextOptions {
                        fontsize: size,
                        fill: Some(PdfColor::Rgb([1.0, 1.0, 1.0])),
                        ..Default::default()
                    },
                )?;
            }
            shape.commit(&mut doc, true)?;
        }

        // Page-level leftovers: annotations (comments, links), actions,
        // thumbnails and private data.
        let mut obj = page.object();
        for key in ["Annots", "AA", "Thumb", "PieceInfo", "Metadata"] {
            obj.dict_delete(key)?;
        }
    }

    let mut catalog = doc.catalog()?;
    for key in [
        "Metadata",
        "Names",
        "OpenAction",
        "AA",
        "AcroForm",
        "Outlines",
        "StructTreeRoot",
        "MarkInfo",
        "PieceInfo",
        "Dests",
        "Threads",
        "SpiderInfo",
    ] {
        catalog.dict_delete(key)?;
    }
    let mut trailer = doc.trailer()?;
    trailer.dict_delete("Info")?;

    let mut options = PdfWriteOptions::default();
    options
        .set_garbage_level(4)
        .set_clean(true)
        .set_sanitize(true)
        .set_compress(true)
        .set_incremental(false);
    let mut out = Vec::new();
    doc.write_to_with_options(&mut out, options)?;

    let kept: Vec<String> = findings
        .iter()
        .filter(|f| !f.enabled)
        .map(|f| normalize_value(&f.text))
        .collect();
    let leftovers = verify(&out, &active, &kept)?;
    Ok(RedactOutput {
        pdf: out,
        leftovers,
    })
}

/// Reads the finished file back and lists any redacted text that can still be
/// found in it. An empty list is the expected result. Texts the user chose to
/// keep somewhere (`kept`) are not checked.
fn verify(pdf: &[u8], redacted: &[&Finding], kept: &[String]) -> Result<Vec<String>, Error> {
    let doc = Document::from_bytes(pdf, "pdf")?;
    let mut all = String::new();
    for page in doc.pages()? {
        all.push_str(&page_text(&page?)?.0);
        all.push('\n');
    }
    let mut leftovers: Vec<String> = redacted
        .iter()
        .filter(|f| !f.text.is_empty())
        .map(|f| f.text.clone())
        .filter(|t| {
            let n = normalize_value(t);
            n.chars().count() >= 3
                && !kept.contains(&n)
                && rule_regex(t).is_some_and(|re| re.is_match(&all))
        })
        .collect();
    leftovers.sort();
    leftovers.dedup();
    Ok(leftovers)
}
