# Scrubline

Local-first app to truly redact sensitive words from PDFs, Word files, scans and images before sharing them with AI tools or anyone else. Redacted text is removed from the file, not just covered. Nothing ever leaves your device.

> Status: first version. The redaction engine is tested on sample documents; the apps are new, please report problems in Issues.

<p>
  <img src="docs/screenshots/mobile-library.png" width="250" alt="Library on a phone">
  <img src="docs/screenshots/mobile-review.png" width="250" alt="Checking a document before saving, on a phone">
  <img src="docs/screenshots/mobile-words.png" width="250" alt="Word list on a phone">
</p>

![Checking a document before saving, on a computer](docs/screenshots/desktop-review.png)

## Download

Get the latest version from the [Releases page](https://github.com/Bagareal/scrubline/releases/latest):

- **Android**: [Scrubline-android.apk](https://github.com/Bagareal/scrubline/releases/latest/download/Scrubline-android.apk)
- **Windows**: the `setup.exe` installer, or `Scrubline-portable-windows-x64.exe` to run it without installing.
- **macOS**: the `.dmg`, or the `portable` zip. `arm64` is for Macs with an Apple chip (M1 and later), `x64` for Intel Macs.
- **Linux**: `.deb`, `.rpm` or `.AppImage`.

The builds are not signed with paid certificates, so on first launch Windows and macOS show a warning about an unverified app:

- Windows: *More info* > *Run anyway*.
- macOS: right-click the app > *Open* > *Open*.

## What it does

- Removes the words you choose (your word list) plus data found automatically: e-mail addresses, phone numbers, IBANs, card numbers, ID and tax numbers (for example codice fiscale, French social security number, US SSN, Spanish DNI), street addresses.
- Writes a numbered label in place of each removed item, so an AI still understands the document: `PERSON_1`, `PERSON_2`, `EMAIL_1`, `IBAN_1`...
- The same person always gets the same number across the whole document.
- The rest of the text stays selectable.
- Word files, scans and photos become PDFs; scans and photos go through OCR (English, Italian, French) first. When scanning with the phone camera, each photo has rotate buttons, so a sideways page is turned upright before it is read.
- Also strips what could leak data without being visible: metadata (author, title...), comments, links, form fields, attachments, bookmarks, page thumbnails, scripts.
- After redacting, the output is read back: if any removed text can still be found, the file is flagged.
- Opens the redacted text in an AI chat: open a document in the library and tap **Copy text** (the text as Markdown, which an AI reads with far fewer tokens than a PDF) or **Open in Claude**, which opens a new chat with the text already in the message box, so you only press send. When the text is too long to fit in a link (roughly more than 3 pages), the Open buttons are switched off and only Copy is available. In *Settings* > *AI assistants* you can switch on ChatGPT or Perplexity, or add any other assistant with its own link (it must start with `https://` and contain `{text}` where the text goes, for example `https://chatgpt.com/?q={text}`); a button appears for each one.

## Privacy

- The app itself makes no network requests. The only way text leaves it is when you tap **Open in ...**: the redacted text (never the original) is put in a link and handed to your browser or app, which sends it to that assistant. **Copy text** keeps it on your device until you paste it.
- The original file is only read, never stored.
- The library, its names and the word list are encrypted on the device (XChaCha20-Poly1305). With a PIN set, the key is derived from the PIN (Argon2id): without the PIN the library cannot be decrypted. Without a PIN the files are still encrypted, but anyone using the device can open the app.
- Fingerprint unlock (Android) is a convenience: the PIN is what encrypts.
- A backup is a single file encrypted with a password you choose, to move the library to a new device.

## More screenshots

| | |
| --- | --- |
| ![Library](docs/screenshots/desktop-library.png) | ![Word list](docs/screenshots/desktop-words.png) |
| ![Settings](docs/screenshots/desktop-settings.png) | <img src="docs/screenshots/mobile-settings.png" width="250" alt="Settings on a phone"> |

The screenshots use fictional test documents.

## Project layout

- `crates/scrubline-core`: the redaction engine (Rust, [MuPDF](https://mupdf.com/)).
- `app`: the app. Svelte + TypeScript interface in `app/src`, Tauri 2 backend in `app/src-tauri` (encrypted storage, commands).

## Development

Requirements: Rust (stable), Node 22, clang (MuPDF is built from source). On Linux also the WebKitGTK libraries listed in the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
./scripts/fetch-tessdata.sh     # OCR language files, built into the app
cd app
npm install
npx tauri dev                   # desktop
npx tauri android dev           # Android (needs Android Studio and the NDK)
```

Tests:

```sh
cargo test -p scrubline-core -p scrubline
```

The OCR tests need Tesseract language files (`eng`, `ita`, `fra`). Point the tests at them with:

```sh
SCRUBLINE_TESSDATA=/usr/share/tesseract-ocr/5/tessdata cargo test -p scrubline-core
```

The test documents in `crates/scrubline-core/tests/fixtures` are fictional and are generated by `make_fixtures.py` in the same folder.

## Android signing key

Android only installs updates signed with the same key. Without a key in the repository secrets, each build is signed with a temporary key, so a new APK must be installed after uninstalling the old one (the library is lost unless backed up). To sign every build with the same key, create it once:

```sh
keytool -genkeypair -keystore scrubline-release.jks -alias scrubline -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=Scrubline"
base64 -w0 scrubline-release.jks > scrubline-release.jks.b64
```

Then in the repository settings (*Settings* > *Secrets and variables* > *Actions*) add:

- `ANDROID_KEYSTORE_BASE64`: the content of `scrubline-release.jks.b64`
- `ANDROID_KEYSTORE_PASSWORD`: the password chosen when creating the key
- `ANDROID_KEY_ALIAS`: `scrubline`

Keep `scrubline-release.jks` and its password somewhere safe and never commit them.

## License

Copyright (c) 2026 Bagareal (github.com/Bagareal)

Scrubline is free software under the GNU Affero General Public License v3.0 or later, see [LICENSE](LICENSE). It uses MuPDF, which is also AGPL.
