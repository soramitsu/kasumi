//! Stable literal JSON values inside otherwise typed Serde contracts.
use serde::{
    Serialize, Serializer,
    ser::{Error, SerializeMap, SerializeSeq},
};
use serde_json::Value;
use std::io;

/// Count the exact JSON encoding without buffering it. A caller can consume
/// the same bytes as they are counted. Stop before accepting an oversized write.
pub(crate) fn measure(
    value: &(impl Serialize + ?Sized),
    limit: u64,
    consume: impl FnMut(&[u8]),
) -> serde_json::Result<u64> {
    struct Counter<F> {
        bytes: u64,
        limit: u64,
        consume: F,
    }
    impl<F: FnMut(&[u8])> io::Write for Counter<F> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.bytes = self
                .bytes
                .checked_add(bytes.len() as u64)
                .filter(|&total| total <= self.limit)
                .ok_or_else(|| io::Error::other("document byte length overflow"))?;
            (self.consume)(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut counter = Counter {
        bytes: 0,
        limit,
        consume,
    };
    serde_json::to_writer(&mut counter, value)?;
    Ok(counter.bytes)
}

/// Byte length of the ordinary JSON encoding, without allocating the payload.
pub(crate) fn encoded_len(value: &(impl Serialize + ?Sized)) -> serde_json::Result<usize> {
    measure(value, usize::MAX as u64, |_| {}).map(|bytes| bytes as usize)
}

/// Hash the exact writer output, preserving the type's field order.
pub(crate) fn digest_and_len(value: &impl Serialize) -> serde_json::Result<(String, usize)> {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    let bytes = measure(value, usize::MAX as u64, |part| digest.update(part))?;
    Ok((format!("{:x}", digest.finalize()), bytes as usize))
}

pub(crate) fn sha256(value: &impl Serialize, failure: &str) -> crate::Result<String> {
    digest_and_len(value)
        .map(|(digest, _)| digest)
        .map_err(|_| crate::invalid(failure))
}

/// Borrowed JSON serialization with recursively sorted object keys.
///
/// Keys use Rust string ordering, matching serde_json's default BTreeMap order.
/// Arrays retain their order; strings and arbitrary-precision numbers retain
/// their exact values. Literal objects, including Serde's private marker keys,
/// remain maps. Only an actual `Value::Number` uses Number's serializer.
///
/// Use with a JSON writer or `staged_digest`. This does not make generic
/// `to_value`/`from_value` bridges safe literal JSON decoders. It neither clones
/// the payload nor constructs an encoded payload buffer. Unsorted objects use
/// temporary borrowed-entry metadata; already sorted objects stream directly.
#[derive(Clone, Copy)]
pub struct CanonicalJsonValue<'a>(pub &'a Value);

impl Serialize for CanonicalJsonValue<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            Value::Null => serializer.serialize_unit(),
            Value::Bool(value) => serializer.serialize_bool(*value),
            Value::Number(value) => value.serialize(serializer),
            Value::String(value) => serializer.serialize_str(value),
            Value::Array(values) => {
                let mut sequence = serializer.serialize_seq(Some(values.len()))?;
                for value in values {
                    sequence.serialize_element(&Self(value))?;
                }
                sequence.end()
            }
            Value::Object(values) => {
                let mut map = serializer.serialize_map(Some(values.len()))?;
                if values.keys().is_sorted() {
                    for (key, value) in values {
                        map.serialize_entry(key, &Self(value))?;
                    }
                } else {
                    let mut entries = Vec::new();
                    entries
                        .try_reserve_exact(values.len())
                        .map_err(|_| S::Error::custom("canonical object metadata exhausted"))?;
                    if entries.capacity() != values.len() {
                        return Err(S::Error::custom("canonical object metadata exhausted"));
                    }
                    entries.extend(values.iter());
                    entries.sort_unstable_by_key(|(left, _)| *left);
                    for (key, value) in entries {
                        map.serialize_entry(key, &Self(value))?;
                    }
                }
                map.end()
            }
        }
    }
}

pub(crate) fn serialize<S: Serializer>(value: &Value, serializer: S) -> Result<S::Ok, S::Error> {
    CanonicalJsonValue(value).serialize(serializer)
}
