//! Device credentials for the rules that read them, encoded by hand as the wire
//! format says, so the tests do not lean on the crate's own encoder.

use ed25519_dalek::SigningKey;
use protocol::device_identity::{DeviceCredential, device_id, sign_device_certificate};

/// The user identity key of `user`.
pub fn identity_key(user: &str) -> SigningKey {
    let mut seed = [0u8; 32];
    for (slot, byte) in seed.iter_mut().zip(user.bytes()) {
        *slot = byte;
    }
    SigningKey::from_bytes(&seed)
}

/// The public half of [`identity_key`].
pub fn identity_public(user: &str) -> [u8; 32] {
    identity_key(user).verifying_key().to_bytes()
}

/// A length-delimited protobuf field.
pub fn field(number: u8, value: &[u8]) -> Vec<u8> {
    let mut out = vec![number << 3 | 2];
    let mut len = value.len();
    while len >= 0x80 {
        out.push((len & 0x7f) as u8 | 0x80);
        len >>= 7;
    }
    out.push(len as u8);
    out.extend_from_slice(value);
    out
}

/// A true protobuf bool field.
pub fn flag(number: u8) -> Vec<u8> {
    vec![number << 3, 1]
}

/// An encoded `DeviceCertificate`.
pub fn certificate(username: &str, id: &[u8], auth_key: &[u8], mls_key: &[u8]) -> Vec<u8> {
    let user = [field(1, username.as_bytes()), field(2, b"chat")].concat();
    let device = [field(1, &user), field(2, id)].concat();
    [field(1, &device), field(2, auth_key), field(3, mls_key)].concat()
}

/// An encoded `SignedDeviceCertificate`.
pub fn signed(certificate: &[u8], signature: &[u8]) -> Vec<u8> {
    [field(1, certificate), field(2, signature)].concat()
}

/// The leaf credential bytes of device number `n` of `<username>@chat`.
pub fn identity_bytes(username: &str, n: u8) -> Vec<u8> {
    identity_bytes_with_key(username, n, [n; 32])
}

/// [`identity_bytes`], with another MLS key in the certificate.
pub fn identity_bytes_with_key(username: &str, n: u8, mls_key: [u8; 32]) -> Vec<u8> {
    let auth_key = [n ^ 0xff; 32];
    let certificate = certificate(username, &device_id(&auth_key), &auth_key, &mls_key);
    let user = format!("{username}@chat");
    let signature = sign_device_certificate(&identity_key(&user), &certificate);
    signed(&certificate, &signature)
}

/// Device number `n` of `<username>@chat`.
pub fn device(username: &str, n: u8) -> DeviceCredential {
    DeviceCredential::parse(&identity_bytes(username, n)).expect("a valid credential")
}
