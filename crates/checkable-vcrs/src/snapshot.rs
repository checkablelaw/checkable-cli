//! The snapshot of core 5.4: the Merkle Tree of RFC 9162, section 2.1, over one line per record, and the manifest that
//! binds the export's context to its root.

use checkable_seal::{Fingerprint, Refused, Value, canonical};
use std::collections::BTreeMap;
use std::fmt::Write;

/// A record's line with its inclusion proof of RFC 9162, section 2.1.3.1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proof {
    pub line: String,
    pub index: usize,
    pub size: usize,
    pub proof: Vec<String>,
    pub root: String,
}

/// `{id} {fingerprint}` per record, ordered by identifier in byte order.
#[must_use]
pub fn lines(fingerprints: &BTreeMap<String, String>) -> Vec<String> {
    fingerprints.iter().map(|(id, f)| format!("{id} {f}")).collect()
}

/// The Merkle Tree Hash of RFC 9162, section 2.1.1, over the lines.
#[must_use]
pub fn root(fingerprints: &BTreeMap<String, String>) -> String {
    let leaves = leaves(fingerprints);
    written(&tree(&leaves, 0, leaves.len()))
}

/// The record's line and its inclusion proof, `None` where the register holds no record `id`.
#[must_use]
pub fn proof(fingerprints: &BTreeMap<String, String>, id: &str) -> Option<Proof> {
    let index = fingerprints.keys().position(|k| k == id)?;
    let leaves = leaves(fingerprints);
    Some(Proof {
        line: format!("{id} {}", fingerprints[id]),
        index,
        size: leaves.len(),
        proof: path(&leaves, index, 0, leaves.len()).iter().map(written).collect(),
        root: written(&tree(&leaves, 0, leaves.len())),
    })
}

/// Whether the line is in the snapshot under `root`, checked from its index, the number of lines and its proof alone,
/// as RFC 9162, section 2.1.3.2 sets out.
#[must_use]
pub fn includes(root: &str, line: &str, index: i64, size: i64, proof: &[Value]) -> bool {
    if index < 0 || index >= size {
        return false;
    }
    let mut hash = leaf(line);
    let mut fn_ = index;
    let mut sn = size - 1;
    for node in proof {
        let Some(node) = node.as_str().filter(|_| sn != 0).and_then(written_hash) else {
            return false;
        };
        if fn_ % 2 == 1 || fn_ == sn {
            hash = join(&node, &hash);
            while fn_ % 2 == 0 && fn_ != 0 {
                fn_ >>= 1;
                sn >>= 1;
            }
        } else {
            hash = join(&hash, &node);
        }
        fn_ >>= 1;
        sn >>= 1;
    }
    sn == 0 && written(&hash) == root
}

/// The manifest of core 5.4: the export without its anchor, its records replaced by their number and the snapshot root.
#[must_use]
pub fn manifest(export: &Value, root: &str) -> Value {
    let mut manifest = export.clone();
    manifest.remove("anchor");
    let count = export
        .get("records")
        .and_then(Value::as_array)
        .map_or(0, <[Value]>::len);
    manifest.set(
        "records",
        Value::Object(vec![
            ("count".into(), Value::Number(count.into())),
            ("root".into(), Value::str(root)),
        ]),
    );
    manifest
}

/// # Errors
///
/// What [`checkable_seal::canonical`] refuses.
pub fn manifest_fingerprint(manifest: &Value) -> Result<Fingerprint, Refused> {
    Ok(Fingerprint::of(canonical(manifest)?.as_bytes()))
}

type Hash = [u8; 32];

fn leaves(fingerprints: &BTreeMap<String, String>) -> Vec<Hash> {
    lines(fingerprints).iter().map(|l| leaf(l)).collect()
}

fn tree(leaves: &[Hash], from: usize, to: usize) -> Hash {
    match to - from {
        0 => *Fingerprint::of(b"").bytes(),
        1 => leaves[from],
        n => {
            let split = from + split(n);
            join(&tree(leaves, from, split), &tree(leaves, split, to))
        }
    }
}

fn path(leaves: &[Hash], m: usize, from: usize, to: usize) -> Vec<Hash> {
    if to - from == 1 {
        return Vec::new();
    }
    let k = split(to - from);
    if m < k {
        let mut nodes = path(leaves, m, from, from + k);
        nodes.push(tree(leaves, from + k, to));
        nodes
    } else {
        let mut nodes = path(leaves, m - k, from + k, to);
        nodes.push(tree(leaves, from, from + k));
        nodes
    }
}

/// The largest power of two smaller than `n`, for `n` above 1.
fn split(n: usize) -> usize {
    let mut k = 1;
    while k * 2 < n {
        k *= 2;
    }
    k
}

fn leaf(line: &str) -> Hash {
    let mut bytes = vec![0u8];
    bytes.extend_from_slice(line.as_bytes());
    *Fingerprint::of(&bytes).bytes()
}

fn join(left: &Hash, right: &Hash) -> Hash {
    let mut bytes = vec![1u8];
    bytes.extend_from_slice(left);
    bytes.extend_from_slice(right);
    *Fingerprint::of(&bytes).bytes()
}

fn written(hash: &Hash) -> String {
    hash.iter().fold(String::from("sha256:"), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// A node as `sha256:` and 64 lowercase hex characters, the only spelling PHP's `includes` takes.
fn written_hash(node: &str) -> Option<Hash> {
    let hex = node.strip_prefix("sha256:")?;
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return None;
    }
    Fingerprint::read(hex).ok().map(|f| *f.bytes())
}
