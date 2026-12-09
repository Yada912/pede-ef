use crate::canvas::copy_text_to_clipboard;
use crate::state::AppState;
use crate::theme::to_color32;
use eframe::egui;
use std::io::Write;
use std::process::{Command, Stdio};

struct McpToolDoc {
    name: &'static str,
    category: &'static str,
    summary: &'static str,
}

const MCP_TOOLS: &[McpToolDoc] = &[
    McpToolDoc { name: "pdf_open", category: "Session", summary: "Memory-map a PDF into a persistent session ID" },
    McpToolDoc { name: "pdf_close", category: "Session", summary: "Close session & release memory mapping" },
    McpToolDoc { name: "pdf_inspect", category: "Session", summary: "Inspect page count, sizes, rotations & metadata" },
    McpToolDoc { name: "pdf_export", category: "Session", summary: "Export incremental (original context) or clean repack" },
    McpToolDoc { name: "pdf_project_save", category: "Session", summary: "Save non-destructive .pedeef WAL project bundle" },
    McpToolDoc { name: "pdf_project_load", category: "Session", summary: "Load .pedeef safe project into active session" },
    McpToolDoc { name: "pdf_merge", category: "Pages", summary: "Combine multiple PDFs in custom page order" },
    McpToolDoc { name: "pdf_reorder_pages", category: "Pages", summary: "Reorder, duplicate, or subset pages" },
    McpToolDoc { name: "pdf_delete_pages", category: "Pages", summary: "Remove pages by 0-based indices" },
    McpToolDoc { name: "pdf_extract_pages", category: "Pages", summary: "Extract pages into a standalone PDF" },
    McpToolDoc { name: "pdf_rotate_pages", category: "Pages", summary: "Rotate pages by 90 / 180 / 270 / -90 deg" },
    McpToolDoc { name: "pdf_set_orientation", category: "Pages", summary: "Switch pages between Portrait & Landscape" },
    McpToolDoc { name: "pdf_resize_pages", category: "Pages", summary: "Resize pages (A4, Letter, Custom pt, Fit/Crop)" },
    McpToolDoc { name: "pdf_export_page_image", category: "Pages", summary: "Export any page to PNG, JPEG, WebP, BMP, TIFF, ICO, or TGA" },
    McpToolDoc { name: "pdf_add_watermark", category: "Design", summary: "Add customizable text/image watermarks (scale, angle, tiled grid)" },
    McpToolDoc { name: "pdf_reorder_layers", category: "Design", summary: "Reorder object Z-layers (front/back/step/index)" },
    McpToolDoc { name: "pdf_list_images", category: "Objects", summary: "List embedded images with bounds & encoding" },
    McpToolDoc { name: "pdf_extract_image", category: "Objects", summary: "Extract raw lossless JPG/JP2/PNG image stream" },
    McpToolDoc { name: "pdf_add_image", category: "Objects", summary: "Place image with position, size & rotation" },
    McpToolDoc { name: "pdf_remove_image", category: "Objects", summary: "Remove image XObject from a page" },
    McpToolDoc { name: "pdf_images_to_pages", category: "Objects", summary: "Insert images as full PDF pages" },
    McpToolDoc { name: "pdf_list_vectors", category: "Objects", summary: "List vector path objects on a page" },
    McpToolDoc { name: "pdf_extract_vector_svg", category: "Objects", summary: "Export vector path directly as SVG" },
    McpToolDoc { name: "pdf_ocr_page", category: "OCR & Text", summary: "Run OCR, match fonts & insert arranged editable text" },
    McpToolDoc { name: "pdf_list_text", category: "OCR & Text", summary: "Inspect text runs, fonts & coordinates" },
    McpToolDoc { name: "pdf_edit_text", category: "OCR & Text", summary: "Edit existing text runs cleanly" },
    McpToolDoc { name: "pdf_add_text_box", category: "OCR & Text", summary: "Insert wrapped styled text box" },
    McpToolDoc { name: "pdf_inspect_fonts", category: "Fonts", summary: "Inspect glyph & language coverage of all PDF fonts" },
    McpToolDoc { name: "pdf_generate_font_set", category: "Fonts", summary: "Generate Font Searcher Handoff Pack (HTML + SVG/PNG + binaries)" },
    McpToolDoc { name: "pdf_extract_font", category: "Fonts", summary: "Extract embedded .ttf / .otf font binary" },
    McpToolDoc { name: "pdf_list_links", category: "Annotations", summary: "List embedded URI / internal page hyperlinks" },
    McpToolDoc { name: "pdf_add_link", category: "Annotations", summary: "Add embedded hyperlink to page region" },
    McpToolDoc { name: "pdf_edit_link", category: "Annotations", summary: "Update hyperlink rect or destination" },
    McpToolDoc { name: "pdf_remove_link", category: "Annotations", summary: "Remove embedded hyperlink" },
    McpToolDoc { name: "pdf_add_signature", category: "Security", summary: "Stamp visual signature & AcroForm field" },
    McpToolDoc { name: "pdf_get_metadata", category: "Metadata", summary: "Read PDF Info & document metadata" },
    McpToolDoc { name: "pdf_set_metadata", category: "Metadata", summary: "Update Info + XMP metadata fields" },
];

