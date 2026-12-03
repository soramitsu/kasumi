"""Check construction, root selection and the owner operations of the resident compound index."""

from publication import at, sequence
from rust_source import Cursor, body, read, reviewed_body, tokens, write_or_check
from unique_index import exact


def generate():
    src = read('crates/kasumi-query/src/structured.rs')
    index = body(src, 'impl UniqueIndex')
    exact(src, 'fn record_value', '''
        match record {
            Record::Live(document) => document.body.pointer(path),
            Record::Archived(document) => document.indexed_fields.get(path),
        }
    ''')
    exact(src, 'fn unique_tuple', '''
        let key = fields.iter().map(|field| scalar(record_value(record, &field.path), Some(field.kind)))
            .collect::<Result<Vec<_>>>()?;
        Ok((!key.contains(&Scalar::Missing)).then_some(key))
    ''')
    scalar = read('crates/kasumi-query/src/scalar.rs')
    at(body(scalar, 'fn scalar'), '''
        let Some(value) = value else { return Ok(Scalar::Missing); };
        if value.is_null() { return Ok(Scalar::Null); }
    ''')
    exact(index, 'fn same_fields', '''
        self.fields.iter().all(|field| record_value(old, &field.path) == record_value(new, &field.path))
    ''')
    exact(index, 'fn key', 'unique_tuple(&self.fields, record)')
    route = Cursor(body(index, 'fn owned_entries'))
    route.expect('if self.fields.len() > 1 && crate::ordered_tuple::encode(key).')
    select = {'is_none': '!fits', 'is_some': 'fits'}[route.word()]
    route.expect('() { &mut self.overflow } else { self.entries.as_mut().expect("private unique tuple tree") }')
    route.done()
    # OrdMap::get_key_value supplies a stored key equal to its query. The two
    # forms of IndexString compare by their str content, including in tuple Ord.
    exact(index, 'fn share_components', '''
        for (part, field) in key.iter_mut().zip(&self.fields) {
            if let Scalar::String(_) = part
                && let Some((stored @ Scalar::String(IndexString::Shared(_)), _)) =
                    fields[&field.path].entries.get_key_value(part)
            { *part = stored.clone(); }
        }
    ''')
    exact(body(scalar, 'impl PartialEq for IndexString'), 'fn eq', '**self == **other')
    exact(body(scalar, 'impl Ord for IndexString'), 'fn cmp', '(**self).cmp(other)')
    exact(index, 'fn insert_tuple', '''
        if let Some(mut key) = self.key(record)? {
            if self.fields.len() > 1 { self.share_components(&mut key, fields); }
            if self.owned_entries(&key).insert(key, owner()).is_some() { return Err(unique_conflict(name)); }
        }
        Ok(())
    ''')
    # The existing unique_index check covers the complete ordinary fallback,
    # Finalize, repeated visits, gate priority and the BTree change journal.
    delta = body(src, 'fn unique_delta')
    reviewed_body(src, 'fn unique_delta', 'd6091e9e4d84641bc3f95b6ebcc0e1c1195ca35ef6c46020fbfb7beaec333fe7')
    sequence(delta,
             'changes.visit_changes(|delta| { if let Some(old) = delta.old',
             'if let Some(mut key) = index.key(old)?',
             'let unchanged = delta.new.is_some_and(|new| index.same_fields(old, new));',
             'if index.entries.is_some() { let entries = index.owned_entries(&key); '
             'if entries.get(&key).is_none_or(|owner| owner.as_ref() != delta.id) '
             '{ return Err(old_owner_mismatch()); } if !unchanged { entries.remove(&key); }',
             'Ok(()) })?; changes.visit_changes(|delta| { if let Some(new) = delta.new',
             'if delta.old.is_some_and(|old| index.same_fields(old, new)) { continue; }',
             'if index.entries.is_some() { index.insert_tuple(name, || Arc::clone(&owner), new, &self.fields)?; }')

    # The short-key test uses parts(key,false). Reserve the tag, escape zero
    # bytes and terminate variable-width fields before moving to the next.
    ordered = read('crates/kasumi-query/src/ordered_tuple.rs')
    declaration = 'pub const MAX_ORDERED_TUPLE_BYTES: usize ='
    limit = ordered[at(ordered, declaration) + len(tokens(declaration))]
    if not limit.isdigit():
        raise ValueError('expected a literal ordered tuple limit')
    exact(ordered, 'fn encode', 'let (result, complete) = parts(key, false); complete.then_some(result)')
    exact(ordered, 'fn parts', """
        let mut result = Vec::new();
        for scalar in key {
            let value = if *scalar == Scalar::UpperBound {
              FieldValue { tag: 6, bytes: std::borrow::Cow::Borrowed(&[]), }
            } else { FieldValue::from_scalar(scalar) };
            if (!keep_prefix && value.bytes.len() > MAX_ORDERED_TUPLE_BYTES - result.len())
                || !part(&mut result, value) { return (result, false); }
        }
        (result,true)
    """)
    exact(ordered, 'fn part', """
        let mut push = |byte| {
            if out.len() == MAX_ORDERED_TUPLE_BYTES { return false; }
            out.push(byte); true
        };
        if !push(value.tag) { return false; }
        if matches!(value.tag,4 | 5) {
          for &byte in value.bytes.as_ref() {
            if !push(byte) || (byte == 0 && !push(255)) { return false; }
          }
          if !push(0) || !push(1) { return false; }
        }
        true
    """)
    value = body(read('crates/kasumi-query/src/field_postings.rs'), "impl<'a> FieldValue<'a>")
    exact(value, 'fn from_scalar', """
        match value { Scalar::Missing => Self::empty(0), Scalar::Null => Self::empty(1),
          Scalar::Boolean(b) => Self::empty(2 + u8::from(*b)), Scalar::Number(n) => Self::number(n),
          Scalar::String(s) => Self::string(s),
          Scalar::UpperBound => unreachable!("range sentinel cannot be inserted into a posting"), }
    """)
    exact(value, 'fn empty', 'Self { tag, bytes: Cow::Borrowed(&[]), }')
    exact(value, 'fn string', 'Self { tag: 5, bytes: Cow::Borrowed(value.as_bytes()), }')
    at(body(value, 'fn number'), 'Self { tag: 4, bytes: Cow::Owned(bytes), }')

    return f'''-- Generated by scripts/compound_unique.py from the compound root selector.
namespace Kasumi.CompoundUnique.Source

def limit : Nat := {limit}

def overflow (fits : Bool) : Bool := {select}

end Kasumi.CompoundUnique.Source
'''


if __name__ == '__main__':
    write_or_check('CompoundUniqueSource', generate())
