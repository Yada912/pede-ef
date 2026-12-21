use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyChord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
}

impl KeyChord {
    pub fn new(ctrl: bool, alt: bool, shift: bool, key: &str) -> Self {
        Self {
            ctrl,
            alt,
            shift,
            key: key.to_string(),
        }
    }

    pub fn display_string(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        parts.push(&self.key);
        parts.join("+")
    }

    pub fn parse_str(s: &str) -> Option<Self> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        let mut key = String::new();
        for tok in trimmed.split('+').map(|t| t.trim()) {
            match tok.to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "cmd" => ctrl = true,
                "alt" | "option" => alt = true,
                "shift" => shift = true,
                "" => {}
                _ => key = normalize_key_name(tok),
            }
        }
        if key.is_empty() {
            None
        } else {
            Some(Self {
                ctrl,
                alt,
                shift,
                key,
            })
        }
    }

    pub fn to_egui_key(&self) -> Option<egui::Key> {
        str_to_egui_key(&self.key)
    }

    pub fn pressed_in(&self, ctx: &egui::Context) -> bool {
        let Some(k) = self.to_egui_key() else {
            return false;
        };
        ctx.input(|i| {
            let mod_ctrl = i.modifiers.ctrl || i.modifiers.command;
            mod_ctrl == self.ctrl
                && i.modifiers.alt == self.alt
                && i.modifiers.shift == self.shift
                && i.key_pressed(k)
        })
    }
}

pub fn normalize_key_name(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "del" | "delete" => "Delete".into(),
        "bs" | "backspace" => "Backspace".into(),
        "ret" | "return" | "enter" => "Enter".into(),
        "esc" | "escape" => "Escape".into(),
        "space" => "Space".into(),
        "tab" => "Tab".into(),
        "[" | "openbracket" => "OpenBracket".into(),
        "]" | "closebracket" => "CloseBracket".into(),
        "left" | "arrowleft" => "ArrowLeft".into(),
        "right" | "arrowright" => "ArrowRight".into(),
        "up" | "arrowup" => "ArrowUp".into(),
        "down" | "arrowdown" => "ArrowDown".into(),
        "0" | "num0" => "0".into(),
        "1" | "num1" => "1".into(),
        "2" | "num2" => "2".into(),
        "3" | "num3" => "3".into(),
        "4" | "num4" => "4".into(),
        "5" | "num5" => "5".into(),
        "6" | "num6" => "6".into(),
        "7" | "num7" => "7".into(),
        "8" | "num8" => "8".into(),
        "9" | "num9" => "9".into(),
        other => {
            if other.len() == 1 {
                other.to_ascii_uppercase()
            } else {
                raw.trim().to_string()
            }
        }
    }
}

