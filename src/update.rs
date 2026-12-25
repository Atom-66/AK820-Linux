//! Automatic update checking and verified installation from GitHub Releases.
//!
//! Works regardless of how AK820-Linux was installed:
//! * package installs (Arch `.pkg.tar.zst`, Debian `.deb`, Fedora `.rpm`) are
//!   installed through `pkexec` with the native package manager,
//! * an AppImage is atomically replaced in place,
//! * a plain binary (tarball / local build / manual install) is atomically
//!   replaced when its directory is writable, or installed through `pkexec`
//!   when needed, with a verified local download as fallback.
//!
//! Every download is checked against the release `SHA256SUMS` file, whose
//! Ed25519 signature (`SHA256SUMS.sig`) is verified with the embedded public
//! key when present.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const REPO_SLUG: &str = "Atom-66/AK820-Linux";
pub const RELEASE_SIGNING_PUBLIC_KEY: &str =
    include_str!("../packaging/release-signing-public.pem");
const MAX_ASSET_BYTES: u64 = 512 * 1024 * 1024;
const MAX_METADATA_BYTES: u64 = 2 * 1024 * 1024;
const CHECKSUMS_NAME: &str = "SHA256SUMS";
const CHECKSUMS_SIG_NAME: &str = "SHA256SUMS.sig";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    #[serde(rename = "browser_download_url")]
    pub url: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GithubRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub name: String,
    pub notes: String,
    pub html_url: String,
    pub published_at: String,
    pub assets: Vec<ReleaseAsset>,
}

impl ReleaseInfo {
    pub fn asset(&self, name: &str) -> Option<&ReleaseAsset> {
        self.assets.iter().find(|asset| asset.name == name)
    }
}

/// Renders GitHub release Markdown as clean plain text for the About tab:
/// heading/code-fence markers are removed, bullets become `•`, inline
/// `**bold**`, backticks and links are reduced to readable text.
pub fn plain_release_notes(markdown: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut in_code_fence = false;
    for raw_line in markdown.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") {
            in_code_fence = !in_code_fence;
            continue;
        }
        if in_code_fence {
            if !trimmed.is_empty() {
                out.push(format!("  {trimmed}"));
            }
            continue;
        }
        let mut line = trimmed.trim_start_matches('#').trim().to_owned();
        if let Some(rest) = line.strip_prefix('>') {
            line = rest.trim_start_matches('>').trim().to_owned();
        }
        if let Some(rest) = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))
            .or_else(|| line.strip_prefix("+ "))
        {
            line = format!("• {}", rest.trim());
        }
        // Images: ![alt](url) -> alt
        while let Some(start) = line.find("![") {
            let Some(mid) = line[start + 2..].find("](") else {
                break;
            };
            let Some(end_rel) = line[start + 2 + mid + 2..].find(')') else {
                break;
            };
            let alt = line[start + 2..start + 2 + mid].to_owned();
            let end = start + 2 + mid + 2 + end_rel + 1;
            line.replace_range(start..end, &alt);
        }
        // Links: [text](url) -> text (url)
        while let Some(start) = line.find('[') {
            let Some(mid) = line[start + 1..].find("](") else {
                break;
            };
            let Some(end_rel) = line[start + 1 + mid + 2..].find(')') else {
                break;
            };
            let label = line[start + 1..start + 1 + mid].to_owned();
            let url = line[start + 1 + mid + 2..start + 1 + mid + 2 + end_rel].to_owned();
            let replacement = if label == url {
                label
            } else {
                format!("{label} ({url})")
            };
            let end = start + 1 + mid + 2 + end_rel + 1;
            line.replace_range(start..end, &replacement);
        }
        line = line
            .replace("**", "")
            .replace("__", "")
            .replace(['`', '*'], "")
            .replace('→', "->")
            .replace('←', "<-")
            .replace('↑', "^")
            .replace('↓', "v");
        if line.trim().is_empty() {
            if out.last().is_some_and(|last| !last.is_empty()) {
                out.push(String::new());
            }
        } else {
            out.push(line.trim_end().to_owned());
        }
    }
    while out.last().is_some_and(|line| line.is_empty()) {
        out.pop();
    }
    out.join("\n")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallMethod {
    AppImage(PathBuf),
    Arch,
    Deb,
    Rpm,
    Manual(PathBuf),
    DevBuild,
}

