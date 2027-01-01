"""Check the shared text match collector and its selected-version predicates."""
from publication import at, sequence
from rust_source import Cursor, body, read, reviewed_body, write_or_check
from text_expansion import check_routes, exact


QUERY = 'crates/kasumi-query/src/'
ENGINE = 'crates/kasumi-engine/src/'


def score_loop(search):
    caller = body(search, 'fn run_search')
    at(caller, '''
        let statistics = Statistics { documents: access.indexed_documents()?, tokens: tokens_by_field, doc_freq, };
        let mut matches = BTreeMap::new();
        for shard in 0..access.shard_count() {
            cancellation.check()?;
            access.with_searcher(shard, &mut |searcher| {
                score_shard(layout, access, searcher, query.as_ref(), &statistics, cap, &mut matches, cancellation,)
            })?;
        }
        Ok(matches)
    ''')
    reviewed_body(search, 'fn run_search',
                  '374cfbca57ecb11ec9697fb6f45bc5be5963c2a20fb407a49452b05f8d2df8ff')
    # Consume every branch, including the side effect of BTreeMap::insert on
    # a duplicate. Only normal return exposes the outer matches map.
    cursor = Cursor(body(search, 'fn score_shard'))
    cursor.expect('''
        let weight = query.weight(EnableScoring::enabled_from_statistics_provider(statistics, searcher,))
                          .map_err(search_error)?;
        for segment in searcher.segment_readers() {
            cancellation.check()?;
            let stored = segment.get_store_reader(1).map_err(search_error)?;
            let mut scorer = weight.scorer(segment, 1.0).map_err(search_error)?;
            while scorer.doc() != TERMINATED {
                cancellation.check()?;
                let doc = scorer.doc();
                if segment.is_deleted(doc) { scorer.advance(); continue; }
                let record: TantivyDocument = stored.get(doc).map_err(search_error)?;
                let (id, version) = layout.row(&record)?;
                if !access.current(id, version)? { scorer.advance(); continue; }
                if matches.len()
    ''')
    comparison = cursor.items[cursor.pos]
    if comparison not in ('>=', '>'):
        raise ValueError('unrecognized text candidate limit comparison')
    cursor.expect(comparison)
    cursor.expect('''
                cap { return Err(exhausted("text candidate budget exceeded")); }
                if matches.insert(id.to_owned(), scorer.score()).is_some() {
                    return Err(search_error("duplicate stored document ID"));
                }
                scorer.advance();
            }
        }
        Ok(())
    ''')
    cursor.done()
    exact(body(search, 'impl TextLayout'), 'fn row', '''
        let mut ids = document.get_all(self.id_field);
        let id = ids.next().and_then(|id| id.as_str()).filter(|id| kasumi_types::validate_name(id).is_ok())
                    .ok_or_else(|| search_error("missing or invalid stored document ID"))?;
        let mut versions = document.get_all(self.version_field);
        let version = versions.next().and_then(|version| version.as_u64())
                              .ok_or_else(|| search_error("missing stored document version"))?;
        if ids.next().is_some() || versions.next().is_some() {
            return Err(search_error("duplicate stored document identity"));
        }
        Ok((id, version))
    ''')
    exact(search, 'fn search_error(', 'Error::new(ErrorCode::Unavailable, format!("text index: {error}"))')
    exact(read(QUERY + 'scalar.rs'), 'fn exhausted(', 'Error::new(ErrorCode::ResourceExhausted, message)')
    return comparison


