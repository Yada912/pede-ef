# `pede-ef` Mods & Extensions Directory

Drop subdirectories inside `mods/` to extend `pede-ef` without recompiling.

## Mod Layout
```text
mods/
  my-mod/
    mod.json
    themes/
      custom.json
```

## `mod.json` Schema
```json
{
  "id": "my-mod",
  "name": "My Custom PDF Mod",
  "version": "0.1.0",
  "author": "Your Name",
  "description": "Adds custom theme and external CLI/MCP tool hooks",
  "themes": ["themes/custom.json"],
  "tools": [
    {
      "id": "ocr_page",
      "label": "Run External OCR",
      "description": "Invokes external command with {pdf_path} and {page_index}",
      "command": "tesseract",
      "args": ["{image_path}", "stdout"]
    }
  ],
  "panels": [],
  "wasm_entry": null
}
```
Note: `wasm_entry` is reserved for future sandboxed WASM plugin execution via `pede-ef-plugin-api`.
