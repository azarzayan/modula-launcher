use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::UNIX_EPOCH;

use bytes::Bytes;
use freya::animation::{
    AnimNum, Ease, Function, OnChange, OnCreation, OnFinish, use_animation_with_dependencies,
};
use freya::elements::image::{AspectRatio, ImageCover, ImageHandle, image};
use freya::prelude::*;
use modula_common::domain::GameLoader;
use modula_common::version::format_mc_version;
use modula_common::{VersionKey, parse_mc_version};
use modula_core::clusters::Cluster;
use modula_core::images::{DEFAULT_IMAGE_EDGE, PREVIEW_IMAGE_EDGE};

use super::local_image::decode;
use crate::AppAssets;
use crate::hooks::{
    loaded_image, resolve_art_url, settled_or_loading, use_cached_image, use_local_image,
    use_version_art, use_version_metadata,
};
use crate::layout::HOME_BACKGROUND_ASSET;
use crate::theme::colors;

pub const ART_PREVIEW_EDGE: u32 = PREVIEW_IMAGE_EDGE;

#[derive(PartialEq, Clone)]
pub struct DynamicArt {
    major: Option<u32>,
    key: Option<VersionKey>,
    loader: Option<GameLoader>,
    raw_version: Option<String>,
    cover: Option<PathBuf>,
    cover_picked: bool,
    max_edge: u32,
    preview_edge: Option<u32>,
    url: Option<String>,
    skeleton: bool,
}

impl DynamicArt {
    pub fn for_version(major: u32, key: Option<VersionKey>, loader: Option<GameLoader>) -> Self {
        Self {
            major: Some(major),
            key,
            loader,
            ..Self::fallback()
        }
    }

    pub fn for_cluster(cluster: &Cluster) -> Self {
        let parsed = parse_mc_version(&cluster.mc_version);
        Self {
            major: parsed.as_ref().map(|p| p.major),
            key: parsed.and_then(|p| p.key()),
            loader: Some(cluster.mc_loader),
            raw_version: Some(cluster.mc_version.clone()),
            cover: cluster.cover_file(),
            ..Self::fallback()
        }
    }

    pub fn for_url(url: String) -> Self {
        Self {
            url: Some(url),
            ..Self::fallback()
        }
    }

    pub fn fallback() -> Self {
        Self {
            major: None,
            key: None,
            loader: None,
            raw_version: None,
            cover: None,
            cover_picked: false,
            max_edge: DEFAULT_IMAGE_EDGE,
            preview_edge: None,
            url: None,
            skeleton: false,
        }
    }

    #[must_use]
    pub fn version_name(mut self, version: Option<String>) -> Self {
        self.raw_version = version.filter(|v| !v.trim().is_empty());
        self
    }

    #[must_use]
    pub fn cover(mut self, cover: Option<PathBuf>) -> Self {
        self.cover = cover;
        self
    }

    #[must_use]
    pub fn picked_cover(mut self, cover: Option<PathBuf>) -> Self {
        self.cover = cover;
        self.cover_picked = true;
        self
    }

    #[must_use]
    pub fn skeleton(mut self, skeleton: bool) -> Self {
        self.skeleton = skeleton;
        self
    }

    #[must_use]
    pub fn max_edge(mut self, max_edge: u32) -> Self {
        self.max_edge = max_edge;
        self
    }

    /// Stand in with a smaller cached variant until the full-size art downloads
    #[must_use]
    pub fn preview_edge(mut self, preview_edge: u32) -> Self {
        self.preview_edge = Some(preview_edge);
        self
    }

    pub fn use_bytes(&self) -> (String, Bytes) {
        use_art_bytes(self)
    }
}

pub fn use_art_bytes(art: &DynamicArt) -> (String, Bytes) {
    let max_edge = art.max_edge;
    use_resolved_art(art)
        .unwrap_or_else(|| (format!("{max_edge}|{HOME_BACKGROUND_ASSET}"), bundled_art()))
}

fn bundled_art() -> Bytes {
    static ART: LazyLock<Bytes> =
        LazyLock::new(|| AppAssets::get_bytes(HOME_BACKGROUND_ASSET).unwrap_or_default());
    ART.clone()
}

const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp"];
const HANDLE_CACHE_LIMIT: usize = 64;

