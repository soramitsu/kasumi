"""Check the production Get projections; extract resident-source decision and wire fields."""
from rust_source import Cursor, body, read, reviewed_body, tokens, write_or_check

FILES = {
    'rpc': 'crates/kasumi-server/src/rpc.rs', 'mcp': 'crates/kasumi-server/src/mcp.rs',
    'response': 'crates/kasumi-server/src/response_owner.rs', 'api': 'crates/kasumi-server/src/api.rs',
    'point': 'crates/kasumi-engine/src/point_read.rs', 'index': 'crates/kasumi-engine/src/index_source.rs',
    'records': 'crates/kasumi-engine/src/application_records.rs',
    'source': 'crates/kasumi-engine/src/application_source_reader.rs',
    'selection': 'crates/kasumi-engine/src/application_sources.rs',
    'documents': 'crates/kasumi-engine/src/document_store.rs',
    'service': 'crates/kasumi-engine/src/service.rs', 'types': 'crates/kasumi-types/src/lib.rs',
    'proto': 'crates/kasumi-client/proto/kasumi.proto',
}
REVIEWED = {
    ('rpc', 'async fn get'): '7fd73adfcb2798a6a65cc6ae0937b03a8a0c9133c6dec5a297b3569155a30701',
    ('rpc', 'fn routed'): '0fd8b06cbaec5dfda7d95bfd8db454609a23230ed8def48bc51b86ef6687c52e',
    ('rpc', 'async fn verified'): '1076574002410b308f81abe69c7019d85061465ce19751a22435a655052da50a',
    ('mcp', 'async fn execute'): '4bb023a3028b2411f1f4fdd9018aa3fca0a4d4ce33aba4140f8502fac4bb805f',
    ('mcp', 'async fn call_tool'): 'd92e9b640b78fee84d0d0bc800bdd7dcbf4ee596b73dda8fdc125c56012166d8',
    ('mcp', 'fn bounded_tool_result'): '289fc7f18dca914b4dc9003a1cc416db14912c2bf7eb52e2838a8f0bc4862137',
    ('mcp', 'fn output'): 'b5d4718d604411bfe0c86e8db0d07f8a8a9ebb8cee166deaf2107121eb8c14ce',
    ('response', 'fn release_absent_get'): '448323e00e9e1cbd5bb40c1b7e661b6d3e26ce3c1a8948d5c516e64c692e0d4a',
    ('response', 'fn encode_json'): 'da5a631a213b59a333e21d480193b2c4cd063bebc9a6eff43fad5223d28693ee',
    ('api', 'fn database'): 'cf9b24eccd1d4044d5a61c689e33c6ce919ad571e7e795bf1c14220ecb603e1f',
    ('point', 'fn get'): '12dadd0a87afd2b8c2ff89296e4f86c9eff1f1d74176f4bdbeb4724c59bc0fdc',
    ('point', 'fn owned'): '0c68f802af9f4a9f41955073538f6bbe2beef71e7f936c848373bd3edc114281',
    # Get.selectPoint and the live branch of Get.fetch now share one worker.
    # read_document still fetches archives and checks release on all three paths.
    ('point', 'fn read_native'): '4810abcf58c3cb0c516dc863662f7c8e6c5a774f699756496edc71e46cee6b76',
    ('point', 'fn read_document'): '1077735e8b5171982f49261161e1869f20f93e3d4bdd3773f3180bf7053dc832',
    ('point', 'fn lookup_primary'): '9fd6062ccbe8ad682cb00433fcf07c1c4ccc2fa80e8df06f0960b87769171830',
    ('point', 'fn retain_charge'): '78e4bf9c7651b5d8f99213ea5ec65c70612eb7362ba7e829bbaf8badac8533fa',
    ('records', 'fn resident'): '53ecb3ee866388ac1221cfb01f480db1a2b22a332399c477a71ff820d43cc520',
    ('records', 'fn snapshot_point'): 'dde754a9886c7663da7f4eb0385f04f7e8b14f3d6af8ceb94c564f462c7fa62b',
    ('source', 'fn primary_point'): 'ef14cad0326a4b17712960b40b49b7187cf185952c3d2171590d5bcb17c85504',
    # Get.Collection.pinned can reuse the ordinary root verified on this
    # selection. Every lookup still owns a checked reader of that exact cell.
    ('selection', 'fn matches_primary_boundary'): 'af44e939d45c10f1b2c6a650a31d2b09f9ce0c2479c755fe2350925bae12fed9',
    ('selection', 'fn cell_bytes'): 'eedb64bc07b8df6d3f4e3359cd0927092452d1cef129455a594054ecf6e8d5ec',
    ('documents', 'fn with_directory_reader'): '0e364854aa0e129d38d4545507f13083de795109c3b1beb01b1a2f4bf4570218',
    ('source', 'fn same_selection'): '3407f89a558b7c712316185e19da6d35c3ec7326bb4b949a0aed67658b334581',
    ('source', 'fn open_selected_reader'): 'd22032a6844eb42876e5069eccf6659dde860f2891b81749afbb5e0b6165cb8a',
    ('source', 'fn with_record_reader'): 'b72ca13b41ffc09827300d349991f1f452b9fe6b2301273673fa2aa7c6b07120',
    ('source', 'fn with_fresh_record_reader'): 'eaf6df5d0e931dcb9840f3f5b2263756353cd2ee50538038a713eb760fa24cda',
    ('source', 'fn current_primary_manifest'): 'f2dcac8cd09a4b83a901e2d8ccf4152afb7a2c56af8aaf84aa960527dd24a2ea',
    ('source', 'fn with_current_primary'): '41ca475305385fa556d38036e0e568b6d9b7ee54fc89ec3f8a1fd525b736d031',
    ('source', 'fn from_current'): 'aae4be1065e9fd84424f70b0b35b433c9384704e23628a2b4fa56d9f1fecda05',
    ('source', 'fn root_at'): '6fa60199259b45525a09bfb824b71b4953cff86cf2f7fd7ae2e22e00a389c836',
    ('service', 'fn audit_result'): '3157945676f38877b729a9b706b22fcc7861c37dc3c4cfa0f431da876b0a4ecf',
    ('service', 'fn release'): 'f1f328b6a69843af2eaf7acc05bd3eccf76d8f43386691e606bfc4fb1a146841',
    ('service', 'fn release_event'): 'f89d7a405a7ac244da6adcb45a98878a5102213a837a208d5befc317a55440d1',
}


