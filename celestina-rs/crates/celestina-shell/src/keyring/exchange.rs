//! gcr's `sx-aes-1` secret exchange.
//!
//! The keyring daemon never sees the typed password in the clear on the bus:
//! gcr's prompter and the daemon agree on a key by Diffie-Hellman and the
//! prompter sends the password sealed under it (plan
//! `docs/superpowers/plans/2026-12-04-celestina-keyring-prompter-plan.md`,
//! "`sx-aes-1`"; `gcr/gcr-secret-exchange.c` of gcr 3.41.2).
//!
//! - Text: a GLib key file with one group, `[sx-aes-1]`, and the keys
//!   `public`, `secret` and `iv`, each standard padded base64.
//! - Group: RFC 3526's 1536-bit MODP prime, generator 2. The private key is
//!   random below `2^1535`; integers travel big-endian without leading zero
//!   bytes, and the shared secret goes into the key derivation the same way.
//! - Key: HKDF-SHA256, no salt, empty info, 16 bytes.
//! - Cipher: AES-128-CBC with PKCS#7 padding and a fresh IV per message.
//!
//! The shell is always the prompter's side: it [`SecretExchange::begin`]s,
//! [`SecretExchange::receive`]s the daemon's public key and
//! [`SecretExchange::seal`]s the password. A `secret` the daemon sends is
//! never decrypted (the daemon has no reason to send one). Unlike gcr, the
//! peer's public value is checked (`2 <= y <= p - 2`) and may not change once
//! the key is derived.

use core::fmt;

use aes::Aes128;
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use cbc::cipher::block_padding::Pkcs7;
#[cfg(test)]
use cbc::cipher::BlockModeDecrypt as _;
use cbc::cipher::{BlockModeEncrypt as _, KeyIvInit as _};
use crypto_bigint::modular::{FixedMontyForm, FixedMontyParams};
use crypto_bigint::{Odd, U1536};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

/// The protocol's name, also the key file's one group.
pub const PROTOCOL: &str = "sx-aes-1";
/// The longest exchange text read, in bytes. gcr's own are under 600.
pub const MAX_EXCHANGE_BYTES: usize = 8192;

/// The group header line.
const HEADER: &str = "[sx-aes-1]";
/// Bytes in an element of the group.
const GROUP_BYTES: usize = 192;
/// Bytes in the AES-128 key and in a block.
const BLOCK: usize = 16;
/// Attempts at a non-zero private key before giving up.
const RANDOM_ATTEMPTS: usize = 8;

/// RFC 3526's 1536-bit MODP prime (`ietf-ike-grp-modp-1536`). A constant, so
/// a malformed literal fails the build instead of a call.
const PRIME: Odd<U1536> = Odd::<U1536>::from_be_hex(concat!(
    "FFFFFFFFFFFFFFFFC90FDAA22168C234C4C6628B80DC1CD129024E088A67CC74",
    "020BBEA63B139B22514A08798E3404DDEF9519B3CD3A431B302B0A6DF25F1437",
    "4FE1356D6D51C245E485B576625E7EC6F44C42E9A637ED6B0BFF5CB6F406B7ED",
    "EE386BFB5A899FA5AE9F24117C4B1FE649286651ECE45B3DC2007CB8A163BF05",
    "98DA48361C55D39A69163FA8FD24CF5F83655D23DCA3AD961C62F356208552BB",
    "9ED529077096966D670C354E4ABC9804F1746C08CA237327FFFFFFFFFFFFFFFF",
));
/// Montgomery parameters of [`PRIME`]. The modulus is public, so the
/// variable-time set-up is fine; the exponentiation itself is constant-time.
const PARAMS: FixedMontyParams<{ U1536::LIMBS }> = FixedMontyParams::new_vartime(PRIME);
/// The group's generator.
const GENERATOR: U1536 = U1536::from_u8(2);

type Encryptor = cbc::Encryptor<Aes128>;
#[cfg(test)]
type Decryptor = cbc::Decryptor<Aes128>;

