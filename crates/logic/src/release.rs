use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

const FORMAT: &str = "stacks-release 1";

#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    pub version: String,
    pub file: String,
    pub sha256: String,
}

impl Statement {
    fn text(&self) -> String {
        format!("{FORMAT}\nversion={}\nfile={}\nsha256={}\n", self.version, self.file, self.sha256)
    }

    pub fn sign(&self, secret: &[u8; 32]) -> String {
        let text = self.text();
        let signature = SigningKey::from_bytes(secret).sign(text.as_bytes());
        format!("{text}signature={}\n", to_hex(&signature.to_bytes()))
    }

    pub fn read(text: &str, keys: &str) -> Option<Statement> {
        let at = text.find("signature=")?;
        let (signed, signature) = text.split_at(at);
        let signature = from_hex(signature.strip_prefix("signature=")?.strip_suffix('\n')?)?;
        let signature = Signature::from_bytes(&signature);
        if !public_keys(keys).any(|key| key.verify_strict(signed.as_bytes(), &signature).is_ok()) {
            return None;
        }
        let mut lines = signed.lines();
        let mut next = |start: &str| lines.next()?.strip_prefix(start).map(String::from);
        next(FORMAT)?;
        let read = Statement { version: next("version=")?, file: next("file=")?, sha256: next("sha256=")? };
        (read.text() == signed).then_some(read)
    }
}

pub fn public_key(secret: &[u8; 32]) -> String {
    to_hex(SigningKey::from_bytes(secret).verifying_key().as_bytes())
}

pub fn has_key(keys: &str) -> bool {
    public_keys(keys).next().is_some()
}

fn public_keys(keys: &str) -> impl Iterator<Item = VerifyingKey> {
    keys.lines().filter_map(|line| VerifyingKey::from_bytes(&from_hex(line.trim())?).ok()).filter(|key| !key.is_weak())
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0; N];
    for (at, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[at * 2..at * 2 + 2], 16).ok()?;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OURS: [u8; 32] = [7; 32];
    const THEIRS: [u8; 32] = [8; 32];

    fn statement() -> Statement {
        Statement { version: "0.2.0".into(), file: "stacks-macos.dmg".into(), sha256: "ab12".into() }
    }

    #[test]
    fn reads_what_our_key_signed() {
        let keys = public_key(&OURS);
        assert_eq!(Statement::read(&statement().sign(&OURS), &keys), Some(statement()));
    }

    #[test]
    fn refuses_another_key_and_no_key() {
        let keys = public_key(&OURS);
        assert_eq!(Statement::read(&statement().sign(&THEIRS), &keys), None);
        assert_eq!(Statement::read(&statement().sign(&OURS), ""), None);
        assert!(has_key(&keys) && !has_key("") && !has_key("not a key\n"));
    }

    #[test]
    fn a_second_key_is_accepted_beside_the_first() {
        let keys = format!("{}\n{}\n", public_key(&OURS), public_key(&THEIRS));
        assert!(Statement::read(&statement().sign(&OURS), &keys).is_some());
        assert!(Statement::read(&statement().sign(&THEIRS), &keys).is_some());
    }

    #[test]
    fn refuses_a_statement_that_was_changed() {
        let (keys, signed) = (public_key(&OURS), statement().sign(&OURS));
        for (from, to) in [("0.2.0", "0.3.0"), ("macos", "other"), ("ab12", "ab13"), ("release 1", "release 2")] {
            assert_eq!(Statement::read(&signed.replace(from, to), &keys), None, "{from}");
        }
        assert_eq!(Statement::read(&format!("{signed}more\n"), &keys), None);
        assert_eq!(Statement::read(&format!("more\n{signed}"), &keys), None);
        assert_eq!(Statement::read(signed.trim_end(), &keys), None);
        for cut in 0..signed.len() {
            assert_eq!(Statement::read(&signed[..cut], &keys), None, "cut at {cut}");
        }
    }

    #[test]
    fn reads_hexadecimal_of_the_right_length_only() {
        assert_eq!(from_hex::<2>("0aFF"), Some([10, 255]));
        assert_eq!(from_hex::<2>("0aF"), None);
        assert_eq!(from_hex::<2>("0aFg"), None);
        assert_eq!(from_hex::<2>("+a+b"), None);
        assert_eq!(from_hex::<2>("éé"), None);
    }
}
