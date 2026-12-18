# `pede-ef` Mods & Extensions Directory

Drop folders (`mods/<my-mod>/mod.json`) **or single-file `.json` manifests (`mods/<my-mod>.json`)** inside `mods/` to extend `pede-ef` without recompiling. Click **Rescan Mods** in **Preferences -> Mods** to load newly dropped mods immediately while running.

## Drop-in Layouts
```text
mods/
  my-mod/
    mod.json
    themes/
      custom.json        # auto-discovered even if omitted from "themes"
    backgrounds/
      panel.png          # optional panel background textures
  single-file-mod.json   # single-file drop-in manifest also supported
```

## Full `mod.json` Schema
```json
{
  "id": "my-mod",
  "name": "My Custom PDF Mod",
  "version": "1.0.0",
  "author": "Your Name",
  "description": "Adds custom themes, transparency, panel backgrounds, shortcuts, and workflow actions",
  "themes": ["themes/custom.json"],
  "background_images": {
    "global": "backgrounds/panel.png",
    "Canvas": "backgrounds/canvas.png"
  },
  "tools": [
    {
      "id": "ocr_page",
      "label": "Run External OCR",
      "description": "Invokes external command with {pdf_path} and {page_index}",
      "command": "tesseract",
      "args": ["{image_path}", "stdout"]
    }
  ],
  "shortcuts": [
    {
      "key": "Ctrl+Shift+T",
      "command": "focus_tables",
      "label": "Open Tables & Sheets"
    }
  ],
  "actions": [
    {
      "id": "extract_table_flow",
      "label": "Table Extractor Flow",
      "description": "Activates Box Table Extract and opens the Tables panel",
      "steps": ["tool_box_table", "focus_tables"],
      "shortcut": "Ctrl+Shift+T"
    }
  ],
  "panels": [],
  "enabled_by_default": true,
  "wasm_entry": null
}
```
Note: `wasm_entry` is reserved for future sandboxed WASM plugin execution via `pede-ef-plugin-api`.
