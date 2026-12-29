//! obs-websocket's password check: the password never travels, only a hash bound to the server's
//! one-time challenge. Defined in obs-websocket's `docs/generated/protocol.md` ("Creating an
//! authentication string").

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use sha2::{Digest, Sha256};

/// base64(sha256(base64(sha256(password + salt)) + challenge)).
pub fn authentication_string(password: &str, salt: &str, challenge: &str) -> String {
    let secret = base64_sha256(&[password, salt]);
    base64_sha256(&[&secret, challenge])
}

fn base64_sha256(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_bytes());
    }
    STANDARD.encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The worked example from obs-websocket's protocol documentation.
    #[test]
    fn matches_the_documented_example() {
        assert_eq!(
            authentication_string(
                "supersecretpassword",
                "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=",
                "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY="
            ),
            "1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4="
        );
    }
}
