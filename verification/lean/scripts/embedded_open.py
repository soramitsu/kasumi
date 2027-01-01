"""Check standalone bootstrap routing, guards, publication order and public error classification."""
from publication import sequence
from rust_source import Cursor, body, read, reviewed_body, tokens, write_or_check

FENCES = {
    'crates/kasumi-engine/src/bootstrap.rs': {
        'fn load_local(': '789b4843224e41622dff347bd31cbcb8f9bd927964ca3c324006d87043f21eb2',
        'fn load_checked(': '1691e3d3827f0b0711c72181b8145fc89cfc245f53a57d2447a6c9d09f3b1801',
        'fn copy_bootstrap(': 'e38e9b3b4d022021fe36d52956d747e10713dabf871a206da6335781f075546f',
        'fn pin_local(': '3c576ed19ebd41acbddbbb2e4a69b0c52426d5ea825fc03fff823188dd2adf17',
        'fn bootstrap_view(': '2f505a226d03972658b1a88a1bff0ad20f79db5187cc00f435f1efb8282d0d69',
        'fn visit_chunks(': 'bc267dac6dbef9975b08786073adbbbce82e4dfd4480740258813bff37948395',
        'fn decode_local(': '5676d932d063b06c67967952e9594d93119f0566074595e208938d9c866f7f54',
        'fn failed_local_start(': 'f00b3e1c95253e9966645f68b5ff74e71a334f6b5cd9e576c38080801c040ffc',
        'pub async fn open_local_with_incarnation': '4a299bbe4988abd896f68b9c4e5408f170ab783451e38953b04fe8fbe4405684',
        'pub async fn open_existing_local': 'a56e9fbffa1be56d5c9434e6b74b63d49c239111ce043ae965237d708652c089',
        'fn unreserved': 'b5906652eb2506eb3b50047be4931ab7127517e148f106b0abd98ee0c2e86c3a',
        'fn construction': 'a6216e72fc861d7647183720c5ebb8eb4262d55b61bbacc28f05a31247f2a21e',
        'pub async fn reopen': 'ea458fce2d62b7ee0f6a75e075074daa8bb0c5de5f17094439cb15a3376bc131',
        'pub async fn initialize(': '05906fcf8bfdeb41d6799a357d5c7985f7e41e382dbcb3ef119f17273330535e',
        'async fn initialize_as': '2a560f9bb7d9bcf1de30b26437dedd0b95965a95e2c10cccb1622e71bb34fcfc',
        'async fn open_local_inner': 'd7956b8b482b3dd3ee79edad3631483d511911faba11f80f0af5894ec02d1e1d',
        'async fn start(': '2dc8cfdd9f346bc1723bd807030344309fa780accc304036b24865920c65108a',
        'async fn start_prepared': 'd01884269636dda715c31feb19656e177918c12f843383c491caac68bb03994f',
        'fn reject_retired_serving_open': 'b602871bf63a95032ee0acc8a7c8a27292a3bb3563e97cb602c10d0e7f0015e0',
        'fn bind_deployment': '42609314ec3d7ef198a98c8ef8cc883632bfed0a5827d14259a66ef8863b1617',
        'fn require_deployment': '0bd18bc8962be313b39b60176f2241c4ef05d66c22ae108ac1715becd2141ab0',
        'pub(crate) fn load(': 'b55557ca69c12ffe526ea228dbd1f17025bda25c1c34eefc749b107a33d10f80',
        'fn read_current_manifest(': '5bfa67d1405d9b8ecb856243d3499666297bf55c4d7e372cbb289d6eb968ff3e',
        'fn load_chunks': 'e94006d33e9093fdec4537ddf26b10407a4c830bdaf36bf04337b4457bdc03f8',
        'fn validate_bootstrap_control(': 'b5f1aa06a88e6c48f4db531e73d749f4a0c562799e57fca4a990d81e5bda4fbe',
        'fn persist_new_checked': '6e8ea2a7e0d75bbdb3654c4c76859605cfc3b91aff4305d92fc73eb44fa67dc5',
        'impl From<uuid::Uuid> for ExistingIncarnation': '04a49cdfc439660c70a1eabee0f227a5e6509f8f4a8394cc2ab7099010af6d1f',
    },
    'crates/kasumi-engine/src/state.rs': {
        'pub(crate) fn from_bootstrap_checked(': 'aa9e59c3de205cdf086f1beb949207647bdd36be329f43fd870cf6d830700040',
        'fn genesis_metadata': 'be59f204f9b554c5f73c8a4d7e401ca4dd76f3a386666feab2ce382f62f7c9d5',
        'pub(crate) fn from_bootstrap(': 'd6348cd0f2e1bd65a3d6de704722c8025b2888e69acaf0893834339d7f8bf898',
        'fn from_bootstrap_state': '3b4b08bfd7150ff5c5aa2fc796be08d441d6e587683bb772b3fd54a43f815926',
        'pub(crate) fn new_genesis': '633e5a6f18c3d3f4499c4cc81d8f02aecc6b453d0c88ed458780a8b66966b9d8',
    },
    'crates/kasumi-engine/src/snapshot_failure.rs': {
        'impl From<anyhow::Error> for SnapshotFailure': '761f9e350dffddf288db3a630fb86130ad2e90e8a20bb28f7f30748c14dd31a9',
        'impl From<Error> for SnapshotFailure': '0add20dbd12d976f572ac90fc223502c0b7ba554cbc3e33f500268d47d160fd1',
        'pub(crate) fn ordinary': '30369da9be4fb7a2c9e5c5c76cb22bf82696d98f90ac91687f76963856a252e6',
    },
    'crates/kasumi-store/src/pinned_snapshot.rs': {
        'fn offset(': 'aae78842a14e2a54c9f11b0974a34e1c7e73d340df5a9cc547686e7bffb2bda5',
        'fn read_at(': '103546bad9e20c8c609fb4a32e62c1003da50549dda8b7199b4c4dd2bb4f0eb1',
        'pub fn from_stored_frames(': '4cf169529d4018958a80ae856ad7f38d97665ac3c9938ff9fa3a5b576869b824',
        'pub fn close(': '1fff60e01d0060f2a914e0b504ef6b0945f2af11248a0c3d4d17bd3fdce177c5',
    },
    'crates/kasumi-store/src/storage_domains.rs': {
        'fn matching_deployment_bindings': '04cfcf02761f2454dc29f23a463692a8e26b964dc926a24f5e0ae0827ef068ca',
    },
}


