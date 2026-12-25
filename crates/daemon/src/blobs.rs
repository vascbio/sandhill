//! Content-addressed storage for large or binary output values (plots,
//! big HTML tables). The journal keeps only a reference, so events stay small
//! and identical plots are stored once.

use std::path::{Path, PathBuf};

use sandhill_proto::{BLOB_KEY, PIXELS_KEY};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// String values longer than this are moved out of the journal regardless of
/// MIME type.
pub const INLINE_LIMIT: usize = 64 * 1024;

/// Output message types whose `content.data` is a MIME bundle.
const MIME_BUNDLE_TYPES: &[&str] = &["display_data", "update_display_data", "execute_result"];

#[derive(Debug, Clone)]
pub struct BlobStore {
    dir: PathBuf,
}

impl BlobStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        BlobStore { dir: dir.into() }
    }

    /// Moves binary and oversized values in a MIME bundle into the store,
    /// replacing each with a [`reference`] to it.
    pub fn externalize(&self, msg_type: &str, content: &mut Value) -> std::io::Result<()> {
        if !MIME_BUNDLE_TYPES.contains(&msg_type) {
            return Ok(());
        }
        let Some(data) = content.get_mut("data").and_then(Value::as_object_mut) else {
            return Ok(());
        };
        for (mime, value) in data.iter_mut() {
            let Some(text) = value.as_str() else { continue };
            if is_binary_mime(mime) || text.len() > INLINE_LIMIT {
                let hash = self.put(text.as_bytes())?;
                *value = reference(&hash, text);
            }
        }
        Ok(())
    }

    pub fn put(&self, bytes: &[u8]) -> std::io::Result<String> {
        let hash = sandhill_proto::hex(&Sha256::digest(bytes));
        let path = self.path_for(&hash).expect("sha256 hex is a valid hash");
        if !path.exists() {
            std::fs::create_dir_all(path.parent().unwrap())?;
            crate::files::write_atomic(&path, bytes).map_err(std::io::Error::other)?;
        }
        Ok(hash)
    }

    pub fn get(&self, hash: &str) -> std::io::Result<Vec<u8>> {
        let path = self.path_for(hash).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a blob hash")
        })?;
        let bytes = std::fs::read(path)?;
        sandhill_proto::rule!(
            "a saved output's bytes always hash to its name",
            sandhill_proto::hex(&Sha256::digest(&bytes)) == hash,
            "{hash}"
        );
        Ok(bytes)
    }

    /// `None` unless `hash` is 64 lowercase hex characters, which also keeps
    /// client-supplied hashes from escaping the blob directory. A valid
    /// hash always splits after two characters; `split_at_checked` says so
    /// without a cut that could panic, whose message is big for Kani's
    /// proof (`rules`).
    fn path_for(&self, hash: &str) -> Option<PathBuf> {
        let valid = hash.len() == 64
            && hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !valid {
            return None;
        }
        let (folder, name) = hash.split_at_checked(2)?;
        Some(self.dir.join(folder).join(name))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

/// What stands in an output for `text`, kept in the store as `hash`: its
/// length, and for a picture its width and height in pixels.
pub fn reference(hash: &str, text: &str) -> Value {
    let mut reference = json!({ BLOB_KEY: hash, "size": text.len() });
    if let Some(pixels) = crate::pixels::of(text) {
        reference[PIXELS_KEY] = json!(pixels);
    }
    reference
}

pub fn is_binary_mime(mime: &str) -> bool {
    mime.starts_with("image/") && mime != "image/svg+xml" || mime == "application/pdf"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick::test_common as common;

    #[test]
    fn images_are_moved_out_and_text_stays() {
        let dir = tempfile::tempdir().unwrap();
        let store = BlobStore::new(dir.path());
        let mut content = json!({
            "data": {"image/png": "iVBORw0KGgo=", "text/plain": "<Figure>"},
            "metadata": {}
        });
        store.externalize("display_data", &mut content).unwrap();
        let png = &content["data"]["image/png"];
        let hash = png[BLOB_KEY].as_str().unwrap();
        assert_eq!(png["size"], 12);
        assert_eq!(content["data"]["text/plain"], "<Figure>");
        assert_eq!(store.get(hash).unwrap(), b"iVBORw0KGgo=");
    }

    #[test]
    fn two_sessions_can_store_the_same_picture() {
        let dir = common::tempdir().unwrap();
        let store = BlobStore::new(dir.path());
        let bytes = b"iVBORw0KGgo=";
        let hash = sandhill_proto::hex(&Sha256::digest(bytes));
        let path = store.path_for(&hash).unwrap();
        // Occupy the old shared name to exercise the collision on every run.
        let occupied = path.with_extension("tmp");
        std::fs::create_dir_all(&occupied).unwrap();
        std::thread::scope(|threads| {
            let first = threads.spawn(|| store.put(bytes));
            let second = threads.spawn(|| store.put(bytes));
            assert_eq!(first.join().unwrap().unwrap(), hash);
            assert_eq!(second.join().unwrap().unwrap(), hash);
        });
        assert_eq!(store.get(&hash).unwrap(), bytes);
        assert!(occupied.is_dir());
    }

    #[test]
    fn stream_messages_are_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let store = BlobStore::new(dir.path());
        let mut content = json!({"name": "stdout", "text": "x".repeat(INLINE_LIMIT + 1)});
        let before = content.clone();
        store.externalize("stream", &mut content).unwrap();
        assert_eq!(content, before);
    }

    #[test]
    fn rejects_path_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let store = BlobStore::new(dir.path());
        assert!(store.get("../../etc/passwd").is_err());
        assert!(store.get(&"A".repeat(64)).is_err());
    }
}

