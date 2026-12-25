pub const DUMMY_REPLACE_NEWLINE: &str = "\n";

/// Azure app registration client ID used for Microsoft sign-in.
///
/// UNVERIFIED: the built-in fallback has not been confirmed to belong to Modula (it may be
/// inherited from upstream). Replace it with a Modula-owned Azure app ID, or set
/// `MODULA_MICROSOFT_CLIENT_ID` at build time (the release workflow does), before release.
pub const MICROSOFT_CLIENT_ID: &str = match option_env!("MODULA_MICROSOFT_CLIENT_ID") {
    Some(id) => id,
    None => "9419b7ee-1448-4d1b-b52a-550d8f36ab56",
};
pub const MINECRAFT_SCOPES: &str = "XboxLive.SignIn XboxLive.offline_access";
pub const CURSEFORGE_API_KEY: &str = "$2a$10$IGEMfvoHtJlM6nhGaW78wORjRek6gemerVGrj83wCopZmvrUMRwVq";
pub const DISCORD_CLIENT_ID: &str = "1495332929008828547";
/// Canonical host of the Modula website.
///
/// Must be `www.`: the apex domain answers every request (API included) with a 308 to `www`,
/// and the HTTP client drops the `Authorization` header when a redirect changes host, which
/// made every signed-in website request fail with 401. API calls have to start at `www`.
pub const WEBSITE_URL: &str = "https://www.modulamc.in";
/// GitHub `owner/repo` slug (no scheme). Build GitHub URLs from this at runtime with
/// `format!("https://github.com/{GITHUB_REPO}/...")`; `option_env!` values cannot be
/// concatenated in a `const`.
pub const GITHUB_REPO: &str = match option_env!("MODULA_GITHUB_REPO") {
    Some(repo) => repo,
    None => "azarzayan/modula-launcher",
};

pub const MODRINTH_API_URL: &str = "https://api.modrinth.com";
pub const MODRINTH_CDN_PREFIX: &str = "https://cdn.modrinth.com/data/";
pub const CURSEFORGE_API_URL: &str = "https://api.curseforge.com/v1";
pub const CURSEFORGE_GAME_ID: u32 = 432;
pub const METADATA_API_URL: &str = "https://meta.polyfrost.org";
pub const MCLOGS_API_URL: &str = "https://api.mclo.gs/1";
pub const SKYCLIENT_BASE_URL: &str =
    "https://raw.githubusercontent.com/SkyblockClient/SkyblockClient-REPO/refs/heads/main/v1";
pub const META_URL_BASE: &str = "https://data-v2.polyfrost.org";
pub const TOS_URL: &str = "https://modulamc.in/terms";
pub const PRIVACY_URL: &str = "https://modulamc.in/privacy";
pub const PLUS_BACKEND_URL: &str = "https://plus.polyfrost.org";
pub const CRASH_DATA_URL: &str =
    "https://raw.githubusercontent.com/Polyfrost/CrashData/refs/heads/main/crashes.json";

pub const DISCORD_URL: &str = "https://discord.gg/SJUaHNgYTF";

pub const SENTRY_DSN: &str = match option_env!("MODULA_SENTRY_DSN") {
    Some(dsn) => dsn,
    None => "",
};

pub const LAUNCHER_LABEL: &str = concat!(
    "Modula Launcher v",
    env!("CARGO_PKG_VERSION"),
    cfg_select! {
        debug_assertions => " (debug)",
        _ => " (release)"
    }
);

pub const TARGET_OS: &str = cfg_select! {
    target_os = "windows" => "windows",
    target_os = "macos" => "osx",
    target_os = "linux" => "linux"
};

pub const NATIVE_ARCH: &str = cfg_select! {
    target_arch = "x86" => "32",
    target_arch = "x86_64" => "64",
    _ => "64"
};

pub const JAVA_BIN: &str = if cfg!(windows) { "javaw.exe" } else { "java" };

pub const ARCH_WIDTH: &str = if cfg!(target_pointer_width = "64") {
    "64"
} else {
    "32"
};

pub const LINE_ENDING: &str = if cfg!(windows) { "\r\n" } else { "\n" };
pub const CLASSPATH_SEPARATOR: &str = if cfg!(windows) { ";" } else { ":" };