impl InstallMethod {
    pub fn label(&self) -> &'static str {
        match self {
            Self::AppImage(_) => "AppImage",
            Self::Arch => "pacman (Arch/Garuda)",
            Self::Deb => "dpkg/apt (Debian/Ubuntu)",
            Self::Rpm => "rpm/dnf (Fedora)",
            Self::Manual(_) => "binarka / instalacja lokalna",
            Self::DevBuild => "build deweloperski (target)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct UpdateCheck {
    pub current: String,
    pub latest: String,
    pub newer: bool,
    pub release: ReleaseInfo,
    pub install_method: InstallMethod,
    pub asset: Option<ReleaseAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallOutcome {
    RestartRequired { installed_path: PathBuf },
    ManualDownload { path: PathBuf, instructions: String },
}

pub fn api_base() -> String {
    std::env::var("AK820_UPDATE_API_BASE")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "https://api.github.com".to_owned())
}

fn build_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(format!("AK820-Linux/{}", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|err| format!("Nie można utworzyć klienta HTTP: {err}"))
}

fn parse_version(text: &str) -> Result<semver::Version, String> {
    let trimmed = text.trim().trim_start_matches('v');
    semver::Version::parse(trimmed).map_err(|err| format!("Nieprawidłowa wersja '{text}': {err}"))
}

pub fn is_newer(current: &str, latest: &str) -> Result<bool, String> {
    let current = parse_version(current)?;
    let latest = parse_version(latest)?;
    Ok(latest > current)
}

pub fn parse_release_json(text: &str) -> Result<ReleaseInfo, String> {
    if text.trim_start().starts_with('<') {
        return Err("GitHub API zwróciło HTML zamiast JSON.".to_owned());
    }
    let release: GithubRelease =
        serde_json::from_str(text).map_err(|err| format!("Invalid GitHub release JSON: {err}"))?;
    if release.draft || release.prerelease {
        return Err("Najnowsze wydanie nie jest stabilne.".to_owned());
    }
    let version = parse_version(&release.tag_name)?;
    let name = release
        .name
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| format!("AK820-Linux {version}"));
    let notes = release.body.unwrap_or_default().trim().to_owned();
    Ok(ReleaseInfo {
        tag: release.tag_name.trim().to_owned(),
        version: version.to_string(),
        name,
        notes,
        html_url: release.html_url,
        published_at: release.published_at.unwrap_or_default(),
        assets: release
            .assets
            .into_iter()
            .filter(|asset| !asset.name.trim().is_empty())
            .collect(),
    })
}

pub fn fetch_latest_release_from(
    client: &reqwest::blocking::Client,
    api_base: &str,
) -> Result<ReleaseInfo, String> {
    let url = format!(
        "{}/repos/{}/releases/latest",
        api_base.trim_end_matches('/'),
        REPO_SLUG
    );
    let response = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .map_err(|err| format!("GitHub API request failed: {err}"))?;
    let status = response.status();
    if !status.is_success() {
        let body = response.text().unwrap_or_default();
        let snippet: String = body.chars().take(200).collect();
        return Err(format!("GitHub API HTTP {status}: {snippet}"));
    }
    let text = response
        .text()
        .map_err(|err| format!("Nie można odczytać odpowiedzi GitHub: {err}"))?;
    if text.len() as u64 > MAX_METADATA_BYTES {
        return Err("Odpowiedź GitHub API jest zbyt duża.".to_owned());
    }
    parse_release_json(&text)
}

pub fn fetch_latest_release() -> Result<ReleaseInfo, String> {
    let client = build_client()?;
    fetch_latest_release_from(&client, &api_base())
}

fn pacman_has_ak820() -> bool {
    fs::read_dir("/var/lib/pacman/local")
        .map(|entries| {
            entries.flatten().any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("ak820-linux-")
            })
        })
        .unwrap_or(false)
}

fn deb_has_ak820() -> bool {
    Path::new("/var/lib/dpkg/info/ak820-linux.list").is_file()
}

fn rpm_has_ak820() -> bool {
    Path::new("/var/lib/rpm").is_dir() && !pacman_has_ak820() && !deb_has_ak820()
}

fn classify_install_method(
    exe: &Path,
    appimage_env: Option<&str>,
    pacman: bool,
    deb: bool,
    rpm: bool,
) -> InstallMethod {
    if let Some(appimage) = appimage_env.filter(|value| !value.trim().is_empty()) {
        return InstallMethod::AppImage(PathBuf::from(appimage));
    }
    let exe_str = exe.to_string_lossy();
    if exe_str.ends_with(".AppImage") {
        return InstallMethod::AppImage(exe.to_path_buf());
    }
    if exe_str.contains("/target/") || exe_str.contains("/.worktrees/") {
        return InstallMethod::DevBuild;
    }
    if exe_str.starts_with("/usr/bin/") {
        if pacman {
            return InstallMethod::Arch;
        }
        if deb {
            return InstallMethod::Deb;
        }
        if rpm {
            return InstallMethod::Rpm;
        }
    }
    InstallMethod::Manual(exe.to_path_buf())
}

