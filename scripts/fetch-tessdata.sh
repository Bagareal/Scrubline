#!/usr/bin/env sh
# Downloads the OCR language files (English, Italian, French) built into the app.
# Source: https://github.com/tesseract-ocr/tessdata_fast (Apache-2.0).
set -eu
DEST="$(dirname "$0")/../app/src-tauri/tessdata"
BASE="https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/4.1.0"
mkdir -p "$DEST"
for lang in eng ita fra; do
  if [ ! -s "$DEST/$lang.traineddata" ]; then
    curl -fsSL "$BASE/$lang.traineddata" -o "$DEST/$lang.traineddata"
  fi
done
ls -l "$DEST"
