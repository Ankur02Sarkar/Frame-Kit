//! Managed video-engine components (Chrome headless shell and FFmpeg).
//!
//! Components are declared in a pinned manifest (`resources/components.json`), downloaded over
//! HTTPS from allowlisted hosts with SHA-256 verification, extracted safely into a staging folder
//! and atomically installed with a receipt. The desktop app owns the install directory under the
//! app data folder; tests provide their own manifest and local fixture server.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component as PathComponent, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::settings::write_atomic;

pub const COMPONENTS_MANIFEST_JSON: &str = include_str!("../resources/components.json");
pub const RECEIPT_FILE: &str = ".framekit-component.json";
pub const CHROMIUM_COMPONENT: &str = "chromium";
pub const FFMPEG_COMPONENT: &str = "ffmpeg";
pub const KOKORO_COMPONENT: &str = "kokoro";

#[derive(Clone, Debug)]
pub enum ComponentError {
    UnknownComponent(String),
    UnsupportedPlatform {
        component: String,
        target: String,
    },
    Manifest(String),
    Http(String),
    HostNotAllowed(String),
    InsufficientDisk {
        needed: u64,
        available: u64,
    },
    ChecksumMismatch {
        expected: String,
        actual: String,
    },
    UnsafeArchiveEntry(String),
    Archive(String),
    Io {
        path: PathBuf,
        message: String,
    },
    MissingExecutable {
        component: String,
        executable: String,
    },
    Cancelled,
}

impl fmt::Display for ComponentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownComponent(id) => write!(f, "unknown component: {id}"),
            Self::UnsupportedPlatform { component, target } => {
                write!(f, "{component} has no build for {target}")
            }
            Self::Manifest(message) => write!(f, "invalid component manifest: {message}"),
            Self::Http(message) => write!(f, "download failed: {message}"),
            Self::HostNotAllowed(host) => write!(f, "download host is not allowed: {host}"),
            Self::InsufficientDisk { needed, available } => write!(
                f,
                "not enough disk space: need {}, have {}",
                format_bytes(*needed),
                format_bytes(*available)
            ),
            Self::ChecksumMismatch { expected, actual } => {
                write!(f, "checksum mismatch (expected {expected}, got {actual})")
            }
            Self::UnsafeArchiveEntry(entry) => write!(f, "unsafe archive entry: {entry}"),
            Self::Archive(message) => write!(f, "could not extract archive: {message}"),
            Self::Io { path, message } => {
                write!(f, "could not access {}: {message}", path.display())
            }
            Self::MissingExecutable {
                component,
                executable,
            } => write!(f, "{component} is missing its executable {executable}"),
            Self::Cancelled => write!(f, "cancelled"),
        }
    }
}

impl std::error::Error for ComponentError {}