pub fn detect_install_method() -> InstallMethod {
    if let Ok(override_method) = std::env::var("AK820_UPDATE_METHOD") {
        match override_method.trim() {
            "arch" | "pacman" => return InstallMethod::Arch,
            "deb" | "debian" | "apt" => return InstallMethod::Deb,
            "rpm" | "fedora" | "dnf" => return InstallMethod::Rpm,
            "appimage" => {
                if let Ok(exe) = std::env::current_exe() {
                    return InstallMethod::AppImage(exe);
                }
            }
            "manual" | "binary" => {
                if let Ok(exe) = std::env::current_exe() {
                    return InstallMethod::Manual(exe);
                }
            }
            "dev" => return InstallMethod::DevBuild,
            _ => {}
        }
    }
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("/usr/bin/ak820-linux"));
    let appimage = std::env::var("APPIMAGE").ok();
    classify_install_method(
        &exe,
        appimage.as_deref(),
        pacman_has_ak820(),
        deb_has_ak820(),
        rpm_has_ak820(),
    )
}

pub fn select_asset<'a>(
    release: &'a ReleaseInfo,
    method: &InstallMethod,
) -> Result<&'a ReleaseAsset, String> {
    let matches: Box<dyn Fn(&ReleaseAsset) -> bool> = match method {
        InstallMethod::Arch => Box::new(|asset| {
            asset.name.starts_with("ak820-linux-") && asset.name.ends_with(".pkg.tar.zst")
        }),
        InstallMethod::Deb => {
            Box::new(|asset| asset.name.starts_with("ak820-linux") && asset.name.ends_with(".deb"))
        }
        InstallMethod::Rpm => {
            Box::new(|asset| asset.name.starts_with("ak820-linux") && asset.name.ends_with(".rpm"))
        }
        InstallMethod::AppImage(_) => Box::new(|asset| asset.name.ends_with(".AppImage")),
        InstallMethod::Manual(_) | InstallMethod::DevBuild => Box::new(|asset| {
            asset.name.starts_with("ak820-linux-")
                && asset.name.ends_with("x86_64-linux.tar.gz")
                && !asset.name.contains("-src")
        }),
    };
    if let Some(asset) = release.assets.iter().find(|asset| matches(asset)) {
        return Ok(asset);
    }
    // AppImage releases may not publish an AppImage; a generic tarball works
    // for replacing the AppImage binary as a last-resort fallback.
    if matches!(method, InstallMethod::AppImage(_)) {
        if let Some(asset) = release.assets.iter().find(|asset| {
            asset.name.starts_with("ak820-linux-")
                && asset.name.ends_with("x86_64-linux.tar.gz")
                && !asset.name.contains("-src")
        }) {
            return Ok(asset);
        }
    }
    Err(format!(
        "Wydanie {} nie zawiera paczki odpowiedniej dla {}",
        release.tag,
        method.label()
    ))
}

pub fn check_for_update(current: &str) -> Result<UpdateCheck, String> {
    let release = fetch_latest_release()?;
    let newer = is_newer(current, &release.version)?;
    let method = detect_install_method();
    let asset = select_asset(&release, &method).ok().cloned();
    Ok(UpdateCheck {
        current: current.to_owned(),
        latest: release.version.clone(),
        newer,
        release,
        install_method: method,
        asset,
    })
}

pub fn parse_sha256sums(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else { continue };
        let Some(name) = parts.next() else { continue };
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let clean = name.trim_start_matches('*').trim_start_matches("./");
        if !clean.is_empty() {
            map.insert(clean.to_owned(), hash.to_ascii_lowercase());
        }
    }
    map
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|err| format!("Nie można otworzyć {}: {err}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|err| format!("Nie można odczytać {}: {err}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

pub fn verify_sha256(path: &Path, expected: &str) -> Result<String, String> {
    let expected = expected.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Nieprawidłowy format sumy SHA-256.".to_owned());
    }
    let actual = sha256_file(path)?;
    if actual != expected {
        return Err(format!(
            "SHA-256 nie zgadza się dla {} (oczekiwano {expected}, otrzymano {actual})",
            path.display()
        ));
    }
    Ok(actual)
}

