//! Small shared helpers.

/// blake3 hex digest of a byte slice.
pub fn hash_bytes(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// Current unix timestamp (seconds).
pub fn now_ts() -> i64 {
    chrono::Utc::now().timestamp()
}
