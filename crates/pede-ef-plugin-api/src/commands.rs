use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PanelId {
    Toolbar,
    Pages,
    Layers,
    Canvas,
    Inspector,
    Objects,
    Metadata,
    Fonts,
    Links,
    Sign,
    Clipboard,
    History,
    Find,
    Measurements,
    Tables,
    Formulas,
    Codes,
    Scanner,
    Shortcuts,
    Console,
    Mcp,
    Settings,
}

impl PanelId {
    pub fn title(self) -> &'static str {
        match self {
            PanelId::Toolbar => "Tools",
            PanelId::Pages => "Pages",
            PanelId::Layers => "Layers",
            PanelId::Canvas => "Document",
            PanelId::Inspector => "Inspector",
            PanelId::Objects => "Objects",
            PanelId::Metadata => "Metadata",
            PanelId::Fonts => "Fonts",
            PanelId::Links => "Links",
            PanelId::Sign => "Sign",
            PanelId::Clipboard => "Clipboard",
            PanelId::History => "History",
            PanelId::Find => "Find & Replace",
            PanelId::Measurements => "Measurements",
            PanelId::Tables => "Tables & Sheets",
            PanelId::Formulas => "Formulas",
            PanelId::Codes => "QR & Barcodes",
            PanelId::Scanner => "Webcam Scanner",
            PanelId::Shortcuts => "Shortcuts",
            PanelId::Console => "Console & MCP",
            PanelId::Mcp => "MCP Guide",
            PanelId::Settings => "Preferences",
        }
    }

    pub fn all_dockable() -> &'static [PanelId] {
        &[
            PanelId::Toolbar,
            PanelId::Pages,
            PanelId::Layers,
            PanelId::Canvas,
            PanelId::Inspector,
            PanelId::Objects,
            PanelId::Metadata,
            PanelId::Fonts,
            PanelId::Links,
            PanelId::Sign,
            PanelId::Clipboard,
            PanelId::History,
            PanelId::Find,
            PanelId::Measurements,
            PanelId::Tables,
            PanelId::Formulas,
            PanelId::Codes,
            PanelId::Scanner,
            PanelId::Shortcuts,
            PanelId::Console,
            PanelId::Mcp,
            PanelId::Settings,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolDescriptor {
    pub id: String,
    pub label: String,
    pub category: String,
    pub shortcut: Option<String>,
    pub description: String,
}

#[derive(Debug, Clone, Default)]
pub struct CommandContext {
    pub active_pdf_path: Option<String>,
    pub active_page_index: Option<usize>,
    pub params: BTreeMap<String, String>,
}

pub trait CommandAction: Send + Sync {
    fn descriptor(&self) -> ToolDescriptor;
    fn execute(&self, ctx: &CommandContext) -> Result<String, String>;
}

#[derive(Default)]
pub struct CommandRegistry {
    actions: BTreeMap<String, Box<dyn CommandAction>>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, action: Box<dyn CommandAction>) {
        let id = action.descriptor().id;
        self.actions.insert(id, action);
    }

    pub fn descriptors(&self) -> Vec<ToolDescriptor> {
        self.actions.values().map(|a| a.descriptor()).collect()
    }

    pub fn execute(&self, id: &str, ctx: &CommandContext) -> Result<String, String> {
        let action = self
            .actions
            .get(id)
            .ok_or_else(|| format!("unknown command '{id}'"))?;
        action.execute(ctx)
    }
}