/// Verifies `SHA256SUMS.sig` (Ed25519) over `SHA256SUMS` using `openssl`.
pub fn verify_checksum_signature(
    sums_path: &Path,
    sig_path: &Path,
    public_key_pem: &str,
) -> Result<(), String> {
    let pid = std::process::id();
    let key_path = std::env::temp_dir().join(format!("ak820-release-key-{pid}.pem"));
    fs::write(&key_path, public_key_pem)
        .map_err(|err| format!("Nie można zapisać klucza publicznego: {err}"))?;
    let output = Command::new("openssl")
        .arg("pkeyutl")
        .arg("-verify")
        .arg("-pubin")
        .arg("-inkey")
        .arg(&key_path)
        .arg("-rawin")
        .arg("-in")
        .arg(sums_path)
        .arg("-sigfile")
        .arg(sig_path)
        .output();
    let _ = fs::remove_file(&key_path);
    match output {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => Err(format!(
            "Podpis SHA256SUMS jest nieprawidłowy: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
        Err(err) => Err(format!(
            "Nie można uruchomić openssl do weryfikacji podpisu: {err}"
        )),
    }
}

fn download_file(
    client: &reqwest::blocking::Client,
    url: &str,
    dest: &Path,
    limit: u64,
) -> Result<(), String> {
    let mut response = client
        .get(url)
        .send()
        .map_err(|err| format!("Nie można pobrać {url}: {err}"))?;
    if !response.status().is_success() {
        return Err(format!("HTTP {} przy pobieraniu {url}", response.status()));
    }
    if let Some(length) = response.content_length() {
        if length > limit {
            return Err(format!(
                "Plik {url} jest zbyt duży ({length} B, limit {limit} B)"
            ));
        }
    }
    let mut file = File::create(dest)
        .map_err(|err| format!("Nie można utworzyć {}: {err}", dest.display()))?;
    let mut written = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = response
            .read(&mut buffer)
            .map_err(|err| format!("Błąd pobierania {url}: {err}"))?;
        if read == 0 {
            break;
        }
        written += read as u64;
        if written > limit {
            return Err(format!("Plik {url} przekroczył limit rozmiaru."));
        }
        file.write_all(&buffer[..read])
            .map_err(|err| format!("Nie można zapisać {}: {err}", dest.display()))?;
    }
    file.flush()
        .map_err(|err| format!("Nie można zapisać {}: {err}", dest.display()))?;
    if written == 0 {
        return Err(format!("Pobrany plik {url} jest pusty."));
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct DownloadedRelease {
    pub asset_path: PathBuf,
    pub asset_name: String,
    pub checksum: String,
    pub signature_verified: bool,
}

pub fn update_cache_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("AK820_UPDATE_DIR") {
        let path = PathBuf::from(dir);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .unwrap_or_else(|| PathBuf::from(".cache"));
    base.join("ak820-linux").join("updates")
}

pub fn download_release(
    client: &reqwest::blocking::Client,
    release: &ReleaseInfo,
    asset: &ReleaseAsset,
    cache_dir: &Path,
    progress: &mut dyn FnMut(&str),
) -> Result<DownloadedRelease, String> {
    fs::create_dir_all(cache_dir)
        .map_err(|err| format!("Nie można utworzyć {}: {err}", cache_dir.display()))?;
    progress("Pobieranie SHA256SUMS…");
    let sums_asset = release
        .asset(CHECKSUMS_NAME)
        .ok_or("Wydanie nie zawiera pliku SHA256SUMS — odmawiam instalacji.")?;
    let sums_path = cache_dir.join(CHECKSUMS_NAME);
    download_file(client, &sums_asset.url, &sums_path, MAX_METADATA_BYTES)?;
    let sums_text = fs::read_to_string(&sums_path)
        .map_err(|err| format!("Nie można odczytać SHA256SUMS: {err}"))?;
    let checksums = parse_sha256sums(&sums_text);

    let mut signature_verified = false;
    if let Some(sig_asset) = release.asset(CHECKSUMS_SIG_NAME) {
        progress("Weryfikacja podpisu Ed25519…");
        let sig_path = cache_dir.join(CHECKSUMS_SIG_NAME);
        download_file(client, &sig_asset.url, &sig_path, MAX_METADATA_BYTES)?;
        verify_checksum_signature(&sums_path, &sig_path, RELEASE_SIGNING_PUBLIC_KEY)?;
        signature_verified = true;
    }

    let expected = checksums.get(&asset.name).ok_or_else(|| {
        format!(
            "Brak {} w SHA256SUMS — nie można zweryfikować paczki.",
            asset.name
        )
    })?;
    let asset_path = cache_dir.join(&asset.name);
    progress("Pobieranie paczki aktualizacji…");
    download_file(client, &asset.url, &asset_path, MAX_ASSET_BYTES)?;
    progress("Weryfikacja SHA-256…");
    let checksum = verify_sha256(&asset_path, expected)?;
    if let Some(size) = (asset.size > 0).then_some(asset.size) {
        let actual = fs::metadata(&asset_path)
            .map_err(|err| format!("Brak metadanych pobranego pliku: {err}"))?
            .len();
        if actual != size {
            return Err(format!(
                "Rozmiar paczki nie zgadza się (oczekiwano {size}, otrzymano {actual})."
            ));
        }
    }
    Ok(DownloadedRelease {
        asset_path,
        asset_name: asset.name.clone(),
        checksum,
        signature_verified,
    })
}

fn atomic_replace_file(source: &Path, target: &Path) -> Result<(), String> {
    let target = if target.exists() || target.is_symlink() {
        fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf())
    } else {
        target.to_path_buf()
    };
    let parent = target
        .parent()
        .ok_or_else(|| format!("Brak katalogu docelowego dla {}", target.display()))?;
    if !parent.is_dir() {
        return Err(format!("Katalog {} nie istnieje.", parent.display()));
    }
    let file_name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "ak820-linux".to_owned());
    let staged = parent.join(format!(".{file_name}.update-{}.tmp", std::process::id()));
    fs::copy(source, &staged)
        .map_err(|err| format!("Nie można zapisać {}: {err}", staged.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))
            .map_err(|err| format!("Nie można ustawić uprawnień: {err}"))?;
    }
    if let Ok(file) = File::open(&staged) {
        let _ = file.sync_all();
    }
    if target.is_file() {
        let backup = parent.join(format!("{file_name}.bak"));
        let _ = fs::copy(&target, &backup);
    }
    if let Err(err) = fs::rename(&staged, &target) {
        let _ = fs::remove_file(&staged);
        return Err(format!(
            "Nie można atomowo podmienić {}: {err}",
            target.display()
        ));
    }
    Ok(())
}