fn local_versions_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let dev_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join("versions");
    dirs.push(dev_dir);
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        dirs.push(parent.join("assets").join("versions"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("packages").join("modula_app").join("assets").join("versions"));
        dirs.push(cwd.join("assets").join("versions"));
    }
    dirs
}

fn push_stem(stems: &mut Vec<String>, loader_slug: Option<&str>, base: &str) {
    let base = base.trim();
    if base.is_empty() {
        return;
    }
    if let Some(loader) = loader_slug {
        let with_loader = format!("{base}-{loader}");
        if !stems.contains(&with_loader) {
            stems.push(with_loader);
        }
    }
    let plain = base.to_string();
    if !stems.contains(&plain) {
        stems.push(plain);
    }
}

fn version_art_stems(
    raw_version: Option<&str>,
    major: Option<u32>,
    key: Option<VersionKey>,
    loader: Option<GameLoader>,
) -> Vec<String> {
    let loader_slug = loader.map(|l| l.to_string().to_lowercase());
    let loader_ref = loader_slug.as_deref();
    let mut stems = Vec::new();

    if let Some(raw) = raw_version {
        push_stem(&mut stems, loader_ref, raw);
    }

    if let Some(major) = major {
        if let Some((minor, patch)) = key {
            if patch.is_some() {
                push_stem(
                    &mut stems,
                    loader_ref,
                    &format_mc_version(major, minor, patch),
                );
            }
            push_stem(
                &mut stems,
                loader_ref,
                &format_mc_version(major, minor, None),
            );
        }
        if major < 26 {
            push_stem(&mut stems, loader_ref, &format!("1.{major}"));
        }
        push_stem(&mut stems, loader_ref, &major.to_string());
    }

    stems
}

fn read_fresh_local_file(path: &Path) -> Option<(String, Bytes)> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let len = meta.len();
    let bytes = std::fs::read(path).ok().map(Bytes::from)?;
    if bytes.is_empty() {
        return None;
    }
    Some((
        format!("file:{}:{mtime_ns}:{len}", path.display()),
        bytes,
    ))
}

fn resolve_folder_version_image(stem: &str) -> Option<(String, Bytes)> {
    let dirs = local_versions_dirs();
    for dir in &dirs {
        if !dir.is_dir() {
            continue;
        }
        for ext in IMAGE_EXTS {
            let path = dir.join(format!("{stem}.{ext}"));
            if let Some(hit) = read_fresh_local_file(&path) {
                return Some(hit);
            }
        }
    }
    for ext in IMAGE_EXTS {
        let rel = format!("versions/{stem}.{ext}");
        if let Some(bytes) = AppAssets::get_bytes(&rel)
            && !bytes.is_empty()
        {
            return Some((format!("embed:{rel}:{}", bytes.len()), bytes));
        }
    }
    None
}

fn resolve_local_version_art(
    raw_version: Option<&str>,
    major: Option<u32>,
    key: Option<VersionKey>,
    loader: Option<GameLoader>,
) -> Option<(String, Bytes)> {
    for stem in version_art_stems(raw_version, major, key, loader) {
        if let Some(hit) = resolve_folder_version_image(&stem) {
            return Some(hit);
        }
    }
    None
}

fn cached_decode(key: &str, bytes: &Bytes) -> Option<ImageHandle> {
    static HANDLES: LazyLock<Mutex<HashMap<String, ImageHandle>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));

    if let Ok(guard) = HANDLES.lock()
        && let Some(handle) = guard.get(key)
    {
        return Some(handle.clone());
    }

    let handle = decode(bytes)?;
    if let Ok(mut guard) = HANDLES.lock() {
        if guard.len() >= HANDLE_CACHE_LIMIT {
            guard.clear();
        }
        guard.insert(key.to_string(), handle.clone());
    }
    Some(handle)
}

