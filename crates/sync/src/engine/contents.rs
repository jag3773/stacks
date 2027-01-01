//! Reads contents back from the bucket: every piece is opened and checked by itself, and the file as a whole again.

use std::collections::HashMap;

use futures::{StreamExt, stream};
use logic::lang::tr;

use super::Engine;
use crate::{
    crypto::seal::{Key, Purpose, sha256},
    error::SyncError,
    model::{Hash, ObjectName, Piece, Version},
};

/// Requests under way at once.
pub(super) const AT_ONCE: usize = 4;
/// Two pieces of an object this close are read in one request: the bytes between cost less than another one.
const GAP: u64 = 256 << 10;
/// The most one request reads.
const SPAN: u64 = 16 << 20;

pub(super) fn object_key(vault: &crate::VaultId, object: &ObjectName) -> String {
    format!("stacks/{vault}/data/{object}")
}

/// Pieces of one object, side by side.
struct Span<'a> {
    object: ObjectName,
    at: u64,
    end: u64,
    pieces: Vec<&'a Piece>,
}

fn spans<'a>(pieces: impl IntoIterator<Item = &'a Piece>) -> Vec<Span<'a>> {
    let mut pieces: Vec<&Piece> = pieces.into_iter().collect();
    pieces.sort_by_key(|p| (p.object, p.at));
    pieces.dedup();
    let mut spans: Vec<Span> = Vec::new();
    for piece in pieces {
        let end = piece.at.saturating_add(u64::from(piece.len));
        match spans.last_mut() {
            Some(s)
                if s.object == piece.object && piece.at <= s.end.saturating_add(GAP) && end - s.at.min(end) <= SPAN =>
            {
                s.end = s.end.max(end);
                s.pieces.push(piece);
            }
            _ => spans.push(Span { object: piece.object, at: piece.at, end, pieces: vec![piece] }),
        }
    }
    spans
}

impl Engine {
    /// The clear bytes of these pieces, or why some could not be asked for.
    pub(super) async fn gather(
        &self,
        pieces: impl IntoIterator<Item = &Piece>,
    ) -> Result<HashMap<Hash, Vec<u8>>, SyncError> {
        let (clear, ended) = self.gather_some(pieces).await;
        ended.map(|()| clear)
    }

    /// The same, with what arrived before a failure. One that is missing, damaged or under an unknown key is not in the answer: the
    /// file that needs it is the only one to suffer.
    pub(super) async fn gather_some(
        &self,
        pieces: impl IntoIterator<Item = &Piece>,
    ) -> (HashMap<Hash, Vec<u8>>, Result<(), SyncError>) {
        let vault = &self.secrets.vault;
        let reads = spans(pieces).into_iter().map(|span| async move {
            let (key, len) = (object_key(vault, &span.object), span.end - span.at);
            self.doors.bucket.read(&key, Some((span.at, len)), len).await.map(|bytes| (span, bytes))
        });
        let mut reads = stream::iter(reads).buffer_unordered(AT_ONCE);
        let (mut keys, mut clear): (HashMap<_, Option<Key>>, _) = (HashMap::new(), HashMap::new());
        while let Some(read) = reads.next().await {
            let (span, bytes) = match self.go_on().and_then(|()| Ok(read?)) {
                Ok((span, Some(bytes))) => (span, bytes),
                Ok((_, None)) => continue,
                Err(e) => return (clear, Err(e)),
            };
            for piece in span.pieces {
                let key = keys.entry(piece.epoch).or_insert_with(|| {
                    self.secrets.key(piece.epoch).map(|secret| Key::derive(secret, vault, Purpose::Piece))
                });
                let start = (piece.at - span.at) as usize;
                let sealed = bytes.get(start..start + piece.len as usize);
                let opened = key.as_ref().zip(sealed).and_then(|(key, sealed)| key.open(&piece.id.0, sealed));
                if let Some(opened) = opened.filter(|bytes| sha256(bytes) == piece.id) {
                    clear.insert(piece.id, opened);
                }
            }
        }
        (clear, Ok(()))
    }

    /// A whole content, for a merge or to show a file this device does not hold. At most `most` bytes.
    pub async fn content(&self, version: &Version, most: u64) -> Result<Vec<u8>, SyncError> {
        if version.size > most {
            return Err(SyncError::Bucket(crate::BucketError::TooLarge));
        }
        let pieces = self.gather(&version.pieces).await?;
        whole(version, &pieces).ok_or_else(damaged)
    }
}

/// The content in one block, if every piece is there and they make what was announced.
pub(super) fn whole(version: &Version, pieces: &HashMap<Hash, Vec<u8>>) -> Option<Vec<u8>> {
    let parts: Option<Vec<&[u8]>> = version.pieces.iter().map(|p| pieces.get(&p.id).map(Vec::as_slice)).collect();
    parts.map(|parts| parts.concat()).filter(|all| sha256(all) == version.hash)
}

pub(super) fn damaged() -> SyncError {
    let text = tr("its content is missing or altered", "son contenu est absent ou altéré");
    SyncError::Damaged(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(object: u8, at: u64, len: u32) -> Piece {
        Piece { id: Hash([at as u8; 32]), object: ObjectName([object; 16]), at, len, epoch: 1 }
    }

    #[test]
    fn neighbours_are_read_together_and_far_ones_apart() {
        let far = GAP + 200;
        let pieces = [piece(1, 100, 50), piece(1, 0, 100), piece(2, 0, 10), piece(1, 150 + far, 10), piece(1, 0, 100)];
        let found: Vec<_> = spans(&pieces).iter().map(|s| (s.object.0[0], s.at, s.end, s.pieces.len())).collect();
        assert_eq!(found, [(1, 0, 150, 2), (1, 150 + far, 160 + far, 1), (2, 0, 10, 1)]);
    }

    /// The numbers come from another device: none may overflow.
    #[test]
    fn absurd_places_are_only_read_in_vain() {
        let pieces = [piece(1, u64::MAX - 1, u32::MAX), piece(1, 0, u32::MAX)];
        assert_eq!(spans(&pieces).len(), 2);
    }
}