def after(items, snippet):
    seq = tokens(snippet)
    hits = [i+len(seq) for i,t in enumerate(items) if t == seq[0] and items[i:i+len(seq)] == seq]
    if len(hits) != 1:
        raise ValueError(f'expected one {snippet}')
    return Cursor(items[hits[0]:])


def generate():
    sources = {}
    for path, guards in FENCES.items():
        source = read(path)
        for decl, fingerprint in guards.items():
            reviewed_body(source,decl,fingerprint)
            sources[decl] = body(source,decl)
    get = lambda decl, text: after(sources[decl],text)
    bind = get('async fn open_local_inner','bind_deployment(&stores,').items[0]
    require = get('pub async fn reopen','require_deployment(stores,').items[0]
    if bind != require or not bind.startswith('b"'):
        raise ValueError('local binding paths differ')
    # Both loading strategies must authenticate the selected image before
    # checking the paired custody commitment or constructing the engine.
    sequence(sources['pub async fn reopen'], 'require_deployment(stores,',
             'load_local(stores.application())?', 'start(construction, bytes,')
    sequence(sources['async fn open_local_inner'], 'bind_deployment(&stores,',
             'match load_local(&store)?', 'persist_new_checked(&stores,', 'start(construction, bytes,')
    sequence(sources['fn load_checked('], 'read_current_manifest(store)?',
             'EncryptedSpool::fits_copies(store.scratch_disk(), manifest.bytes, 3)?',
             'return load_chunks(', 'pin_local(store, &manifest, check)')
    sequence(sources['fn visit_chunks('], 'for i in 0..manifest.chunks',
             'get(&i.to_be_bytes())?', 'bytes.len() == remaining.min(CHUNK as u64) as usize',
             'accept(&bytes)?', 'remaining -= bytes.len() as u64', 'remaining == 0')
    sequence(sources['fn load_chunks'], 'visit_chunks(', 'SnapshotImage::freeze(spool)?',
             'snapshot.sha256() == manifest.digest', 'Ok(snapshot)')
    sequence(sources['fn bootstrap_view('], 'let view = store.read_view()?',
             'view.get(NS, b"manifest", MAX_BOOTSTRAP_MANIFEST_BYTES)',
             'row.as_bytes() == expected', 'Ok(view)')
    sequence(sources['fn pin_local('], 'SnapshotImage::from_stored_frames(',
             'bootstrap_view(store, manifest)?', 'if image.sha256() != manifest.digest',
             'image.close()?', 'Ok(image)')
    if get('fn pin_local(', 'anyhow::bail!(').string() != get(
            'fn load_chunks', 'snapshot.sha256() == manifest.digest,').string():
        raise ValueError('pinned and copied bootstrap digest errors differ')
    sequence(sources['fn decode_local('], 'validate_bootstrap_control(stores, bytes)?',
             'None => TenantEngine::from_bootstrap(', 'expected.incarnation.to_string()',
             'generation.state.incarnation == incarnation.to_string()')
    data = ['-- Generated by scripts/embedded_open.py.','import Kasumi.GetTypes',
            'namespace Kasumi.EmbeddedOpen','inductive Failure where',
            '  | source (detail : String) | operation (code : Get.Code) (detail : String)',
            '  | admissionRefused | creation deriving DecidableEq, Repr',
            'namespace Source','def localMode := '+bind[1:]+'.toUTF8.data.toList']
    originals = [
        ('nilId','async fn initialize_as','!incarnation.is_nil(),'),
        ('authority','async fn open_local_inner','store.storage_access().serving_gate().is_none(),'),
        ('retired','fn reject_retired_serving_open','!control.is_retired()?,'),
        ('pairedMismatch','fn matching_deployment_bindings','app.as_bytes() == peer.as_bytes(),'),
        ('pairedMissing','fn matching_deployment_bindings','_ => bail!('),
        ('wrongBinding','fn bind_deployment','existing.as_bytes() == binding,'),
        ('orphanBinding','fn bind_deployment','get("raft.meta",b"node_id")?.is_none(),'),
        ('missingManifest','pub async fn reopen','ok_or_else(|| anyhow::anyhow!('),
        ('occupied','fn persist_new_checked','get("raft.meta",b"node_id")?.is_none(),'),
        ('incomplete','fn visit_chunks(','ok_or_else(|| anyhow::anyhow!('),
        ('chunkSize','fn visit_chunks(','remaining.min(CHUNK as u64) as usize,'),
        ('manifestDigest','fn load_chunks','snapshot.sha256() == manifest.digest,'),
        ('custodyDigest','fn validate_bootstrap_control(','== Some(expected.as_slice()),'),
        ('wrongId','fn decode_local(','engine.generation()?.state.incarnation == expected.incarnation.to_string(),'),
        ('wrongPurpose','fn decode_local(','generation.state.incarnation == incarnation.to_string(),'),
    ]
    for name,decl,prefix in originals:
        data.append(f'def {name} : Failure := .source '+get(decl,prefix).string())
    # Error::new returned as anyhow becomes Operation, while a plain bail or
    # ensure message above remains Source, as checked by SnapshotFailure::from.
    for name,decl in [('requiredBinding','fn require_deployment'),('invalidState','fn from_bootstrap_state')]:
        error = get(decl,'return Err(Error::new(ErrorCode::')
        code = error.word()
        error.expect(',')
        data.append(f'def {name} : Failure := .operation .{code} '+error.string())
    return '\n'.join(data+['end Source','end Kasumi.EmbeddedOpen',''])


if __name__ == '__main__':
    write_or_check('EmbeddedOpenSource',generate())