impl ComponentError {
    fn io(path: &Path, error: std::io::Error) -> Self {
        Self::Io {
            path: path.to_path_buf(),
            message: error.to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Target {
    MacX64,
    MacArm64,
    LinuxX64,
    LinuxArm64,
    WinX64,
}

impl Target {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MacX64 => "mac-x64",
            Self::MacArm64 => "mac-arm64",
            Self::LinuxX64 => "linux-x64",
            Self::LinuxArm64 => "linux-arm64",
            Self::WinX64 => "win-x64",
        }
    }

    pub fn host() -> Self {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        {
            return Self::MacArm64;
        }
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        {
            return Self::MacX64;
        }
        #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
        {
            return Self::LinuxArm64;
        }
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            return Self::LinuxX64;
        }
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        {
            return Self::WinX64;
        }
        #[allow(unreachable_code)]
        {
            Self::MacX64
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArchiveKind {
    Zip,
    TarXz,
    /// A single executable file downloaded directly (e.g. ffmpeg-static binaries).
    Binary,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactDef {
    pub target: Target,
    pub url: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub archive: ArchiveKind,
    /// Executable name inside the install folder for `ArchiveKind::Binary`.
    #[serde(default)]
    pub binary_name: Option<String>,
}

/// A standalone data file downloaded directly into the install folder (e.g. Kokoro model and
/// voice files). Not tied to a platform target; the same files are used on every target.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ComponentFileDef {
    pub id: String,
    pub url: String,
    /// Safe relative path inside the install folder (for example `voices/af_heart.bin`).
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ComponentDef {
    pub id: String,
    pub name: String,
    pub version: String,
    pub license: String,
    pub source: String,
    /// Estimated total download + extracted footprint, used for the disk-space check.
    pub install_bytes: u64,
    #[serde(default)]
    pub executables: Vec<String>,
    #[serde(default)]
    pub artifacts: Vec<ArtifactDef>,
    #[serde(default)]
    pub files: Vec<ComponentFileDef>,
}

impl ComponentDef {
    pub fn artifacts_for(&self, target: Target) -> Vec<&ArtifactDef> {
        self.artifacts
            .iter()
            .filter(|artifact| artifact.target == target)
            .collect()
    }

    pub fn artifact_for(&self, target: Target) -> Option<&ArtifactDef> {
        self.artifacts
            .iter()
            .find(|artifact| artifact.target == target)
    }

    pub fn download_bytes(&self, target: Target) -> u64 {
        let artifacts: u64 = self
            .artifacts_for(target)
            .iter()
            .map(|artifact| artifact.size_bytes)
            .sum();
        let files: u64 = self.files.iter().map(|file| file.size_bytes).sum();
        artifacts + files
    }

    pub fn expected_file_paths(&self) -> Vec<String> {
        self.files.iter().map(|file| file.path.clone()).collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ComponentsManifest {
    pub schema_version: u32,
    pub allowed_hosts: Vec<String>,
    pub components: Vec<ComponentDef>,
}

impl ComponentsManifest {
    pub fn bundled() -> Result<Self, ComponentError> {
        Self::from_json(COMPONENTS_MANIFEST_JSON)
    }

    pub fn from_json(text: &str) -> Result<Self, ComponentError> {
        let manifest: Self = serde_json::from_str(text)
            .map_err(|error| ComponentError::Manifest(error.to_string()))?;
        if manifest.schema_version != 1 {
            return Err(ComponentError::Manifest(format!(
                "unsupported schemaVersion {}",
                manifest.schema_version
            )));
        }
        Ok(manifest)
    }

    pub fn component(&self, id: &str) -> Result<&ComponentDef, ComponentError> {
        self.components
            .iter()
            .find(|component| component.id == id)
            .ok_or_else(|| ComponentError::UnknownComponent(id.to_string()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallPhase {
    Downloading,
    Verifying,
    Extracting,
    Finalizing,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgress {
    pub component: String,
    pub phase: InstallPhase,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f32,
    pub artifact_index: usize,
    pub artifact_count: usize,
}

#[derive(Clone, Debug)]
pub struct InstallOptions {
    /// Test-only override for the free-space check.
    pub free_space_override: Option<u64>,
    /// Allows `http://` loopback URLs in fixture tests.
    pub allow_insecure_loopback: bool,
    pub resume: bool,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            free_space_override: None,
            allow_insecure_loopback: false,
            resume: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExecutableReceipt {
    pub name: String,
    pub rel_path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileReceipt {
    pub id: String,
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentReceipt {
    pub schema_version: u32,
    pub component: String,
    pub version: String,
    pub installed_at: String,
    pub total_bytes: u64,
    pub artifacts: Vec<String>,
    pub executables: Vec<ExecutableReceipt>,
    #[serde(default)]
    pub files: Vec<FileReceipt>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InstalledComponent {
    pub component: String,
    pub version: String,
    pub dir: PathBuf,
    pub executables: BTreeMap<String, PathBuf>,
    /// Relative (posix) path -> absolute file path for manifest `files` entries.
    pub files: BTreeMap<String, PathBuf>,
    pub total_bytes: u64,
}

impl InstalledComponent {
    pub fn executable(&self, name: &str) -> Option<&Path> {
        self.executables.get(name).map(PathBuf::as_path)
    }

    pub fn file(&self, relative: &str) -> Option<&Path> {
        self.files.get(relative).map(PathBuf::as_path)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ComponentStatus {
    Missing,
    Installed(InstalledComponent),
    RepairNeeded { reason: String },
}

impl ComponentStatus {
    pub fn is_installed(&self) -> bool {
        matches!(self, Self::Installed(_))
    }

    pub fn is_ready(&self) -> bool {
        self.is_installed()
    }
}

#[derive(Clone, Debug)]
pub struct ComponentManager {
    manifest: ComponentsManifest,
    components_dir: PathBuf,
    target: Target,
}

impl ComponentManager {
    pub fn new(manifest: ComponentsManifest, components_dir: impl Into<PathBuf>) -> Self {
        Self {
            manifest,
            components_dir: components_dir.into(),
            target: Target::host(),
        }
    }

    pub fn with_target(mut self, target: Target) -> Self {
        self.target = target;
        self
    }

    pub fn manifest(&self) -> &ComponentsManifest {
        &self.manifest
    }

    pub fn components_dir(&self) -> &Path {
        &self.components_dir
    }

    pub fn target(&self) -> Target {
        self.target
    }

    pub fn component_def(&self, id: &str) -> Result<&ComponentDef, ComponentError> {
        self.manifest.component(id)
    }

    pub fn install_dir(&self, id: &str) -> Result<PathBuf, ComponentError> {
        let component = self.component_def(id)?;
        Ok(self
            .components_dir
            .join(&component.id)
            .join(&component.version))
    }

    pub fn receipt_path(&self, id: &str) -> Result<PathBuf, ComponentError> {
        Ok(self.install_dir(id)?.join(RECEIPT_FILE))
    }

    pub fn status(&self, id: &str) -> ComponentStatus {
        match self.inspect(id, false) {
            Ok(status) => status,
            Err(error) => ComponentStatus::RepairNeeded {
                reason: error.to_string(),
            },
        }
    }

    pub fn status_deep(&self, id: &str) -> ComponentStatus {
        match self.inspect(id, true) {
            Ok(status) => status,
            Err(error) => ComponentStatus::RepairNeeded {
                reason: error.to_string(),
            },
        }
    }

    fn inspect(&self, id: &str, deep: bool) -> Result<ComponentStatus, ComponentError> {
        let component = self.component_def(id)?;
        let dir = self.install_dir(id)?;
        let receipt_path = dir.join(RECEIPT_FILE);
        if !dir.exists() {
            return Ok(ComponentStatus::Missing);
        }
        let text = match fs::read_to_string(&receipt_path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(ComponentStatus::RepairNeeded {
                    reason: "installation receipt is missing".into(),
                });
            }
            Err(error) => return Err(ComponentError::io(&receipt_path, error)),
        };
        let receipt: ComponentReceipt = serde_json::from_str(&text).map_err(|error| {
            ComponentError::Archive(format!("invalid installation receipt: {error}"))
        })?;
        if receipt.component != component.id || receipt.version != component.version {
            return Ok(ComponentStatus::RepairNeeded {
                reason: format!(
                    "receipt is for {} {} but {} {} is required",
                    receipt.component, receipt.version, component.id, component.version
                ),
            });
        }
        let mut executables = BTreeMap::new();
        for exe in &receipt.executables {
            let path = dir.join(&exe.rel_path);
            let metadata = match fs::metadata(&path) {
                Ok(metadata) => metadata,
                Err(_) => {
                    return Ok(ComponentStatus::RepairNeeded {
                        reason: format!("{} is missing", exe.name),
                    });
                }
            };
            if metadata.len() != exe.size_bytes {
                return Ok(ComponentStatus::RepairNeeded {
                    reason: format!("{} has an unexpected size", exe.name),
                });
            }
            if deep {
                let actual = sha256_file(&path)?;
                if !actual.eq_ignore_ascii_case(&exe.sha256) {
                    return Ok(ComponentStatus::RepairNeeded {
                        reason: format!("{} failed checksum verification", exe.name),
                    });
                }
            }
            executables.insert(exe.name.clone(), path);
        }
        for required in &component.executables {
            if !executables.contains_key(required) {
                return Ok(ComponentStatus::RepairNeeded {
                    reason: format!("receipt does not list {required}"),
                });
            }
        }
        let mut files = BTreeMap::new();
        for def in &component.files {
            let normalized = def.path.replace('\\', "/");
            let Some(entry) = receipt.files.iter().find(|file| file.path == normalized) else {
                return Ok(ComponentStatus::RepairNeeded {
                    reason: format!("receipt does not list {}", def.path),
                });
            };
            if entry.size_bytes != def.size_bytes {
                return Ok(ComponentStatus::RepairNeeded {
                    reason: format!("{} has an unexpected size", def.path),
                });
            }
            let path = dir.join(&normalized);
            let metadata = match fs::metadata(&path) {
                Ok(metadata) => metadata,
                Err(_) => {
                    return Ok(ComponentStatus::RepairNeeded {
                        reason: format!("{} is missing", def.path),
                    });
                }
            };
            if metadata.len() != def.size_bytes {
                return Ok(ComponentStatus::RepairNeeded {
                    reason: format!("{} has an unexpected size", def.path),
                });
            }
            if deep {
                let actual = sha256_file(&path)?;
                if !actual.eq_ignore_ascii_case(&def.sha256) {
                    return Ok(ComponentStatus::RepairNeeded {
                        reason: format!("{} failed checksum verification", def.path),
                    });
                }
            }
            files.insert(normalized, path);
        }
        let total_bytes = receipt.total_bytes;
        Ok(ComponentStatus::Installed(InstalledComponent {
            component: component.id.clone(),
            version: component.version.clone(),
            dir,
            executables,
            files,
            total_bytes,
        }))
    }

    /// Downloads and installs a component, reporting progress. Cancellation is cooperative via
    /// `cancel` and leaves no partial files behind.
    pub fn install(
        &self,
        id: &str,
        options: &InstallOptions,
        cancel: &AtomicBool,
        mut progress: impl FnMut(InstallProgress),
    ) -> Result<InstalledComponent, ComponentError> {
        let component = self.component_def(id)?;
        let artifacts = component.artifacts_for(self.target);
        let files_def = &component.files;
        if artifacts.is_empty() && files_def.is_empty() {
            return Err(ComponentError::UnsupportedPlatform {
                component: component.id.clone(),
                target: self.target.as_str().to_string(),
            });
        }
        let mut validated_files: Vec<(&ComponentFileDef, PathBuf)> =
            Vec::with_capacity(files_def.len());
        for file in files_def {
            let relative = safe_entry_path(&file.path)?;
            if relative.as_os_str().is_empty() {
                return Err(ComponentError::Manifest(format!(
                    "file entry {} has an empty path",
                    file.id
                )));
            }
            validated_files.push((file, relative));
        }
        let final_dir = self.install_dir(id)?;
        let parent = final_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.components_dir.clone());
        fs::create_dir_all(&parent).map_err(|error| ComponentError::io(&parent, error))?;

        let download_total: u64 = artifacts
            .iter()
            .map(|artifact| artifact.size_bytes)
            .sum::<u64>()
            + files_def.iter().map(|file| file.size_bytes).sum::<u64>();
        let unit_count = artifacts.len() + files_def.len();
        let needed = component
            .install_bytes
            .max(download_total.saturating_mul(2));
        let available = match options.free_space_override {
            Some(bytes) => bytes,
            None => {
                fs2::available_space(&parent).map_err(|error| ComponentError::io(&parent, error))?
            }
        };
        if available < needed {
            return Err(ComponentError::InsufficientDisk { needed, available });
        }

        let nonce = unique_nonce();
        let staging = parent.join(format!(".staging-{}-{nonce}", component.version));
        let part_for = |index: usize| {
            parent.join(format!(
                ".download-{}-{nonce}-{index}.part",
                component.version
            ))
        };
        let cleanup = || {
            let _ = fs::remove_dir_all(&staging);
            for index in 0..unit_count {
                let _ = fs::remove_file(part_for(index));
            }
        };
        let _ = fs::remove_dir_all(&staging);
        let artifact_count = unit_count;

        let result = (|| -> Result<InstalledComponent, ComponentError> {
            fs::create_dir_all(&staging).map_err(|error| ComponentError::io(&staging, error))?;
            let mut completed_bytes = 0_u64;
            let mut artifact_hashes = Vec::new();
            for (artifact_index, artifact) in artifacts.iter().enumerate() {
                let part = part_for(artifact_index);
                progress(InstallProgress {
                    component: component.id.clone(),
                    phase: InstallPhase::Downloading,
                    downloaded_bytes: completed_bytes,
                    total_bytes: download_total,
                    percent: if download_total > 0 {
                        (completed_bytes as f64 / download_total as f64 * 100.0) as f32
                    } else {
                        0.0
                    },
                    artifact_index,
                    artifact_count,
                });
                download_url(
                    &self.manifest,
                    DownloadTarget {
                        url: &artifact.url,
                        expected_size: artifact.size_bytes,
                        expected_sha256: &artifact.sha256,
                        part: &part,
                    },
                    options,
                    cancel,
                    |downloaded, _total| {
                        let overall = completed_bytes + downloaded.min(artifact.size_bytes);
                        let pct = if download_total > 0 {
                            (overall as f64 / download_total as f64 * 100.0).min(100.0) as f32
                        } else {
                            0.0
                        };
                        progress(InstallProgress {
                            component: component.id.clone(),
                            phase: InstallPhase::Downloading,
                            downloaded_bytes: overall,
                            total_bytes: download_total,
                            percent: pct,
                            artifact_index,
                            artifact_count,
                        });
                    },
                )?;
                if cancel.load(Ordering::SeqCst) {
                    return Err(ComponentError::Cancelled);
                }
                progress(InstallProgress {
                    component: component.id.clone(),
                    phase: InstallPhase::Extracting,
                    downloaded_bytes: completed_bytes + artifact.size_bytes,
                    total_bytes: download_total,
                    percent: if download_total > 0 {
                        ((completed_bytes + artifact.size_bytes) as f64 / download_total as f64
                            * 100.0)
                            .min(100.0) as f32
                    } else {
                        0.0
                    },
                    artifact_index,
                    artifact_count,
                });
                match artifact.archive {
                    ArchiveKind::Binary => {
                        let name = artifact.binary_name.clone().ok_or_else(|| {
                            ComponentError::Manifest(format!(
                                "binary artifact for {} is missing binaryName",
                                component.id
                            ))
                        })?;
                        let target = staging.join(&name);
                        fs::rename(&part, &target)
                            .or_else(|_| {
                                fs::copy(&part, &target)
                                    .map(|_| ())
                                    .and_then(|()| fs::remove_file(&part))
                            })
                            .map_err(|error| ComponentError::io(&target, error))?;
                        set_executable(&target)?;
                    }
                    kind => extract_archive(&part, kind, &staging, &component.executables)?,
                }
                let _ = fs::remove_file(&part);
                completed_bytes += artifact.size_bytes;
                artifact_hashes.push(artifact.sha256.clone());
            }

            let mut file_receipts: Vec<FileReceipt> = Vec::with_capacity(validated_files.len());
            for (offset, (file, relative)) in validated_files.iter().enumerate() {
                if cancel.load(Ordering::SeqCst) {
                    return Err(ComponentError::Cancelled);
                }
                let unit_index = artifacts.len() + offset;
                let part = part_for(unit_index);
                progress(InstallProgress {
                    component: component.id.clone(),
                    phase: InstallPhase::Downloading,
                    downloaded_bytes: completed_bytes,
                    total_bytes: download_total,
                    percent: if download_total > 0 {
                        (completed_bytes as f64 / download_total as f64 * 100.0) as f32
                    } else {
                        0.0
                    },
                    artifact_index: unit_index,
                    artifact_count,
                });
                download_url(
                    &self.manifest,
                    DownloadTarget {
                        url: &file.url,
                        expected_size: file.size_bytes,
                        expected_sha256: &file.sha256,
                        part: &part,
                    },
                    options,
                    cancel,
                    |downloaded, _total| {
                        let overall = completed_bytes + downloaded.min(file.size_bytes);
                        let pct = if download_total > 0 {
                            (overall as f64 / download_total as f64 * 100.0).min(100.0) as f32
                        } else {
                            0.0
                        };
                        progress(InstallProgress {
                            component: component.id.clone(),
                            phase: InstallPhase::Downloading,
                            downloaded_bytes: overall,
                            total_bytes: download_total,
                            percent: pct,
                            artifact_index: unit_index,
                            artifact_count,
                        });
                    },
                )?;
                if cancel.load(Ordering::SeqCst) {
                    let _ = fs::remove_file(&part);
                    return Err(ComponentError::Cancelled);
                }
                let target = staging.join(relative);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|error| ComponentError::io(parent, error))?;
                }
                fs::rename(&part, &target)
                    .or_else(|_| {
                        fs::copy(&part, &target)
                            .map(|_| ())
                            .and_then(|()| fs::remove_file(&part))
                    })
                    .map_err(|error| ComponentError::io(&target, error))?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt as _;
                    let _ = fs::set_permissions(&target, fs::Permissions::from_mode(0o644));
                }
                completed_bytes += file.size_bytes;
                file_receipts.push(FileReceipt {
                    id: file.id.clone(),
                    path: file.path.replace('\\', "/"),
                    size_bytes: file.size_bytes,
                    sha256: file.sha256.to_ascii_lowercase(),
                });
            }

            progress(InstallProgress {
                component: component.id.clone(),
                phase: InstallPhase::Finalizing,
                downloaded_bytes: download_total,
                total_bytes: download_total,
                percent: 100.0,
                artifact_index: artifact_count.saturating_sub(1),
                artifact_count,
            });

            let mut executables = Vec::new();
            let mut executable_paths = BTreeMap::new();
            for name in &component.executables {
                let found = find_executable(&staging, name).ok_or_else(|| {
                    ComponentError::MissingExecutable {
                        component: component.id.clone(),
                        executable: name.clone(),
                    }
                })?;
                let rel_path = found
                    .strip_prefix(&staging)
                    .unwrap_or(&found)
                    .to_string_lossy()
                    .replace('\\', "/");
                let metadata =
                    fs::metadata(&found).map_err(|error| ComponentError::io(&found, error))?;
                let sha256 = sha256_file(&found)?;
                executables.push(ExecutableReceipt {
                    name: name.clone(),
                    rel_path,
                    size_bytes: metadata.len(),
                    sha256,
                });
                executable_paths.insert(name.clone(), found);
            }
            let total_bytes = dir_size(&staging);
            let receipt = ComponentReceipt {
                schema_version: 1,
                component: component.id.clone(),
                version: component.version.clone(),
                installed_at: now_iso(),
                total_bytes,
                artifacts: artifact_hashes,
                executables,
                files: file_receipts,
            };
            let receipt_bytes = serde_json::to_vec_pretty(&receipt)
                .map_err(|error| ComponentError::Archive(error.to_string()))?;
            write_atomic(&staging.join(RECEIPT_FILE), &receipt_bytes)
                .map_err(|error| ComponentError::Archive(error.to_string()))?;

            if final_dir.exists() {
                fs::remove_dir_all(&final_dir)
                    .map_err(|error| ComponentError::io(&final_dir, error))?;
            }
            fs::rename(&staging, &final_dir)
                .map_err(|error| ComponentError::io(&final_dir, error))?;
            let mut installed_executables = BTreeMap::new();
            for (name, path) in executable_paths {
                let rel = path.strip_prefix(&staging).unwrap_or(&path).to_path_buf();
                installed_executables.insert(name, final_dir.join(rel));
            }
            let mut installed_files = BTreeMap::new();
            for (_, relative) in &validated_files {
                let key = relative.to_string_lossy().replace('\\', "/");
                installed_files.insert(key, final_dir.join(relative));
            }
            Ok(InstalledComponent {
                component: component.id.clone(),
                version: component.version.clone(),
                dir: final_dir.clone(),
                executables: installed_executables,
                files: installed_files,
                total_bytes,
            })
        })();

        if result.is_err() {
            cleanup();
        }
        result
    }

    pub fn verify(&self, id: &str) -> Result<bool, ComponentError> {
        Ok(self.status_deep(id).is_installed())
    }

    pub fn repair(
        &self,
        id: &str,
        options: &InstallOptions,
        cancel: &AtomicBool,
        progress: impl FnMut(InstallProgress),
    ) -> Result<InstalledComponent, ComponentError> {
        let _ = self.remove(id);
        self.install(id, options, cancel, progress)
    }

    pub fn remove(&self, id: &str) -> Result<(), ComponentError> {
        let component = self.component_def(id)?;
        let dir = self.install_dir(id)?;
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|error| ComponentError::io(&dir, error))?;
        }
        let parent = self.components_dir.join(&component.id);
        if parent.exists()
            && let Ok(entries) = fs::read_dir(&parent)
        {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with(".download-") || name.starts_with(".staging-") {
                    let path = entry.path();
                    if path.is_dir() {
                        let _ = fs::remove_dir_all(path);
                    } else {
                        let _ = fs::remove_file(path);
                    }
                }
            }
        }
        Ok(())
    }
}

struct DownloadTarget<'a> {
    url: &'a str,
    expected_size: u64,
    expected_sha256: &'a str,
    part: &'a Path,
}

fn download_url(
    manifest: &ComponentsManifest,
    target: DownloadTarget<'_>,
    options: &InstallOptions,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<(), ComponentError> {
    let DownloadTarget {
        url: url_str,
        expected_size,
        expected_sha256,
        part,
    } = target;
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(120))
        .build();
    let mut url = url::Url::parse(url_str)
        .map_err(|error| ComponentError::Http(format!("invalid URL {url_str}: {error}")))?;
    let existing = if options.resume && part.exists() {
        fs::metadata(part)
            .map(|metadata| metadata.len())
            .unwrap_or(0)
    } else {
        0
    };
    let mut redirects = 0;
    let response = loop {
        validate_url(&url, manifest, options)?;
        let mut request = agent.get(url.as_str());
        if existing > 0 {
            request = request.set("Range", &format!("bytes={existing}-"));
        }
        let result = request.call();
        let response = match result {
            Ok(response) => response,
            Err(ureq::Error::Status(status, _response)) => {
                return Err(ComponentError::Http(format!(
                    "{} returned HTTP {status}",
                    url.host_str().unwrap_or("download")
                )));
            }
            Err(error) => return Err(ComponentError::Http(error.to_string())),
        };
        let status = response.status();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            redirects += 1;
            if redirects > 5 {
                return Err(ComponentError::Http("too many redirects".into()));
            }
            let location = response
                .header("location")
                .ok_or_else(|| ComponentError::Http("redirect without Location".into()))?;
            url = url
                .join(location)
                .map_err(|error| ComponentError::Http(format!("bad redirect: {error}")))?;
            continue;
        }
        if status != 200 && status != 206 {
            return Err(ComponentError::Http(format!(
                "unexpected HTTP status {status}"
            )));
        }
        break response;
    };

    let append = existing > 0 && response.status() == 206;
    let start_offset = if append { existing } else { 0 };
    let total = response
        .header("content-length")
        .and_then(|value| value.parse::<u64>().ok())
        .map(|length| start_offset + length)
        .unwrap_or(expected_size)
        .max(expected_size);
    let mut file = if append {
        fs::OpenOptions::new()
            .append(true)
            .open(part)
            .map_err(|error| ComponentError::io(part, error))?
    } else {
        File::create(part).map_err(|error| ComponentError::io(part, error))?
    };
    let mut reader = response.into_reader();
    let mut downloaded = start_offset;
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        if cancel.load(Ordering::SeqCst) {
            drop(file);
            let _ = fs::remove_file(part);
            return Err(ComponentError::Cancelled);
        }
        let read = reader
            .read(&mut buffer)
            .map_err(|error| ComponentError::Http(error.to_string()))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .map_err(|error| ComponentError::io(part, error))?;
        downloaded += read as u64;
        on_progress(downloaded, total);
    }
    file.flush()
        .map_err(|error| ComponentError::io(part, error))?;
    drop(file);
    on_progress(downloaded, total);

    let actual = sha256_file(part)?;
    if !actual.eq_ignore_ascii_case(expected_sha256) {
        let _ = fs::remove_file(part);
        return Err(ComponentError::ChecksumMismatch {
            expected: expected_sha256.to_string(),
            actual,
        });
    }
    Ok(())
}

fn validate_url(
    url: &url::Url,
    manifest: &ComponentsManifest,
    options: &InstallOptions,
) -> Result<(), ComponentError> {
    let host = url
        .host_str()
        .ok_or_else(|| ComponentError::Http("URL has no host".into()))?;
    let allowed = manifest.allowed_hosts.iter().any(|entry| {
        if entry == "*" {
            return true;
        }
        if let Some(suffix) = entry.strip_prefix('.') {
            let host_lower = host.to_ascii_lowercase();
            let suffix_lower = suffix.to_ascii_lowercase();
            host_lower == suffix_lower || host_lower.ends_with(&format!(".{suffix_lower}"))
        } else {
            host.eq_ignore_ascii_case(entry)
        }
    });
    if !allowed {
        return Err(ComponentError::HostNotAllowed(host.to_string()));
    }
    match url.scheme() {
        "https" => Ok(()),
        "http" => {
            let loopback = matches!(host, "127.0.0.1" | "localhost" | "::1");
            if options.allow_insecure_loopback && loopback {
                Ok(())
            } else {
                Err(ComponentError::Http(format!(
                    "insecure HTTP URL rejected: {url}"
                )))
            }
        }
        other => Err(ComponentError::Http(format!(
            "unsupported URL scheme: {other}"
        ))),
    }
}

fn extract_archive(
    archive_path: &Path,
    kind: ArchiveKind,
    destination: &Path,
    executables: &[String],
) -> Result<(), ComponentError> {
    match kind {
        ArchiveKind::Zip => extract_zip(archive_path, destination, executables),
        ArchiveKind::TarXz => extract_tar_xz(archive_path, destination),
        ArchiveKind::Binary => Err(ComponentError::Archive(
            "binary artifacts are handled directly".into(),
        )),
    }
}

fn set_executable(path: &Path) -> Result<(), ComponentError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))
            .map_err(|error| ComponentError::io(path, error))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn extract_zip(
    archive_path: &Path,
    destination: &Path,
    executables: &[String],
) -> Result<(), ComponentError> {
    let file = File::open(archive_path).map_err(|error| ComponentError::io(archive_path, error))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|error| ComponentError::Archive(error.to_string()))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| ComponentError::Archive(error.to_string()))?;
        let raw_name = entry.name().to_string();
        if let Some(mode) = entry.unix_mode()
            && mode & 0o170000 == 0o120000
        {
            return Err(ComponentError::UnsafeArchiveEntry(raw_name));
        }
        let relative = safe_entry_path(&raw_name)?;
        if relative.as_os_str().is_empty() {
            continue;
        }
        let target = destination.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|error| ComponentError::io(&target, error))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| ComponentError::io(parent, error))?;
        }
        let mut out = File::create(&target).map_err(|error| ComponentError::io(&target, error))?;
        std::io::copy(&mut entry, &mut out).map_err(|error| ComponentError::io(&target, error))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let base = raw_name.rsplit('/').next().unwrap_or(&raw_name);
            let is_exe = entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0)
                || executables
                    .iter()
                    .any(|name| name == base || format!("{name}.exe") == base);
            let mode = if is_exe { 0o755 } else { 0o644 };
            let _ = fs::set_permissions(&target, fs::Permissions::from_mode(mode));
        }
    }
    Ok(())
}

