"""Check bounded Admin SDK dispatch and project the typed JSON field inventories."""
from publication import at, sequence
from rust_source import body, read, reviewed_body, write_or_check


def fields(tokens):
    return [tokens[i + 3] for i in range(len(tokens) - 4)
            if tokens[i:i+3] in (['.', 'field', '('], ['.', 'raw', '('])
            and tokens[i+3].startswith('"')]


def generate():
    source = read("crates/kasumi-client/src/literal_decode/json.rs")
    entry = read("crates/kasumi-client/src/literal_decode/mod.rs")
    for decl, digest in [
        ('pub(super) fn schema(', '86d5f086ae00563049b333b2b12e1c2b4511131bdc5b864b2a47397c47944926'),
        ('pub(super) fn policy_limits(', 'd545bc9982b892fa7617fc2ee286541ad241dc6b6a1bd5eaf9bd6eaca2d3e845'),
        ('pub(crate) fn definition(', '11a70017ac899d3572120f8b95c53697fd2855fa790177e5f027da321ab643e4'),
        ('fn visit_map<', '72ed1852c75720c018a5a48348146629783dd9857b149ecc4d4d2e72fea7c5a0'),
        ('pub(super) fn raw(', '908b05fa12f05ca5ef0168b80b9f2d0ff69452a2b06da2e0c18ceff7bd53ff42'),
        ('pub(super) fn finish(', '3662f6be3410de3f51d000e72ee58f3ebe9213ad653a8ce9229f8210c0a8862d'),
    ]:
        reviewed_body(source, decl, digest)
    for decl, digest in [
        ('fn decode<T:', 'fd68a20866a18e8acac9a706378ba66774f1722a71c4ef6f5e7dac8834f67c7d'),
        ('pub async fn read_policy_limits(', '0a40d6e300af8d93796bb013329ab979cac8b4be7401417f73caab266a066a9c'),
        ('pub async fn read_schema(', '048a4d83d11df0b88b9e46e90afb111920cca4d63be8eaa5d0708df0443df6c0'),
    ]:
        reviewed_body(entry, decl, digest)
    policy = body(source, 'pub(super) fn policy_limits(')
    schema = body(source, 'pub(super) fn schema(')
    split = schema.index('for')
    sequence(schema, 'values.0.len() > call.limits.max_rows',
             'values.0.len() > MAX_SCHEMA_CHANGESET_COLLECTIONS',
             'values.0.len() != collections.len()', 'schema_epoch > policy_epoch',
             '!collections.contains(&name)', 'raw.get() == "null"', 'if named.is_none()',
             'schema_epoch == 0 || data_epoch > revision', 'definition.name != name')
    sequence(policy, 'tenant != request.tenant', 'incarnation != request.expected_incarnation',
             'id.is_nil() || id.to_string() != incarnation', 'policy.grants.len() > call.limits.max_rows')
    for kind, func in [('Schema', 'schema'), ('PolicyLimits', 'policy_limits')]:
        sequence(body(entry, 'fn decode<T:'), 'tokens::admit(bytes, call)?',
                 'serde_json::from_slice(bytes)?', f'Kind::{kind}(request)', f'json::{func}(raw, request, call)?',
                 'call.check()?;', 'T::take(value)')
    at(read('crates/kasumi-types/src/schema.rs'), 'MAX_SCHEMA_CHANGESET_COLLECTIONS: usize = 128;')
    at(read('crates/kasumi-types/src/lib.rs'), 'MAX_POLICY_LIMITS_SNAPSHOT_BYTES: usize = 4 << 20;')
    out = ['-- Generated from literal_decode by scripts/admin_read_sdk.py.',
           'namespace Kasumi.AdminReadSdk.Source']
    for name, labels in [('policyFields', fields(policy)), ('schemaFields', fields(schema[:split])),
                         ('rowFields', fields(schema[split:])),
                         ('definitionFields', fields(body(source, 'pub(crate) fn definition(')))]:
        if not labels or len(labels) != len(set(labels)):
            raise ValueError(f'expected distinct fields for {name}, got {labels}')
        out.append('def ' + name + ' : List String := [' + ', '.join(labels) + ']')
    return '\n'.join(out + ['end Kasumi.AdminReadSdk.Source', ''])


if __name__ == '__main__':
    write_or_check('AdminReadSdkSource', generate())
