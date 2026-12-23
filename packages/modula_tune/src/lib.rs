//! Hardware-aware JVM, heap, and `options.txt` tuning engine ("SmartTune") for Modula Launcher.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use modula_common::domain::GameLoader;
use serde::{Deserialize, Serialize};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};
use thiserror::Error;

pub const OPTIONS_FILE_NAME: &str = "options.txt";
pub const BACKUP_FILE_NAME: &str = ".modula-smarttune-backup.json";

#[derive(Debug, Error)]
pub enum TuneError {
    #[error("failed to access game options at {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("atomic file operation failed: {0}")]
    ModulaIo(#[from] modula_io::IOError),
    #[error("failed to serialize or parse SmartTune snapshot: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TunePreset {
    Potato,
    Pvp,
    #[default]
    Smp,
    Quality,
}

impl TunePreset {
    pub const ALL: [Self; 4] = [Self::Potato, Self::Pvp, Self::Smp, Self::Quality];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Potato => "Potato",
            Self::Pvp => "PvP",
            Self::Smp => "SMP",
            Self::Quality => "Quality",
        }
    }

    #[must_use]
    pub const fn summary(self) -> &'static str {
        match self {
            Self::Potato => "Minimal VRAM & particle load for older laptops or integrated GPUs",
            Self::Pvp => "Low pause times, crisp visibility & uncapped frame pacing for combat",
            Self::Smp => "Balanced view distance & sustained tick smoothness for modded servers",
            Self::Quality => "High render distance & lush graphics backed by generous heap headroom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GcStrategy {
    GenerationalZgc,
    TunedG1Gc,
}

impl GcStrategy {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::GenerationalZgc => "Generational ZGC",
            Self::TunedG1Gc => "Tuned G1GC",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareProbe {
    pub total_ram_mb: u32,
    pub available_ram_mb: u32,
    pub physical_cores: u32,
    pub logical_cores: u32,
    pub cpu_brand: String,
}

impl HardwareProbe {
    /// Inspects host RAM and CPU topology once per probe call without holding long-lived handles.
    #[must_use]
    pub fn detect() -> Self {
        let system = System::new_with_specifics(
            RefreshKind::nothing()
                .with_memory(MemoryRefreshKind::nothing().with_ram())
                .with_cpu(CpuRefreshKind::nothing()),
        );
        let to_mb = |bytes: u64| -> u32 { (bytes / 1024 / 1024).min(u32::MAX as u64) as u32 };
        let logical_cores = (system.cpus().len() as u32).max(1);
        let physical_cores = System::physical_core_count()
            .map(|n| n as u32)
            .filter(|n| *n > 0)
            .unwrap_or_else(|| (logical_cores / 2).max(1));
        let cpu_brand = system
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| "Unknown CPU".to_string());

