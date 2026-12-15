# MCP Server Agent Playbook (`pede-ef.exe --mcp`)

`pede-ef` ships an official `rmcp` stdio MCP server (`49` tools) that lets external AI agents manipulate gigabyte-scale PDFs using the same hybrid `lopdf` + PDFium + OCR + `rxing` engine as the desktop GUI.

## Client Configuration

```json
{
  "mcpServers": {
    "pede-ef": {
      "command": "C:\\path\\to\\pede-ef.exe",
      "args": ["--mcp"]
    }
  }
}
```

## Token-Optimization Rules for AI Agents

1. **Reuse sessions (`pdf_open`)**: Memory-map the file once into a `session_id` and pass that `session_id` as `target` across all subsequent calls. End with `pdf_export` + `pdf_close`.
2. **Filter every inspection**: Pass `kind` (`"text"`, `"image"`, `"path"`), `offset`, `limit`, and `pages` (`[0, 1]`) on `pdf_inspect_visual` and `pdf_find` rather than reading whole multi-hundred-page dumps.
3. **Batch mutations (`pdf_batch` / `pdf_replace`)**: Combine rotations, paper resizing, page deletions, watermarks, text boxes, links, and metadata updates into a single `pdf_batch` call instead of sequential tool turns.
4. **Write files instead of base64**: Supply `output_path` on `pdf_extract_image`, `pdf_extract_image_mode`, `pdf_extract_font`, and `pdf_export_page_image` so large binaries never consume LLM context tokens.
5. **Query `pdf_guide` on startup**: Call `pdf_guide` (with optional `category`) to fetch compact workflow rules and coordinate math (`1 pt = 25.4/72 mm`, origin = bottom-left of `MediaBox`, 0-based page/object indices).

## Complete Tool Catalog (49 Tools)

| Category | Tools |
| :--- | :--- |
| **Session & Batch** | `pdf_open`, `pdf_close`, `pdf_inspect`, `pdf_export`, `pdf_batch`, `pdf_project_save`, `pdf_project_load`, `pdf_guide` |
| **Pages & Images Out** | `pdf_merge`, `pdf_reorder_pages`, `pdf_delete_pages`, `pdf_extract_pages`, `pdf_rotate_pages`, `pdf_set_orientation`, `pdf_resize_pages`, `pdf_export_page_image` |
| **Search & Replace** | `pdf_inspect_visual`, `pdf_find`, `pdf_replace` |
| **Shapes, SVG & Design** | `pdf_add_shape` (11 shapes), `pdf_add_svg` (file or markup), `pdf_add_watermark`, `pdf_transform_objects`, `pdf_reorder_layers` |
| **Images & Vectors** | `pdf_list_images`, `pdf_extract_image`, `pdf_extract_image_mode` (`raw`/`transparent_png`/`white_bg_png`), `pdf_add_image`, `pdf_remove_image`, `pdf_images_to_pages`, `pdf_list_vectors`, `pdf_extract_vector_svg` |
| **Text & Fonts** | `pdf_list_text`, `pdf_edit_text`, `pdf_add_text_box`, `pdf_change_text_font` (builtin or `.ttf`), `pdf_inspect_fonts`, `pdf_generate_font_set`, `pdf_extract_font` |
| **OCR, Codes & Measure** | `pdf_ocr_page` (supports `mimic_scan_appearance` & `generate_vector_font`), `pdf_scan_codes` (QR & 1D/2D barcodes), `pdf_measure` (`mm`/`cm`/`in`/`pt`/`px`) |
| **Links, Sign & Metadata** | `pdf_list_links`, `pdf_add_link`, `pdf_edit_link`, `pdf_remove_link`, `pdf_add_signature`, `pdf_get_metadata`, `pdf_set_metadata` |
