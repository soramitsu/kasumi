#!/usr/bin/env python3
"""Check the Rust projections, build the proof library and replay its declarations."""

import json
import subprocess
import sys
from pathlib import Path

PROJECT = Path(__file__).resolve().parent

SOURCE_CHECKS = (
    'admin_read', 'admin_read_sdk', 'admin_write', 'admin_write_exchange', 'admission', 'admission_mir', 'aggregate_api', 'api_entry', 'atomic', 'audit_api', 'authority',
    'authority_api', 'authority_lease', 'backup_api', 'batch', 'benchmark', 'capacity_api',
    'catalog_api', 'client', 'close_lease', 'compound_unique', 'control_signer_api', 'credentials_api', 'custody_api',
    'daemon_routes', 'durable', 'embedded_open', 'embedded_shutdown', 'get', 'grpc_error', 'help', 'history_api', 'lifecycle_api', 'management',
    'management_api', 'mcp', 'mcp_protocol', 'mcp_terminal', 'merge_patch', 'mir_api', 'mutate_api', 'mutation',
    'native', 'observation', 'ordered', 'ordered_query_api', 'private_admin_api', 'publication', 'query', 'query_api',
    'query_equality', 'query_projection', 'query_sdk', 'quorum_read', 'receipt_api', 'receipt_mir', 'recovery_api', 'recovery_http', 'replay',
    'request_wire', 'response_wire', 'schema_history_api', 'sdk_paging', 'sdk_reply', 'sdk_routes', 'seek_continuation', 'snapshot_api', 'snapshot_read_api',
    'staged_api', 'staged_finalize', 'target_api', 'text_expansion', 'text_matches', 'text_postings', 'text_prefix', 'text_rank',
    'tonic_dispatch', 'transfer', 'unique_index',
)


def check_binaries():
    root = PROJECT.parents[1]
    metadata = json.loads(subprocess.check_output(
        ['cargo', 'metadata', '--locked', '--offline', '--no-deps', '--format-version', '1'],
        cwd=root,
    ))
    targets = {
        (target['name'], Path(target['src_path']).relative_to(root).as_posix())
        for crate in metadata['packages']
        for target in crate['targets']
        if 'bin' in target['kind']
    }
    expected = {(name, f'crates/kasumi-server/src/bin/{name}.rs')
                for name in ('kasumi-authority', 'kasumid', 'kasumictl')}
    expected.add(('kasumi-live-transfer', 'crates/kasumi-frozen-run/src/bin/kasumi-live-transfer.rs'))
    expected.add(('kasumi-bench', 'crates/kasumi-bench/src/main.rs'))
    expected.add(('kasumi-console', 'crates/kasumi-console/src/main.rs'))
    expected.update((f'kasumi-bench-{mode}', f'crates/kasumi-bench/src/bin/{mode}.rs')
                    for mode in ('capacity', 'compare', 'loopback', 'network'))
    if expected != targets:
        raise SystemExit(f'Workspace binary coverage differs: {sorted(targets ^ expected)}')
    print(f'Checked all {len(targets)} Cargo binary entry points.', flush=True)


def main():
    check_binaries()
    scripts = PROJECT / 'scripts'
    if {p.stem for p in scripts.glob('*.py')} != set(SOURCE_CHECKS) | {'rust_source'}:
        raise SystemExit('Rust source-check inventory differs from the scripts directory')
    for name in SOURCE_CHECKS:
        script = scripts / f'{name}.py'
        print(f'Checking Rust source for {script.stem}', flush=True)
        subprocess.run([sys.executable, str(script), '--check'], cwd=PROJECT, check=True)
    subprocess.run(['lake', 'build'], cwd=PROJECT, check=True)
    subprocess.run(['lake', 'env', 'lean', 'Audit.lean'], cwd=PROJECT, check=True)
    subprocess.run(['lake', 'env', 'leanchecker', 'Kasumi'], cwd=PROJECT, check=True)
    print('Rust source checks, Lean proofs, axiom audit, and kernel replay passed.')


if __name__ == '__main__':
    main()
