use orrery_core::Error;
use orrery_core::security::{OsKeyringStore, SecretStore, SecretValue};
use uuid::Uuid;

struct KeyringCleanupGuard<'a> {
    store: &'a OsKeyringStore,
    service: &'a str,
    account: &'a str,
}

impl Drop for KeyringCleanupGuard<'_> {
    fn drop(&mut self) {
        let _ = self.store.delete(self.service, self.account);
    }
}

#[test]
fn os_keyring_round_trip() {
    let store = OsKeyringStore::new().expect("OS keyring store should initialize");
    eprintln!("OsKeyringStore backend: {:?}", store.backend());

    let service = "orrery.test";
    let account = format!("testuser-{}", Uuid::new_v4());
    let secret = SecretValue::new("live-test-value-123");

    let _cleanup = KeyringCleanupGuard {
        store: &store,
        service,
        account: &account,
    };

    store
        .set(service, &account, &secret)
        .expect("set should succeed");

    let fetched = store.get(service, &account).expect("get should succeed");
    assert_eq!(fetched.len(), "live-test-value-123".len());
    assert!(!fetched.is_empty());

    store
        .delete(service, &account)
        .expect("delete should succeed");

    let after_delete = store.get(service, &account);
    assert!(
        matches!(after_delete, Err(Error::Keychain(_))),
        "expected Error::Keychain after delete, got {after_delete:?}"
    );
}