/// Why an exchange text or step was refused. The text names the case only,
/// never a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExchangeError {
    /// The text is longer than [`MAX_EXCHANGE_BYTES`].
    TooLong,
    /// The text is not a key file with one group before its keys, or repeats
    /// a key.
    NotKeyFile,
    /// The group is not `[sx-aes-1]`.
    WrongProtocol,
    /// No `public` key.
    MissingPublic,
    /// A value is not standard padded base64.
    BadBase64,
    /// The peer's public value is empty, too long or outside `2..=p-2`.
    BadPeerKey,
    /// The peer sent a different public value after the key was derived.
    PeerKeyChanged,
    /// No key yet: nothing was received from the peer.
    NoKey,
    /// The `iv` is missing or not 16 bytes.
    BadIv,
    /// The `secret` is missing, empty or not a multiple of 16 bytes.
    BadCipherLength,
    /// The decrypted `secret` does not end in valid PKCS#7 padding.
    BadPadding,
    /// The system's random source failed.
    Random,
}

impl fmt::Display for ExchangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLong => "the exchange text is too long",
            Self::NotKeyFile => "the exchange text is not a key file",
            Self::WrongProtocol => "the exchange is not sx-aes-1",
            Self::MissingPublic => "the exchange has no public key",
            Self::BadBase64 => "the exchange has a value that is not base64",
            Self::BadPeerKey => "the peer's public key is out of range",
            Self::PeerKeyChanged => "the peer's public key changed",
            Self::NoKey => "no key was agreed yet",
            Self::BadIv => "the exchange's iv is not 16 bytes",
            Self::BadCipherLength => "the exchange's secret has a bad length",
            Self::BadPadding => "the exchange's secret has bad padding",
            Self::Random => "the random source failed",
        })
    }
}

impl std::error::Error for ExchangeError {}

/// One side of an `sx-aes-1` exchange: the shell's key pair and, once the
/// peer's public value arrived, the derived AES key. The private key and the
/// derived key are wiped when it is dropped; it is not `Clone`, and its
/// `Debug` shows no key material.
pub struct SecretExchange {
    private: Zeroizing<U1536>,
    /// Our public value, minimal big-endian.
    public: Vec<u8>,
    /// The peer's public value and the key derived from it, set once.
    agreed: Option<Agreed>,
}

struct Agreed {
    peer: U1536,
    key: Zeroizing<[u8; BLOCK]>,
}

impl fmt::Debug for SecretExchange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretExchange")
            .field("has_key", &self.agreed.is_some())
            .finish_non_exhaustive()
    }
}

/// A new exchange with a fresh private key from the system's random source:
/// 192 bytes with bit 1535 cleared, drawn again while zero.
pub fn generate() -> Result<SecretExchange, ExchangeError> {
    let mut bytes = Zeroizing::new([0u8; GROUP_BYTES]);
    for _ in 0..RANDOM_ATTEMPTS {
        getrandom::fill(bytes.as_mut_slice()).map_err(|_| ExchangeError::Random)?;
        if let Some(exchange) = with_private_key(&bytes) {
            return Ok(exchange);
        }
    }
    Err(ExchangeError::Random)
}

/// A fresh IV for [`SecretExchange::seal`] from the system's random source:
/// the prompter's IV source in production.
pub fn random_iv() -> Result<[u8; BLOCK], ExchangeError> {
    let mut iv = [0u8; BLOCK];
    getrandom::fill(&mut iv).map_err(|_| ExchangeError::Random)?;
    Ok(iv)
}

/// An exchange with the given private key (big-endian), bit 1535 and above
/// cleared as [`generate`] does. A key that is zero after that is refused as
/// [`ExchangeError::Random`]. For the known-answer vectors and the
/// prompter's tests only.
#[doc(hidden)]
pub fn from_private_key(x: &[u8; 192]) -> Result<SecretExchange, ExchangeError> {
    with_private_key(x).ok_or(ExchangeError::Random)
}

fn with_private_key(x: &[u8; GROUP_BYTES]) -> Option<SecretExchange> {
    let mut bytes = Zeroizing::new(*x);
    bytes[0] &= 0x7f;
    let private = Zeroizing::new(U1536::from_be_slice(bytes.as_slice()));
    if bool::from(private.is_zero()) {
        return None;
    }
    let public = Zeroizing::new(FixedMontyForm::new(&GENERATOR, &PARAMS).pow(&*private));
    let public = minimal(public.retrieve().to_be_bytes().as_slice()).to_vec();
    Some(SecretExchange {
        private,
        public,
        agreed: None,
    })
}

