//! End-to-end checks on fictional documents in `tests/fixtures`.
//! Each test runs the full flow (prepare, scan, redact) and then reads the
//! output back to prove the redacted text is gone and the labels are there.

use scrubline_core::{prepare, prepare_images_rotated, redact, scan, Finding, Rule, ScanOptions};
use std::path::PathBuf;

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read(path).expect("fixture exists")
}

fn options() -> ScanOptions {
    ScanOptions {
        rules: vec![
            Rule {
                id: "r1".into(),
                text: "Mario Rossi".into(),
                label: "PERSON".into(),
                enabled: true,
            },
            Rule {
                id: "r2".into(),
                text: "Giulia Bianchi".into(),
                label: "PERSON".into(),
                enabled: true,
            },
        ],
        ..Default::default()
    }
}

/// All text of a PDF, read with MuPDF.
fn all_text(pdf: &[u8]) -> String {
    let doc = mupdf::Document::from_bytes(pdf, "pdf").unwrap();
    let mut out = String::new();
    for page in doc.pages().unwrap() {
        out.push_str(&page.unwrap().text(Default::default()).unwrap());
    }
    out
}

fn save_output(name: &str, pdf: &[u8]) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("redacted");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), pdf).unwrap();
}

fn labels(findings: &[Finding]) -> Vec<String> {
    findings
        .iter()
        .map(|f| format!("{}={}", f.label, f.text))
        .collect()
}

#[test]
fn pdf_contract_is_fully_redacted() {
    let opts = options();
    let prepared = prepare(&fixture("contract.pdf"), "contract.pdf", &opts).unwrap();
    assert!(!prepared.ocr_used);
    assert_eq!(prepared.page_count, 2);

    let findings = scan(&prepared.pdf, &opts, prepared.ocr_used).unwrap();
    let l = labels(&findings);
    // Same rule keeps the same number, also in capitals and on another page.
    assert!(l.contains(&"PERSON_1=Mario Rossi".to_string()), "{l:#?}");
    assert!(l.contains(&"PERSON_1=MARIO ROSSI".to_string()), "{l:#?}");
    assert!(l.contains(&"PERSON_2=Giulia Bianchi".to_string()), "{l:#?}");
    assert!(
        l.contains(&"EMAIL_1=mario.rossi@example.com".to_string()),
        "{l:#?}"
    );
    assert!(l.iter().any(|x| x.starts_with("IBAN_1=")), "{l:#?}");
    assert!(l.iter().any(|x| x.starts_with("PHONE_1=")), "{l:#?}");
    assert!(l.iter().any(|x| x.starts_with("ID_NUMBER_1=")), "{l:#?}");
    // The form field value was baked into the page and found too.
    assert!(
        findings.iter().filter(|f| f.text == "Mario Rossi").count() >= 2,
        "{l:#?}"
    );

    let out = redact(&prepared.pdf, &findings).unwrap();
    assert!(out.leftovers.is_empty(), "{:?}", out.leftovers);
    save_output("contract.pdf", &out.pdf);

    let text = all_text(&out.pdf);
    for gone in [
        "Mario",
        "ROSSI",
        "Bianchi",
        "example.com",
        "X054",
        "RSSMRA",
        "12 34 56",
    ] {
        assert!(!text.contains(gone), "'{gone}' still readable:\n{text}");
    }
    for label in ["PERSON_1", "PERSON_2", "EMAIL_1", "IBAN_1", "ID_NUMBER_1"] {
        assert!(text.contains(label), "label {label} missing:\n{text}");
    }
    // Words that only look similar stay.
    assert!(text.contains("Rossini"), "{text}");

    // Nothing else in the file mentions the name: metadata, bookmarks and
    // comments are gone too. Search the raw, uncompressed bytes.
    let doc = mupdf::pdf::PdfDocument::from_bytes(&out.pdf).unwrap();
    let mut opts = mupdf::pdf::PdfWriteOptions::default();
    opts.set_decompress(true)
        .set_compress(false)
        .set_ascii(true);
    let mut raw = Vec::new();
    doc.write_to_with_options(&mut raw, opts).unwrap();
    let raw = String::from_utf8_lossy(&raw);
    for gone in ["Mario", "Bianchi", "Rossi)", "Rossi ", "Call "] {
        assert!(!raw.contains(gone), "'{gone}' still inside the file bytes");
    }
    assert!(!raw.contains("/Author"), "metadata left");
}

#[test]
fn switched_off_finding_is_kept() {
    let opts = options();
    let prepared = prepare(&fixture("contract.pdf"), "contract.pdf", &opts).unwrap();
    let mut findings = scan(&prepared.pdf, &opts, prepared.ocr_used).unwrap();
    for f in findings.iter_mut().filter(|f| f.kind == "EMAIL") {
        f.enabled = false;
    }
    let out = redact(&prepared.pdf, &findings).unwrap();
    assert!(out.leftovers.is_empty(), "{:?}", out.leftovers);
    let text = all_text(&out.pdf);
    assert!(text.contains("mario.rossi@example.com"));
    assert!(!text.contains("Giulia"));
}