fn extract_tar_xz(archive_path: &Path, destination: &Path) -> Result<(), ComponentError> {
    let file = File::open(archive_path).map_err(|error| ComponentError::io(archive_path, error))?;
    let decoder = xz2::read::XzDecoder::new(file);
    let mut archive = tar::Archive::new(decoder);
    let entries = archive
        .entries()
        .map_err(|error| ComponentError::Archive(error.to_string()))?;
    for entry in entries {
        let mut entry = entry.map_err(|error| ComponentError::Archive(error.to_string()))?;
        let entry_type = entry.header().entry_type();
        if entry_type.is_symlink() || entry_type.is_hard_link() {
            return Err(ComponentError::UnsafeArchiveEntry(
                entry
                    .path()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|_| "<unknown>".into()),
            ));
        }
        let raw_path = entry
            .path()
            .map_err(|error| ComponentError::Archive(error.to_string()))?
            .to_path_buf();
        let relative = safe_entry_path(&raw_path.to_string_lossy())?;
        if relative.as_os_str().is_empty() {
            continue;
        }
        let target = destination.join(&relative);
        if entry_type.is_dir() {
            fs::create_dir_all(&target).map_err(|error| ComponentError::io(&target, error))?;
            continue;
        }
        if !entry_type.is_file() {
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| ComponentError::io(parent, error))?;
        }
        let mut out = File::create(&target).map_err(|error| ComponentError::io(&target, error))?;
        std::io::copy(&mut entry, &mut out).map_err(|error| ComponentError::io(&target, error))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = entry.header().mode().unwrap_or(0o644);
            let mode = if mode & 0o111 != 0 { 0o755 } else { 0o644 };
            let _ = fs::set_permissions(&target, fs::Permissions::from_mode(mode));
        }
    }
    Ok(())
}