/// `bytes` without its leading zero bytes, as gcr writes integers.
fn minimal(bytes: &[u8]) -> &[u8] {
    let start = bytes.iter().position(|&b| b != 0).unwrap_or(bytes.len());
    &bytes[start..]
}

impl SecretExchange {
    /// The first message: our public value only.
    pub fn begin(&self) -> String {
        format!("{HEADER}\npublic={}\n", STANDARD.encode(&self.public))
    }

    /// Reads the peer's message. The first `public` derives the key; the
    /// same value again is accepted, a different one is
    /// [`ExchangeError::PeerKeyChanged`]. A `secret` in it is not decrypted.
    pub fn receive(&mut self, text: &str) -> Result<(), ExchangeError> {
        let fields = Fields::parse(text)?;
        let peer = peer_value(fields.public.ok_or(ExchangeError::MissingPublic)?)?;
        if let Some(agreed) = &self.agreed {
            return if agreed.peer == peer {
                Ok(())
            } else {
                Err(ExchangeError::PeerKeyChanged)
            };
        }
        let key = self.derive(&peer);
        self.agreed = Some(Agreed { peer, key });
        Ok(())
    }

    /// Our public value with `secret` sealed under the agreed key and `iv`.
    pub fn seal(&self, secret: &[u8], iv: [u8; 16]) -> Result<String, ExchangeError> {
        let key = self.key()?;
        let mut buffer = Zeroizing::new(vec![0u8; secret.len() + BLOCK]);
        buffer[..secret.len()].copy_from_slice(secret);
        let sealed = Encryptor::new((&**key).into(), &iv.into())
            .encrypt_padded::<Pkcs7>(buffer.as_mut_slice(), secret.len())
            .map_err(|_| ExchangeError::BadPadding)?;
        Ok(format!(
            "{HEADER}\npublic={}\nsecret={}\niv={}\n",
            STANDARD.encode(&self.public),
            STANDARD.encode(sealed),
            STANDARD.encode(iv),
        ))
    }

    /// Our public value alone, for a reply that carries no secret (a confirm
    /// or a cancel). Like gcr, it needs the key agreed first.
    pub fn reply_without_secret(&self) -> Result<String, ExchangeError> {
        self.key()?;
        Ok(self.begin())
    }

    fn key(&self) -> Result<&Zeroizing<[u8; BLOCK]>, ExchangeError> {
        self.agreed
            .as_ref()
            .map(|agreed| &agreed.key)
            .ok_or(ExchangeError::NoKey)
    }

    /// HKDF-SHA256 of the minimal encoding of `peer^private mod p`.
    fn derive(&self, peer: &U1536) -> Zeroizing<[u8; BLOCK]> {
        let shared = Zeroizing::new(FixedMontyForm::new(peer, &PARAMS).pow(&*self.private));
        let shared = Zeroizing::new(shared.retrieve());
        let encoded = Zeroizing::new(shared.to_be_bytes());
        let mut key = Zeroizing::new([0u8; BLOCK]);
        // 16 bytes is far below HKDF-SHA256's 8160-byte limit, so `expand`
        // cannot fail; the zero key it would leave is never reached.
        let _ =
            Hkdf::<Sha256>::new(None, minimal(encoded.as_slice())).expand(&[], key.as_mut_slice());
        key
    }

    /// The inverse of [`Self::seal`], for the vectors.
    #[cfg(test)]
    pub(crate) fn open(&self, text: &str) -> Result<Zeroizing<Vec<u8>>, ExchangeError> {
        let key = self.key()?;
        let fields = Fields::parse(text)?;
        let iv: [u8; BLOCK] = decode(fields.iv.ok_or(ExchangeError::BadIv)?)?
            .try_into()
            .map_err(|_| ExchangeError::BadIv)?;
        let mut buffer = Zeroizing::new(decode(
            fields.secret.ok_or(ExchangeError::BadCipherLength)?,
        )?);
        if buffer.is_empty() || buffer.len() % BLOCK != 0 {
            return Err(ExchangeError::BadCipherLength);
        }
        let len = Decryptor::new((&**key).into(), &iv.into())
            .decrypt_padded::<Pkcs7>(buffer.as_mut_slice())
            .map_err(|_| ExchangeError::BadPadding)?
            .len();
        buffer.truncate(len);
        Ok(buffer)
    }