def check_directory():
    shards = body(read(QUERY + 'search/shards.rs'),
                  "impl<S: TextShardSet + ?Sized> ShardAccess for DiskShards<'_, S>")
    exact(shards, 'fn current(', 'self.0.current(id, version)')
    text = read(ENGINE + 'application_text.rs')
    directory = body(text, "impl TextShardSet for DirectoryShards<'_, '_>")
    exact(directory, 'fn current(', '''
        self.stop.check()?;
        (self.current)(id, version).map_err(|error| self.fail(error))
    ''')
    reviewed_body(text, 'fn search_collection',
                  '3542060f2f8c684a32fa356009a0ef9d66f1b5b83e9b136f2fd22dd74cfd2f61')
    sequence(body(text, 'fn search_collection'),
             'let set = DirectoryShards {', 'current: &current,', 'let result = search(&set);',
             'if let Some(error) = set.failure.into_inner() { return Err(error); }', 'Ok(result)')

    source = read(ENGINE + 'document_source.rs')
    reviewed_body(source, 'fn with_text_shards_until',
                  '5f37367286c7cadf3624ba758872d3d5a37e85d654fc14c0532b8b793dc81bfd')
    sequence(body(source, 'fn with_text_shards_until'),
             'let state = &self.generation.state;',
             'let Some(selection) = self.generation.application_selection.get()',
             'let shared = self.directory_reader();',
             '.with_text_records(shared, state,',
             'selection.text_version_root_at(source, state, &self.collection)?',
             'TreeReader::new(source, space, *records, text_directory_pages(shared, source),)',
             '''let collection = self.collection();
                crate::application_text::search_collection(tree, source, manifest, &collection.definition,
                    |id, version| match &primary {
                        Some(primary) => crate::application_records::current_text_row(
                            primary, &self.collection, id, version, state.revision,),
                        None => Ok(crate::application_text::live_version(collection, id) == Some(version)),
                    }, (memory, &stop), search,)''')
    reader = read(ENGINE + 'application_source_reader.rs')
    reviewed_body(reader, 'fn with_text_records',
                  '13bbda652b005104dca7c6e47d4d40cec56867941f8f28f3482ee7d86b37e50a')
    at(body(reader, 'fn with_text_records'), '''
        if !manifest.is_current() || !manifest.matches(&boundary) || manifest.revision != state.revision
            || manifest.incarnation != state.incarnation || manifest.revision_base != state.revision_base
        { return Ok(None); }
    ''')
    reviewed_body(reader, 'fn text_version_root_at',
                  'ad27523ba70cfac8ec16abb77cd14af6bdf7a78445aa3789e0cd21bfecb8b903')
    # A primary live header can coexist with an archive row after hydration.
    # Both storage branches exclude it even if its version matches the shard.
    records = read(ENGINE + 'application_records.rs')
    exact(records, 'fn current_text_row', '''
        let header = primary_header(tree, collection, id, revision)?;
        if header != Some((version, kasumi_query::RecordKind::Live)) { return Ok(false); }
        Ok(!tree.contains_key(&archive_key(collection, id))?)
    ''')
    exact(records, 'fn primary_header', '''
        let mut key = header_prefix(collection); key.extend_from_slice(id.as_bytes());
        tree.with_value(&key, 9, |value| { value.map(|bytes| decode_header(bytes, revision)).transpose() })
    ''')
    exact(records, 'fn decode_header', '''
        ensure!(bytes.len() == 9, "invalid document header length");
        let kind = match bytes[0] {
            0 => kasumi_query::RecordKind::Live, 1 => kasumi_query::RecordKind::Archived,
            _ => anyhow::bail!("unknown document header kind"),
        };
        let version = u64::from_be_bytes(bytes[1..].try_into()?);
        ensure!(version <= revision, "document header exceeds selected revision");
        Ok((version, kind))
    ''')
    exact(text, 'fn live_version', '''
        if collection.archived_documents.contains_key(id) { return None; }
        collection.documents.get(id).map(|slot| slot.version())
    ''')


def generate():
    search = read(QUERY + 'search.rs')
    check_routes(search)
    cancellation = body(read(QUERY + 'cancellation.rs'), 'impl QueryCancellation')
    at(body(cancellation, 'pub fn check('), '''
        if self.is_cancelled() {
            Err(Error::new(ErrorCode::ResourceExhausted, "query work cancelled",))
        } else { Ok(()) }
    ''')
    comparison = score_loop(search)
    resident = body(body(search, 'impl ShardAccess for TextSnapshot'), 'fn current(')
    cursor = Cursor(resident)
    cursor.expect('Ok(')
    current = cursor.word()
    if current not in ('true', 'false'):
        raise ValueError('expected a constant resident text liveness predicate')
    cursor.expect(')')
    cursor.done()
    check_directory()
    return f"""-- Generated by scripts/text_matches.py from score_shard and its liveness callbacks.
namespace Kasumi.TextMatches.Source

def full (size cap : Nat) : Bool := size {comparison} cap
def residentCurrent (_id : String) (_v : UInt64) : Bool := {current}

/-- liveVersion is the selected live header's version or the resident slot's
    version. An archive entry excludes a hydrated document in both backends.
    This predicate models the successful lookup result. -/
def directoryCurrent (archived : Bool) (liveVersion : Option UInt64) (stored : UInt64) : Bool :=
  !archived && liveVersion == some stored

end Kasumi.TextMatches.Source
"""


if __name__ == '__main__':
    write_or_check('TextMatchesSource', generate())
