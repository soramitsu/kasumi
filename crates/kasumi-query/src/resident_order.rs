//! An indexed scalar has one posting per distinct value, including Missing
//! and Null. Those postings partition the resident IDs. Reversing only the
//! dictionary preserves ascending ID ties in both directions.
use crate::structured::{FieldIndex, Posting};
use crate::{
    OrderedRow, QueryCancellation, QueryMemory, QueryWorkspace, Scalar, allocation, workspace,
};
use kasumi_types::{Direction, ErrorCode, Result};

/// The caller has validated a scalar sort and admitted one tree iterator.
/// Decline without retaining scratch if the partition is incomplete or the
/// extra iterator for a multi-ID posting would exceed the workspace.
pub(super) fn rows<'a, W: QueryWorkspace>(
    field: &'a FieldIndex,
    direction: Direction,
    count: usize,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<Option<(Vec<OrderedRow<'a>>, u64)>> {
    let missing = field.entries.get(&Scalar::Missing).map_or(0, Posting::len);
    if field.present.len().checked_add(missing) != Some(count) {
        return Ok(None);
    }
    memory.scope(|memory| {
        let bytes = allocation::vec_bytes::<OrderedRow<'_>>(count)?;
        memory.reserve(bytes)?;
        let mut ordered = Vec::with_capacity(count);
        let mut nested = false;
        let mut postings = field.entries.values();
        while let Some(posting) = match direction {
            Direction::Asc => postings.next(),
            Direction::Desc => postings.next_back(),
        } {
            cancellation.check()?;
            if posting.len() > count - ordered.len() {
                return Ok((None, 0));
            }
            if !nested && matches!(posting, Posting::Many(_)) {
                if let Err(error) = memory.reserve(workspace::imbl_iterator_bytes()?) {
                    if error.code == ErrorCode::ResourceExhausted {
                        return Ok((None, 0));
                    }
                    return Err(error);
                }
                nested = true;
            }
            for id in posting {
                cancellation.check()?;
                ordered.push(OrderedRow {
                    id,
                    score: None,
                    keys: Box::default(),
                    position: 0, // No copies to look up.
                });
            }
        }
        if ordered.len() != count {
            return Ok((None, 0));
        }
        Ok((Some((ordered, bytes)), bytes))
    })
}

#[cfg(test)]
mod tests;
