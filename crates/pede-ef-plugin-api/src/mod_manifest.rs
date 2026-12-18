use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModToolHook {
    pub id: String,
    pub label: String,
    pub description: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModPanelHook {
    pub id: String,
    pub title: String,
    pub command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModShortcutHook {
    pub key: String,
    pub command: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModActionPipeline {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub steps: Vec<String>,
    #[serde(default)]
    pub shortcut: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub themes: Vec<String>,
    #[serde(default)]
    pub tools: Vec<ModToolHook>,
    #[serde(default)]
    pub panels: Vec<ModPanelHook>,
    #[serde(default)]
    pub shortcuts: Vec<ModShortcutHook>,
    #[serde(default)]
    pub actions: Vec<ModActionPipeline>,
    #[serde(default)]
    pub background_images: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub enabled_by_default: bool,
    /// Reserved for future sandboxed WASM plugin runtime (wasmtime/extism).
    #[serde(default)]
    pub wasm_entry: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LoadedMod {
    pub root_dir: PathBuf,
    pub manifest: ModManifest,
    pub resolved_themes: Vec<PathBuf>,
    pub resolved_backgrounds: BTreeMap<String, PathBuf>,
}

fn push_unique_path(list: &mut Vec<PathBuf>, path: PathBuf) {
    if path.is_file() && !list.iter().any(|p| p == &path) {
        list.push(path);
    }
}

fn load_mod_from_manifest(manifest_path: &Path, root_dir: &Path) -> Option<LoadedMod> {
    let raw = std::fs::read_to_string(manifest_path).ok()?;
    let manifest = serde_json::from_str::<ModManifest>(&raw).ok()?;
    let mut resolved_themes: Vec<PathBuf> = Vec::new();
    for rel in &manifest.themes {
        push_unique_path(&mut resolved_themes, root_dir.join(rel));
    }
    // Auto-discover drop-in themes under `<mod_dir>/themes/*.json` if any exist.
    let sub_themes_dir = root_dir.join("themes");
    if sub_themes_dir.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&sub_themes_dir) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.extension().is_some_and(|e| e == "json") {
                    push_unique_path(&mut resolved_themes, p);
                }
            }
        }
    }
    let mut resolved_backgrounds = BTreeMap::new();
    for (k, rel) in &manifest.background_images {
        let p = root_dir.join(rel);
        if p.is_file() {
            resolved_backgrounds.insert(k.clone(), p);
        }
    }
    Some(LoadedMod {
        root_dir: root_dir.to_path_buf(),
        manifest,
        resolved_themes,
        resolved_backgrounds,
    })
}

/// Scans `mods_dir` for `<mod-name>/mod.json` folders AND single-file `<name>.json` drop-in manifests.
pub fn discover_mods(mods_dir: &Path) -> Vec<LoadedMod> {
    let mut loaded = Vec::new();
    let Ok(entries) = std::fs::read_dir(mods_dir) else {
        return loaded;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let manifest_path = path.join("mod.json");
            if manifest_path.is_file() {
                if let Some(m) = load_mod_from_manifest(&manifest_path, &path) {
                    loaded.push(m);
                }
            }
        } else if path.is_file() && path.extension().is_some_and(|e| e == "json") {
            if let Some(m) = load_mod_from_manifest(&path, mods_dir) {
                loaded.push(m);
            }
        }
    }

    loaded.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id));
    loaded
}
