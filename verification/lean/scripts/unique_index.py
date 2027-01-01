"""Check ordinary mutation fallback and the resident one-field uniqueness passes."""

from publication import at, ordered_stages, sequence
from rust_source import Cursor, body, read, reviewed_body, write_or_check
from staged_api import checked as checked_stage


def exact(source, declaration, expected):
    cursor = Cursor(body(source, declaration))
    cursor.expect(expected)
    cursor.done()


def fenced(source, declaration, digest, *steps):
    reviewed_body(source, declaration, digest)
    sequence(body(source, declaration), *steps)


def generate():
    engine = 'crates/kasumi-engine/src/'
    query = 'crates/kasumi-query/src/'
    structured = read(query + 'structured.rs')
    adapter = read(engine + 'index_source.rs')

    # The durable ordered-tree proof can terminate the ordinary write before
    # the resident validator. The projection begins only on the fallback.
    at(read(engine + 'application_structured.rs'),
       '#[path = "application_unique.rs"] pub(crate) mod unique;')
    fenced(read(engine + 'mutation_apply.rs'), 'fn prepare_mutation_ordered',
           'a372a4c1b31f4872fd1abae4770241cf8f59624530d292f4ac66a32396e59af7',
           'let (key, digest, batch_bytes, lookup) =',
           'let lookup = previous.receipts.lookup(&key)?;',
           'let absent = match lookup', 'Lookup::Found(row) =>',
           'if row.receipt.request_digest == digest',
           'let permit = match Permit::prepare(&reserved, command, batch, applied, key, digest)',
           'apply.begin_mutation_change_tree(batch)?;',
           'let changed = batch_changes(batch);',
           'let receipt = apply_batch(',
           'crate::application_structured::unique::validate_ordinary(previous, &next, &changed, '
           'self.application_sources.get(), apply.prior_group_claims(),)?;',
           'crate::change_feed_state::append(state, &mut next, &changed)?;',
           'Err(ReadFailure::Source(error)) => return Err(error.0),',
           'Err(ReadFailure::Query(error)) if error.code == ErrorCode::Corruption => '
           '{ return Err(error.into()); }',
           'Err(ReadFailure::Query(error)) => Err(error),')
    fenced(read(engine + 'application_unique.rs'), 'fn validate_ordinary',
           '2a6e475fefb78514c0fc1484ac9f35b105efc4d5a9725394cc317b678b25bd03',
           'let old = &previous.state; let resolver = previous.document_resolver();',
           'if any_unique && changed.values().map(|ids| ids.len()).sum::<usize>() <= DOCUMENTS',
           'Some(Decision::Accepted) => return Ok(()),',
           'Some(Decision::Conflict(name)) => { return Err(kasumi_query::unique_conflict(&name).into()); }',
           'Some(Decision::Inconclusive) | None => {}',
           'index_source::validate_changes_with_resolvers(&previous.indexes, old, candidate, '
           'changed, resolver, resolver,)')
    stage = checked_stage("kasumi-engine/src/staging", "pub(super) fn apply(")
    begin = at(stage, 'Operation::FinalizeStaged(reference) => { let stage = lookup(state,')
    finish = at(stage[begin:], 'Operation::StopStaged(request) =>')
    sequence(stage[begin:begin + finish], 'let receipt = apply_mutations(',
             'crate::index_source::validate_changes_with_resolvers(indexes, state, &staged, &changes(&stage), resolver, resolver,)?;',
             'if outcome.is_err() { staged = state.clone(); }', 'terminal(&mut completed, outcome.clone());')
    fenced(adapter, 'fn validate_changes_with_resolvers',
           'c029d04f629dbd0f4adc9cd4752e0aa2c760784ac3ab2a8bc9c6c60963dac250',
           'check_scope(old, new)?;',
           'for (name, ids) in changed { changes_for(indexes, old, new, name, ids, old_resolver, new_resolver)?; }',
           'indexes.validate_unique_changes(changed.iter().map(|(name, ids)| { '
           'changes_for(indexes, old, new, name, ids, old_resolver, new_resolver)')
    fenced(adapter, 'fn changes_for',
           '0abc22e329a056fe13859f8526abfdab6cbc0468d6b87b2484615800988a980a',
           'let previous = old.collections.get(name)', 'let next = new.collections.get(name)',
           'if previous.definition != next.definition',
           'old: StateCollection::with_resolver(old, name, previous, old_resolver),',
           'new: StateCollection::with_resolver(new, name, next, new_resolver), indexes, ids,')
    fenced(body(adapter, "impl DocumentChanges for StateChanges<'_>"), 'fn visit_changes',
           '007abc068ad7a17d6afca9ed4ede5583d89b4ecd76039bb34ef7da92b95920f3',
           'for id in self.ids', 'let old = record(', 'let new = record(',
           'lend(DocumentDelta { id, old: old.as_ref().map(RecordLoan::as_record), '
           'new: new.as_ref().map(RecordLoan::as_record), })?;')
    fenced(read(query + 'lib.rs'), 'fn validate_unique_changes',
           '50db75a7b2f86924645846fdbbf0e326aa1382d614de35c1e5adeca7ae2974ea',
           'if self.seek_projection.is_some()', 'for source in sources',
           'let source = index_input::CheckedChanges::new(&source)?;',
           'self.delta_indexes(&source)?.structured.validate_unique_changes(&source)?;')
    checked = body(read(query + 'index_input.rs'),
                   "impl<D: DocumentChanges + ?Sized> DocumentChanges for CheckedChanges<'_, D>")
    fenced(checked, 'fn visit_changes',
           '0c70ef819f9b8a687f125ae21141e0ff6d4588808b08e4d4db7f88fe08f83971',
           'let mut order = Order::new();', 'self.source.visit_changes(|delta|',
           'order.row(delta.id, delta.old)?;', 'check_record(delta.id, new)?;',
           'proof.row(&(delta.id, record_header(delta.old), record_header(delta.new)))?;',
           'lend(delta)', 'proof.finish(&self.proof)?;')
    exact(structured, 'fn validate_unique_changes', '''
        self.unique_delta(changes, |id, _| {
            self.ids.get(id).cloned().unwrap_or_else(|| Arc::from(id))
        }).map(|_| ())
    ''')

    # Scalar parsing is supplied as an input to the projection. Missing fields
    # produce no key, while a present null has its own scalar key.
    fenced(structured, 'fn empty_unique',
           '8c6bad20e66182dd687937c48471da70ecb49fbd36f690a04a4c2f19de53e42a',
           '.filter(|index| index.unique)', 'fields: index.fields.clone(),',
           'entries: (index.fields.len() != 1).then(OrdMap::new),')
    index = body(structured, 'impl UniqueIndex')
    exact(index, 'fn key', 'unique_tuple(&self.fields, record)')
    exact(index, 'fn same_fields', '''
        self.fields.iter().all(|field| record_value(old, &field.path) == record_value(new, &field.path))
    ''')
    exact(structured, 'fn record_value', '''
        match record { Record::Live(document) => document.body.pointer(path),
                       Record::Archived(document) => document.indexed_fields.get(path), }
    ''')
    exact(structured, 'fn unique_tuple', '''
        let key = fields.iter().map(|field| scalar(record_value(record, &field.path), Some(field.kind)))
                        .collect::<Result<Vec<_>>>()?;
        Ok((!key.contains(&Scalar::Missing)).then_some(key))
    ''')
    at(body(read(query + 'scalar.rs'), 'fn scalar'), '''
        let Some(value) = value else { return Ok(Scalar::Missing); };
        if value.is_null() { return Ok(Scalar::Null); }
    ''')

    posting = body(structured, 'impl Posting')
    exact(posting, 'fn len',
          'match self { Self::One(_) => 1, Self::Many(ids) => ids.len(), }')
    exact(posting, 'fn contains', '''
        match self { Self::One(owner) => owner.as_ref() == id, Self::Many(ids) => ids.contains(id), }
    ''')
    fenced(structured, 'fn unique_delta',
           'd6091e9e4d84641bc3f95b6ebcc0e1c1195ca35ef6c46020fbfb7beaec333fe7',
           'let mut unique = self.unique.clone(); if unique.is_empty() { return Ok(unique); }',
           '.filter(|(_, index)| index.entries.is_none())',
           'self.fields[&index.fields[0].path].entries.clone(),',
           'changes.visit_changes(|delta| { if let Some(old) = delta.old',
           'if let Some(mut key) = index.key(old)?',
           'let unchanged = delta.new.is_some_and(|new| index.same_fields(old, new));',
           'if index.entries.is_some() { let entries = index.owned_entries(&key);',
           '} else { let scalar = key.pop().expect("one-field unique key"); '
           'let entries = singles.get_mut(name).expect("shared unique posting"); '
           'let ids = entries.get(&scalar).ok_or_else(old_owner_mismatch)?; '
           'if ids.len() != 1 || !ids.contains(delta.id) { return Err(old_owner_mismatch()); } '
           'if !unchanged { entries.remove(&scalar); }',
           'Ok(()) })?; changes.visit_changes(|delta| { if let Some(new) = delta.new',
           'if delta.old.is_some_and(|old| index.same_fields(old, new)) { continue; }',
           'if index.entries.is_some() { index.insert_tuple(name, || Arc::clone(&owner), new, &self.fields)?; } '
           'else if let Some(mut key) = index.key(new)? { '
           'let entries = singles.get_mut(name).expect("shared unique posting"); '
           'let scalar = key.pop().expect("one-field unique key"); '
           'if entries.contains_key(&scalar) { return Err(unique_conflict(name)); } '
           'entries.insert(scalar, Posting::Many(IdSet::new()));',
           'Ok(()) })?; Ok(unique)')
    # Extract the stage order from the visit positions. Error constructors and
    # the vacancy guard are read from the same bodies checked above.
    delta = body(structured, 'fn unique_delta')
    stages = ordered_stages(delta, [
        ('changes.visit_changes(|delta| { if let Some(old) = delta.old', 'release'),
        ('changes.visit_changes(|delta| { if let Some(new) = delta.new', 'claim'),
    ])
    phases = ', '.join('.' + stage for stage in stages)
    guard = Cursor(delta)
    guard.pos = at(delta, 'if entries.contains_key(&scalar)') + 1
    negated = guard.take('!')
    guard.expect('entries.contains_key(&scalar) { return Err(unique_conflict(name)); }')
    conflict_condition = '!occupied' if negated else 'occupied'

    def error_code(declaration, arguments):
        cursor = Cursor(body(structured, declaration))
        cursor.expect('Error::new(ErrorCode::')
        code = cursor.word()
        cursor.expect(arguments)
        cursor.done()
        return code

    old_error = error_code('fn old_owner_mismatch', ', "old unique mapping differs from delta",)')
    claim_error = error_code('fn unique_conflict', ', format!("unique index {name} conflicts"),)')
    return f"""-- Generated by scripts/unique_index.py from the resident single-field validation path.
import Kasumi.ClientExtracted

namespace Kasumi.UniqueIndex

inductive Phase where
  | release | claim
  deriving DecidableEq, Repr

namespace Source

def phases : List Phase := [{phases}]
def claimConflicts (occupied : Bool) : Bool := {conflict_condition}
def oldOwnerError : Client.Rust.DatabaseCode := .{old_error}
def claimError : Client.Rust.DatabaseCode := .{claim_error}

end Source
end Kasumi.UniqueIndex
"""


if __name__ == '__main__':
    write_or_check('UniqueIndexSource', generate())
