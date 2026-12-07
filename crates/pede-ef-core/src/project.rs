use crate::error::{CoreError, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Writes bytes safely via `<path>.pedeef.tmp` + flush + atomic rename.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("output");
    let tmp_path = path.with_file_name(format!(".{file_name}.{}.pedeef.tmp", std::process::id()));
    {
        let mut f = File::create(&tmp_path)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    // On Windows, fs::rename replaces existing target cleanly in modern std, but remove fallback ensures reliability.
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path)?;
    Ok(())
}

pub fn sha256_file_streaming(path: &Path) -> Result<String> {
    use std::io::Read;
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectOpRecord {
    pub seq: u64,
    pub timestamp: String,
    pub action: String,
    pub details: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectManifest {
    pub format_version: u32,
    pub project_id: String,
    pub created_at: String,
    pub updated_at: String,
    pub source_pdf_path: Option<String>,
    pub source_pdf_sha256: Option<String>,
    pub source_pdf_size_bytes: u64,
    pub staged_blobs: Vec<String>,
    pub has_working_snapshot: bool,
    pub op_count: u64,
}

/// Non-destructive `.pedeef` project bundle directory.
/// Original source PDFs are never mutated in-place.
#[derive(Debug, Clone)]
pub struct SafeProject {
    pub project_dir: PathBuf,
    pub manifest: ProjectManifest,
    pub journal: Vec<ProjectOpRecord>,
    pub dirty: bool,
}

impl SafeProject {
    pub fn create_new(project_dir: &Path, source_pdf: Option<&Path>) -> Result<Self> {
        fs::create_dir_all(project_dir.join("blobs"))?;
        let now = Utc::now().to_rfc3339();
        let (src_path_str, src_hash, src_size) = if let Some(p) = source_pdf {
            let meta = fs::metadata(p)?;
            let hash = if meta.len() <= 512 * 1024 * 1024 {
                Some(sha256_file_streaming(p)?)
            } else {
                // Fast partial fingerprint for multi-GB files can be complemented with size; streaming works too.
                Some(sha256_file_streaming(p)?)
            };
            (Some(p.to_string_lossy().into_owned()), hash, meta.len())
        } else {
            (None, None, 0)
        };

        let manifest = ProjectManifest {
            format_version: 1,
            project_id: format!("pedeef-{}", Utc::now().timestamp_millis()),
            created_at: now.clone(),
            updated_at: now,
            source_pdf_path: src_path_str,
            source_pdf_sha256: src_hash,
            source_pdf_size_bytes: src_size,
            staged_blobs: Vec::new(),
            has_working_snapshot: false,
            op_count: 0,
        };

        let project = Self {
            project_dir: project_dir.to_path_buf(),
            manifest,
            journal: Vec::new(),
            dirty: false,
        };
        project.save_manifest()?;
        Ok(project)
    }

    pub fn open(project_dir: &Path) -> Result<Self> {
        let manifest_path = project_dir.join("manifest.json");
        let raw = fs::read_to_string(&manifest_path)?;
        let manifest: ProjectManifest = serde_json::from_str(&raw)?;
        let journal_path = project_dir.join("journal.jsonl");
        let mut journal = Vec::new();
        if journal_path.is_file() {
            let lines = fs::read_to_string(&journal_path)?;
            for line in lines.lines() {
                if !line.trim().is_empty() {
                    journal.push(serde_json::from_str::<ProjectOpRecord>(line)?);
                }
            }
        }
        Ok(Self {
            project_dir: project_dir.to_path_buf(),
            manifest,
            journal,
            dirty: false,
        })
    }

    pub fn stage_blob(&mut self, name: &str, bytes: &[u8]) -> Result<PathBuf> {
        let blobs_dir = self.project_dir.join("blobs");
        fs::create_dir_all(&blobs_dir)?;
        let safe_name = name.replace(['/', '\\', ':'], "_");
        let target = blobs_dir.join(&safe_name);
        atomic_write(&target, bytes)?;
        if !self.manifest.staged_blobs.contains(&safe_name) {
            self.manifest.staged_blobs.push(safe_name);
        }
        self.dirty = true;
        Ok(target)
    }

    pub fn record_op(&mut self, action: impl Into<String>, details: serde_json::Value) -> Result<()> {
        let seq = self.manifest.op_count + 1;
        let rec = ProjectOpRecord {
            seq,
            timestamp: Utc::now().to_rfc3339(),
            action: action.into(),
            details,
        };
        let line = format!("{}\n", serde_json::to_string(&rec)?);
        let journal_path = self.project_dir.join("journal.jsonl");
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&journal_path)?;
        file.write_all(line.as_bytes())?;
        file.sync_all()?;

        self.manifest.op_count = seq;
        self.manifest.updated_at = Utc::now().to_rfc3339();
        self.journal.push(rec);
        self.dirty = true;
        Ok(())
    }

    pub fn save_working_snapshot(&mut self, pdf_bytes: &[u8]) -> Result<()> {
        let snap_path = self.project_dir.join("working.pdf");
        atomic_write(&snap_path, pdf_bytes)?;
        self.manifest.has_working_snapshot = true;
        self.manifest.updated_at = Utc::now().to_rfc3339();
        self.save_manifest()?;
        self.dirty = false;
        Ok(())
    }

    pub fn load_working_snapshot(&self) -> Result<Option<Vec<u8>>> {
        let snap_path = self.project_dir.join("working.pdf");
        if snap_path.is_file() {
            Ok(Some(fs::read(snap_path)?))
        } else {
            Ok(None)
        }
    }

    pub fn save_recovery_snapshot(&self, pdf_bytes: &[u8]) -> Result<()> {
        let rec_path = self.project_dir.join("recovery.snapshot.pdf");
        atomic_write(&rec_path, pdf_bytes)
    }

    pub fn recover_if_present(&self) -> Result<Option<Vec<u8>>> {
        let rec_path = self.project_dir.join("recovery.snapshot.pdf");
        if rec_path.is_file() {
            Ok(Some(fs::read(rec_path)?))
        } else {
            Ok(None)
        }
    }

    pub fn clear_recovery(&self) {
        let rec_path = self.project_dir.join("recovery.snapshot.pdf");
        let _ = fs::remove_file(rec_path);
    }

    pub fn save_manifest(&self) -> Result<()> {
        let manifest_path = self.project_dir.join("manifest.json");
        let json = serde_json::to_string_pretty(&self.manifest)?;
        atomic_write(&manifest_path, json.as_bytes())
    }

    pub fn source_pdf_path(&self) -> Result<PathBuf> {
        self.manifest
            .source_pdf_path
            .as_ref()
            .map(PathBuf::from)
            .ok_or_else(|| CoreError::Operation("project has no source PDF attached".into()))
    }
}