    #[cfg(test)]
    fn key_bytes(&self) -> Option<[u8; BLOCK]> {
        self.agreed.as_ref().map(|agreed| *agreed.key)
    }
}

/// The values of one exchange text, still base64.
#[derive(Default)]
struct Fields<'a> {
    public: Option<&'a str>,
    secret: Option<&'a str>,
    iv: Option<&'a str>,
}

impl<'a> Fields<'a> {
    /// The GKeyFile subset gcr writes: lines split on `\n` (a trailing `\r`
    /// dropped), blank and `#` lines skipped, exactly one group header before
    /// any key, `key=value` split at the first `=` and trimmed of spaces, a
    /// repeated key refused, unknown keys ignored.
    fn parse(text: &'a str) -> Result<Self, ExchangeError> {
        if text.len() > MAX_EXCHANGE_BYTES {
            return Err(ExchangeError::TooLong);
        }
        let mut fields = Fields::default();
        let mut in_group = false;
        let mut others: Vec<&'a str> = Vec::new();
        for line in text.split('\n') {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.trim_matches(' ').is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                if in_group {
                    return Err(ExchangeError::NotKeyFile);
                }
                if line != HEADER {
                    return Err(ExchangeError::WrongProtocol);
                }
                in_group = true;
                continue;
            }
            if !in_group {
                return Err(ExchangeError::NotKeyFile);
            }
            let (key, value) = line.split_once('=').ok_or(ExchangeError::NotKeyFile)?;
            let (key, value) = (key.trim_matches(' '), value.trim_matches(' '));
            let slot = match key {
                "" => return Err(ExchangeError::NotKeyFile),
                "public" => &mut fields.public,
                "secret" => &mut fields.secret,
                "iv" => &mut fields.iv,
                other => {
                    if others.contains(&other) {
                        return Err(ExchangeError::NotKeyFile);
                    }
                    others.push(other);
                    continue;
                }
            };
            if slot.replace(value).is_some() {
                return Err(ExchangeError::NotKeyFile);
            }
        }
        if !in_group {
            return Err(ExchangeError::NotKeyFile);
        }
        Ok(fields)
    }
}

fn decode(value: &str) -> Result<Vec<u8>, ExchangeError> {
    STANDARD.decode(value).map_err(|_| ExchangeError::BadBase64)
}