fn use_resolved_art(art: &DynamicArt) -> Option<(String, Bytes)> {
    let DynamicArt {
        major,
        key,
        loader,
        raw_version,
        cover,
        cover_picked,
        max_edge,
        preview_edge,
        url,
        skeleton: _,
    } = art.clone();

    let cover_query = use_local_image(
        cover.clone().unwrap_or_default(),
        max_edge,
        cover_picked,
        false,
    );

    let cover_bytes = cover.as_ref().and_then(|path| {
        settled_or_loading(&cover_query)
            .filter(|bytes: &Bytes| !bytes.is_empty())
            .map(|bytes| (format!("{max_edge}|{}", path.display()), bytes))
    });

    let folder_specific = url
        .is_none()
        .then(|| resolve_local_version_art(raw_version.as_deref(), major, key, loader))
        .flatten();

    let curated = use_version_metadata(major, key, loader);
    let candidates = use_version_art(major, key);
    let art_url = url.or_else(|| resolve_art_url(curated.as_ref(), &candidates));

    let image_query = use_cached_image(art_url.clone(), max_edge);

    let preview_edge = preview_edge.filter(|edge| *edge != max_edge);
    let preview_query = match preview_edge {
        Some(edge) => use_cached_image(art_url.clone(), edge),
        None => use_cached_image(None, 0),
    };

    let full = loaded_image(art_url.as_deref(), &image_query)
        .map(|(url, bytes)| (format!("{max_edge}|{url}"), bytes));
    let preview = || {
        let edge = preview_edge?;
        loaded_image(art_url.as_deref(), &preview_query)
            .map(|(url, bytes)| (format!("{edge}|{url}"), bytes))
    };
    let folder_default = || {
        art_url
            .is_none()
            .then(|| resolve_folder_version_image("default"))
            .flatten()
    };

    cover_bytes
        .or(folder_specific)
        .or(full)
        .or_else(preview)
        .or_else(folder_default)
}

impl Component for DynamicArt {
    fn render(&self) -> impl IntoElement {
        let resolved = use_resolved_art(self);
        let max_edge = self.max_edge;
        let show_skeleton = self.skeleton && resolved.is_none();

        let pulse = use_animation_with_dependencies(&show_skeleton, |conf, show| {
            conf.on_change(OnChange::Rerun);

            if *show {
                conf.on_creation(OnCreation::Run);
                conf.on_finish(OnFinish::reverse());
            }

            AnimNum::new(0.4, 0.9)
                .time(800)
                .ease(Ease::InOut)
                .function(Function::Sine)
        });
        let pulse_v = pulse.read().value();

        if show_skeleton {
            return rect()
                .width(Size::fill())
                .height(Size::fill())
                .background(colors::component_bg())
                .opacity(pulse_v)
                .into_element();
        }

        let (key, bytes) = resolved.unwrap_or_else(|| {
            resolve_folder_version_image("default")
                .unwrap_or_else(|| (format!("{max_edge}|{HOME_BACKGROUND_ASSET}"), bundled_art()))
        });

        let handle = cached_decode(&key, &bytes);

        match handle {
            Some(handle) => image(handle)
                .width(Size::fill())
                .height(Size::fill())
                .aspect_ratio(AspectRatio::Max)
                .image_cover(ImageCover::Center)
                .into_element(),
            None => rect()
                .width(Size::fill())
                .height(Size::fill())
                .background(colors::component_bg())
                .into_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_stems_prefer_exact_then_line_then_major() {
        assert_eq!(
            version_art_stems(Some("1.21.4"), Some(21), Some((4, None)), Some(GameLoader::Fabric)),
            vec![
                "1.21.4-fabric",
                "1.21.4",
                "1.21-fabric",
                "1.21",
                "21-fabric",
                "21",
            ]
        );
        assert_eq!(
            version_art_stems(Some("26.2"), Some(26), Some((2, None)), Some(GameLoader::Fabric)),
            vec!["26.2-fabric", "26.2", "26-fabric", "26"]
        );
    }

    #[test]
    fn resolves_fresh_file_by_mtime_from_folder() {
        let dir = std::env::temp_dir().join(format!("modula_art_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("1.21.4.png");
        std::fs::write(&file, b"png-v1").unwrap();
        let (key1, bytes1) = read_fresh_local_file(&file).expect("v1 readable");
        assert_eq!(&bytes1[..], b"png-v1");
        std::fs::write(&file, b"png-v2-longer").unwrap();
        let (key2, bytes2) = read_fresh_local_file(&file).expect("v2 readable");
        assert_eq!(&bytes2[..], b"png-v2-longer");
        assert_ne!(key1, key2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