fn find_named_binary(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_named_binary(&path) {
                return Some(found);
            }
        } else if path.file_name().and_then(|name| name.to_str()) == Some("ak820-linux") {
            return Some(path);
        }
    }
    None
}

fn extract_binary_from_tarball(tarball: &Path, cache_dir: &Path) -> Result<PathBuf, String> {
    let extract_dir = cache_dir.join(format!("extract-{}", std::process::id()));
    let _ = fs::remove_dir_all(&extract_dir);
    fs::create_dir_all(&extract_dir)
        .map_err(|err| format!("Nie można utworzyć {}: {err}", extract_dir.display()))?;
    let status = Command::new("tar")
        .arg("-xzf")
        .arg(tarball)
        .arg("-C")
        .arg(&extract_dir)
        .status()
        .map_err(|err| format!("Nie można uruchomić tar: {err}"))?;
    if !status.success() {
        return Err("Nie udało się rozpakować archiwum tar.gz.".to_owned());
    }
    let binary =
        find_named_binary(&extract_dir).ok_or("Archiwum nie zawiera pliku usr/bin/ak820-linux.")?;
    let bytes = fs::read(&binary).map_err(|err| format!("Nie można odczytać binarki: {err}"))?;
    if bytes.len() < 4 || &bytes[..4] != b"\x7fELF" {
        return Err("Rozpakowany plik nie jest binarką ELF.".to_owned());
    }
    Ok(binary)
}

fn pkexec_available() -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join("pkexec").is_file()))
        .unwrap_or(false)
}