/// The peer's public value: 1 to 192 bytes, `2 <= y <= p - 2`.
fn peer_value(value: &str) -> Result<U1536, ExchangeError> {
    let bytes = decode(value)?;
    if bytes.is_empty() || bytes.len() > GROUP_BYTES {
        return Err(ExchangeError::BadPeerKey);
    }
    let mut padded = [0u8; GROUP_BYTES];
    padded[GROUP_BYTES - bytes.len()..].copy_from_slice(&bytes);
    let y = U1536::from_be_slice(&padded);
    let p_minus_1 = PRIME.as_ref().wrapping_sub(&U1536::ONE);
    if y < GENERATOR || y >= p_minus_1 {
        return Err(ExchangeError::BadPeerKey);
    }
    Ok(y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KAT_X: &str = "154434197601b92ef9994f7c39e53d8562d31accc49bd2f54ab1dff20e709d5b6137d877b6ce1a59bf8bf3b53306192c89a2cc62b1de376cb12560a978868e55f2c6ad9aa44286a136bcda4123018d048f2737d989f75bd8c8a2ca118e1d5f9aa70925ddb5962b458d52cde0298319c72c61bdb237011145b1cc4d30b3962a6c45dfef711a707cdbb8075526275ec45244f38db593fbd069f1f9dc91799e394dc6b737f95e1dfefadac91f97986dcfe22da2dfbd871dee1a4cf6819b651a4124";
    const KAT_BEGIN: &str = "[sx-aes-1]\npublic=BGJqnvkYWEuJt5ciLDLCN3Nvfmsv2xHs8H3m3FOQtvA1wb9XO0fIj/+gfrfJOwomZ6W5j8PEUt4wEMMeEyfqv6R9ZQOwIZhWUbiEDaX2bHC8lZEZuy+jVF1NwXxejaRKgRXhCR+3vzNW2xXaOFThcPvxq2N4UHL+U1ZwfcXtBEWy8wqvAXAu/fC3mu7yR0ZB2k6P/AuhxOA+nlVRoQSU8nXWaoJ8MUkUDvylDfjBSYHOj2T6hZEL7N3tH7kBJD5R\n";
    const KAT_1: &str = "[sx-aes-1]\npublic=49QlXsgRfVHeHv0sNb4pcBqGO1FQdGE6Re4RfVyNcc6yh4rfp+8cQruZIpfr2nO9CGrkmpW6tp5RaFxTGARceeNB4A/YoMzYCUymdfluTOHLSxOyT+lI6iuMWqvFe1XpWeE1P+a7dT8MLQp5cWQjTvOAOwU4GKmhs9XpX6wURsv0Q5vLdoX9ohbyiE1YCsK4SfWULCazsbE5DPywGKlEmwsZzGx+bZ8BmbDbsfJ5Xz1/MsA5exB37+rCfakrn/WG\nsecret=v0jPWLssLkga+jccRceMRw==\niv=hZkj+19fBnogUwHdUgy9MQ==\n";
    const KAT_1_KEY: &str = "134e83cd6a100fec85ee76b24d445e1d";
    const KAT_2: &str = "[sx-aes-1]\npublic=i97wpmgoF9guBnBTKR88EoBU3baL8OBcIsiW/6/HMpKUdGm//x8dNSiOcqZM9JgfkosEB5xt+eEg3AWEQaSWVlN+nkHfIKQyiDEWF1HH9yaL/xFUDYMBANQ6QvAPlgmGcl+hO5Hszh4jR9fWl1khktzhly7r1+rC8xTcdbYOpnXSQ9EzYUmNJCn5HWocGajKqImCjLkGcz3bE9SrZKuAm+Y+VhimKLe0Qqgpgh3LYMuxLFdNT/93ZNy24nQfVslT\nsecret=bssmDb7Oh3zr7M8706MJ7A==\niv=J1abkTuGTOMom5qe9B+S5A==\n";
    const KAT_2_KEY: &str = "f13f0ac7ebfe5253699ca0554a4277b5";
    const KAT_2_PADDED_KEY: &str = "e30cb2cb50a30def56f8411be4844d16";
    const KAT_3_TAIL: &str = "secret=9h66wrBfKh3ZWXTjGTzc1g==\niv=AAECAwQFBgcICQoLDA0ODw==\n";
    const P_HEX: &str = "FFFFFFFFFFFFFFFFC90FDAA22168C234C4C6628B80DC1CD129024E088A67CC74020BBEA63B139B22514A08798E3404DDEF9519B3CD3A431B302B0A6DF25F14374FE1356D6D51C245E485B576625E7EC6F44C42E9A637ED6B0BFF5CB6F406B7EDEE386BFB5A899FA5AE9F24117C4B1FE649286651ECE45B3DC2007CB8A163BF0598DA48361C55D39A69163FA8FD24CF5F83655D23DCA3AD961C62F356208552BB9ED529077096966D670C354E4ABC9804F1746C08CA237327FFFFFFFFFFFFFFFF";

    fn unhex(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn random_ivs_differ() {
        let first = random_iv().unwrap();
        let second = random_iv().unwrap();
        assert_ne!(first, second);
    }

    fn known() -> SecretExchange {
        let x: [u8; 192] = unhex(KAT_X).try_into().unwrap();
        from_private_key(&x).unwrap()
    }

    fn with_public(bytes: &[u8]) -> String {
        format!("[sx-aes-1]\npublic={}\n", STANDARD.encode(bytes))
    }

    fn kat_1_public() -> String {
        KAT_1.lines().nth(1).unwrap().to_owned()
    }

    #[test]
    fn the_known_private_key_gives_the_known_begin() {
        assert_eq!(known().begin(), KAT_BEGIN);
    }

    #[test]
    fn opens_gcrs_reply_with_a_full_length_shared_secret() {
        let mut ours = known();
        ours.receive(KAT_1).unwrap();
        assert_eq!(hex(&ours.key_bytes().unwrap()), KAT_1_KEY);
        assert_eq!(ours.open(KAT_1).unwrap().as_slice(), "pässwörd".as_bytes());
    }

    #[test]
    fn opens_gcrs_reply_whose_shared_secret_has_a_leading_zero() {
        let mut ours = known();
        ours.receive(KAT_2).unwrap();
        assert_eq!(ours.open(KAT_2).unwrap().as_slice(), b"pw");
    }

    #[test]
    fn the_key_comes_from_the_minimal_encoding() {
        let mut ours = known();
        ours.receive(KAT_2).unwrap();
        let key = hex(&ours.key_bytes().unwrap());
        assert_eq!(key, KAT_2_KEY);
        assert_ne!(key, KAT_2_PADDED_KEY);
    }

    #[test]
    fn seals_what_gcr_reads() {
        let mut ours = known();
        ours.receive(KAT_1).unwrap();
        let iv: [u8; 16] = core::array::from_fn(|i| i as u8);
        let sealed = ours.seal(b"hunter2", iv).unwrap();
        assert_eq!(sealed, format!("{KAT_BEGIN}{KAT_3_TAIL}"));
    }

    #[test]
    fn a_sealed_secret_opens_to_itself() {
        let mut ours = known();
        ours.receive(KAT_1).unwrap();
        for len in [0usize, 1, 15, 16, 17, 510] {
            let secret: Vec<u8> = (0..len).map(|i| (i * 7 + 3) as u8).collect();
            let sealed = ours.seal(&secret, [9; 16]).unwrap();
            assert_eq!(ours.open(&sealed).unwrap().as_slice(), secret.as_slice());
        }
    }

    #[test]
    fn padding_always_adds_a_block_to_aligned_input() {
        let mut ours = known();
        ours.receive(KAT_1).unwrap();
        let sealed = ours.seal(&[5; 16], [0; 16]).unwrap();
        let line = sealed.lines().find(|l| l.starts_with("secret=")).unwrap();
        assert_eq!(STANDARD.decode(&line["secret=".len()..]).unwrap().len(), 32);
    }

    #[test]
    fn begin_has_no_leading_zero_byte() {
        for _ in 0..100 {
            let begin = generate().unwrap().begin();
            let line = begin.lines().nth(1).unwrap();
            let public = STANDARD.decode(&line["public=".len()..]).unwrap();
            assert!(!public.is_empty());
            assert_ne!(public[0], 0);
        }
    }

    #[test]
    fn refuses_peer_keys_out_of_range() {
        let p = unhex(P_HEX);
        let mut p_minus_1 = p.clone();
        p_minus_1[191] -= 1;
        for bad in [vec![0u8], vec![1], p_minus_1, p, vec![1; 193], vec![]] {
            let mut ours = known();
            assert_eq!(
                ours.receive(&with_public(&bad)),
                Err(ExchangeError::BadPeerKey)
            );
            assert_eq!(ours.key_bytes(), None);
        }
        let mut ours = known();
        assert_eq!(ours.receive(&with_public(&[2])), Ok(()));
    }

    #[test]
    fn refuses_malformed_text() {
        let public = kat_1_public();
        let cases: Vec<(String, ExchangeError)> = vec![
            (format!("{public}\n"), ExchangeError::NotKeyFile),
            (
                format!("[sx-aes-2]\n{public}\n"),
                ExchangeError::WrongProtocol,
            ),
            (format!("{public}\n[sx-aes-1]\n"), ExchangeError::NotKeyFile),
            (
                "[sx-aes-1]\niv=AAAA\n".to_owned(),
                ExchangeError::MissingPublic,
            ),
            (
                "[sx-aes-1]\npublic=***\n".to_owned(),
                ExchangeError::BadBase64,
            ),
            (
                format!("[sx-aes-1]\n{public}\n#{}\n", "x".repeat(8192)),
                ExchangeError::TooLong,
            ),
            (
                format!("[sx-aes-1]\n{public}\n{public}\n"),
                ExchangeError::NotKeyFile,
            ),
        ];
        for (text, error) in cases {
            let mut ours = known();
            assert_eq!(ours.receive(&text), Err(error), "{text:?}");
            assert_eq!(ours.key_bytes(), None);
        }
        let exact = format!("[sx-aes-1]\n{public}\n");
        let exact = format!(
            "{exact}#{}",
            "x".repeat(MAX_EXCHANGE_BYTES - exact.len() - 1)
        );
        assert_eq!(exact.len(), MAX_EXCHANGE_BYTES);
        assert_eq!(known().receive(&exact), Ok(()));
    }

    #[test]
    fn accepts_gkeyfile_spacing_comments_and_unknown_keys() {
        let line = kat_1_public();
        let (_, value) = line.split_once('=').unwrap();
        let text = format!("# hi\r\n\r\n[sx-aes-1]\r\nother=1\n  public  =  {value}  \r\n");
        let mut ours = known();
        assert_eq!(ours.receive(&text), Ok(()));
        assert_eq!(hex(&ours.key_bytes().unwrap()), KAT_1_KEY);
    }

    #[test]
    fn refuses_a_bad_iv_or_cipher_length() {
        let mut ours = known();
        ours.receive(KAT_1).unwrap();
        let public = kat_1_public();
        let cases = [
            (
                "secret=v0jPWLssLkga+jccRceMRw==\niv=AAAA\n",
                ExchangeError::BadIv,
            ),
            ("secret=v0jPWLssLkga+jccRceMRw==\n", ExchangeError::BadIv),
            (
                "secret=AAAA\niv=hZkj+19fBnogUwHdUgy9MQ==\n",
                ExchangeError::BadCipherLength,
            ),
            (
                "secret=\niv=hZkj+19fBnogUwHdUgy9MQ==\n",
                ExchangeError::BadCipherLength,
            ),
            (
                "iv=hZkj+19fBnogUwHdUgy9MQ==\n",
                ExchangeError::BadCipherLength,
            ),
            (
                "secret=AAAAAAAAAAAAAAAAAAAAAA==\niv=hZkj+19fBnogUwHdUgy9MQ==\n",
                ExchangeError::BadPadding,
            ),
        ];
        for (tail, error) in cases {
            let text = format!("[sx-aes-1]\n{public}\n{tail}");
            assert_eq!(ours.open(&text).map(|_| ()), Err(error), "{tail:?}");
        }
        assert_eq!(known().open(KAT_1).map(|_| ()), Err(ExchangeError::NoKey));
    }

    #[test]
    fn a_changed_peer_key_is_refused() {
        let mut ours = known();
        ours.receive(KAT_1).unwrap();
        assert_eq!(ours.receive(KAT_1), Ok(()));
        assert_eq!(ours.receive(KAT_2), Err(ExchangeError::PeerKeyChanged));
        assert_eq!(hex(&ours.key_bytes().unwrap()), KAT_1_KEY);
    }

    #[test]
    fn reply_without_secret_needs_a_key() {
        let mut ours = known();
        assert_eq!(ours.reply_without_secret(), Err(ExchangeError::NoKey));
        assert_eq!(ours.seal(b"x", [0; 16]), Err(ExchangeError::NoKey));
        ours.receive(KAT_1).unwrap();
        assert_eq!(ours.reply_without_secret().unwrap(), KAT_BEGIN);
    }

    #[test]
    fn debug_shows_no_key_material() {
        let mut ours = known();
        ours.receive(KAT_1).unwrap();
        let shown = format!("{ours:?}").to_lowercase();
        assert!(!shown.contains(&KAT_1_KEY[..8]), "{shown}");
        assert!(!shown.contains(&KAT_X[..8]), "{shown}");
        let key = ours.key_bytes().unwrap();
        assert!(!shown.contains(&format!("{:?}", &key[..4])), "{shown}");
    }

    #[test]
    fn errors_name_only_their_case() {
        assert_eq!(
            ExchangeError::PeerKeyChanged.to_string(),
            "the peer's public key changed"
        );
    }
}
