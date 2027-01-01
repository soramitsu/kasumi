#!/usr/bin/env python3
"""Check the Rust projections, build the proof library and replay its declarations."""

import sys

if not sys.flags.isolated:
    # A file beside this one or on PYTHONPATH could stand in for a module below.
    sys.path.pop(0)
    import os
    os.execv(sys.executable, [sys.executable, '-I', *sys.argv])

import json
import os
import subprocess
import tempfile
from pathlib import Path

PROJECT = Path(__file__).resolve().parent
# Runs a script that imports its neighbors, which `-I` alone does not allow.
RUN = 'import runpy, sys; sys.path.insert(0, sys.argv[1]); del sys.argv[:2]; runpy.run_path(sys.argv[0], run_name="__main__")'

SOURCE_CHECKS = (
    'admin_read', 'admin_read_sdk', 'admin_write', 'admin_write_exchange',
    'admission', 'admission_mir', 'aggregate_api', 'api_entry', 'atomic', 'audit_api', 'authority',
    'authority_api', 'authority_lease', 'backup_api', 'batch', 'benchmark', 'capacity_api',
    'catalog_api', 'classifier_bins', 'classifier_cursor', 'classifier_eligibility',
    'classifier_offset', 'classifier_residual', 'classifier_short', 'classifier_tiny', 'classifier_words',
    'client', 'close_lease', 'compound_unique',
    'control_signer_api', 'credentials_api', 'custody_api',
    'daemon_routes', 'directory_page', 'durable', 'embedded_open', 'embedded_shutdown', 'frozen_block', 'get', 'grpc_error',
    'group_admission', 'group_boolean', 'group_bounds', 'group_candidate', 'group_card', 'group_conjunct', 'group_cutoff', 'group_direction',
    'group_estimate', 'group_histogram', 'group_intake', 'group_leaf', 'group_lowest', 'group_narrow', 'group_ordinal', 'group_posting', 'group_primary', 'group_probe',
    'group_range', 'group_refill', 'group_remaining',
    'group_request', 'group_row', 'group_run_page', 'group_sample', 'group_schedule', 'group_sparse',
    'group_stored', 'group_topk', 'group_totals', 'group_winner',
    'help', 'history_api', 'joint_table', 'learned_field', 'lifecycle_api', 'management',
    'management_api', 'mcp', 'mcp_protocol', 'mcp_terminal', 'merge_patch', 'mir_api', 'mutate_api', 'mutation',
    'native', 'observation', 'ordered', 'ordered_query_api', 'packed_membership', 'page_decode', 'predicate_program', 'private_admin_api', 'publication', 'query', 'query_api',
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
    # Python would also import libraries and bytecode from here.
    expected = {f'{name}.py' for name in (*SOURCE_CHECKS, 'rust_source', 'makoto_package')}
    if {p.name for p in scripts.iterdir()} - {'__pycache__'} != expected:
        raise SystemExit('Rust source-check inventory differs from the scripts directory')
    # These change how Cargo compiles the C, which no check below runs.
    if found := sorted(name for name in os.environ if name.startswith(('CC', 'CFLAGS', 'TARGET_C', 'HOST_C', 'RUST', 'CARGO_'))):
        print(f'Compiler settings in the environment: {", ".join(found)}', flush=True)
    with tempfile.TemporaryDirectory() as bytecode:
        # Bytecode goes to a fresh directory, and none is read from the tree.
        python = [sys.executable, '-I', '-X', f'pycache_prefix={bytecode}', '-c', RUN, str(scripts)]
        for name in SOURCE_CHECKS:
            print(f'Checking Rust source for {name}', flush=True)
            subprocess.run([*python, str(scripts / f'{name}.py'), '--check'], cwd=PROJECT, check=True)
        subprocess.run([*python, str(PROJECT / 'check_classifier_mutations.py')], cwd=PROJECT, check=True)
    subprocess.run(['lake', 'build'], cwd=PROJECT, check=True)
    subprocess.run(['lake', 'env', 'lean', 'Audit.lean'], cwd=PROJECT, check=True)
    subprocess.run(['lake', 'env', 'leanchecker', 'Kasumi'], cwd=PROJECT, check=True)
    print('Rust source checks, Lean proofs, axiom audit, and kernel replay passed.')


if __name__ == '__main__':
    main()
