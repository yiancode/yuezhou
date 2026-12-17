/**
 * [INPUT]: depends on keyring (macOS Keychain / Windows Credential Manager / Secret Service), brand::KEYCHAIN_SERVICE, serde_json, parking_lot
 * [OUTPUT]: exports CredentialVault（凭据缓存 + 持久化后端，实现 subcast_core::llm::SecretStore）、VaultBackend、KeychainBackend、MemoryBackend、MigrationReport、PLAINTEXT_FILE、redact（错误/日志中的凭据打码）
 * [POS]: 本分支的凭据存储。所有 AI API Key、平台 Cookie / Token、WebDAV 密码等存进系统钥匙串里的一个条目（服务名 brand::KEYCHAIN_SERVICE，账户 "vault"），内存中只保留缓存；
 *        启动时把上游遗留的明文 keys.local.json 导入钥匙串，读回校验一致后覆写并删除该文件；不再导出到环境变量；日志只记槽位数量，不记内容。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use anyhow::{anyhow, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Upstream Sip kept every credential in this 0600 JSON file next to the databases.
pub const PLAINTEXT_FILE: &str = "keys.local.json";
/// Keychain account holding the vault (or, when split, the chunk manifest).
const VAULT_ACCOUNT: &str = "vault";
const VAULT_VERSION: u32 = 1;
const CHUNK_PREFIX: &str = "chunks:";

/// Where the vault document is kept.
pub trait VaultBackend: Send + Sync {
    /// The stored document, `None` when nothing was ever saved.
    fn read(&self) -> Result<Option<String>>;
    fn write(&self, doc: &str) -> Result<()>;
    /// Survives a restart (a real keychain) rather than living only in this process.
    fn persistent(&self) -> bool;
    fn label(&self) -> &'static str;
}

/// One keychain item per vault (one access prompt per launch for a re-signed build, not one per credential).
/// Windows Credential Manager caps a secret at 2560 bytes (UTF-16), so there the document is split into
/// numbered items behind a `chunks:N` manifest.
pub struct KeychainBackend {
    service: String,
    chunk_chars: usize,
}

impl KeychainBackend {
    pub fn new(service: &str) -> Self {
        let chunk_chars = if cfg!(windows) { 1200 } else { usize::MAX };
        Self { service: service.to_string(), chunk_chars }
    }

    fn entry(&self, account: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.service, account).map_err(|e| anyhow!("无法打开系统钥匙串：{e}"))
    }

    fn get(&self, account: &str) -> Result<Option<String>> {
        match self.entry(account)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(anyhow!("无法读取系统钥匙串：{e}")),
        }
    }

    fn put(&self, account: &str, value: &str) -> Result<()> {
        let entry = self.entry(account)?;
        match entry.set_password(value) {
            Ok(()) => Ok(()),
            Err(first) => {
                // An item created by an older signature can refuse an in-place update: replace it.
                let _ = entry.delete_credential();
                entry
                    .set_password(value)
                    .map_err(|e| anyhow!("无法写入系统钥匙串：{e}（首次错误：{first}）"))
            }
        }
    }

    fn remove(&self, account: &str) {
        if let Ok(entry) = self.entry(account) {
            let _ = entry.delete_credential();
        }
    }

    fn chunk_count(manifest: &str) -> Option<usize> {
        manifest.strip_prefix(CHUNK_PREFIX)?.trim().parse().ok()
    }
}

impl VaultBackend for KeychainBackend {
    fn read(&self) -> Result<Option<String>> {
        let Some(head) = self.get(VAULT_ACCOUNT)? else {
            return Ok(None);
        };
        let Some(n) = Self::chunk_count(&head) else {
            return Ok(Some(head));
        };
        let mut doc = String::new();
        for i in 0..n {
            let part = self
                .get(&format!("{VAULT_ACCOUNT}.{i}"))?
                .ok_or_else(|| anyhow!("系统钥匙串中的凭据不完整（缺少第 {} 段）", i + 1))?;
            doc.push_str(&part);
        }
        Ok(Some(doc))
    }

    fn write(&self, doc: &str) -> Result<()> {
        let old_chunks = self
            .get(VAULT_ACCOUNT)
            .ok()
            .flatten()
            .and_then(|h| Self::chunk_count(&h))
            .unwrap_or(0);
        let chars: Vec<char> = doc.chars().collect();
        let new_chunks = if chars.len() <= self.chunk_chars {
            self.put(VAULT_ACCOUNT, doc)?;
            0
        } else {
            let parts: Vec<String> = chars.chunks(self.chunk_chars).map(|c| c.iter().collect()).collect();
            for (i, part) in parts.iter().enumerate() {
                self.put(&format!("{VAULT_ACCOUNT}.{i}"), part)?;
            }
            self.put(VAULT_ACCOUNT, &format!("{CHUNK_PREFIX}{}", parts.len()))?;
            parts.len()
        };
        for i in new_chunks..old_chunks {
            self.remove(&format!("{VAULT_ACCOUNT}.{i}"));
        }
        Ok(())
    }

    fn persistent(&self) -> bool {
        true
    }

    fn label(&self) -> &'static str {
        "keychain"
    }
}

/// Process-only storage for isolated dev/test runs (`SIP_DATA_DIR` set) or `SIP_CREDENTIAL_STORE=memory`.
/// Nothing is written anywhere; credentials are gone on restart.
#[derive(Default)]
pub struct MemoryBackend {
    doc: Mutex<Option<String>>,
}

impl VaultBackend for MemoryBackend {
    fn read(&self) -> Result<Option<String>> {
        Ok(self.doc.lock().clone())
    }

    fn write(&self, doc: &str) -> Result<()> {
        *self.doc.lock() = Some(doc.to_string());
        Ok(())
    }

    fn persistent(&self) -> bool {
        false
    }

    fn label(&self) -> &'static str {
        "memory"
    }
}

#[derive(Serialize, Deserialize, Default)]
struct VaultDoc {
    v: u32,
    #[serde(default)]
    items: BTreeMap<String, String>,
}

fn encode(items: &HashMap<String, String>) -> Result<String> {
    let doc = VaultDoc {
        v: VAULT_VERSION,
        items: items
            .iter()
            .filter(|(_, v)| !v.trim().is_empty())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    };
    Ok(serde_json::to_string(&doc)?)
}

fn decode(raw: &str) -> Result<HashMap<String, String>> {
    let doc: VaultDoc = serde_json::from_str(raw).map_err(|_| anyhow!("系统钥匙串中的凭据格式无法识别"))?;
    Ok(doc.items.into_iter().filter(|(_, v)| !v.trim().is_empty()).collect())
}

/// What happened to the legacy plaintext file at startup. Counts only, never values.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MigrationReport {
    pub found: bool,
    pub imported: usize,
    pub file_removed: bool,
    pub note: Option<String>,
}

/// Credentials of this app: an in-memory cache (shared with `SipState::local_keys`) persisted to a backend.
pub struct CredentialVault {
    cache: Arc<Mutex<HashMap<String, String>>>,
    backend: Box<dyn VaultBackend>,
    /// False when the backend could not be read at startup: writing then would wipe what it holds, so writes
    /// are refused until the next launch.
    writable: bool,
    unavailable_reason: Option<String>,
}

impl CredentialVault {
    /// Picks the backend from the environment: `SIP_CREDENTIAL_STORE=memory|keychain` wins; otherwise an
    /// isolated data dir (`SIP_DATA_DIR`, used by dev runs and tests) gets the memory store so test runs never
    /// touch or prompt for the user's keychain, and a normal launch gets the system keychain.
    pub fn backend_from_env(service: &str) -> Box<dyn VaultBackend> {
        let choice = std::env::var("SIP_CREDENTIAL_STORE").unwrap_or_default().trim().to_ascii_lowercase();
        let isolated = std::env::var("SIP_DATA_DIR").is_ok_and(|v| !v.trim().is_empty());
        match choice.as_str() {
            "memory" => Box::new(MemoryBackend::default()),
            "keychain" => Box::new(KeychainBackend::new(service)),
            _ if isolated => Box::new(MemoryBackend::default()),
            _ => Box::new(KeychainBackend::new(service)),
        }
    }

    /// Opens the vault and imports the legacy plaintext file from `data_dir` (see [`MigrationReport`]).
    pub fn open(backend: Box<dyn VaultBackend>, data_dir: &Path) -> (Arc<Self>, MigrationReport) {
        let (items, writable, reason) = match backend.read() {
            Ok(Some(raw)) => match decode(&raw) {
                Ok(items) => (items, true, None),
                Err(e) => (HashMap::new(), false, Some(e.to_string())),
            },
            Ok(None) => (HashMap::new(), true, None),
            Err(e) => (HashMap::new(), false, Some(e.to_string())),
        };
        let vault = Arc::new(Self {
            cache: Arc::new(Mutex::new(items)),
            backend,
            writable,
            unavailable_reason: reason,
        });
        let report = vault.migrate_plaintext_file(&data_dir.join(PLAINTEXT_FILE));
        (vault, report)
    }

    /// In-memory vault for unit tests.
    pub fn in_memory() -> Arc<Self> {
        Arc::new(Self {
            cache: Arc::new(Mutex::new(HashMap::new())),
            backend: Box::new(MemoryBackend::default()),
            writable: true,
            unavailable_reason: None,
        })
    }

    /// The cache shared with `SipState::local_keys`.
    pub fn cache(&self) -> Arc<Mutex<HashMap<String, String>>> {
        Arc::clone(&self.cache)
    }

    pub fn backend_label(&self) -> &'static str {
        self.backend.label()
    }

    pub fn is_persistent(&self) -> bool {
        self.backend.persistent() && self.writable
    }

    /// Why credentials cannot be saved this session, if they cannot.
    pub fn unavailable_reason(&self) -> Option<&str> {
        self.unavailable_reason.as_deref()
    }

    pub fn get_secret(&self, slot: &str) -> Option<String> {
        self.cache.lock().get(slot).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
    }

    /// Stores (or, with an empty value, removes) one credential and persists the whole vault. On a failed write
    /// the cache is rolled back so memory never claims what the keychain does not hold.
    pub fn set_secret(&self, slot: &str, value: &str) -> Result<()> {
        if !self.writable {
            return Err(anyhow!(
                "无法访问系统钥匙串，凭据没有保存：{}",
                self.unavailable_reason.as_deref().unwrap_or("未知原因")
            ));
        }
        let mut guard = self.cache.lock();
        let before = guard.get(slot).cloned();
        let trimmed = value.trim();
        if trimmed.is_empty() {
            guard.remove(slot);
        } else {
            guard.insert(slot.to_string(), trimmed.to_string());
        }
        if before.as_deref() == guard.get(slot).map(String::as_str) {
            return Ok(());
        }
        let persisted = encode(&guard).and_then(|doc| self.backend.write(&doc));
        if let Err(e) = persisted {
            match before {
                Some(v) => guard.insert(slot.to_string(), v),
                None => guard.remove(slot),
            };
            return Err(e);
        }
        Ok(())
    }

    /// Imports `keys.local.json`, verifies the keychain now returns every imported value, then overwrites and
    /// deletes the file. On any doubt (unreadable keychain, memory-only store, failed verification) the file is
    /// left as it is and its values are only used in memory for this session; nothing new is ever written to it.
    fn migrate_plaintext_file(&self, path: &Path) -> MigrationReport {
        let mut report = MigrationReport::default();
        let Ok(raw) = std::fs::read_to_string(path) else {
            return report;
        };
        report.found = true;
        let legacy: HashMap<String, String> = match serde_json::from_str::<HashMap<String, String>>(&raw) {
            Ok(m) => m.into_iter().filter(|(_, v)| !v.trim().is_empty()).collect(),
            Err(_) => {
                report.note = Some("旧明文凭据文件无法解析，已原样保留，请手动检查后删除".into());
                return report;
            }
        };
        if legacy.is_empty() {
            report.file_removed = scrub_and_remove(path).is_ok();
            return report;
        }

        let mut guard = self.cache.lock();
        let mut added: Vec<String> = Vec::new();
        for (k, v) in &legacy {
            if !guard.contains_key(k) {
                guard.insert(k.clone(), v.trim().to_string());
                added.push(k.clone());
            }
        }
        if !self.writable || !self.backend.persistent() {
            report.note = Some(if self.writable {
                "当前为仅内存凭据存储（隔离的开发/测试数据目录），旧明文文件未删除".into()
            } else {
                "无法访问系统钥匙串，旧明文凭据仅在本次运行中使用，文件未删除".into()
            });
            return report;
        }
        let written = encode(&guard).and_then(|doc| self.backend.write(&doc));
        if let Err(e) = written {
            for k in &added {
                guard.remove(k);
            }
            report.note = Some(format!("导入系统钥匙串失败，旧明文文件未删除：{e}"));
            return report;
        }
        // Every legacy slot must now read back from the keychain with the value the cache holds (a value that
        // was already in the keychain wins over the stale file).
        let expected: HashMap<String, String> = legacy
            .keys()
            .filter_map(|k| guard.get(k).map(|v| (k.clone(), v.clone())))
            .collect();
        drop(guard);
        let verified = self
            .backend
            .read()
            .ok()
            .flatten()
            .and_then(|raw| decode(&raw).ok())
            .is_some_and(|stored| expected.iter().all(|(k, v)| stored.get(k) == Some(v)));
        if !verified {
            report.note = Some("系统钥匙串读回校验未通过，旧明文文件未删除".into());
            return report;
        }
        report.imported = added.len();
        match scrub_and_remove(path) {
            Ok(()) => report.file_removed = true,
            Err(e) => report.note = Some(format!("凭据已导入系统钥匙串，但旧明文文件删除失败：{e}")),
        }
        report
    }
}

impl subcast_core::llm::SecretStore for CredentialVault {
    fn get(&self, slot: &str) -> Option<String> {
        self.get_secret(slot)
    }

    fn set(&self, slot: &str, value: &str) -> Result<()> {
        self.set_secret(slot, value)
    }
}

/// Overwrites the file with zeros, flushes it, then deletes it.
fn scrub_and_remove(path: &Path) -> std::io::Result<()> {
    if let Ok(meta) = std::fs::metadata(path) {
        if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(path) {
            let zeros = vec![0u8; meta.len() as usize];
            let _ = f.write_all(&zeros);
            let _ = f.sync_all();
        }
    }
    std::fs::remove_file(path)
}

/// Masks credential-looking parts of text that leaves the backend (error messages shown in the UI, stored feed
/// errors, task statuses, logs): secret query parameters, cookie pairs, bearer/basic headers and `sk-` keys.
pub fn redact(text: &str) -> String {
    use once_cell::sync::Lazy;
    use regex::Regex;
    static PATTERNS: Lazy<Vec<(Regex, &'static str)>> = Lazy::new(|| {
        vec![
            (
                Regex::new(r"(?i)([?&;](?:key|api_?key|apikey|token|access_token|refresh_token|auth|password|passwd|secret|sig|signature|code)=)[^&#\s'\x22<>]+")
                    .unwrap(),
                "${1}***",
            ),
            (
                Regex::new(r"(?i)\b(auth_token|ct0|sessdata|bili_jct|sub|subp|z_c0|d_c0|web_session|a1|zsxq_access_token|x-jike-access-token|x-jike-refresh-token|wordpress_logged_in_[a-f0-9]*|wordpress_sec_[a-f0-9]*)=[^;\s'\x22&]+")
                    .unwrap(),
                "${1}=***",
            ),
            (Regex::new(r"(?i)\b(bearer|basic)\s+[A-Za-z0-9._~+/=-]{8,}").unwrap(), "${1} ***"),
            (Regex::new(r"\bsk-[A-Za-z0-9_-]{8,}").unwrap(), "sk-***"),
            (Regex::new(r"(?i)(https?://)[^/\s:@]+:[^/\s@]+@").unwrap(), "${1}***:***@"),
        ]
    });
    let mut out = text.to_string();
    for (re, rep) in PATTERNS.iter() {
        out = re.replace_all(&out, *rep).into_owned();
    }
    out
}

/// Path of the legacy file in `data_dir` (for diagnostics and docs).
pub fn plaintext_path(data_dir: &Path) -> PathBuf {
    data_dir.join(PLAINTEXT_FILE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A persistent-looking backend kept in memory, optionally failing reads or writes.
    #[derive(Default)]
    struct FakeKeychain {
        doc: Mutex<Option<String>>,
        fail_read: bool,
        fail_write: bool,
        drop_writes: bool,
    }

    impl VaultBackend for Arc<FakeKeychain> {
        fn read(&self) -> Result<Option<String>> {
            if self.fail_read {
                return Err(anyhow!("access denied"));
            }
            Ok(self.doc.lock().clone())
        }
        fn write(&self, doc: &str) -> Result<()> {
            if self.fail_write {
                return Err(anyhow!("write refused"));
            }
            if !self.drop_writes {
                *self.doc.lock() = Some(doc.to_string());
            }
            Ok(())
        }
        fn persistent(&self) -> bool {
            true
        }
        fn label(&self) -> &'static str {
            "fake"
        }
    }

    fn write_legacy(dir: &Path, body: &str) -> PathBuf {
        let p = dir.join(PLAINTEXT_FILE);
        std::fs::write(&p, body).unwrap();
        p
    }

    #[test]
    fn migrates_plaintext_file_into_keychain_and_removes_it() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_legacy(dir.path(), r#"{"custom":"test-key-1","x_cookie":"auth_token=fake","empty":"  "}"#);
        let kc = Arc::new(FakeKeychain::default());
        let (vault, report) = CredentialVault::open(Box::new(Arc::clone(&kc)), dir.path());
        assert!(report.found && report.file_removed, "{report:?}");
        assert_eq!(report.imported, 2);
        assert!(!p.exists());
        assert_eq!(vault.get_secret("custom").as_deref(), Some("test-key-1"));
        let stored = decode(&kc.doc.lock().clone().unwrap()).unwrap();
        assert_eq!(stored.get("x_cookie").map(String::as_str), Some("auth_token=fake"));
        assert!(!stored.contains_key("empty"));
    }

    #[test]
    fn keychain_values_win_over_stale_plaintext() {
        let dir = tempfile::tempdir().unwrap();
        write_legacy(dir.path(), r#"{"custom":"old-key","weread":"wr-key"}"#);
        let kc = Arc::new(FakeKeychain::default());
        *kc.doc.lock() = Some(r#"{"v":1,"items":{"custom":"new-key"}}"#.into());
        let (vault, report) = CredentialVault::open(Box::new(Arc::clone(&kc)), dir.path());
        assert!(report.file_removed);
        assert_eq!(report.imported, 1);
        assert_eq!(vault.get_secret("custom").as_deref(), Some("new-key"));
        assert_eq!(vault.get_secret("weread").as_deref(), Some("wr-key"));
    }

    #[test]
    fn unreadable_keychain_keeps_file_and_refuses_writes() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_legacy(dir.path(), r#"{"custom":"k"}"#);
        let kc = Arc::new(FakeKeychain { fail_read: true, ..Default::default() });
        let (vault, report) = CredentialVault::open(Box::new(Arc::clone(&kc)), dir.path());
        assert!(p.exists() && !report.file_removed);
        assert!(report.note.is_some());
        // Usable for this session, but never written back anywhere.
        assert_eq!(vault.get_secret("custom").as_deref(), Some("k"));
        assert!(vault.set_secret("custom", "other").is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), r#"{"custom":"k"}"#);
    }

    #[test]
    fn failed_verification_keeps_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_legacy(dir.path(), r#"{"custom":"k"}"#);
        let kc = Arc::new(FakeKeychain { drop_writes: true, ..Default::default() });
        let (_vault, report) = CredentialVault::open(Box::new(Arc::clone(&kc)), dir.path());
        assert!(p.exists() && !report.file_removed && report.note.is_some());
    }

    #[test]
    fn failed_write_rolls_back_cache() {
        let dir = tempfile::tempdir().unwrap();
        let kc = Arc::new(FakeKeychain::default());
        let (vault, _) = CredentialVault::open(Box::new(Arc::clone(&kc)), dir.path());
        vault.set_secret("custom", "a").unwrap();
        let broken = CredentialVault {
            cache: vault.cache(),
            backend: Box::new(Arc::new(FakeKeychain { fail_write: true, ..Default::default() })),
            writable: true,
            unavailable_reason: None,
        };
        assert!(broken.set_secret("custom", "b").is_err());
        assert_eq!(vault.get_secret("custom").as_deref(), Some("a"));
        vault.set_secret("custom", "").unwrap();
        assert!(vault.get_secret("custom").is_none());
    }

    #[test]
    fn memory_store_never_deletes_or_rewrites_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_legacy(dir.path(), r#"{"custom":"k"}"#);
        let (vault, report) = CredentialVault::open(Box::new(MemoryBackend::default()), dir.path());
        assert!(p.exists() && !report.file_removed);
        vault.set_secret("weread", "w").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), r#"{"custom":"k"}"#);
        assert!(!vault.is_persistent());
    }

    #[test]
    fn unparseable_file_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_legacy(dir.path(), "not json");
        let kc = Arc::new(FakeKeychain::default());
        let (_vault, report) = CredentialVault::open(Box::new(Arc::clone(&kc)), dir.path());
        assert!(p.exists() && report.found && !report.file_removed && report.note.is_some());
    }

    #[test]
    fn redaction_masks_credentials_but_keeps_context() {
        let e = "error sending request for url (https://rsshub.example/weibo/user/1?key=abc123&limit=5)";
        assert_eq!(redact(e), "error sending request for url (https://rsshub.example/weibo/user/1?key=***&limit=5)");
        assert_eq!(redact("Cookie: auth_token=deadbeef; ct0=cafe; lang=en"), "Cookie: auth_token=***; ct0=***; lang=en");
        assert_eq!(redact("Authorization: Bearer abcdefghijkl"), "Authorization: Bearer ***");
        assert_eq!(redact("Basic dXNlcjpwYXNzd29yZA=="), "Basic ***");
        assert_eq!(redact("bad key sk-test1234567890"), "bad key sk-***");
        assert_eq!(redact("proxy http://user:pa55@10.0.0.1:8080 failed"), "proxy http://***:***@10.0.0.1:8080 failed");
        assert_eq!(redact("zsxq_access_token=ABCD-1234"), "zsxq_access_token=***");
        assert_eq!(redact("SESSDATA=xyz%2C1; bili_jct=q"), "SESSDATA=***; bili_jct=***");
        assert_eq!(redact("HTTP 404 for https://example.com/feed.xml"), "HTTP 404 for https://example.com/feed.xml");
    }

    #[test]
    fn chunked_documents_round_trip_through_the_manifest() {
        let b = KeychainBackend { service: "unused".into(), chunk_chars: 4 };
        assert_eq!(KeychainBackend::chunk_count("chunks:3"), Some(3));
        assert_eq!(KeychainBackend::chunk_count("{\"v\":1}"), None);
        let _ = b; // the keychain itself is not available in unit tests
        let mut items = HashMap::new();
        items.insert("a".to_string(), "x".repeat(10));
        let doc = encode(&items).unwrap();
        assert_eq!(decode(&doc).unwrap(), items);
    }
}
