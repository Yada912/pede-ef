use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub label: String,
    /// Serialized PDF snapshot bytes for clean, exact undo/redo across structural mutations.
    /// For multi-GB workflows, large unchanged blobs are avoided via project incremental deltas
    /// or bounded history depth.
    pub pdf_snapshot: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct EditHistory {
    undo_stack: Vec<HistoryEntry>,
    redo_stack: Vec<HistoryEntry>,
    max_entries: usize,
}

impl Default for EditHistory {
    fn default() -> Self {
        Self::new(32)
    }
}

impl EditHistory {
    pub fn new(max_entries: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_entries: max_entries.max(1),
        }
    }

    pub fn push(&mut self, label: impl Into<String>, snapshot: Vec<u8>) {
        self.redo_stack.clear();
        if self.undo_stack.len() >= self.max_entries {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(HistoryEntry {
            label: label.into(),
            pdf_snapshot: snapshot,
        });
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self, current_label: impl Into<String>, current_snapshot: Vec<u8>) -> Option<HistoryEntry> {
        let prev = self.undo_stack.pop()?;
        self.redo_stack.push(HistoryEntry {
            label: current_label.into(),
            pdf_snapshot: current_snapshot,
        });
        Some(prev)
    }

    pub fn redo(&mut self, current_label: impl Into<String>, current_snapshot: Vec<u8>) -> Option<HistoryEntry> {
        let next = self.redo_stack.pop()?;
        if self.undo_stack.len() >= self.max_entries {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(HistoryEntry {
            label: current_label.into(),
            pdf_snapshot: current_snapshot,
        });
        Some(next)
    }

    pub fn undo_labels(&self) -> Vec<&str> {
        self.undo_stack.iter().map(|e| e.label.as_str()).collect()
    }

    pub fn redo_labels(&self) -> Vec<&str> {
        self.redo_stack.iter().map(|e| e.label.as_str()).collect()
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}
