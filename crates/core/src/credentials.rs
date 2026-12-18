//! Short text secrets in the operating system's credential store.
//!
//! The app's key goes in as the account and its identifier as the service, so
//! two apps never meet. There is no fallback: with no OS store, `set` is
//! `Unsupported` and nothing is written anywhere. See
//! agent-docs/capabilities/credentials/CONTRACT.md.

use std::{sync::Arc, time::Duration};

const MAX_KEY_BYTES: usize = 256;
const MAX_SECRET_BYTES: usize = 4096;
const STORE_TIMEOUT: Duration = Duration::from_secs(20);
#[cfg(target_os = "macos")]
const PROBE_ACCOUNT: &str = "chain-availability-probe";

#[derive(Debug)]
pub enum CredentialsError {
    Unsupported(String),
    InvalidArgument(String),
    PermissionDenied(String),
    Unavailable(String),
    TimedOut(String),
    Other(String),
}

/// What an OS store can say. Never carries the secret.
#[derive(Debug)]
pub enum StoreError {
    Unsupported,
    Denied,
    Locked,
    Other(String),
}

pub trait Store: Send + Sync + 'static {
    fn available(&self, service: &str) -> bool;
    fn set(&self, service: &str, account: &str, secret: &[u8]) -> Result<(), StoreError>;
    fn get(&self, service: &str, account: &str) -> Result<Option<Vec<u8>>, StoreError>;
    fn remove(&self, service: &str, account: &str) -> Result<(), StoreError>;
}

#[derive(Clone)]
pub struct Credentials {
    service: String,
    store: Arc<dyn Store>,
    timeout: Duration,
}

impl Credentials {
    pub fn system(app_identifier: &str) -> Self {
        Self::with_store(app_identifier, Arc::new(system_store()))
    }

