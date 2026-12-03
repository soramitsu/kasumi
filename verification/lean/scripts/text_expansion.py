"""Extract the resident and sharded text expansion plan and cardinality limits."""
from publication import at, sequence
from rust_source import Cursor, body, read, reviewed_body, write_or_check


QUERY = 'crates/kasumi-query/src/'


def exact(source, decl, snippet):
    cursor = Cursor(body(source, decl))
    cursor.expect(snippet)
    cursor.done()


def check_routes(search):
    caller = body(read(QUERY + 'lib.rs'), 'fn execute_in<')
    at(caller, '''
        let scores = match &request.search {
            None => None,
            Some(search) => Some(match &indexes.text {
                Some(text) => text.search(search, limits.max_query_candidates, cancellation)?,
                None if self.text_residency == TextResidency::Directory
                    && source.definition().indexes.iter().any(|index| index.text.is_some()) => {
                    source.with_text_shards_until(cancellation, |shards| {
                        search::search_shards(shards, search, limits.max_query_candidates, cancellation,)
                    })?
    ''')
    exact(search, 'pub fn search(', 'run_search(&self.core.layout, self, request, cap, cancellation)')
    resident = body(search, 'impl ShardAccess for TextSnapshot')
    exact(resident, 'fn shard_count(', '1')
    exact(resident, 'fn with_searcher(', 'visit(&self.searcher)')
    shards = read(QUERY + 'search/shards.rs')
    exact(shards, 'pub fn search_shards<', '''
        let layout = shards.layout().0.clone();
        run_search(&layout, &DiskShards(shards), request, cap, cancellation)
    ''')
    disk = body(shards, "impl<S: TextShardSet + ?Sized> ShardAccess for DiskShards<'_, S>")
    exact(disk, 'fn shard_count(', 'self.0.shard_count()')
    exact(disk, 'fn with_searcher(', '''
        let layout = self.0.layout().sha256();
        self.0.with_shard(shard, &mut |opened| {
            if opened.layout.sha256() != layout { return Err(search_error("text shard layout differs")); }
            visit(opened.searcher())
        })
    ''')


def check_plan(search):
    # The enclosing body fence binds early exits and the later postings and
    # scoring stages. The projection ends when the expansion loop finishes.
    decl = 'fn run_search('
    reviewed_body(search, decl, '374cfbca57ecb11ec9697fb6f45bc5be5963c2a20fb407a49452b05f8d2df8ff')
    plan = body(search, decl)
    sequence(plan,
             'let fuzzy = request.mode == TextMode::Fuzzy;',
             'let surface_query = fuzzy || request.mode == TextMode::Prefix;',
             'let mut tokenizations = vec![terms];',
             'if fuzzy && fields.analyzer == Analyzer::JapaneseV1',
             'tokenizations.push(words);',
             'let searched: Vec<Field> = fields.paths.iter().map(|(_, ranked, surface)| '
             'if surface_query { *surface } else { *ranked }).collect();',
             'let mut expansions: Vec<Expansion> = Vec::new();',
             'for terms in &tokenizations { cancellation.check()?;',
             'if request.mode == TextMode::Phrase && terms.len() > 1',
             'for (i, (_, text)) in terms.iter().enumerate() { cancellation.check()?;',
             'let dfa = if fuzzy',
             'Some(fuzzy_automaton(text, distance)?) } else { None };',
             '''for (&field, field_clauses) in searched.iter().zip(&mut clauses) {
                    let clause = if let Some(dfa) = &dfa {
                        expansions.push(Expansion { field, expander: Expander::Fuzzy(dfa.clone()), terms: BTreeSet::new(), });
                        Clause::Fuzzy(expansions.len() - 1)
                    } else if request.mode == TextMode::Prefix && i + 1 == terms.len() {
                        expansions.push(Expansion { field, expander: Expander::Prefix(text.as_bytes().to_vec()), terms: BTreeSet::new(), });
                        Clause::Prefix(expansions.len() - 1)
                    } else { Clause::Term(field, text.clone()) };
                    field_clauses.push(clause);
                }''',
             '''if !expansions.is_empty() {
                    let mut expanded_count = 0;
                    for shard in 0..access.shard_count() {
                        cancellation.check()?;
                        access.with_searcher(shard, &mut |searcher| {
                            for expansion in &mut expansions {
                                match expansion.expander.clone() {
                                    Expander::Fuzzy(dfa) => expand(searcher, expansion.field, Dfa(dfa),
                                        &mut expansion.terms, &mut expanded_count, cancellation,)?,
                                    Expander::Prefix(prefix) => expand(searcher, expansion.field, Prefix(prefix),
                                        &mut expansion.terms, &mut expanded_count, cancellation,)?,
                                }
                            }
                            Ok(())
                        })?;
                    }
                    cancellation.check()?;
                }''',
             'let mut occurrences: Vec<Term> = Vec::new();',
             'Clause::Fuzzy(index) | Clause::Prefix(index) => { let expansion = &expansions[*index];')


