use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static SESSION_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SessionKind {
    Normal,
    IsolatedAnonymous,
}

impl fmt::Display for SessionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Normal => write!(f, "normal"),
            Self::IsolatedAnonymous => write!(f, "isolated-anonymous"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct SessionId(String);

impl SessionId {
    pub fn new(prefix: &str) -> Self {
        let count = SESSION_COUNTER.fetch_add(1, Ordering::Relaxed);
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or_default();

        Self(format!("{prefix}-{millis:x}-{count:x}"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BrowserSession {
    pub id: SessionId,
    pub kind: SessionKind,
    pub storage_path: PathBuf,
}

impl BrowserSession {
    pub fn is_ephemeral(&self) -> bool {
        matches!(self.kind, SessionKind::IsolatedAnonymous)
    }

    pub fn prepare_storage(&self) -> io::Result<()> {
        fs::create_dir_all(&self.storage_path)
    }

    pub fn cleanup_storage(&self) -> io::Result<()> {
        if self.is_ephemeral() && self.storage_path.exists() {
            fs::remove_dir_all(&self.storage_path)?;
        }

        Ok(())
    }
}

#[derive(Debug)]
pub struct SessionManager {
    root: PathBuf,
    sessions: BTreeMap<SessionId, BrowserSession>,
}

impl SessionManager {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            sessions: BTreeMap::new(),
        }
    }

    pub fn create_normal_session(&mut self) -> BrowserSession {
        self.create_session(SessionKind::Normal, "normal")
    }

    pub fn create_isolated_session(&mut self) -> BrowserSession {
        self.create_session(SessionKind::IsolatedAnonymous, "iso")
    }

    pub fn close_session(&mut self, id: &SessionId) -> Option<BrowserSession> {
        self.sessions.remove(id)
    }

    pub fn sessions(&self) -> impl Iterator<Item = &BrowserSession> {
        self.sessions.values()
    }

    fn create_session(&mut self, kind: SessionKind, prefix: &str) -> BrowserSession {
        let id = SessionId::new(prefix);
        let storage_path = match kind {
            SessionKind::Normal => self.root.join("normal"),
            SessionKind::IsolatedAnonymous => self.root.join("isolated").join(id.as_str()),
        };

        let session = BrowserSession {
            id: id.clone(),
            kind,
            storage_path,
        };

        self.sessions.insert(id, session.clone());
        session
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_sessions_get_distinct_paths() {
        let mut manager = SessionManager::new("/tmp/devbrowser-test");

        let first = manager.create_isolated_session();
        let second = manager.create_isolated_session();

        assert_ne!(first.id, second.id);
        assert_ne!(first.storage_path, second.storage_path);
        assert!(first.is_ephemeral());
        assert!(second.is_ephemeral());
    }

    #[test]
    fn normal_sessions_share_normal_path() {
        let mut manager = SessionManager::new("/tmp/devbrowser-test");

        let first = manager.create_normal_session();
        let second = manager.create_normal_session();

        assert_eq!(first.storage_path, second.storage_path);
        assert!(!first.is_ephemeral());
        assert!(!second.is_ephemeral());
    }

    #[test]
    fn cleanup_only_removes_ephemeral_storage() {
        let root = std::env::temp_dir().join(SessionId::new("devbrowser-test").as_str());
        let mut manager = SessionManager::new(&root);

        let normal = manager.create_normal_session();
        let isolated = manager.create_isolated_session();

        normal.prepare_storage().unwrap();
        isolated.prepare_storage().unwrap();

        normal.cleanup_storage().unwrap();
        isolated.cleanup_storage().unwrap();

        assert!(normal.storage_path.exists());
        assert!(!isolated.storage_path.exists());

        fs::remove_dir_all(root).unwrap();
    }
}