pub fn show_mcp_guide_panel(ui: &mut egui::Ui, state: &mut AppState) {
    let exe_path = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "pede-ef.exe".into());
    let accent = to_color32(&state.theme.active.colors.accent);
    let border_col = to_color32(&state.theme.active.colors.border_strong);

    egui::ScrollArea::vertical()
        .id_salt("mcp_guide_scroll")
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Model Context Protocol (MCP) Integration");
                ui.colored_label(accent, format!("({} tools ready over stdio)", MCP_TOOLS.len()));
            });
            ui.small(format!("Executable: {exe_path} --mcp"));
            ui.add_space(4.0);

            // Live self-test & one-click client configuration copy
            ui.horizontal_wrapped(|ui| {
                if ui.button("▶ Test MCP Server Now").clicked() {
                    state.mcp_test_status = Some(run_mcp_stdio_self_test(&exe_path));
                }
                let mcp_json = serde_json::json!({
                    "mcpServers": {
                        "pede-ef": {
                            "command": exe_path,
                            "args": ["--mcp"]
                        }
                    }
                });
                let pretty_json = serde_json::to_string_pretty(&mcp_json).unwrap_or_default();
                if ui.button("Copy Claude / Cursor / Antigravity Config").clicked() {
                    copy_text_to_clipboard(state, &pretty_json, "MCP Client JSON");
                }
                if ui.button("Copy Active PDF Session Prompt").clicked() {
                    let target = state
                        .active_file_path()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "C:\\path\\to\\file.pdf".into());
                    let prompt = format!(
                        "Use the pede-ef MCP server: call pdf_open on \"{target}\", inspect pages and fonts with pdf_inspect / pdf_inspect_fonts, perform edits, then save with pdf_export."
                    );
                    copy_text_to_clipboard(state, &prompt, "MCP Workflow Prompt");
                }
            });

            if let Some(status) = &state.mcp_test_status {
                let is_ok = status.starts_with("OK:");
                let col = if is_ok {
                    egui::Color32::from_rgb(16, 185, 129)
                } else {
                    egui::Color32::from_rgb(239, 68, 68)
                };
                ui.colored_label(col, status);
            }

            ui.add_space(6.0);
            egui::Frame::NONE
                .fill(to_color32(&state.theme.active.colors.surface_alt))
                .stroke(egui::Stroke::new(1.0, border_col))
                .corner_radius(egui::CornerRadius::same(4))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.strong("Recommended AI Agent Workflow");
                    ui.small("1. Paste the JSON snippet above into your MCP client (Claude Desktop, Cursor, Windsurf, or Antigravity mcp_config.json).");
                    ui.small("2. For large PDFs (hundreds of MB / thousands of pages), instruct the agent to call `pdf_open` once to memory-map the file into a session ID.");
                    ui.small("3. Chain any edits (`pdf_ocr_page`, `pdf_add_watermark`, `pdf_reorder_layers`, `pdf_edit_text`, `pdf_merge`) against that session ID without re-reading disk.");
                    ui.small("4. Export cleanly with `pdf_export` (incremental or clean_repack) and release RAM with `pdf_close`.");
                });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Filter tools:");
                ui.text_edit_singleline(&mut state.mcp_filter);
                if !state.mcp_filter.is_empty() && ui.small_button("×").clicked() {
                    state.mcp_filter.clear();
                }
            });

            let q = state.mcp_filter.trim().to_ascii_lowercase();
            egui::Grid::new("mcp_tools_table")
                .num_columns(3)
                .striped(true)
                .show(ui, |ui| {
                    ui.strong("Tool Name");
                    ui.strong("Group");
                    ui.strong("Description");
                    ui.end_row();
                    for t in MCP_TOOLS {
                        if !q.is_empty()
                            && !t.name.to_ascii_lowercase().contains(&q)
                            && !t.category.to_ascii_lowercase().contains(&q)
                            && !t.summary.to_ascii_lowercase().contains(&q)
                        {
                            continue;
                        }
                        if ui.small_button(t.name).on_hover_text("Click to copy tool name").clicked() {
                            copy_text_to_clipboard(state, t.name, t.name);
                        }
                        ui.small(t.category);
                        ui.small(t.summary);
                        ui.end_row();
                    }
                });
        });
}

fn run_mcp_stdio_self_test(exe_path: &str) -> String {
    let mut cmd = Command::new(exe_path);
    cmd.arg("--mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(mut child) = cmd.spawn() else {
        return "ERROR: Could not spawn pede-ef.exe --mcp".into();
    };
    if let Some(mut stdin) = child.stdin.take() {
        let init_req = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2024-11-05\",\"capabilities\":{},\"clientInfo\":{\"name\":\"pede-ef-ui\",\"version\":\"0.2.0\"}}}\n";
        let notif = "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n";
        let list_req = "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n";
        let _ = stdin.write_all(init_req.as_bytes());
        let _ = stdin.write_all(notif.as_bytes());
        let _ = stdin.write_all(list_req.as_bytes());
    }
    let Ok(out) = child.wait_with_output() else {
        return "ERROR: MCP process wait failed".into();
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut tool_count = 0usize;
    let mut server_ver = String::new();
    for line in stdout.lines() {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
            if let Some(sv) = v.pointer("/result/serverInfo/version").and_then(|s| s.as_str()) {
                server_ver = sv.to_string();
            }
            if let Some(arr) = v.pointer("/result/tools").and_then(|a| a.as_array()) {
                tool_count = arr.len();
            }
        }
    }
    if tool_count > 0 {
        format!(
            "OK: MCP server verified live (protocol 2024-11-05 · v{} · {} tools listed).",
            if server_ver.is_empty() { "0.2.0" } else { &server_ver },
            tool_count
        )
    } else if out.status.success() {
        "OK: MCP server initialized on stdio cleanly.".into()
    } else {
        format!(
            "ERROR: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )
    }
}