#[test]
fn docx_becomes_redacted_pdf() {
    let opts = options();
    let prepared = prepare(&fixture("letter.docx"), "letter.docx", &opts).unwrap();
    let findings = scan(&prepared.pdf, &opts, prepared.ocr_used).unwrap();
    let out = redact(&prepared.pdf, &findings).unwrap();
    assert!(out.leftovers.is_empty(), "{:?}", out.leftovers);
    save_output("letter.pdf", &out.pdf);
    let text = all_text(&out.pdf);
    assert!(text.contains("Job offer"), "{text}");
    assert!(
        !text.contains("Rossi") && !text.contains("hr@example.org") && !text.contains("1234567"),
        "{text}"
    );
    assert!(
        text.contains("PERSON_1") && text.contains("EMAIL_1") && text.contains("PHONE_1"),
        "{text}"
    );
}

fn ocr_options() -> ScanOptions {
    ScanOptions {
        tessdata_dir: std::env::var_os("SCRUBLINE_TESSDATA").map(PathBuf::from),
        ..options()
    }
}

#[test]
fn photo_is_ocred_and_redacted() {
    let opts = ocr_options();
    let prepared = prepare(&fixture("scan.png"), "scan.png", &opts).unwrap();
    assert!(prepared.ocr_used);
    let findings = scan(&prepared.pdf, &opts, prepared.ocr_used).unwrap();
    let l = labels(&findings);
    assert!(l.iter().any(|x| x.starts_with("PERSON_1=")), "{l:#?}");
    assert!(l.iter().any(|x| x.starts_with("EMAIL_1=")), "{l:#?}");
    let out = redact(&prepared.pdf, &findings).unwrap();
    assert!(out.leftovers.is_empty(), "{:?}", out.leftovers);
    save_output("scan-photo.pdf", &out.pdf);
    let text = all_text(&out.pdf);
    assert!(
        !text.contains("Rossi") && !text.contains("example.com"),
        "{text}"
    );
    assert!(text.contains("Patient"), "{text}");
}

#[test]
fn scanned_pdf_is_detected_and_redacted() {
    let opts = ocr_options();
    let prepared = prepare(&fixture("scan.pdf"), "scan.pdf", &opts).unwrap();
    assert!(prepared.ocr_used);
    let findings = scan(&prepared.pdf, &opts, prepared.ocr_used).unwrap();
    let out = redact(&prepared.pdf, &findings).unwrap();
    assert!(out.leftovers.is_empty(), "{:?}", out.leftovers);
    save_output("scan-pdf.pdf", &out.pdf);
    let text = all_text(&out.pdf);
    assert!(!text.contains("Rossi"), "{text}");
}

#[test]
fn camera_pages_become_one_document() {
    let opts = ocr_options();
    let png = fixture("scan.png");
    let jpg = fixture("photo.jpg");
    let prepared =
        scrubline_core::prepare_images(&[(&png, "page1.png"), (&jpg, "page2.jpg")], &opts).unwrap();
    assert!(prepared.ocr_used);
    assert_eq!(prepared.page_count, 2);
    let findings = scan(&prepared.pdf, &opts, true).unwrap();
    for page in 0..2 {
        assert!(
            findings
                .iter()
                .any(|f| f.page == page && f.label == "PERSON_1"),
            "page {page}: {:#?}",
            labels(&findings)
        );
    }
    let out = redact(&prepared.pdf, &findings).unwrap();
    assert!(out.leftovers.is_empty(), "{:?}", out.leftovers);
    save_output("camera.pdf", &out.pdf);
    // Big photos are scaled to page size, so the file stays small.
    assert!(out.pdf.len() < 3_000_000, "{} bytes", out.pdf.len());
}

#[test]
fn markdown_of_redacted_pdf_has_labels_and_no_removed_text() {
    let opts = options();
    let prepared = prepare(&fixture("contract.pdf"), "contract.pdf", &opts).unwrap();
    let findings = scan(&prepared.pdf, &opts, prepared.ocr_used).unwrap();
    let out = redact(&prepared.pdf, &findings).unwrap();

    let md = scrubline_core::to_markdown(&out.pdf).unwrap();
    assert!(md.starts_with("## Page 1"), "{md}");
    assert!(md.contains("## Page 2"), "{md}");
    for label in ["PERSON_1", "PERSON_2", "EMAIL_1", "IBAN_1"] {
        assert!(md.contains(label), "label {label} missing:\n{md}");
    }
    for gone in ["Mario", "ROSSI", "Bianchi", "example.com"] {
        assert!(!md.contains(gone), "'{gone}' still readable:\n{md}");
    }
}

#[test]
fn sideways_photo_is_turned_upright_before_ocr() {
    let opts = ocr_options();
    // scan.png turned 90 degrees counter-clockwise: turning it clockwise fixes it.
    let sideways = fixture("scan-sideways.png");
    let prepared =
        prepare_images_rotated(&[(sideways.as_slice(), "page.png")], &[90], &opts).unwrap();
    let findings = scan(&prepared.pdf, &opts, true).unwrap();
    let l = labels(&findings);
    assert!(l.iter().any(|x| x.starts_with("PERSON_1=")), "{l:#?}");
    assert!(l.iter().any(|x| x.starts_with("EMAIL_1=")), "{l:#?}");

    // Without turning it, the OCR cannot read it the right way.
    let flat = prepare_images_rotated(&[(sideways.as_slice(), "page.png")], &[], &opts).unwrap();
    let flat_findings = scan(&flat.pdf, &opts, true).unwrap();
    assert!(flat_findings.len() < findings.len(), "{:#?}", labels(&flat_findings));
}