    pub fn with_store(app_identifier: &str, store: Arc<dyn Store>) -> Self {
        Self { service: app_identifier.to_string(), store, timeout: STORE_TIMEOUT }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Runs a store call on its own thread and stops waiting after the timeout:
    /// a locked keychain or an unanswered prompt blocks until the user acts.
    fn run<T: Send + 'static>(
        &self,
        call: impl FnOnce(&dyn Store, &str) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, CredentialsError> {
        let (store, service) = (self.store.clone(), self.service.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || drop(tx.send(call(store.as_ref(), &service))));
        match rx.recv_timeout(self.timeout) {
            Ok(result) => result.map_err(to_error),
            Err(_) => Err(CredentialsError::TimedOut(
                "The credential store did not answer in time; it may be waiting for you to unlock it or allow access.".into(),
            )),
        }
    }

    pub fn available(&self) -> bool {
        self.run(|store, service| Ok(store.available(service))).unwrap_or(false)
    }

    pub fn set(&self, key: &str, secret: &str) -> Result<(), CredentialsError> {
        check_key(key)?;
        if secret.is_empty() {
            return Err(CredentialsError::InvalidArgument("secret is empty; call remove() to clear an entry.".into()));
        }
        if secret.len() > MAX_SECRET_BYTES {
            return Err(CredentialsError::InvalidArgument(format!("secret is over {MAX_SECRET_BYTES} bytes.")));
        }
        let (key, secret) = (key.to_string(), secret.as_bytes().to_vec());
        self.run(move |store, service| store.set(service, &key, &secret))
    }

    pub fn get(&self, key: &str) -> Result<Option<String>, CredentialsError> {
        check_key(key)?;
        let key = key.to_string();
        let bytes = self.run(move |store, service| store.get(service, &key))?;
        bytes
            .map(|bytes| String::from_utf8(bytes).map_err(|_| CredentialsError::Other("The stored secret is not text.".into())))
            .transpose()
    }

    pub fn remove(&self, key: &str) -> Result<(), CredentialsError> {
        check_key(key)?;
        let key = key.to_string();
        self.run(move |store, service| store.remove(service, &key))
    }
}

fn check_key(key: &str) -> Result<(), CredentialsError> {
    if key.is_empty() || key.len() > MAX_KEY_BYTES || key.contains('\0') {
        return Err(CredentialsError::InvalidArgument(format!(
            "key must be 1 to {MAX_KEY_BYTES} bytes with no NUL."
        )));
    }
    Ok(())
}

fn to_error(error: StoreError) -> CredentialsError {
    match error {
        StoreError::Unsupported => CredentialsError::Unsupported(
            "There is no operating system credential store here, so nothing was stored.".into(),
        ),
        StoreError::Denied => CredentialsError::PermissionDenied("Access to the credential store was denied.".into()),
        StoreError::Locked => CredentialsError::Unavailable(
            "The credential store is locked or has no way to ask you to unlock it.".into(),
        ),
        StoreError::Other(message) => CredentialsError::Other(message),
    }
}

#[cfg(target_os = "macos")]
fn system_store() -> macos::Keychain {
    macos::Keychain
}

#[cfg(not(target_os = "macos"))]
fn system_store() -> NoStore {
    NoStore
}

/// Platforms without an implementation yet: reports unavailable, stores nothing.
#[cfg(not(target_os = "macos"))]
struct NoStore;

#[cfg(not(target_os = "macos"))]
impl Store for NoStore {
    fn available(&self, _: &str) -> bool {
        false
    }
    fn set(&self, _: &str, _: &str, _: &[u8]) -> Result<(), StoreError> {
        Err(StoreError::Unsupported)
    }
    fn get(&self, _: &str, _: &str) -> Result<Option<Vec<u8>>, StoreError> {
        Err(StoreError::Unsupported)
    }
    fn remove(&self, _: &str, _: &str) -> Result<(), StoreError> {
        Err(StoreError::Unsupported)
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{Store, StoreError, PROBE_ACCOUNT};
    use security_framework::passwords::{delete_generic_password, generic_password, set_generic_password, PasswordOptions};

    const NOT_FOUND: i32 = -25300;
    const USER_CANCELED: i32 = -128;
    const AUTH_FAILED: i32 = -25293;
    const INTERACTION_NOT_ALLOWED: i32 = -25308;
    const NO_DEFAULT_KEYCHAIN: i32 = -25307;

    pub struct Keychain;

    fn read(service: &str, account: &str) -> security_framework::base::Result<Vec<u8>> {
        generic_password(PasswordOptions::new_generic_password(service, account))
    }

    fn classify(error: &security_framework::base::Error) -> StoreError {
        match error.code() {
            USER_CANCELED | AUTH_FAILED => StoreError::Denied,
            INTERACTION_NOT_ALLOWED | NO_DEFAULT_KEYCHAIN => StoreError::Locked,
            code => StoreError::Other(format!("The keychain returned error {code}.")),
        }
    }

    impl Store for Keychain {
        fn available(&self, service: &str) -> bool {
            match read(service, PROBE_ACCOUNT) {
                Ok(_) => true,
                Err(error) => error.code() == NOT_FOUND,
            }
        }

        fn set(&self, service: &str, account: &str, secret: &[u8]) -> Result<(), StoreError> {
            set_generic_password(service, account, secret).map_err(|e| classify(&e))
        }

        fn get(&self, service: &str, account: &str) -> Result<Option<Vec<u8>>, StoreError> {
            match read(service, account) {
                Ok(secret) => Ok(Some(secret)),
                Err(error) if error.code() == NOT_FOUND => Ok(None),
                Err(error) => Err(classify(&error)),
            }
        }

        fn remove(&self, service: &str, account: &str) -> Result<(), StoreError> {
            match delete_generic_password(service, account) {
                Ok(()) => Ok(()),
                Err(error) if error.code() == NOT_FOUND => Ok(()),
                Err(error) => Err(classify(&error)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashMap, sync::Mutex};

    #[derive(Default)]
    struct Fake {
        items: Mutex<HashMap<(String, String), Vec<u8>>>,
        failure: Mutex<Option<fn() -> StoreError>>,
        delay: Duration,
    }

    impl Fake {
        fn check(&self) -> Result<(), StoreError> {
            std::thread::sleep(self.delay);
            match *self.failure.lock().unwrap() {
                Some(make) => Err(make()),
                None => Ok(()),
            }
        }
    }

    impl Store for Arc<Fake> {
        fn available(&self, _: &str) -> bool {
            self.check().is_ok()
        }
        fn set(&self, service: &str, account: &str, secret: &[u8]) -> Result<(), StoreError> {
            self.check()?;
            self.items.lock().unwrap().insert((service.into(), account.into()), secret.to_vec());
            Ok(())
        }
        fn get(&self, service: &str, account: &str) -> Result<Option<Vec<u8>>, StoreError> {
            self.check()?;
            Ok(self.items.lock().unwrap().get(&(service.to_string(), account.to_string())).cloned())
        }
        fn remove(&self, service: &str, account: &str) -> Result<(), StoreError> {
            self.check()?;
            self.items.lock().unwrap().remove(&(service.to_string(), account.to_string()));
            Ok(())
        }
    }

    fn credentials(app: &str, fake: &Arc<Fake>) -> Credentials {
        Credentials::with_store(app, Arc::new(fake.clone()))
    }

    #[test]
    fn set_get_replace_and_remove() {
        let fake = Arc::new(Fake::default());
        let c = credentials("com.example.one", &fake);
        assert_eq!(c.get("profile-1").unwrap(), None);
        c.set("profile-1", "first").unwrap();
        c.set("profile-1", "second").unwrap();
        assert_eq!(c.get("profile-1").unwrap().as_deref(), Some("second"));
        c.remove("profile-1").unwrap();
        c.remove("profile-1").unwrap();
        assert_eq!(c.get("profile-1").unwrap(), None);
        assert!(fake.items.lock().unwrap().is_empty());
    }

    #[test]
    fn two_apps_never_see_each_other() {
        let fake = Arc::new(Fake::default());
        credentials("com.example.one", &fake).set("shared-key", "mine").unwrap();
        assert_eq!(credentials("com.example.two", &fake).get("shared-key").unwrap(), None);
    }

    #[test]
    fn unicode_secrets_round_trip() {
        let fake = Arc::new(Fake::default());
        let c = credentials("app", &fake);
        c.set("k", "ពាក្យសម្ងាត់ 🔑").unwrap();
        assert_eq!(c.get("k").unwrap().as_deref(), Some("ពាក្យសម្ងាត់ 🔑"));
    }

    #[test]
    fn arguments_are_checked_before_the_store_is_touched() {
        let fake = Arc::new(Fake::default());
        let c = credentials("app", &fake);
        for key in ["", "a\0b", &"k".repeat(257)] {
            assert!(matches!(c.set(key, "x"), Err(CredentialsError::InvalidArgument(_))));
            assert!(matches!(c.get(key), Err(CredentialsError::InvalidArgument(_))));
            assert!(matches!(c.remove(key), Err(CredentialsError::InvalidArgument(_))));
        }
        assert!(matches!(c.set("k", ""), Err(CredentialsError::InvalidArgument(_))));
        assert!(matches!(c.set("k", &"s".repeat(4097)), Err(CredentialsError::InvalidArgument(_))));
        assert!(fake.items.lock().unwrap().is_empty());
    }

    #[test]
    fn store_failures_map_to_contract_errors_without_the_secret() {
        let secret = "hunter2-do-not-leak";
        let cases: [(fn() -> StoreError, &str); 3] = [
            (|| StoreError::Unsupported, "Unsupported"),
            (|| StoreError::Denied, "PermissionDenied"),
            (|| StoreError::Locked, "Unavailable"),
        ];
        for (make, expected) in cases {
            let fake = Arc::new(Fake::default());
            *fake.failure.lock().unwrap() = Some(make);
            let error = credentials("app", &fake).set("k", secret).unwrap_err();
            let shown = format!("{error:?}");
            assert!(shown.starts_with(expected), "{shown}");
            assert!(!shown.contains(secret));
        }
    }

    #[test]
    fn available_reports_the_store_and_never_fails() {
        let fake = Arc::new(Fake::default());
        assert!(credentials("app", &fake).available());
        *fake.failure.lock().unwrap() = Some(|| StoreError::Locked);
        assert!(!credentials("app", &fake).available());
    }

    #[test]
    fn a_store_that_never_answers_times_out() {
        let fake = Arc::new(Fake { delay: Duration::from_secs(5), ..Fake::default() });
        let c = credentials("app", &fake).with_timeout(Duration::from_millis(100));
        let started = std::time::Instant::now();
        assert!(matches!(c.get("k"), Err(CredentialsError::TimedOut(_))));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(!c.available());
    }
}