def seek(items, snippet):
    needle = tokens(snippet)
    start = [i for i, t in enumerate(items) if t == needle[0] and items[i:i + len(needle)] == needle]
    if len(start) != 1:
        raise ValueError(f"expected one {snippet}")
    c = Cursor(items)
    c.pos = start[0] + len(needle)
    return c


def status_table(api):
    c = Cursor(body(api, 'pub(crate) fn status(error: Error)'))
    c.expect('use tonic::Code; let error=Error::new(error.code,error.message); let code=match error.code {')
    rows = ['def grpcCode : Code → String']
    while c.take('ErrorCode::'):
        keys = [c.word()]
        while c.take('| ErrorCode::'):
            keys.append(c.word())
        c.expect('=>')
        block = c.take('{')
        c.expect('Code::')
        value = c.word()
        if block:
            c.expect('}')
        else:
            c.expect(',')
        rows.append('  | ' + ' | '.join('.' + key for key in keys) + ' => "' + value + '"')
    c.expect('}; let details=serde_json::to_vec(&error).unwrap_or_default();'
             'tonic::Status::with_details(code,error.message,details.into())')
    c.done()
    return rows


def generate():
    src = {k: read(p) for k, p in FILES.items()}
    for (file, decl), digest in REVIEWED.items():
        reviewed_body(src[file], decl, digest)
    # Both the borrowed root and the manifest fallback require the same tenant.
    seek(body(src['source'], 'fn root_at'), 'state.tenant.as_ref() != domain')
    seek(body(src['source'], 'fn current_primary_manifest'), 'manifest.tenant == state.tenant.as_ref()')
    from mutation import exactly
    # Only the absence of a directory permits fallback. Lookup errors and misses stand.
    exactly(body(src['point'], 'fn resident('), """
        let state = &generation.state;
        let selected = state.collections.get(collection)
            .ok_or_else(|| Error::new(ErrorCode::NotFound, "collection not found"))?;
        PrimaryPoint::resident(selected, id, state.revision, generation.document_resolver())
    """)
    # The embedded shared handle uses the same registered read with a different materializer.
    exactly(body(src['point'], 'pub async fn get_shared('), """
        let result = self.read_document(context, collection, id, PointRead::shared).await;
        self.audit_result(context, result).await.map(|output| output.response)
    """)
    exactly(body(src['point'], 'fn shared('), """
        if matches!(self.document.as_ref(), Some(OwnedDocument::Stored(_))) {
            self.claim(OUTPUT_CHARGE_BYTES)?;
            let OwnedDocument::Stored(document) = self.document.take().expect("selected point document")
                else { unreachable!() };
            self.retain_charge(); return Ok(document);
        }
        self.claim(point_arc_bytes::<SharedPointOwner>()?.checked_add(OUTPUT_CHARGE_BYTES)
            .ok_or_else(query_workspace_overflow)?,)?;
        let charge = self.retain_charge();
        let owner = Arc::new(SharedPointOwner {
            document: self.document.take().expect("selected point document"),
            _history: std::mem::replace(&mut self.history, history_reads::HistoryReadCache::new()),
            _charge: charge, });
        Ok(SharedDocument::from_admitted_owner(owner))
    """)
    handle = read('crates/kasumi-types/src/shared_document.rs')
    exactly(body(body(handle, 'impl Clone for SharedDocument'), 'fn clone('),
            'Self { inner: self.inner.clone(), }')
    exactly(body(body(handle, 'impl Deref for SharedDocument'), 'fn deref('), 'self.inner.document()')
    exactly(body(body(handle, 'impl SharedDocument'), 'pub fn from_admitted_owner'), 'Self { inner: owner }')
    name = Cursor(body(src['types'], 'pub fn validate_name'))
    name.expect('if value.is_empty() || value.len() >')
    byte_limit = int(name.items[name.pos])
    name.pos += 1
    name.expect('|| value.chars().any(|c| c.is_control()) {return Err(Error::new(ErrorCode::InvalidArgument,')
    name.string()
    name.expect(',)); } Ok(())')
    name.done()
    resident = Cursor(body(src['index'], 'fn header'))
    resident.expect('let live=collection.documents.get(id); let archived=collection.archived_documents.get(id);')
    resident.expect('let valid_version=|version| version <= revision;')
    resident.expect('if live.is_some_and(|document| !document.has_id(id) || !valid_version(document.version()))'
                    ' || archived.is_some_and(|reference| !valid_version(reference.version)) {return Err(corruption(')
    resident.string()
    resident.expect('));} if let Some((document, reference)) = live.zip(archived) && document.version() != reference.version {return Err(corruption(')
    resident.string()
    resident.expect('));} Ok(live.map(|document| kasumi_query::Header{id,version: document.version(),kind:kasumi_query::RecordKind::Live,})'
                    '.or_else(|| {archived.map(|reference|kasumi_query::Header{id,version:reference.version,kind:kasumi_query::RecordKind::Archived,})}))')
    resident.done()
    seek(src['proto'], 'message GetRequest { string collection = 1; string id = 2; }')
    seek(src['proto'], 'message Document {string id=1;uint64 version=2;bytes body_json=3;}')
    seek(src['proto'], 'message GetResponse {optional Document document=1;}')
    seek(src['mcp'], '#[serde(deny_unknown_fields)] struct GetArguments {collection:String,id:String,}')
    seek(src['types'], 'pub struct Document {pub id:String,pub version:u64,#[serde(serialize_with="canonical_json::serialize")] pub body:Value,}')
    return '\n'.join([
        '-- Generated by scripts/get.py from validate_name and index_source::header.',
        'import Kasumi.GetTypes', '', 'namespace Kasumi.Get', '',
        'def validName (s : String) : Bool :=',
        f'  !s.isEmpty && s.utf8ByteSize ≤ {byte_limit} && !s.toList.any controlChar', '',
        'def resident (id : String) (revision : UInt64) (pair : Records α) : Except Code (Point α) :=',
        '  if pair.live.any (fun d => d.id != id || revision < d.version) ||',
        '      pair.archive.any (fun a => revision < a.version) then .error .Corruption',
        '  else match pair.live, pair.archive with',
        '    | some d, some a => if d.version != a.version then .error .Corruption else .ok (.live d)',
        '    | some d, none => .ok (.live d)', '    | none, some a => .ok (.archived a)',
        '    | none, none => .ok .missing', '', *status_table(src['api']), '', 'end Kasumi.Get', '',
    ])


if __name__ == '__main__':
    write_or_check('GetExtracted', generate())