fn safe_entry_path(raw: &str) -> Result<PathBuf, ComponentError> {
    let normalized = raw.replace('\\', "/");
    let trimmed = normalized.trim_start_matches("./");
    if trimmed.starts_with('/') || normalized.contains(':') {
        return Err(ComponentError::UnsafeArchiveEntry(raw.to_string()));
    }
    let mut out = PathBuf::new();
    for part in trimmed.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(ComponentError::UnsafeArchiveEntry(raw.to_string()));
        }
        out.push(part);
    }
    for component in out.components() {
        if !matches!(component, PathComponent::Normal(_)) {
            return Err(ComponentError::UnsafeArchiveEntry(raw.to_string()));
        }
    }
    Ok(out)
}

fn find_executable(root: &Path, name: &str) -> Option<PathBuf> {
    let mut matches = Vec::new();
    collect_executable_matches(root, name, 0, &mut matches);
    matches.sort_by_key(|path| {
        (
            path.components().count(),
            path.to_string_lossy().to_string(),
        )
    });
    matches.into_iter().next()
}

fn collect_executable_matches(dir: &Path, name: &str, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 8 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_executable_matches(&path, name, depth + 1, out);
        } else if file_type.is_file() {
            let file_name = entry.file_name();
            let file_name = file_name.to_string_lossy();
            if file_name == name || file_name == format!("{name}.exe") {
                out.push(path);
            }
        }
    }
}