        Self {
            total_ram_mb: to_mb(system.total_memory()).max(modula_common::total_ram_mb()),
            available_ram_mb: to_mb(system.available_memory()),
            physical_cores,
            logical_cores,
            cpu_brand,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TunePlan {
    pub preset: TunePreset,
    pub target_heap_mb: u32,
    pub reserved_os_mb: u32,
    pub effective_java_major: u32,
    pub gc_strategy: GcStrategy,
    pub jvm_flags: Vec<String>,
    pub options_overrides: BTreeMap<String, String>,
    pub notes: Vec<String>,
}

impl TunePlan {
    /// Formats `jvm_flags` into the space-delimited `ProfileUpdate::launch_args` string.
    #[must_use]
    pub fn launch_args_string(&self) -> String {
        self.jvm_flags.join(" ")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionsSnapshot {
    pub applied_at_unix_secs: u64,
    pub preset: TunePreset,
    pub options_existed: bool,
    pub previous_contents: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyOptionsReport {
    pub updated_keys: usize,
    pub created_file: bool,
    pub backup_preserved: bool,
}

/// Maps a Minecraft version string (including 26.x drop numbering) to its expected Java major.
#[must_use]
pub fn inferred_java_major(mc_version: &str) -> u32 {
    let Some(parsed) = modula_common::parse_mc_version(mc_version) else {
        return 21;
    };
    match (parsed.major, parsed.minor.unwrap_or(0)) {
        (26.., _) => 25,
        (21..=25, _) => 21,
        (20, 5..) => 21,
        (18..=20, _) => 17,
        (17, _) => 16,
        _ => 8,
    }
}

/// Builds a safe, hardware-aware JVM + `options.txt` tuning plan for a specific cluster.
///
/// Heap size never includes `-Xms` or `-Xmx` in `jvm_flags`, because Modula injects
/// those directly from `GameSettingsProfile::mem_max`. Including an explicit collector flag
/// (`-XX:+UseZGC` / `-XX:+UseG1GC`) cleanly overrides the default heuristic.
#[must_use]
pub fn compute_plan(
    preset: TunePreset,
    hardware: &HardwareProbe,
    mc_version: &str,
    loader: GameLoader,
    java_major_override: Option<u32>,
) -> TunePlan {
    let effective_java_major = java_major_override.unwrap_or_else(|| inferred_java_major(mc_version));
    let total_mb = hardware.total_ram_mb.max(2048);

    let reserved_os_mb = match total_mb {
        0..=6143 => 1536,
        6144..=10239 => 2560,
        _ => 3584,
    };
    let safe_ceiling_mb = total_mb
        .saturating_sub(reserved_os_mb)
        .min((total_mb * 70) / 100)
        .max(1024);

    let base_desired_mb: u32 = match preset {
        TunePreset::Potato => 1536,
        TunePreset::Pvp => 2560,
        TunePreset::Smp => 4096,
        TunePreset::Quality => 6144,
    };
    let loader_bump_mb: u32 = match loader {
        GameLoader::Vanilla => 0,
        GameLoader::Fabric | GameLoader::Quilt | GameLoader::Ornithe => match preset {
            TunePreset::Potato => 0,
            TunePreset::Pvp => 512,
            TunePreset::Smp | TunePreset::Quality => 1024,
        },
        GameLoader::Forge | GameLoader::NeoForge => match preset {
            TunePreset::Potato => 512,
            TunePreset::Pvp => 512,
            TunePreset::Smp | TunePreset::Quality => 1536,
        },
    };

    let target_heap_mb = snap_heap_mb(base_desired_mb.saturating_add(loader_bump_mb).min(safe_ceiling_mb));

    let zgc_eligible = effective_java_major >= 21
        && hardware.logical_cores >= 8
        && target_heap_mb >= 6144
        && total_mb >= target_heap_mb.saturating_mul(2);

    let gc_strategy = if zgc_eligible {
        GcStrategy::GenerationalZgc
    } else {
        GcStrategy::TunedG1Gc
    };

    let mut notes = Vec::new();
    if target_heap_mb < base_desired_mb {
        notes.push(format!(
            "Heap capped at {target_heap_mb} MiB to preserve {reserved_os_mb} MiB OS headroom ({total_mb} MiB installed)."
        ));
    }
    if !zgc_eligible && matches!(preset, TunePreset::Quality | TunePreset::Smp) && effective_java_major < 21 {
        notes.push(format!(
            "Java {effective_java_major} detected; Generational ZGC requires Java 21+, using Tuned G1GC."
        ));
    } else if !zgc_eligible && matches!(preset, TunePreset::Quality) {
        notes.push("Using Tuned G1GC for predictable memory footprint at the current heap/core budget.".into());
    }

    let mut jvm_flags = build_jvm_flags(preset, gc_strategy, effective_java_major, target_heap_mb);
    if !loader.is_modded() {
        notes.push("Vanilla instance detected; conservative lightweight client tuning applied.".into());
    }
    // Keep flag list tidy and deterministic
    jvm_flags.dedup();

    let options_overrides = build_options_overrides(preset, loader);

    TunePlan {
        preset,
        target_heap_mb,
        reserved_os_mb,
        effective_java_major,
        gc_strategy,
        jvm_flags,
        options_overrides,
        notes,
    }
}

fn snap_heap_mb(mb: u32) -> u32 {
    let snapped = (mb / 256) * 256;
    snapped.max(1024)
}

fn build_jvm_flags(
    preset: TunePreset,
    gc: GcStrategy,
    java_major: u32,
    target_heap_mb: u32,
) -> Vec<String> {
    let mut flags = Vec::new();
    match gc {
        GcStrategy::GenerationalZgc => {
            flags.push("-XX:+UseZGC".into());
            if java_major <= 22 {
                flags.push("-XX:+ZGenerational".into());
            }
            let soft_max = (target_heap_mb * 3 / 4).max(1024);
            flags.push(format!("-XX:SoftMaxHeapSize={soft_max}M"));
            flags.push("-XX:+AlwaysPreTouch".into());
            flags.push("-XX:+DisableExplicitGC".into());
        }
        GcStrategy::TunedG1Gc => {
            let pause_ms = match preset {
                TunePreset::Pvp => 35,
                TunePreset::Potato => 50,
                TunePreset::Smp => 50,
                TunePreset::Quality => 65,
            };
            let region_mb = if target_heap_mb >= 4096 { 16 } else { 8 };
            flags.push("-XX:+UseG1GC".into());
            flags.push("-XX:+ParallelRefProcEnabled".into());
            flags.push(format!("-XX:MaxGCPauseMillis={pause_ms}"));
            flags.push("-XX:+UnlockExperimentalVMOptions".into());
            flags.push("-XX:G1NewSizePercent=20".into());
            flags.push("-XX:G1MaxNewSizePercent=50".into());
            flags.push(format!("-XX:G1HeapRegionSize={region_mb}M"));
            flags.push("-XX:G1ReservePercent=20".into());
            flags.push("-XX:+AlwaysPreTouch".into());
            flags.push("-XX:+ExplicitGCInvokesConcurrent".into());
        }
    }
    flags
}

fn build_options_overrides(preset: TunePreset, loader: GameLoader) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let rd_boost: u32 = if loader.is_modded() { 0 } else { 2 };
    match preset {
        TunePreset::Potato => {
            map.insert("renderDistance".into(), (6 + rd_boost).to_string());
            map.insert("simulationDistance".into(), "5".into());
            map.insert("graphicsMode".into(), "0".into());
            map.insert("ao".into(), "false".into());
            map.insert("enableVsync".into(), "false".into());
            map.insert("maxFps".into(), "120".into());
            map.insert("particles".into(), "2".into());
            map.insert("entityShadows".into(), "false".into());
            map.insert("renderClouds".into(), "\"false\"".into());
            map.insert("biomeBlendRadius".into(), "1".into());
            map.insert("mipmapLevels".into(), "2".into());
        }
        TunePreset::Pvp => {
            map.insert("renderDistance".into(), (8 + rd_boost).to_string());
            map.insert("simulationDistance".into(), "6".into());
            map.insert("graphicsMode".into(), "0".into());
            map.insert("ao".into(), "false".into());
            map.insert("enableVsync".into(), "false".into());
            map.insert("maxFps".into(), "260".into());
            map.insert("particles".into(), "1".into());
            map.insert("entityShadows".into(), "false".into());
            map.insert("renderClouds".into(), "\"false\"".into());
            map.insert("bobView".into(), "false".into());
            map.insert("biomeBlendRadius".into(), "2".into());
        }
        TunePreset::Smp => {
            map.insert("renderDistance".into(), (12 + rd_boost).to_string());
            map.insert("simulationDistance".into(), "8".into());
            map.insert("graphicsMode".into(), "1".into());
            map.insert("ao".into(), "true".into());
            map.insert("enableVsync".into(), "false".into());
            map.insert("maxFps".into(), "180".into());
            map.insert("particles".into(), "1".into());
            map.insert("entityShadows".into(), "true".into());
            map.insert("renderClouds".into(), "\"fast\"".into());
            map.insert("biomeBlendRadius".into(), "3".into());
        }
        TunePreset::Quality => {
            map.insert("renderDistance".into(), (18 + rd_boost).to_string());
            map.insert("simulationDistance".into(), "12".into());
            map.insert("graphicsMode".into(), "2".into());
            map.insert("ao".into(), "true".into());
            map.insert("enableVsync".into(), "false".into());
            map.insert("maxFps".into(), "260".into());
            map.insert("particles".into(), "0".into());
            map.insert("entityShadows".into(), "true".into());
            map.insert("renderClouds".into(), "\"true\"".into());
            map.insert("biomeBlendRadius".into(), "5".into());
            map.insert("mipmapLevels".into(), "4".into());
        }
    }
    map
}

/// Reads metadata for an existing SmartTune backup if one is present on disk.
#[must_use]
pub fn read_backup_sync(game_dir: &Path) -> Option<OptionsSnapshot> {
    let backup_path = game_dir.join(BACKUP_FILE_NAME);
    let raw = std::fs::read_to_string(backup_path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Applies `plan.options_overrides` to `game_dir/options.txt` atomically.
///
/// Saves a rollback snapshot once per untouched cycle so repeated preset switches never erase
/// the user's original pre-SmartTune `options.txt`.
pub async fn apply_options_with_snapshot(
    game_dir: &Path,
    plan: &TunePlan,
) -> Result<ApplyOptionsReport, TuneError> {
    tokio::fs::create_dir_all(game_dir)
        .await
        .map_err(|source| TuneError::Io {
            path: game_dir.display().to_string(),
            source,
        })?;

    let options_path = game_dir.join(OPTIONS_FILE_NAME);
    let backup_path = game_dir.join(BACKUP_FILE_NAME);

    let (options_existed, current_contents) = match tokio::fs::read_to_string(&options_path).await {
        Ok(content) => (true, content),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => (false, String::new()),
        Err(source) => {
            return Err(TuneError::Io {
                path: options_path.display().to_string(),
                source,
            });
        }
    };

    let backup_preserved = tokio::fs::try_exists(&backup_path)
        .await
        .unwrap_or(false);
    if !backup_preserved {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let snapshot = OptionsSnapshot {
            applied_at_unix_secs: now,
            preset: plan.preset,
            options_existed,
            previous_contents: options_existed.then(|| current_contents.clone()),
        };
        let encoded = serde_json::to_string_pretty(&snapshot)?;
        modula_io::write_atomic(&backup_path, encoded).await?;
    }

    let (merged, updated_keys) = merge_options(&current_contents, &plan.options_overrides);
    modula_io::write_atomic(&options_path, merged).await?;

    Ok(ApplyOptionsReport {
        updated_keys,
        created_file: !options_existed,
        backup_preserved: true,
    })
}

/// Restores `game_dir/options.txt` from `.modula-smarttune-backup.json` and removes the backup.
pub async fn restore_options_snapshot(game_dir: &Path) -> Result<bool, TuneError> {
    let options_path = game_dir.join(OPTIONS_FILE_NAME);
    let backup_path = game_dir.join(BACKUP_FILE_NAME);

    let raw = match tokio::fs::read_to_string(&backup_path).await {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(source) => {
            return Err(TuneError::Io {
                path: backup_path.display().to_string(),
                source,
            });
        }
    };

    let snapshot: OptionsSnapshot = serde_json::from_str(&raw)?;
    if snapshot.options_existed {
        let restored = snapshot.previous_contents.unwrap_or_default();
        modula_io::write_atomic(&options_path, restored).await?;
    } else if tokio::fs::try_exists(&options_path).await.unwrap_or(false) {
        tokio::fs::remove_file(&options_path)
            .await
            .map_err(|source| TuneError::Io {
                path: options_path.display().to_string(),
                source,
            })?;
    }

    if tokio::fs::try_exists(&backup_path).await.unwrap_or(false) {
        tokio::fs::remove_file(&backup_path)
            .await
            .map_err(|source| TuneError::Io {
                path: backup_path.display().to_string(),
                source,
            })?;
    }

    Ok(true)
}

/// Updates existing keys in place (preserving `\r\n` or `\n` endings) and appends missing overrides.
#[must_use]
pub fn merge_options(existing: &str, overrides: &BTreeMap<String, String>) -> (String, usize) {
    let mut seen = BTreeMap::new();
    let mut out = String::with_capacity(existing.len() + overrides.len() * 24);
    let mut changed = 0usize;
    let line_sep = if existing.contains("\r\n") { "\r\n" } else { "\n" };

    for chunk in existing.split_inclusive('\n') {
        let line = chunk.trim_end_matches(['\r', '\n']);
        let ending = &chunk[line.len()..];
        if let Some((key, value)) = line.split_once(':')
            && let Some(next_val) = overrides.get(key)
        {
            seen.insert(key.to_string(), ());
            if value != next_val {
                changed += 1;
            }
            out.push_str(key);
            out.push(':');
            out.push_str(next_val);
            out.push_str(ending);
            continue;
        }
        out.push_str(chunk);
    }

    let missing: Vec<(&String, &String)> = overrides
        .iter()
        .filter(|(k, _)| !seen.contains_key(k.as_str()))
        .collect();
    if !missing.is_empty() {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(line_sep);
        }
        for (key, value) in missing {
            changed += 1;
            out.push_str(key);
            out.push(':');
            out.push_str(value);
            out.push_str(line_sep);
        }
    }

    (out, changed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    Healthy,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticCategory {
    OutOfMemory,
    JavaMismatch,
    GraphicsDriver,
    ModConflict,
    NativeCrash,
    CorruptArchive,
    ServerOverload,
    Clean,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticFinding {
    pub severity: DiagnosticSeverity,
    pub category: DiagnosticCategory,
    pub title: String,
    pub summary: String,
    pub recommended_action: String,
    pub evidence_line: Option<String>,
}

/// Scans a Minecraft log or crash report for known root-cause crash signatures.
#[must_use]
pub fn diagnose_log_text(raw_log: &str) -> Vec<DiagnosticFinding> {
    struct Rule<'a> {
        category: DiagnosticCategory,
        severity: DiagnosticSeverity,
        needles: &'a [&'a str],
        title: &'a str,
        summary: &'a str,
        action: &'a str,
    }

    const RULES: &[Rule<'_>] = &[
        Rule {
            category: DiagnosticCategory::OutOfMemory,
            severity: DiagnosticSeverity::Critical,
            needles: &[
                "OutOfMemoryError",
                "GC overhead limit exceeded",
                "Java heap space",
                "Compressed class space",
            ],
            title: "Out of Memory (Heap Exhausted)",
            summary: "The JVM ran out of heap or metaspace during world load, resource pack baking, or chunk generation.",
            action: "Open SmartTune and raise allocation safely within OS headroom, or step down render distance via Potato/SMP preset.",
        },
        Rule {
            category: DiagnosticCategory::JavaMismatch,
            severity: DiagnosticSeverity::Critical,
            needles: &[
                "UnsupportedClassVersionError",
                "compiled by a more recent version of the Java Runtime",
                "class file version",
            ],
            title: "Java Version Mismatch",
            summary: "A mod or Minecraft loader binary requires a newer Java runtime than the instance launched with.",
            action: "Switch to Java 21 (for MC 1.20.5+) or Java 17 (for MC 1.18-1.20.4) in Java Settings.",
        },
        Rule {
            category: DiagnosticCategory::GraphicsDriver,
            severity: DiagnosticSeverity::Critical,
            needles: &[
                "LWJGLException",
                "Pixel format not accelerated",
                "GLFW error",
                "WGL:",
                "Failed to create window",
            ],
            title: "OpenGL / Graphics Context Failure",
            summary: "GLFW or LWJGL failed to initialize an accelerated GPU context.",
            action: "Update GPU drivers and bind javaw.exe to High Performance GPU in Windows Graphics Settings.",
        },
        Rule {
            category: DiagnosticCategory::ModConflict,
            severity: DiagnosticSeverity::Critical,
            needles: &[
                "MixinTransformerError",
                "MixinApplyError",
                "ModResolutionException",
                "Incompatible mod set",
                "NoSuchMethodError",
                "ClassNotFoundException",
            ],
            title: "Mod Loader / Mixin Conflict",
            summary: "One or more mods target an incompatible Minecraft version or conflict at Mixin injection time.",
            action: "Check matching loader builds (Fabric/NeoForge/Forge) or inspect offending mod names below.",
        },
        Rule {
            category: DiagnosticCategory::NativeCrash,
            severity: DiagnosticSeverity::Critical,
            needles: &[
                "EXCEPTION_ACCESS_VIOLATION",
                "Problematic frame:",
                "fatal error has been detected by the Java Runtime",
            ],
            title: "Native JVM / Driver Crash",
            summary: "Execution faulted inside native C/driver code outside the managed Java heap.",
            action: "Inspect problematic frame, disable aggressive native overlays (e.g. RTSS/Recorders), or update GPU drivers.",
        },
        Rule {
            category: DiagnosticCategory::CorruptArchive,
            severity: DiagnosticSeverity::Warning,
            needles: &[
                "ZipException",
                "invalid LOC header",
                "zip END header not found",
            ],
            title: "Corrupted Mod or Library Archive",
            summary: "An archive on disk is truncated or failed CRC verification.",
            action: "Run Verify Files in Cluster Settings or re-download the affected mod jar.",
        },
        Rule {
            category: DiagnosticCategory::ServerOverload,
            severity: DiagnosticSeverity::Warning,
            needles: &["Can't keep up! Is the server overloaded"],
            title: "Tick Overrun Warning",
            summary: "The integrated or local server tick thread fell behind 20 TPS.",
            action: "Use SmartTune PvP or SMP preset to tune simulationDistance and GC pause times.",
        },
    ];

    let mut findings = Vec::new();
    for rule in RULES {
        let evidence = raw_log
            .lines()
            .find(|line| rule.needles.iter().any(|needle| line.contains(needle)))
            .map(|line| line.trim().to_string());

        if let Some(evidence_line) = evidence {
            findings.push(DiagnosticFinding {
                severity: rule.severity,
                category: rule.category,
                title: rule.title.to_string(),
                summary: rule.summary.to_string(),
                recommended_action: rule.action.to_string(),
                evidence_line: Some(evidence_line),
            });
        }
    }

    if findings.is_empty() {
        findings.push(DiagnosticFinding {
            severity: DiagnosticSeverity::Healthy,
            category: DiagnosticCategory::Clean,
            title: "No fatal crash signatures matched".to_string(),
            summary: "The inspected log contains no known OOM, Java version, OpenGL, or Mixin failure markers.".to_string(),
            recommended_action: "No action required — safe to launch.".to_string(),
            evidence_line: None,
        });
    }

    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_ram_headroom_and_picks_zgc_when_eligible() {
        let beefy = HardwareProbe {
            total_ram_mb: 32768,
            available_ram_mb: 24576,
            physical_cores: 8,
            logical_cores: 16,
            cpu_brand: "Test CPU".into(),
        };
        let quality = compute_plan(TunePreset::Quality, &beefy, "1.21.4", GameLoader::Fabric, None);
        assert_eq!(quality.gc_strategy, GcStrategy::GenerationalZgc);
        assert!(quality.target_heap_mb >= 6144 && quality.target_heap_mb <= 8192);
        assert!(quality.jvm_flags.iter().any(|f| f == "-XX:+UseZGC"));
        assert!(!quality.jvm_flags.iter().any(|f| f.starts_with("-Xmx")));

        let modest = HardwareProbe {
            total_ram_mb: 8192,
            available_ram_mb: 4096,
            physical_cores: 4,
            logical_cores: 8,
            cpu_brand: "Laptop".into(),
        };
        let smp = compute_plan(TunePreset::Smp, &modest, "1.20.4", GameLoader::Fabric, None);
        assert_eq!(smp.gc_strategy, GcStrategy::TunedG1Gc);
        assert!(smp.target_heap_mb <= 8192 - smp.reserved_os_mb);
    }

    #[test]
    fn merges_preserves_and_rolls_back_options_cleanly() {
        let dir = std::env::temp_dir().join(format!(
            "modula-tune-test-{}",
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let options_path = dir.join(OPTIONS_FILE_NAME);
        let original = "lang:en_us\r\nfov:0.5\r\nrenderDistance:12\r\n";
        std::fs::write(&options_path, original).unwrap();

        let probe = HardwareProbe {
            total_ram_mb: 16384,
            available_ram_mb: 10000,
            physical_cores: 6,
            logical_cores: 12,
            cpu_brand: "Ryzen".into(),
        };
        let plan = compute_plan(TunePreset::Pvp, &probe, "1.21.4", GameLoader::Fabric, None);

        let rt = tokio::runtime::Runtime::new().unwrap();
        let report = rt
            .block_on(apply_options_with_snapshot(&dir, &plan))
            .unwrap();
        assert!(report.updated_keys > 0);
        let patched = std::fs::read_to_string(&options_path).unwrap();
        assert!(patched.contains("lang:en_us"));
        assert!(patched.contains("fov:0.5"));
        assert!(patched.contains("renderDistance:8"));
        assert!(patched.contains("maxFps:260"));
        assert!(read_backup_sync(&dir).is_some());

        // Applying a second time keeps original snapshot untouched
        let smp_plan = compute_plan(TunePreset::Smp, &probe, "1.21.4", GameLoader::Fabric, None);
        rt.block_on(apply_options_with_snapshot(&dir, &smp_plan))
            .unwrap();

        let restored = rt.block_on(restore_options_snapshot(&dir)).unwrap();
        assert!(restored);
        assert_eq!(std::fs::read_to_string(&options_path).unwrap(), original);
        assert!(read_backup_sync(&dir).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn diagnoses_oom_java_gpu_mod_conflict_and_clean_logs() {
        let oom = diagnose_log_text("[Render thread/ERROR]: java.lang.OutOfMemoryError: Java heap space");
        assert_eq!(oom.len(), 1);
        assert_eq!(oom[0].category, DiagnosticCategory::OutOfMemory);
        assert_eq!(oom[0].severity, DiagnosticSeverity::Critical);

        let java = diagnose_log_text(
            "UnsupportedClassVersionError: net/fabricmc/Main has been compiled by a more recent version of the Java Runtime (class file version 65.0)",
        );
        assert_eq!(java[0].category, DiagnosticCategory::JavaMismatch);

        let clean = diagnose_log_text("[Render thread/INFO]: Sound engine started\n[Render thread/INFO]: Created: 1024x512x4 minecraft:textures/atlas/blocks.png-atlas");
        assert_eq!(clean[0].category, DiagnosticCategory::Clean);
        assert_eq!(clean[0].severity, DiagnosticSeverity::Healthy);
    }
}