fn run_pkexec(args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let status = Command::new("pkexec")
        .args(args)
        .status()
        .map_err(|err| format!("Nie można uruchomić pkexec: {err}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("pkexec zakończył się kodem {:?}", status.code()))
    }
}

fn local_fallback(download: &DownloadedRelease, instructions: String) -> InstallOutcome {
    InstallOutcome::ManualDownload {
        path: download.asset_path.clone(),
        instructions,
    }
}

fn install_package(
    download: &DownloadedRelease,
    manager: &str,
    pkexec_args: Vec<std::ffi::OsString>,
    manual_command: String,
) -> InstallOutcome {
    if !download.signature_verified {
        return local_fallback(
            download,
            format!(
                "Wydanie nie miało podpisu SHA256SUMS.sig; paczka została tylko zweryfikowana SHA-256. {manual_command}"
            ),
        );
    }
    if pkexec_available() {
        let args: Vec<&std::ffi::OsStr> = pkexec_args.iter().map(|arg| arg.as_os_str()).collect();
        if run_pkexec(&args).is_ok() {
            return InstallOutcome::RestartRequired {
                installed_path: PathBuf::from("/usr/bin/ak820-linux"),
            };
        }
    }
    local_fallback(
        download,
        format!(
            "Nie udało się zainstalować przez pkexec ({manager}). Paczka pobrana do {} — zainstaluj ręcznie: {manual_command}",
            download.asset_path.display()
        ),
    )
}

/// Downloads, verifies and installs the release asset. Blocking — call from a
/// worker thread.
pub fn perform_update(
    release: &ReleaseInfo,
    method: &InstallMethod,
    progress: &mut dyn FnMut(&str),
) -> Result<InstallOutcome, String> {
    let asset = select_asset(release, method)?;
    let client = build_client()?;
    let cache_dir = update_cache_dir();
    let download = download_release(&client, release, asset, &cache_dir, progress)?;

    match method {
        InstallMethod::Arch => {
            let mut args: Vec<std::ffi::OsString> =
                vec!["pacman".into(), "-U".into(), "--noconfirm".into()];
            args.push(download.asset_path.clone().into_os_string());
            let manual = format!("sudo pacman -U '{}'", download.asset_path.display());
            Ok(install_package(&download, "pacman", args, manual))
        }
        InstallMethod::Deb => {
            let args: Vec<std::ffi::OsString> = vec![
                "apt-get".into(),
                "install".into(),
                "-y".into(),
                download.asset_path.clone().into_os_string(),
            ];
            let manual = format!(
                "sudo apt-get install -y '{}'",
                download.asset_path.display()
            );
            Ok(install_package(&download, "apt-get", args, manual))
        }
        InstallMethod::Rpm => {
            let args: Vec<std::ffi::OsString> = vec![
                "dnf".into(),
                "install".into(),
                "-y".into(),
                download.asset_path.clone().into_os_string(),
            ];
            let manual = format!("sudo dnf install -y '{}'", download.asset_path.display());
            Ok(install_package(&download, "dnf", args, manual))
        }
        InstallMethod::AppImage(target) => {
            progress("Instalowanie nowej wersji aplikacji…");
            let source = if download.asset_name.ends_with(".AppImage") {
                download.asset_path.clone()
            } else {
                extract_binary_from_tarball(&download.asset_path, &cache_dir)?
            };
            install_binary_with_fallback(&source, target, &download)
        }
        InstallMethod::Manual(target) => {
            progress("Instalowanie nowej binarki…");
            let source = if download.asset_name.ends_with(".tar.gz") {
                extract_binary_from_tarball(&download.asset_path, &cache_dir)?
            } else {
                download.asset_path.clone()
            };
            install_binary_with_fallback(&source, target, &download)
        }
        InstallMethod::DevBuild => {
            progress("Instalowanie nowej binarki…");
            let source = extract_binary_from_tarball(&download.asset_path, &cache_dir)?;
            let local_bin = std::env::var_os("HOME")
                .map(|home| PathBuf::from(home).join(".local/bin/ak820-linux"))
                .ok_or("Brak katalogu domowego dla instalacji lokalnej.")?;
            if fs::create_dir_all(local_bin.parent().unwrap_or(Path::new("."))).is_ok()
                && atomic_replace_file(&source, &local_bin).is_ok()
            {
                Ok(InstallOutcome::RestartRequired {
                    installed_path: local_bin,
                })
            } else {
                Ok(local_fallback(
                    &download,
                    format!(
                        "Pobrano i zweryfikowano {} (SHA-256 {}). Rozpakowana binarka nie mogła zostać zainstalowana w ~/.local/bin.",
                        download.asset_path.display(),
                        download.checksum
                    ),
                ))
            }
        }
    }
}

fn install_binary_with_fallback(
    source: &Path,
    target: &Path,
    download: &DownloadedRelease,
) -> Result<InstallOutcome, String> {
    if atomic_replace_file(source, target).is_ok() {
        return Ok(InstallOutcome::RestartRequired {
            installed_path: target.to_path_buf(),
        });
    }
    if pkexec_available() {
        let staged =
            std::env::temp_dir().join(format!("ak820-linux-update-{}-bin", std::process::id()));
        fs::copy(source, &staged).map_err(|err| format!("Nie można przygotować binarki: {err}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&staged, fs::Permissions::from_mode(0o755));
        }
        let staged_os = staged.clone().into_os_string();
        let target_os = target.to_path_buf().into_os_string();
        let args = [
            std::ffi::OsString::from("install"),
            std::ffi::OsString::from("-m755"),
            staged_os,
            target_os,
        ];
        let arg_refs: Vec<&std::ffi::OsStr> = args.iter().map(|arg| arg.as_os_str()).collect();
        let result = run_pkexec(&arg_refs);
        let _ = fs::remove_file(&staged);
        if result.is_ok() {
            return Ok(InstallOutcome::RestartRequired {
                installed_path: target.to_path_buf(),
            });
        }
    }
    let local_bin = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".local/bin/ak820-linux"))
        .ok_or("Brak katalogu domowego dla instalacji lokalnej.")?;
    if fs::create_dir_all(local_bin.parent().unwrap_or(Path::new("."))).is_ok()
        && atomic_replace_file(source, &local_bin).is_ok()
    {
        return Ok(InstallOutcome::ManualDownload {
            path: local_bin.clone(),
            instructions: format!(
                "Brak uprawnień do {}; zainstalowano lokalnie w {}. Uruchom ponownie z tej ścieżki lub skopiuj ją do /usr/bin.",
                target.display(),
                local_bin.display()
            ),
        });
    }
    Ok(InstallOutcome::ManualDownload {
        path: download.asset_path.clone(),
        instructions: format!(
            "Nie udało się podmienić {}. Zweryfikowana paczka: {} (SHA-256 {})",
            target.display(),
            download.asset_path.display(),
            download.checksum
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_release() -> ReleaseInfo {
        ReleaseInfo {
            tag: "v0.4.0".to_owned(),
            version: "0.4.0".to_owned(),
            name: "AK820-Linux 0.4.0".to_owned(),
            notes: "Zmiany".to_owned(),
            html_url: "https://github.com/Atom-66/AK820-Linux/releases/tag/v0.4.0".to_owned(),
            published_at: "2026-12-24T00:00:00Z".to_owned(),
            assets: vec![
                ReleaseAsset {
                    name: "ak820-linux-0.4.0-1-x86_64.pkg.tar.zst".to_owned(),
                    url: "https://example.invalid/arch".to_owned(),
                    size: 1,
                },
                ReleaseAsset {
                    name: "ak820-linux_0.4.0_amd64.deb".to_owned(),
                    url: "https://example.invalid/deb".to_owned(),
                    size: 1,
                },
                ReleaseAsset {
                    name: "ak820-linux-0.4.0-1.x86_64.rpm".to_owned(),
                    url: "https://example.invalid/rpm".to_owned(),
                    size: 1,
                },
                ReleaseAsset {
                    name: "ak820-linux-0.4.0-x86_64-linux.tar.gz".to_owned(),
                    url: "https://example.invalid/tar".to_owned(),
                    size: 1,
                },
                ReleaseAsset {
                    name: "ak820-linux-0.4.0-src.tar.gz".to_owned(),
                    url: "https://example.invalid/src".to_owned(),
                    size: 1,
                },
                ReleaseAsset {
                    name: "SHA256SUMS".to_owned(),
                    url: "https://example.invalid/sums".to_owned(),
                    size: 1,
                },
                ReleaseAsset {
                    name: "SHA256SUMS.sig".to_owned(),
                    url: "https://example.invalid/sig".to_owned(),
                    size: 1,
                },
            ],
        }
    }

    #[test]
    fn parses_release_json_and_compares_versions() {
        let json = r##"{
            "tag_name": "v0.4.0",
            "name": "AK820-Linux 0.4.0",
            "body": "- nowe GUI",
            "html_url": "https://github.com/Atom-66/AK820-Linux/releases/tag/v0.4.0",
            "published_at": "2026-12-24T00:00:00Z",
            "draft": false,
            "prerelease": false,
            "assets": [
              {"name": "ak820-linux-0.4.0-1-x86_64.pkg.tar.zst", "browser_download_url": "https://example.invalid/pkg", "size": 42}
            ]
        }"##;
        let release = parse_release_json(json).unwrap();
        assert_eq!(release.version, "0.4.0");
        assert_eq!(release.assets.len(), 1);
        assert_eq!(release.notes, "- nowe GUI");
        assert!(is_newer("0.3.0", "0.4.0").unwrap());
        assert!(!is_newer("0.4.0", "0.4.0").unwrap());
        assert!(parse_release_json("<html>error</html>").is_err());
    }

    #[test]
    fn selects_asset_for_each_install_method() {
        let release = sample_release();
        assert_eq!(
            select_asset(&release, &InstallMethod::Arch).unwrap().name,
            "ak820-linux-0.4.0-1-x86_64.pkg.tar.zst"
        );
        assert_eq!(
            select_asset(&release, &InstallMethod::Deb).unwrap().name,
            "ak820-linux_0.4.0_amd64.deb"
        );
        assert_eq!(
            select_asset(&release, &InstallMethod::Rpm).unwrap().name,
            "ak820-linux-0.4.0-1.x86_64.rpm"
        );
        assert_eq!(
            select_asset(
                &release,
                &InstallMethod::Manual(PathBuf::from("/usr/bin/ak820-linux"))
            )
            .unwrap()
            .name,
            "ak820-linux-0.4.0-x86_64-linux.tar.gz"
        );
        assert!(select_asset(
            &release,
            &InstallMethod::AppImage(PathBuf::from("x.AppImage"))
        )
        .is_ok());
    }

    #[test]
    fn classifies_install_methods() {
        assert_eq!(
            classify_install_method(Path::new("/usr/bin/ak820-linux"), None, true, false, false),
            InstallMethod::Arch
        );
        assert_eq!(
            classify_install_method(Path::new("/usr/bin/ak820-linux"), None, false, true, false),
            InstallMethod::Deb
        );
        assert_eq!(
            classify_install_method(Path::new("/usr/bin/ak820-linux"), None, false, false, true),
            InstallMethod::Rpm
        );
        assert_eq!(
            classify_install_method(
                Path::new("/usr/bin/ak820-linux"),
                Some("/opt/AK.AppImage"),
                false,
                false,
                false
            ),
            InstallMethod::AppImage(PathBuf::from("/opt/AK.AppImage"))
        );
        assert_eq!(
            classify_install_method(Path::new("/tmp/x.AppImage"), None, false, false, false),
            InstallMethod::AppImage(PathBuf::from("/tmp/x.AppImage"))
        );
        assert_eq!(
            classify_install_method(
                Path::new("/home/a/git/AK820-Linux/target/release/ak820-linux"),
                None,
                false,
                false,
                false
            ),
            InstallMethod::DevBuild
        );
        assert_eq!(
            classify_install_method(
                Path::new("/usr/local/bin/ak820-linux"),
                None,
                false,
                false,
                false
            ),
            InstallMethod::Manual(PathBuf::from("/usr/local/bin/ak820-linux"))
        );
    }

    #[test]
    fn parses_checksums_and_verifies_files() {
        let sums = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  ak820-linux-0.4.0-1-x86_64.pkg.tar.zst\nbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb *ak820-linux_0.4.0_amd64.deb\nnot-a-hash x.deb\n";
        let map = parse_sha256sums(sums);
        assert_eq!(
            map.get("ak820-linux-0.4.0-1-x86_64.pkg.tar.zst")
                .map(String::as_str),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        assert_eq!(
            map.get("ak820-linux_0.4.0_amd64.deb").map(String::as_str),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        );
        assert_eq!(map.len(), 2);

        let dir = std::env::temp_dir().join(format!("ak820-update-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sample");
        fs::write(&file, b"hello").unwrap();
        let hash = sha256_file(&file).unwrap();
        assert_eq!(
            hash,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
        verify_sha256(&file, &hash).unwrap();
        assert!(verify_sha256(&file, &"0".repeat(64)).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_replace_swaps_binary_and_keeps_backup() {
        let dir = std::env::temp_dir().join(format!("ak820-replace-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("ak820-linux");
        let source = dir.join("new-binary");
        fs::write(&target, b"old").unwrap();
        fs::write(&source, b"new").unwrap();
        atomic_replace_file(&source, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert_eq!(fs::read(dir.join("ak820-linux.bak")).unwrap(), b"old");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plain_release_notes_strips_markdown_markers() {
        let markdown = "## Nowości\n\n- **Auto** tray `X` → 0x02\n- [Strona](https://ak820.atomicmc.pl)\n\n```sh\ncargo test --features gui\n```\n\n# Nagłówek\n> cytat\n";
        let plain = plain_release_notes(markdown);
        assert!(!plain.contains("##"));
        assert!(!plain.contains("```"));
        assert!(!plain.contains("**"));
        assert!(!plain.contains('`'));
        assert!(!plain.contains('→'));
        assert!(plain.contains("-> 0x02"));
        assert!(plain.contains("Nowości"));
        assert!(plain.contains("• Auto tray X -> 0x02"));
        assert!(plain.contains("• Auto tray X"));
        assert!(plain.contains("Strona (https://ak820.atomicmc.pl)"));
        assert!(plain.contains("cargo test --features gui"));
        assert!(!plain.contains("> cytat"));
        assert!(plain.contains("cytat"));
    }
}