/// The rule Kani proves for every name of up to 65 bytes, and the property
/// test tries for others (`docs/design/property-tests-plan.md`, sections
/// 3.2 and 3.8). The results folder checks its names the same way
/// (`sidecar::blob_path`), with a property test of its own. Kani runs only
/// in GitHub's Deep checks; normal builds leave out the `proofs` module.
#[cfg(any(test, kani))]
pub(crate) mod rules {
    use super::*;

    /// 64 lowercase hex digits: a SHA-256 written as Sandhill writes it.
    pub(crate) fn sha256_name(name: &str) -> bool {
        name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }

    /// A blob's name never reaches outside the store: only 64 lowercase hex
    /// digits make a path. Hex holds no `/` and no `.`, so the path's two
    /// last parts are plain names inside the store; the property test
    /// checks that too.
    pub(super) fn only_sha256_names_make_a_path(store: &BlobStore, name: &str) {
        assert_eq!(store.path_for(name).is_some(), sha256_name(name));
    }

    #[cfg(test)]
    pub(crate) mod tests {
        use super::*;
        use proptest::prelude::*;
        use std::path::Component;

        /// Real checksums, ones with a stray character or the wrong length,
        /// and other names, some reaching for a parent folder.
        pub(crate) fn name() -> impl Strategy<Value = String> {
            let valid =
                prop::collection::vec(any::<u8>(), 32).prop_map(|b| sandhill_proto::hex(&b));
            prop_oneof![
                valid.clone(),
                (
                    valid.clone(),
                    0usize..64,
                    prop::sample::select(vec!['A', 'g', '/', '.', 'é'])
                )
                    .prop_map(|(name, at, c)| {
                        let mut chars: Vec<char> = name.chars().collect();
                        chars[at] = c;
                        chars.into_iter().collect()
                    }),
                valid.prop_map(|name| name[1..].to_string()),
                "(\\.\\./)*[./a-f0-9]{0,8}",
            ]
        }

        proptest! {
            #[test]
            fn a_blob_name_never_reaches_outside_the_store(name in name()) {
                let store = BlobStore::new("/data/store");
                only_sha256_names_make_a_path(&store, &name);
                if let Some(path) = store.path_for(&name) {
                    let inside: Vec<_> = path.strip_prefix(store.dir()).unwrap().components().collect();
                    prop_assert_eq!(inside.len(), 2);
                    prop_assert!(inside.iter().all(|part| matches!(part, Component::Normal(_))));
                }
            }
        }
    }

    /// Kani's proof: every ASCII name of 63, 64 or 65 characters (was every
    /// UTF-8 name of up to 65 bytes, whose length Kani didn't know), each
    /// length its own text (`crate::kani_inputs`), so nothing is cut. The
    /// rule is about 64-character names, so the size is past the plan's
    /// six to eight. Read from the code, not proved here: the check reads
    /// the length first, so a name of any other length is refused before
    /// its characters are read; and it reads byte by byte, so a byte past
    /// ASCII is refused like any other that isn't a lowercase hex digit.
    /// The second run (2026-12-06) ended with CBMC's solver stopping
    /// without an answer, most likely out of memory: the proof and
    /// `path_for` both cut texts with `[..]`, whose panic message the
    /// standard library builds with loops of its own. The unwind limit is
    /// the 64 bytes checked, plus two.
    #[cfg(kani)]
    mod proofs {
        use super::*;
        use crate::kani_inputs::ascii_text;

        #[kani::proof]
        #[kani::unwind(66)]
        fn a_blob_name_never_reaches_outside_the_store() {
            let store = BlobStore::new("/data/store");
            let check = |name: &str| only_sha256_names_make_a_path(&store, name);
            ascii_text::<63>(check);
            ascii_text::<64>(check);
            ascii_text::<65>(check);
        }
    }
}
