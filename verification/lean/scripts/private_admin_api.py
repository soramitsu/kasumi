"""Extract private administration release decisions and guard the reviewed Rust callers."""
from rust_source import Cursor, body, read, reviewed_body, tokens, write_or_check

FILES = {
    'rpc': 'crates/kasumi-server/src/rpc.rs',
    'callback': 'crates/kasumi-server/src/remote_backup.rs',
    'backup': 'crates/kasumi-engine/src/remote_backup_control.rs',
    'inventory': 'crates/kasumi-engine/src/remote_backup_inventory_control.rs',
    'owner': 'crates/kasumi-engine/src/backup_control_service.rs',
    'member': 'crates/kasumi-engine/src/key_retention_data_member.rs',
    'read': 'crates/kasumi-engine/src/key_retention_service.rs',
    'service': 'crates/kasumi-engine/src/key_retirement_service.rs',
    'retire': 'crates/kasumi-types/src/key_retention.rs',
    'memberTypes': 'crates/kasumi-types/src/data_member_catalog.rs',
    'backupTypes': 'crates/kasumi-types/src/remote_backup.rs',
}
REVIEWED = {
    ('read', 'fn check_group'): '8d156428101894e32cc5b5d626fa42f7ff8f2c10096a2124c5f68fd59179873f',
    ('rpc', 'fn read_data_member_catalog'): 'ee870b98dd0419d197bfbb69834ba2124ee8fbe276d43cefbb91de7149274240',
    ('rpc', 'fn read_backup_inventory'): '6ff88380fc884d0bd387a816f3c6831791f605f92e486d2da17b11c0e36203af',
    ('rpc', 'fn exchange_backup_binding'): 'b2a3d2b48dedeb61a6b9a7ce13842298259ea93f41fdf1f4ff9da41be4a14ca8',
    ('rpc', 'fn confirm_backup_source'): '9915b503a726c1989405cee476d2a5022a0fe5cb0f57c2551457e5a80acba599',
    ('rpc', 'fn read_key_retention'): '15823fdb82d07ca171453465cdfbf2492dde4a788771cf9bc489b4b38c5a322f',
    ('rpc', 'fn retire_key_versions'): 'df407b5f6a99ef01c1280ec1d44e3f4d4f00c2a3608ffe0a20dbc703f18442a9',
    ('rpc', 'fn abort_key_retirement'): 'f7c4875478fc99857623724735e3ea987c75a4300ebe4e7dc8fb21dadfbe6c46',
    ('rpc', 'fn key_retirement_status'): 'd613c2bd8c2c9896df7eeedfe6100d0b1bcfb6728a526001db5261b44c53f7b2',
    ('rpc', 'fn private_read_input'): 'c504eb13004b301d62b4fe5e92deac381d53f77d582376dcec4ad6353d9e2d48',
    ('rpc', 'fn private_read_reply'): '160efa220f039200a087074f1219056c95b81fe5a05ba27b181705ae1b93b14b',
    ('callback', 'fn authorize'): '002cf26e193a263000645ac81b0a24ce89bed231cfa03ecc4f8ca8dd6c214f81',
    ('callback', 'pub(crate) async fn confirm'): '418a6b7b1a088dd40a1e0284eb6b83c1da53b32f0fce0228f0b0e0796c8a39ec',
    ('callback', 'fn denied'): '82edbb5b20c039f0aa46ad38226187b027d318ea63fd1392251ffc650eec452b',
    ('backup', 'fn execute_remote_backup_inner'): '210dd27cfacf5311d538a2c6fcd0ad1a899dfa5f1bfbcc911a9e3f0b9ede9511',
    ('backup', 'fn same_authority'): '941813562a271b4a3bbe2519c09b102a407a9bad8efa7f64707e98a255b45629',
    ('backup', 'fn release'): '2a9af5fcdc158346159e71632127f6a729e8fbee2edec4a9873eafb30dd4b145',
    ('backup', 'pub async fn confirm'): '42a1983e9247ab6d1ddfaa712261e1ca6dcfe3f8a7734664ccd7b5778374474b',
    ('inventory', 'fn read_remote_backup_inventory_inner'): '1d5f3f316c86f2bd5d03ec32e07db043e60040ed66508e28f7e916c9ecb2074b',
    ('inventory', 'fn binding_page'): 'd0a162402eb9a540b4f9b8911af8a1582e6eace3688835c362958d1fbd877308',
    ('inventory', 'fn recovery_page'): 'c9c1030337c7262ca3f5cef73a0e88a7518305a150abfb1f4936d9b420367338',
    ('owner', 'fn wrong_owner'): '4fa6c4faca3fa499cd303e9c545297d588b35ecdf8abd3217c986619fce82c70',
    ('member', 'fn read_enrolled_data_member_catalog'): '61269c6f7db6561538d6bb8b4cb9d63e2331e7157c7268a82bcb3b6defd1c484',
    ('member', 'fn check_enrolled_data_member_catalog_release'): '1bd7069c5814a5496941717fe6f9b0dd1059f968090ad8b83cf943fc7f178889',
    ('member', 'fn check_member_service_release'): '12badebd27ee9f77281439f59a73a9a7ebc70637557cf938f58483ad51706a52',
    ('member', 'fn data_member_catalog_access'): 'fe42d907194afa04ec2912ac2765c357d51d4b0109673c9a84eebed539f6ef1e',
    ('read', 'fn read_key_retention'): '50299f9099f0d9b1f9e690bf8b1af232a9cda5cebeb6296e9f0226400d490cb7',
    ('read', 'fn key_retention_page'): '0ed30dda484dd05e6f419ed3c8418e277517a56a637c7765090889ffb1e4dfd3',
    ('read', 'fn page'): '2056b6eba2c0277e7ac266a9d65ef5274262ef9e3bd9cfb8f021009b4ab4dc75',
    ('read', 'fn key_retention_scope'): '71d6e515aafdaa2cbe5a187d819c51a48e76036ac0e9a323866001156439e6d3',
    ('service', 'fn retire_key_versions_inner'): '9d1b988af1b70a055c71aa9164b70c110ee70c1481614ffa34142c22aef026bb',
    ('service', 'fn decide_key_retirement'): 'f4a9cd469be2206f48bb6fee668c4f483cba03c13f563511ff80de417defc5b5',
    ('service', 'fn abort_key_retirement_inner'): '83d7981b71ad18623ae8fff7c3911363aef783cb2dddce123f4a3d67fa7bd961',
    ('service', 'fn retained_key_retirement'): '3768c8464862c2390ed786c430ba7bd60ee64df3405bd7316e04323fe212577a',
    ('service', 'fn key_retirement_status'): '1d6ed954268d104c3091a1f9cd3f7d9c3d13856968ab737193302051927db5ff',
    ('service', 'fn spent'): '5a3781df96c5fbe25c1b887dde9b3e79489c6ca647557e577e84b537dad333f4',
    ('service', 'fn retired_reference'): 'b6002cc07915aa76ca465c918e2460376e2c131700cb04270d2f92fd8a3eefe3',
    ('retire', 'fn matches'): '75f88cc52792bd066d55849a4aa70b9ecca316fcdbd61db415a9f25c017131f0',
    ('retire', 'fn floor'): '3aef4c41c3a1928074cd853aef88cddd2f94afac13808d1f7cf419a8d55725e4',
    ('retire', 'fn floor_for'): '0691956ee5fc03a17d19966f75d7a3eec136ef0f112b7cfe9c3b59784ed38ab4',
    ('retire', 'fn effective_fences'): '6f9ad335322d57911d954c9778d6879ccc167423c692fa57b192e66592c54191',
    ('retire', 'fn retained_fences'): '977b54d337e345c9624584da313c52ce036319b9265add4abb1b061a5bb470a7',
    ('retire', 'fn with_fence'): '1ada3c2561a6bf4037305b1ba442d5afa2902b23cf1d990cf185a2c9e7c7078a',
    ('retire', 'pub fn begin'): '1f95523149a5869fd2ed1e132e5c957833416b633020303b3e56c171be756937',
    ('retire', 'pub fn complete'): '5b7d852cb14f37741dd71bce1072753cef4e17a96d8d0aa89617316c21357b8b',
    ('retire', 'fn after_completion'): 'f18c7d3b5bd96770ed67aaba17f7e2e6afba2bf6bc547d26fb13c3a49067f999',
    ('retire', 'pub fn abort'): '5191451de3e1d6837324c8bfdb65e1ed2ce97c2f5d9e6883bca74547c045f509',
    ('retire', 'fn after_abort'): 'd3e7b428da84fb6c31bdc6693fe5dab1fa3bd9451ceb7c02ac3e5faddbb768c1',
    ('retire', 'fn validate_abort'): 'e3f0586fa52605126c655762082d22216323807640fa5e67cfdd6cb22326700d',
    ('retire', 'pub fn status'): '8158c494d6ffb0fad867b50b1e3548ce0b3519ce49d5b889e644f2ea6383f583',
    ('retire', 'fn last_ordinal'): 'bbe6683de14577ecbadc393e992e097b9f690b47ff01b113a5815830715fd848',
}


