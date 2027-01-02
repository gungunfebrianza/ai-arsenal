//! API key storage in the desktop keyring (GNOME Keyring, KWallet) over the
//! Secret Service D-Bus API.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use secret_service::blocking::SecretService;
use secret_service::EncryptionType;

const SCHEMA: &str = "com.aiarsenal.monitor.apikeys";
/// Reads run at startup and on every poll, so an unresponsive keyring can't be waited on for long.
const READ_TIMEOUT: Duration = Duration::from_secs(4);
/// Saving may ask the user for their keyring password.
const WRITE_TIMEOUT: Duration = Duration::from_secs(120);
/// Backoff after a locked or unresponsive keyring read so polls don't pile up hanging threads.
const UNAVAILABLE_BACKOFF: Duration = Duration::from_secs(60);
/// Hard cap on concurrent D-Bus keyring worker threads to prevent unbounded leaks on hangs.
const MAX_INFLIGHT_WORKERS: usize = 4;

static INFLIGHT_WORKERS: AtomicUsize = AtomicUsize::new(0);
static UNAVAILABLE_UNTIL: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

fn unavailable_until() -> &'static Mutex<Option<Instant>> {
    UNAVAILABLE_UNTIL.get_or_init(|| Mutex::new(None))
}

fn is_in_unavailable_backoff() -> bool {
    unavailable_until()
        .lock()
        .ok()
        .and_then(|g| *g)
        .is_some_and(|until| Instant::now() < until)
}

fn mark_unavailable() {
    if let Ok(mut g) = unavailable_until().lock() {
        *g = Some(Instant::now() + UNAVAILABLE_BACKOFF);
    }
}

fn clear_unavailable() {
    if let Ok(mut g) = unavailable_until().lock() {
        *g = None;
    }
}

struct WorkerSlot;
impl WorkerSlot {
    fn try_acquire() -> Option<Self> {
        let prev = INFLIGHT_WORKERS.fetch_add(1, Ordering::AcqRel);
        if prev >= MAX_INFLIGHT_WORKERS {
            INFLIGHT_WORKERS.fetch_sub(1, Ordering::AcqRel);
            None
        } else {
            Some(Self)
        }
    }
}
impl Drop for WorkerSlot {
    fn drop(&mut self) {
        INFLIGHT_WORKERS.fetch_sub(1, Ordering::AcqRel);
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Lookup {
    Found(String),
    Missing,
    /// The key may exist, but can't be read right now: the keyring is locked
    /// (as it is after an automatic login) or not answering.
    Unavailable,
}

/// Runs keyring calls on a thread of their own. They block on D-Bus, which must
/// not happen inside a Tokio worker.
fn on_own_thread<T: Send + 'static>(
    timeout: Duration,
    work: impl FnOnce(&SecretService) -> Result<T, secret_service::Error> + Send + 'static,
) -> Result<T, String> {
    let Some(slot) = WorkerSlot::try_acquire() else {
        mark_unavailable();
        return Err("the keyring is still busy with earlier timed-out requests".to_string());
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _slot = slot;
        let result = SecretService::connect(EncryptionType::Dh)
            .and_then(|service| work(&service))
            .map_err(|e| e.to_string());
        let _ = tx.send(result);
    });
    match rx.recv_timeout(timeout) {
        Ok(res) => res,
        Err(_) => {
            mark_unavailable();
            Err("the keyring did not answer in time".to_string())
        }
    }
}

fn attributes(service_id: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", SCHEMA), ("service", service_id)])
}

pub fn store(service_id: &str, key: &str) -> Result<(), String> {
    clear_unavailable();
    let (id, key) = (service_id.to_string(), key.to_string());
    on_own_thread(WRITE_TIMEOUT, move |service| {
        let collection = service.get_default_collection()?;
        if collection.is_locked()? {
            collection.unlock()?;
        }
        collection.create_item(
            &format!("AI Arsenal API key ({})", id),
            attributes(&id),
            key.as_bytes(),
            true,
            "text/plain",
        )?;
        Ok(())
    })
    .map_err(|e| format!("Couldn't save the API key in your login keyring: {}", e))
}

pub fn load(service_id: &str) -> Lookup {
    if is_in_unavailable_backoff() {
        return Lookup::Unavailable;
    }
    let id = service_id.to_string();
    let found = on_own_thread(READ_TIMEOUT, move |service| {
        let items = service.search_items(attributes(&id))?;
        if let Some(item) = items.unlocked.first() {
            let secret = String::from_utf8(item.get_secret()?).unwrap_or_default();
            return Ok(match secret.trim() {
                "" => Lookup::Missing,
                key => Lookup::Found(key.to_string()),
            });
        }
        Ok(if items.locked.is_empty() {
            Lookup::Missing
        } else {
            Lookup::Unavailable
        })
    });
    match found {
        Ok(Lookup::Unavailable) | Err(_) => {
            mark_unavailable();
            Lookup::Unavailable
        }
        Ok(other) => {
            clear_unavailable();
            other
        }
    }
}

/// Whether a key is saved. Works on a locked keyring too, without asking for a password.
pub fn exists(service_id: &str) -> bool {
    if is_in_unavailable_backoff() {
        return false;
    }
    let id = service_id.to_string();
    on_own_thread(READ_TIMEOUT, move |service| {
        let items = service.search_items(attributes(&id))?;
        Ok(!items.unlocked.is_empty() || !items.locked.is_empty())
    })
    .unwrap_or(false)
}

/// Never asks for a password, because leftover keys are also cleaned up in the background.
pub fn delete(service_id: &str) -> Result<(), String> {
    clear_unavailable();
    let id = service_id.to_string();
    on_own_thread(READ_TIMEOUT, move |service| {
        let items = service.search_items(attributes(&id))?;
        for item in items.unlocked {
            item.delete()?;
        }
        if items.locked.is_empty() {
            Ok(())
        } else {
            Err(secret_service::Error::Locked)
        }
    })
    .map_err(|e| format!("Couldn't remove the API key from your login keyring: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs an unlocked keyring, writes to it and leaves it locked. Run it on a private D-Bus session.
    #[test]
    #[ignore]
    fn keyring_round_trip() {
        let id = "ai-arsenal-round-trip-test";
        assert_eq!(load(id), Lookup::Missing);
        assert!(!exists(id));
        store(id, "sk-first").unwrap();
        store(id, "sk-second").unwrap();
        assert!(exists(id));
        assert_eq!(load(id), Lookup::Found("sk-second".to_string()));
        delete(id).unwrap();
        assert!(!exists(id));
        assert_eq!(load(id), Lookup::Missing);

        // Locked must not be mistaken for missing
        store(id, "sk-locked").unwrap();
        on_own_thread(READ_TIMEOUT, |service| service.get_default_collection()?.lock()).unwrap();
        assert_eq!(load(id), Lookup::Unavailable);
        assert!(exists(id));
        assert!(delete(id).is_err());
        assert!(exists(id));
    }
}
