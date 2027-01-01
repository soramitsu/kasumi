//! An indexed scalar has one posting per distinct value, including Missing
//! and Null. Those postings partition the resident IDs. Reversing only the
//! dictionary preserves ascending ID ties in both directions.
use crate::structured::{IdSet, Posting, Structured};
use crate::{
    OrderedRow, QueryCancellation, QueryMemory, QueryWorkspace, Scalar, allocation, workspace,
};
use kasumi_types::{Direction, ErrorCode, Result, Sort};

/// Posting IDs visited at most for each candidate, as for broad grouped
/// counts. More selective queries sort just their own document keys.
const MAX_VISITS: usize = 8;

/// Walk one index in result order, keeping the candidates. The caller has
/// validated a scalar sort and admitted one tree iterator. Decline without
/// retaining scratch if the walk is too broad, the partition is incomplete
/// or the extra iterator for a multi-ID posting would exceed the workspace.
pub(super) fn rows<'a, W: QueryWorkspace>(
    structured: &'a Structured,
    sort: &Sort,
    candidates: &IdSet,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<Option<(Vec<OrderedRow<'a>>, u64)>> {
    // Paired tests and benchmarks force the document plan.
    #[cfg(test)]
    if crate::group_counts::FORCE.get().is_some() {
        return Ok(None);
    }
    let (count, resident) = (candidates.len(), structured.ids.len());
    if count == 0 || count > resident || resident > count.saturating_mul(MAX_VISITS) {
        return Ok(None);
    }
    let Some(field) = structured.fields.get(&sort.field) else {
        return Ok(None);
    };
    let missing = field.entries.get(&Scalar::Missing).map_or(0, Posting::len);
    if field.present.len().checked_add(missing) != Some(resident) {
        return Ok(None);
    }
    let whole = candidates.ptr_eq(&structured.ids);
    memory.scope(|memory| {
        let bytes = allocation::vec_bytes::<OrderedRow<'_>>(count)?;
        memory.reserve(bytes)?;
        let mut ordered = Vec::with_capacity(count);
        let mut nested = false;
        let mut postings = field.entries.values();
        while let Some(posting) = match sort.direction {
            Direction::Asc => postings.next(),
            Direction::Desc => postings.next_back(),
        } {
            cancellation.check()?;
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
                if !whole && !candidates.contains(id) {
                    continue;
                }
                if ordered.len() == count {
                    return Ok((None, 0));
                }
                ordered.push(OrderedRow {
                    id,
                    score: None,
                    keys: Box::default(),
                    position: 0, // No copies to look up.
                });
            }
        }
        // A candidate the index does not hold leaves the order to documents.
        if ordered.len() != count {
            return Ok((None, 0));
        }
        Ok((Some((ordered, bytes)), bytes))
    })
}

#[cfg(test)]
mod tests;
