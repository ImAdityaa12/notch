//! Secrets in Windows Credential Manager: one entry per Gmail account, plus
//! the Google client's secret when there is one. Windows encrypts them for
//! the signed-in Windows user.

use serde::{Deserialize, Serialize};
use windows::{
    core::{HSTRING, PWSTR},
    Win32::{
        Foundation::ERROR_NOT_FOUND,
        Security::Credentials::{
            CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
        },
    },
};

/// What one account's entry holds. Never leaves Rust and has no `Debug`, so
/// it cannot end up in a log by accident.
#[derive(Serialize, Deserialize, Clone)]
pub struct Grant {
    pub refresh: String,
    /// The Google client it was given to; it works with no other.
    pub client: String,
}

pub trait Vault {
    fn get(&self, key: &str) -> Result<Option<String>, ()>;
    fn put(&self, key: &str, value: &str) -> Result<(), ()>;
    fn delete(&self, key: &str) -> Result<(), ()>;

    fn grant(&self, email: &str) -> Result<Option<Grant>, ()> {
        Ok(self.get(&account_key(email))?.and_then(|v| serde_json::from_str(&v).ok()))
    }
    fn put_grant(&self, email: &str, grant: &Grant) -> Result<(), ()> {
        self.put(&account_key(email), &serde_json::to_string(grant).map_err(|_| ())?)
    }
    fn delete_grant(&self, email: &str) -> Result<(), ()> {
        self.delete(&account_key(email))
    }
}

pub const CLIENT_SECRET: &str = "client-secret";

fn account_key(email: &str) -> String {
    format!("account/{email}")
}

/// `prefix` keeps the tests' entries away from the real ones.
pub struct Credentials {
    prefix: &'static str,
}

impl Credentials {
    pub const fn new() -> Self {
        Self { prefix: "Notch/gmail" }
    }

    fn target(&self, key: &str) -> HSTRING {
        HSTRING::from(format!("{}/{key}", self.prefix))
    }
}

impl Vault for Credentials {
    fn get(&self, key: &str) -> Result<Option<String>, ()> {
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        match unsafe { CredReadW(&self.target(key), CRED_TYPE_GENERIC, None, &mut found) } {
            Ok(()) => unsafe {
                let c = &*found;
                let bytes = if c.CredentialBlob.is_null() {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
                };
                CredFree(found.cast());
                Ok(String::from_utf8(bytes).ok())
            },
            Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(None),
            Err(_) => Err(()),
        }
    }

    fn put(&self, key: &str, value: &str) -> Result<(), ()> {
        let target = self.target(key);
        let user = HSTRING::from("Notch");
        let mut blob = value.as_bytes().to_vec();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            // Windows only reads these.
            TargetName: PWSTR(target.as_ptr().cast_mut()),
            UserName: PWSTR(user.as_ptr().cast_mut()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        unsafe { CredWriteW(&credential, 0) }.map_err(|_| ())
    }

    fn delete(&self, key: &str) -> Result<(), ()> {
        match unsafe { CredDeleteW(&self.target(key), CRED_TYPE_GENERIC, None) } {
            Ok(()) => Ok(()),
            Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
            Err(_) => Err(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grant(refresh: &str) -> Grant {
        Grant { refresh: refresh.into(), client: "c.apps.googleusercontent.com".into() }
    }

    /// Against the real Credential Manager, under names of its own.
    #[test]
    fn each_account_has_its_own_entry() {
        let v = Credentials { prefix: "Notch-test/gmail" };
        let (a, b) = ("a@example.com", "b@example.com");
        assert!(v.grant(a).unwrap().is_none());
        v.put_grant(a, &grant("token-a")).unwrap();
        v.put_grant(b, &grant("token-b")).unwrap();
        // Signing in again replaces the entry.
        v.put_grant(a, &grant("token-a2")).unwrap();
        assert_eq!(v.grant(a).unwrap().unwrap().refresh, "token-a2");
        // Removing one leaves the other.
        v.delete_grant(a).unwrap();
        assert!(v.grant(a).unwrap().is_none());
        assert_eq!(v.grant(b).unwrap().unwrap().refresh, "token-b");
        v.delete_grant(b).unwrap();
        // Deleting what is gone is fine.
        v.delete_grant(b).unwrap();
    }
}