pub fn sha256_file(path: &Path) -> Result<String, ComponentError> {
    let mut file = File::open(path).map_err(|error| ComponentError::io(path, error))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| ComponentError::io(path, error))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex_encode(&hasher.finalize()))
}

pub fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0;
    for entry in entries.flatten() {
        let p = entry.path();
        if let Ok(metadata) = fs::symlink_metadata(&p) {
            if metadata.is_dir() {
                total += dir_size(&p);
            } else {
                total += metadata.len();
            }
        }
    }
    total
}

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub fn format_bytes(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * MB;
    let value = bytes as f64;
    if value >= GB {
        format!("{:.1} GB", value / GB)
    } else if value >= MB {
        format!("{:.0} MB", value / MB)
    } else if value >= 1024.0 {
        format!("{:.0} KB", value / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn unique_nonce() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("{}-{nanos}", std::process::id())
}

fn now_iso() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0) as i64;
    let format = time::format_description::well_known::Rfc3339;
    time::OffsetDateTime::from_unix_timestamp(seconds)
        .ok()
        .and_then(|value| value.format(&format).ok())
        .unwrap_or_else(|| "1970-01-01T00:00:00Z".into())
}

/// Convenience: the installed executable paths for the media-host environment.
pub fn component_env(manager: &ComponentManager) -> HashMap<String, PathBuf> {
    let mut env = HashMap::new();
    for id in [CHROMIUM_COMPONENT, FFMPEG_COMPONENT] {
        if let ComponentStatus::Installed(installed) = manager.status(id) {
            match id {
                CHROMIUM_COMPONENT => {
                    if let Some(path) = installed.executable("chrome-headless-shell") {
                        env.insert("chromium".into(), path.to_path_buf());
                    }
                }
                FFMPEG_COMPONENT => {
                    if let Some(path) = installed.executable("ffmpeg") {
                        env.insert("ffmpeg".into(), path.to_path_buf());
                    }
                    if let Some(path) = installed.executable("ffprobe") {
                        env.insert("ffprobe".into(), path.to_path_buf());
                    }
                }
                _ => {}
            }
        }
    }
    env
}