pub fn str_to_egui_key(k: &str) -> Option<egui::Key> {
    Some(match k.trim().to_ascii_uppercase().as_str() {
        "A" => egui::Key::A,
        "B" => egui::Key::B,
        "C" => egui::Key::C,
        "D" => egui::Key::D,
        "E" => egui::Key::E,
        "F" => egui::Key::F,
        "G" => egui::Key::G,
        "H" => egui::Key::H,
        "I" => egui::Key::I,
        "J" => egui::Key::J,
        "K" => egui::Key::K,
        "L" => egui::Key::L,
        "M" => egui::Key::M,
        "N" => egui::Key::N,
        "O" => egui::Key::O,
        "P" => egui::Key::P,
        "Q" => egui::Key::Q,
        "R" => egui::Key::R,
        "S" => egui::Key::S,
        "T" => egui::Key::T,
        "U" => egui::Key::U,
        "V" => egui::Key::V,
        "W" => egui::Key::W,
        "X" => egui::Key::X,
        "Y" => egui::Key::Y,
        "Z" => egui::Key::Z,
        "0" | "NUM0" => egui::Key::Num0,
        "1" | "NUM1" => egui::Key::Num1,
        "2" | "NUM2" => egui::Key::Num2,
        "3" | "NUM3" => egui::Key::Num3,
        "4" | "NUM4" => egui::Key::Num4,
        "5" | "NUM5" => egui::Key::Num5,
        "6" | "NUM6" => egui::Key::Num6,
        "7" | "NUM7" => egui::Key::Num7,
        "8" | "NUM8" => egui::Key::Num8,
        "9" | "NUM9" => egui::Key::Num9,
        "DELETE" | "DEL" => egui::Key::Delete,
        "BACKSPACE" => egui::Key::Backspace,
        "ENTER" => egui::Key::Enter,
        "ESCAPE" => egui::Key::Escape,
        "SPACE" => egui::Key::Space,
        "TAB" => egui::Key::Tab,
        "OPENBRACKET" | "[" => egui::Key::OpenBracket,
        "CLOSEBRACKET" | "]" => egui::Key::CloseBracket,
        "ARROWLEFT" | "LEFT" => egui::Key::ArrowLeft,
        "ARROWRIGHT" | "RIGHT" => egui::Key::ArrowRight,
        "ARROWUP" | "UP" => egui::Key::ArrowUp,
        "ARROWDOWN" | "DOWN" => egui::Key::ArrowDown,
        "F1" => egui::Key::F1,
        "F2" => egui::Key::F2,
        "F3" => egui::Key::F3,
        "F4" => egui::Key::F4,
        "F5" => egui::Key::F5,
        "F6" => egui::Key::F6,
        "F7" => egui::Key::F7,
        "F8" => egui::Key::F8,
        "F9" => egui::Key::F9,
        "F10" => egui::Key::F10,
        "F11" => egui::Key::F11,
        "F12" => egui::Key::F12,
        _ => return None,
    })
}

pub fn egui_key_to_name(k: egui::Key) -> Option<&'static str> {
    Some(match k {
        egui::Key::A => "A",
        egui::Key::B => "B",
        egui::Key::C => "C",
        egui::Key::D => "D",
        egui::Key::E => "E",
        egui::Key::F => "F",
        egui::Key::G => "G",
        egui::Key::H => "H",
        egui::Key::I => "I",
        egui::Key::J => "J",
        egui::Key::K => "K",
        egui::Key::L => "L",
        egui::Key::M => "M",
        egui::Key::N => "N",
        egui::Key::O => "O",
        egui::Key::P => "P",
        egui::Key::Q => "Q",
        egui::Key::R => "R",
        egui::Key::S => "S",
        egui::Key::T => "T",
        egui::Key::U => "U",
        egui::Key::V => "V",
        egui::Key::W => "W",
        egui::Key::X => "X",
        egui::Key::Y => "Y",
        egui::Key::Z => "Z",
        egui::Key::Num0 => "0",
        egui::Key::Num1 => "1",
        egui::Key::Num2 => "2",
        egui::Key::Num3 => "3",
        egui::Key::Num4 => "4",
        egui::Key::Num5 => "5",
        egui::Key::Num6 => "6",
        egui::Key::Num7 => "7",
        egui::Key::Num8 => "8",
        egui::Key::Num9 => "9",
        egui::Key::Delete => "Delete",
        egui::Key::Backspace => "Backspace",
        egui::Key::Enter => "Enter",
        egui::Key::Escape => "Escape",
        egui::Key::Space => "Space",
        egui::Key::Tab => "Tab",
        egui::Key::OpenBracket => "OpenBracket",
        egui::Key::CloseBracket => "CloseBracket",
        egui::Key::ArrowLeft => "ArrowLeft",
        egui::Key::ArrowRight => "ArrowRight",
        egui::Key::ArrowUp => "ArrowUp",
        egui::Key::ArrowDown => "ArrowDown",
        egui::Key::F1 => "F1",
        egui::Key::F2 => "F2",
        egui::Key::F3 => "F3",
        egui::Key::F4 => "F4",
        egui::Key::F5 => "F5",
        egui::Key::F6 => "F6",
        egui::Key::F7 => "F7",
        egui::Key::F8 => "F8",
        egui::Key::F9 => "F9",
        egui::Key::F10 => "F10",
        egui::Key::F11 => "F11",
        egui::Key::F12 => "F12",
        _ => return None,
    })
}

