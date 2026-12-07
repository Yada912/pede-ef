use pede_ef_plugin_api::{
    discover_mods, parse_hex_color, CommandAction, CommandContext, CommandRegistry, ModManifest,
    PanelId, ThemeSpec, ToolDescriptor,
};
use std::fs;

#[test]
fn embedded_themes_roundtrip() {
    let dark = ThemeSpec::default_dark();
    dark.validate().expect("dark theme valid");
    let json = serde_json::to_string_pretty(&dark).unwrap();
    let parsed: ThemeSpec = serde_json::from_str(&json).unwrap();
    assert_eq!(dark, parsed);

    let light = ThemeSpec::default_light();
    light.validate().expect("light theme valid");
    let rgba = parse_hex_color(&light.colors.selection_fill).unwrap();
    assert_eq!(rgba.a, 0x33);
}

#[test]
fn mod_manifest_discovery_works() {
    let dir = std::env::temp_dir().join(format!("pede_ef_mod_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let mod_dir = dir.join("sample-mod");
    let themes_dir = mod_dir.join("themes");
    fs::create_dir_all(&themes_dir).unwrap();

    let dark = ThemeSpec::default_dark();
    dark.save_to_file(&themes_dir.join("custom.json")).unwrap();

    let manifest = ModManifest {
        id: "sample-mod".into(),
        name: "Sample Mod".into(),
        version: "0.1.0".into(),
        author: "Tester".into(),
        description: "Test mod".into(),
        themes: vec!["themes/custom.json".into()],
        tools: vec![],
        panels: vec![],
        wasm_entry: None,
    };
    fs::write(
        mod_dir.join("mod.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();

    let found = discover_mods(&dir);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].manifest.id, "sample-mod");
    assert_eq!(found[0].resolved_themes.len(), 1);

    let _ = fs::remove_dir_all(&dir);
}

struct PingAction;
impl CommandAction for PingAction {
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            id: "ping".into(),
            label: "Ping".into(),
            category: "Debug".into(),
            shortcut: None,
            description: "Returns pong".into(),
        }
    }

    fn execute(&self, _ctx: &CommandContext) -> Result<String, String> {
        Ok("pong".into())
    }
}

#[test]
fn command_registry_executes_registered_actions() {
    let mut reg = CommandRegistry::new();
    reg.register(Box::new(PingAction));
    assert_eq!(reg.descriptors().len(), 1);
    assert_eq!(
        reg.execute("ping", &CommandContext::default()).unwrap(),
        "pong"
    );
    assert_ne!(PanelId::Toolbar.title(), "");
}