def at(items, fragment):
    needle = tokens(fragment)
    starts = [i for i, word in enumerate(items)
              if word == needle[0] and items[i:i + len(needle)] == needle]
    if len(starts) != 1:
        raise ValueError(f'expected one {fragment}, found {len(starts)}')
    c = Cursor(items)
    c.pos = starts[0] + len(needle)
    return c


def generate():
    src = {k: read(path) for k, path in FILES.items()}
    for (key, decl), stamp in REVIEWED.items():
        reviewed_body(src[key], decl, stamp)
    out = ['-- Generated by scripts/private_admin_api.py.',
           'namespace Kasumi.PrivateAdminApi', '',
           'inductive InputRoute where | catalog | control | source | database',
           '  deriving DecidableEq', '',
           'def route : String → Option (InputRoute × String)']
    for name, rust in [('ReadDataMemberCatalog', 'read_data_member_catalog'),
                       ('ReadBackupInventory', 'read_backup_inventory'),
                       ('ExchangeBackupBinding', 'exchange_backup_binding'),
                       ('ConfirmBackupSource', 'confirm_backup_source'),
                       ('ReadKeyRetention', 'read_key_retention'),
                       ('RetireKeyVersions', 'retire_key_versions'),
                       ('AbortKeyRetirement', 'abort_key_retirement'),
                       ('KeyRetirementStatus', 'key_retirement_status')]:
        b = body(src['rpc'], 'async fn ' + rust)
        if rust == 'read_data_member_catalog':
            at(b, 'let Some(listener) = &self.catalog else')
            typ = at(b, 'let read: kasumi_types::').word()
            endpoint = 'catalog'
        elif 'backup' in rust:
            typ = at(b, 'backup_body::<kasumi_types::').word()
            endpoint = at(b, 'let Some(crate::remote_backup::Endpoint::').word().lower()
        else:
            typ = at(b, 'private_read_input::<kasumi_types::').word()
            at(b, 'database.' + rust + '(&context, input).await')
            endpoint = 'database'
        out.append(f'  | "{name}" => some (.{endpoint}, "{typ}")')
    out.extend(['  | _ => none', ''])
    # Use arbitrary values of the appropriate equality type for fields that are only compared.
    c = Cursor(body(src['backup'], 'fn same_authority'))
    out.extend(['inductive AuthorityField where'])
    fields = []
    while c.take('one.'):
        path = c.word()
        if c.take('.'):
            path += '.' + c.word()
        c.expect('== two.' + path + ' &&')
        fields.append(path.replace('.', '_'))
    c.expect('two.committed_index >= one.committed_index')
    c.done()
    out.extend('  | ' + name for name in fields)
    out.extend(['  deriving DecidableEq', '', 'def sameFields (x y : AuthorityField → Nat) : Bool :=',
                '  ' + ' &&\n  '.join(f'x .{f} == y .{f}' for f in fields)])
    c = at(body(src['member'], 'fn check_member_service_release'), 'if next.')
    fields = []
    while True:
        field = c.word()
        if field == 'applied_index':
            c.expect('< first.applied_index')
        else:
            c.expect('!= first.' + field)
            fields.append(field)
        if not c.take('|| next.'):
            break
    c.expect('{return Err(unavailable(')
    out.extend(['', 'inductive CatalogField where'])
    out.extend('  | ' + name for name in fields)
    out.extend(['  deriving DecidableEq', '', 'def sameCatalog (x y : CatalogField → Nat) : Bool :=',
                '  ' + ' &&\n  '.join(f'x .{f} == y .{f}' for f in fields)])
    for field, rust, name, expr, lean in [
        ('retire','MAX_KEY_RETIREMENT_ABORTS','maxAborts','8','8'),
        ('retire','MAX_KEY_RETIREMENT_IDENTITIES','maxIdentities','32','32'),
        ('retire','MAX_KEY_RETENTION_PAGE_BYTES','maxRetentionBytes','1 << 20','2 ^ 20'),
        ('memberTypes','DATA_MEMBER_CATALOG_BYTES','maxCatalogBytes','320 << 10','320 * 2 ^ 10'),
    ]:
        at(src[field], f'const {rust}: usize = {expr};')
        out.append(f'def {name} : Nat := {lean}')
    out.extend(['', 'end Kasumi.PrivateAdminApi', ''])
    return '\n'.join(out)


if __name__ == '__main__':
    write_or_check('PrivateAdminApiExtracted', generate())