pub fn capture_pressed_chord(ctx: &egui::Context) -> Option<KeyChord> {
    let all_keys = [
        egui::Key::A, egui::Key::B, egui::Key::C, egui::Key::D, egui::Key::E,
        egui::Key::F, egui::Key::G, egui::Key::H, egui::Key::I, egui::Key::J,
        egui::Key::K, egui::Key::L, egui::Key::M, egui::Key::N, egui::Key::O,
        egui::Key::P, egui::Key::Q, egui::Key::R, egui::Key::S, egui::Key::T,
        egui::Key::U, egui::Key::V, egui::Key::W, egui::Key::X, egui::Key::Y,
        egui::Key::Z,
        egui::Key::Num0, egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4,
        egui::Key::Num5, egui::Key::Num6, egui::Key::Num7, egui::Key::Num8, egui::Key::Num9,
        egui::Key::Delete, egui::Key::Backspace, egui::Key::Enter, egui::Key::Space, egui::Key::Tab,
        egui::Key::OpenBracket, egui::Key::CloseBracket,
        egui::Key::ArrowLeft, egui::Key::ArrowRight, egui::Key::ArrowUp, egui::Key::ArrowDown,
        egui::Key::F1, egui::Key::F2, egui::Key::F3, egui::Key::F4,
        egui::Key::F5, egui::Key::F6, egui::Key::F7, egui::Key::F8,
        egui::Key::F9, egui::Key::F10, egui::Key::F11, egui::Key::F12,
    ];
    ctx.input(|i| {
        for &k in &all_keys {
            if i.key_pressed(k) {
                if let Some(name) = egui_key_to_name(k) {
                    return Some(KeyChord {
                        ctrl: i.modifiers.ctrl || i.modifiers.command,
                        alt: i.modifiers.alt,
                        shift: i.modifiers.shift,
                        key: name.to_string(),
                    });
                }
            }
        }
        None
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutEntry {
    pub id: String,
    pub label: String,
    pub category: String,
    pub command_id: String,
    pub chord: Option<KeyChord>,
    pub default_chord: Option<KeyChord>,
    #[serde(default)]
    pub is_custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutRegistry {
    pub entries: Vec<ShortcutEntry>,
}

impl Default for ShortcutRegistry {
    fn default() -> Self {
        Self::default_bindings()
    }
}

fn def_entry(
    id: &str,
    label: &str,
    category: &str,
    command_id: &str,
    ctrl: bool,
    alt: bool,
    shift: bool,
    key: &str,
) -> ShortcutEntry {
    let chord = Some(KeyChord::new(ctrl, alt, shift, key));
    ShortcutEntry {
        id: id.into(),
        label: label.into(),
        category: category.into(),
        command_id: command_id.into(),
        chord: chord.clone(),
        default_chord: chord,
        is_custom: false,
    }
}

impl ShortcutRegistry {
    pub fn default_bindings() -> Self {
        Self {
            entries: vec![
                // File
                def_entry("file.open", "Open PDF", "File", "open_pdf", true, false, false, "O"),
                def_entry("file.save", "Save / Export Modal", "File", "save_modal", true, false, false, "S"),
                def_entry("file.save_dup", "Save as New Copy & Switch", "File", "save_duplicate", true, false, true, "S"),
                def_entry("file.print", "Print & N-Up Setup", "File", "print_modal", true, false, false, "P"),
                // Edit
                def_entry("edit.undo", "Undo", "Edit", "undo", true, false, false, "Z"),
                def_entry("edit.redo", "Redo", "Edit", "redo", true, false, false, "Y"),
                def_entry("edit.duplicate", "Duplicate Selection", "Edit", "duplicate_sel", true, false, false, "D"),
                def_entry("edit.select_all", "Select All Objects", "Edit", "select_all", true, false, false, "A"),
                def_entry("edit.delete", "Delete Selection", "Edit", "delete_sel", false, false, false, "Delete"),
                def_entry("edit.delete_bs", "Delete Selection (Backspace)", "Edit", "delete_sel_bs", false, false, false, "Backspace"),
                def_entry("edit.copy_style", "Copy Text Style", "Edit", "copy_style", true, true, false, "C"),
                def_entry("edit.paste_style", "Paste Text Style", "Edit", "paste_style", true, true, false, "V"),
                def_entry("edit.inline_text", "Edit Selected Text Inline", "Edit", "inline_edit", false, false, false, "Enter"),
                // View & Search
                def_entry("view.fullscreen", "Toggle Fullscreen", "View", "toggle_fullscreen", false, false, false, "F11"),
                def_entry("view.present_start", "Present from Slide 1", "View", "present_start", false, false, false, "F5"),
                def_entry("view.present_current", "Present from Current Slide", "View", "present_current", false, false, true, "F5"),
                def_entry("view.command_search", "Command Search", "View", "ribbon_search", true, false, false, "K"),
                def_entry("view.find", "Find & Replace", "View", "find_replace", true, false, false, "F"),
                def_entry("view.zoom_fit", "Zoom Reset 100% (Shift+1)", "View", "zoom_100_1", false, false, true, "1"),
                def_entry("view.zoom_zero", "Zoom Reset 100% (Shift+0)", "View", "zoom_100_0", false, false, true, "0"),
                // Tools
                def_entry("tool.select", "Select Tool", "Tools", "tool_select", false, false, false, "V"),
                def_entry("tool.pan", "Pan Tool", "Tools", "tool_pan", false, false, false, "H"),
                def_entry("tool.edit_text", "Edit Text Tool", "Tools", "tool_edit_text", false, false, false, "T"),
                def_entry("tool.text_box", "Text Box Tool", "Tools", "tool_text_box", false, false, false, "B"),
                def_entry("tool.shape", "Shape Tool", "Tools", "tool_shape", false, false, false, "R"),
                def_entry("tool.image", "Add Image Tool", "Tools", "tool_image", false, false, false, "I"),
                def_entry("tool.link", "Add Link Tool", "Tools", "tool_link", false, false, false, "K"),
                def_entry("tool.sign", "Signature Tool", "Tools", "tool_sign", false, false, false, "S"),
                def_entry("tool.measure", "Measure Distance Tool", "Tools", "tool_measure", false, false, false, "M"),
                // Align & Transform
                def_entry("align.left", "Align Left", "Align & Transform", "align_left", false, true, false, "A"),
                def_entry("align.right", "Align Right", "Align & Transform", "align_right", false, true, false, "D"),
                def_entry("align.top", "Align Top", "Align & Transform", "align_top", false, true, false, "W"),
                def_entry("align.bottom", "Align Bottom", "Align & Transform", "align_bottom", false, true, false, "S"),
                def_entry("align.center_h", "Align Center Horizontal", "Align & Transform", "align_ch", false, true, false, "H"),
                def_entry("align.center_v", "Align Center Vertical", "Align & Transform", "align_cv", false, true, false, "V"),
                def_entry("transform.flip_h", "Flip Horizontal", "Align & Transform", "flip_h", false, false, true, "H"),
                def_entry("transform.flip_v", "Flip Vertical", "Align & Transform", "flip_v", false, false, true, "V"),
                // Layers
                def_entry("layer.front", "Bring to Front", "Layers", "layer_front", false, false, false, "CloseBracket"),
                def_entry("layer.back", "Send to Back", "Layers", "layer_back", false, false, false, "OpenBracket"),
                def_entry("layer.forward", "Bring Forward", "Layers", "layer_forward", true, false, false, "CloseBracket"),
                def_entry("layer.backward", "Send Backward", "Layers", "layer_backward", true, false, false, "OpenBracket"),
            ],
        }
    }

    pub fn load_or_default(path: &Path) -> Self {
        let mut reg = Self::default_bindings();
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(saved) = serde_json::from_str::<Self>(&raw) {
                let mut by_id: BTreeMap<String, ShortcutEntry> = saved
                    .entries
                    .into_iter()
                    .map(|e| (e.id.clone(), e))
                    .collect();
                for e in &mut reg.entries {
                    if let Some(s) = by_id.remove(&e.id) {
                        e.chord = s.chord;
                    }
                }
                for (_, custom) in by_id {
                    if custom.is_custom {
                        reg.entries.push(custom);
                    }
                }
            }
        }
        reg
    }

    pub fn save(&self, path: &Path) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn is_pressed(&self, id: &str, ctx: &egui::Context) -> bool {
        self.entries
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| e.chord.as_ref())
            .is_some_and(|ch| ch.pressed_in(ctx))
    }

    pub fn chord_label(&self, id: &str) -> String {
        self.entries
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| e.chord.as_ref())
            .map(KeyChord::display_string)
            .unwrap_or_default()
    }

    pub fn set_chord(&mut self, id: &str, chord: Option<KeyChord>) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.chord = chord;
        }
    }

    pub fn add_custom_shortcut(
        &mut self,
        label: String,
        command_id: String,
        chord: KeyChord,
    ) -> String {
        let idx = self.entries.iter().filter(|e| e.is_custom).count() + 1;
        let id = format!("custom.{command_id}.{idx}");
        self.entries.push(ShortcutEntry {
            id: id.clone(),
            label,
            category: "Custom".into(),
            command_id,
            chord: Some(chord),
            default_chord: None,
            is_custom: true,
        });
        id
    }

    pub fn remove_custom(&mut self, id: &str) {
        self.entries.retain(|e| !(e.is_custom && e.id == id));
    }

    pub fn reset_entry(&mut self, id: &str) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.chord = e.default_chord.clone();
        }
    }

    pub fn reset_all_defaults(&mut self) {
        let customs: Vec<ShortcutEntry> = self.entries.iter().filter(|e| e.is_custom).cloned().collect();
        let mut fresh = Self::default_bindings();
        fresh.entries.extend(customs);
        *self = fresh;
    }

    pub fn find_conflicts(&self, exclude_id: &str, chord: &KeyChord) -> Vec<String> {
        self.entries
            .iter()
            .filter(|e| e.id != exclude_id && e.chord.as_ref() == Some(chord))
            .map(|e| e.label.clone())
            .collect()
    }

    pub fn merge_mod_shortcuts(&mut self, hooks: &[pede_ef_plugin_api::ModShortcutHook], mod_id: &str) {
        for (i, hk) in hooks.iter().enumerate() {
            let sid = format!("mod.{mod_id}.{i}");
            if self.entries.iter().any(|e| e.id == sid) {
                continue;
            }
            if let Some(chord) = KeyChord::parse_str(&hk.key) {
                self.entries.push(ShortcutEntry {
                    id: sid,
                    label: if hk.label.is_empty() {
                        format!("Mod ({mod_id}): {}", hk.command)
                    } else {
                        hk.label.clone()
                    },
                    category: format!("Mod: {mod_id}"),
                    command_id: hk.command.clone(),
                    chord: Some(chord.clone()),
                    default_chord: Some(chord),
                    is_custom: false,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_registry_custom_conflict_and_roundtrip() {
        let mut reg = ShortcutRegistry::default_bindings();
        assert_eq!(reg.chord_label("file.open"), "Ctrl+O");
        assert_eq!(reg.chord_label("view.fullscreen"), "F11");
        assert_eq!(reg.chord_label("view.present_start"), "F5");
        assert_eq!(reg.chord_label("view.present_current"), "Shift+F5");

        let conflict_chord = KeyChord::new(true, false, false, "O");
        let conflicts = reg.find_conflicts("custom.x", &conflict_chord);
        assert!(conflicts.iter().any(|l| l == "Open PDF"));

        let cid = reg.add_custom_shortcut(
            "Open Tables".into(),
            "focus_tables".into(),
            KeyChord::new(true, true, false, "T"),
        );
        assert_eq!(reg.chord_label(&cid), "Ctrl+Alt+T");

        let dir = std::env::temp_dir().join(format!("pede_ef_shortcuts_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("shortcuts.json");
        reg.set_chord("tool.select", Some(KeyChord::new(false, false, false, "Q")));
        reg.save(&path);

        let loaded = ShortcutRegistry::load_or_default(&path);
        assert_eq!(loaded.chord_label("tool.select"), "Q");
        assert_eq!(loaded.chord_label(&cid), "Ctrl+Alt+T");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
