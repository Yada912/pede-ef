use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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
    /// Reserved for future sandboxed WASM plugin runtime (wasmtime/extism).
    #[serde(default)]
    pub wasm_entry: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LoadedMod {
    pub root_dir: PathBuf,
    pub manifest: ModManifest,
    pub resolved_themes: Vec<PathBuf>,
}

/// Scans `mods_dir` for `<mod-name>/mod.json` manifests without failing startup on invalid mods.
pub fn discover_mods(mods_dir: &Path) -> Vec<LoadedMod> {
    let mut loaded = Vec::new();
    let Ok(entries) = std::fs::read_dir(mods_dir) else {
        return loaded;
    };

    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let manifest_path = dir.join("mod.json");
        if !manifest_path.is_file() {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&manifest_path) else {
            continue;
        };
        let Ok(manifest) = serde_json::from_str::<ModManifest>(&raw) else {
            continue;
        };
        let resolved_themes = manifest
            .themes
            .iter()
            .map(|rel| dir.join(rel))
            .filter(|p| p.is_file())
            .collect();
        loaded.push(LoadedMod {
            root_dir: dir,
            manifest,
            resolved_themes,
        });
    }

    loaded.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id));
    loaded
}