def limits(search):
    # Parse the complete stream reducer, including failure order. Read integer
    # literals from the comparisons, since error messages are not executable.
    cursor = Cursor(body(search, 'fn expand<'))
    cursor.expect('''
        let automaton = CancellableAutomaton { inner: automaton, cancellation, };
        for segment in searcher.segment_readers() {
            cancellation.check()?;
            let inverted = segment.inverted_index(field).map_err(search_error)?;
            let mut stream = inverted.terms().search(&automaton).into_stream().map_err(search_error)?;
            while stream.advance() {
                cancellation.check()?;
                let term = std::str::from_utf8(stream.key()).map_err(search_error)?.to_owned();
                if expansions.insert(term) { *total += 1; if expansions.len() >
    ''')

    def literal():
        value = cursor.items[cursor.pos]
        if not value.isdecimal():
            raise ValueError(f'expected decimal expansion limit, found {value}')
        cursor.pos += 1
        return int(value)

    per = literal()
    cursor.expect('|| *total >')
    total = literal()
    cursor.expect('{ return Err(exhausted(')
    cursor.string()
    cursor.expect(',)); } } } } cancellation.check()?; Ok(())')
    cursor.done()
    return per, total


def generate():
    search = read(QUERY + 'search.rs')
    check_routes(search)
    check_plan(search)
    per, total = limits(search)
    cancel = body(search, "impl<A: Automaton> Automaton for CancellableAutomaton<'_, A>")
    for method in ('is_match', 'can_match'):
        exact(cancel, 'fn ' + method, f'''
            !self.cancellation.is_cancelled() && state.as_ref().is_some_and(|state| self.inner.{method}(state))
        ''')
    exact(cancel, 'fn accept(', '''
        if self.cancellation.is_cancelled() { None } else { state.as_ref().map(|state| self.inner.accept(state, byte)) }
    ''')
    exact(search, 'fn search_error(', 'Error::new(ErrorCode::Unavailable, format!("text index: {error}"))')
    exact(read(QUERY + 'scalar.rs'), 'fn exhausted(', 'Error::new(ErrorCode::ResourceExhausted, message)')
    return f"""-- Generated by scripts/text_expansion.py from run_search and expand.
namespace Kasumi.TextExpansion.Source

def perBudget : Nat := {per}
def globalBudget : Nat := {total}
def over (size total : Nat) : Bool := size > perBudget || total > globalBudget

inductive Mode where | fuzzy | prefix | other deriving DecidableEq, Repr

/-- Each expansion owns a fresh term set. Slots are numbered by alternative,
    term position and field position in the successfully planned query. -/
def slots (mode : Mode) (tokenCounts : List Nat) (fields : Nat) : List (Nat × Nat × Nat) :=
  tokenCounts.zipIdx.flatMap fun (count, alt) =>
    (List.range count).flatMap fun term =>
      if mode == .fuzzy || (mode == .prefix && term + 1 == count) then
        (List.range fields).map fun field => (alt, term, field)
      else []

/-- Dictionary streams in callback order, for successful searcher and
    segment reads. Each stream yields the UTF-8 keys accepted by its automaton. -/
def visits (slotCount : Nat) (segmentCounts : List Nat) : List (Nat × Nat × Nat) :=
  segmentCounts.zipIdx.flatMap fun (count, shard) =>
    (List.range slotCount).flatMap fun slot =>
      (List.range count).map fun segment => (shard, slot, segment)

end Kasumi.TextExpansion.Source
"""


if __name__ == '__main__':
    write_or_check('TextExpansionSource', generate())
