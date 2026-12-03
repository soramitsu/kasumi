"""Check the three top-level help paths and extract the UTF-8 streams they print."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess

from rust_source import Cursor, PROJECT, ROOT, body, read, tokens

SERVER = 'crates/kasumi-server/src/'
OUTPUT = PROJECT / 'Kasumi/HelpSource.lean'


def usage(source):
    prefix = tokens('const USAGE: &str =')
    offsets = [i + len(prefix) for i in range(len(source)) if source[i:i + len(prefix)] == prefix]
    if len(offsets) != 1 or source[offsets[0] + 1] != ';':
        raise ValueError("expected a unique literal USAGE")
    raw = source[offsets[0]]
    # Decode only the Rust escapes present in these ordinary string literals.
    # A backslash-newline continuation also eats whitespace up to the next word.
    if not (raw.startswith('"') and raw.endswith('"')):
        raise ValueError('expected quoted Rust USAGE')
    text = re.sub(r'\\\n[ \t\r\n]*', '', raw[1:-1])
    escapes = {'"': '"', '\\': '\\', 'n': '\n', 't': '\t', 'r': '\r'}
    return re.sub(r'\\(.)', lambda m: escapes[m[1]], text, flags=re.S)


def checked(actual, expected):
    c = Cursor(actual)
    c.expect(expected)
    c.done()


def projection():
    client, data, daemon, authority = [read(SERVER + f) for f in
                                       ['bin/kasumictl.rs', 'data_cli.rs', 'bin/kasumid.rs', 'bin/kasumi-authority.rs']]
    for src in (client, daemon, authority):
        checked(body(src, 'fn main('), 'kasumi_server::process_runtime::block_on(async_main)')

    # Check the process boundary in both debug and release: successful
    # runtime setup returns the user function's status and resumes any panic.
    checked(body(read(SERVER + 'process_runtime.rs'), 'pub fn block_on<F, Fut>'),
            'if !cfg!(debug_assertions) {return runtime(None).block_on(main());}'
            'let polled=std::thread::Builder::new().name("main".into()).stack_size(DEBUG_STACK_BYTES)'
            '.spawn(move || runtime(Some(DEBUG_STACK_BYTES)).block_on(main()))'
            '.expect("failed to start the main runtime thread"); match polled.join(){'
            'Ok(status)=>status,Err(panic)=>std::panic::resume_unwind(panic),}')
    for src in (daemon, authority):
        checked(body(src, 'async fn async_main('), 'let mut daemon=false;let status=invoked(&mut daemon).await;'
                'kasumi_server::process_drain::finish(status,daemon).await')
        # For help the process never enters daemon mode.
        c = Cursor(body(src, 'async fn invoked('))
        c.expect('if kasumi_server::logging::initialize().is_err(){eprintln!(')
        c.expect(r'"{{\"level\":\"ERROR\",\"event\":\"logging_initialization_failed\"}}"')
        c.expect(');return std::process::ExitCode::FAILURE;}'
                 'if let Err(error)=kasumi_server::process_limits::disable_core_files(){eprintln!(')
        c.expect(r'"{{\"level\":\"ERROR\",\"event\":\"core_file_limit_failed\",\"os_error\":{}}}"')
        c.expect(',error.raw_os_error().unwrap_or(0));return std::process::ExitCode::FAILURE;}')
        if src is daemon:
            c.expect('kasumi_engine::set_local_snapshot_archive(serve_options::process_snapshot_archive(None));'
                     'let arguments=std::env::args().skip(1).collect::<Vec<_>>();'
                     'match arguments.first().map(String::as_str) {'
                     'None=>{eprintln!("{USAGE}");return std::process::ExitCode::FAILURE;}'
                     'Some("help" | "--help" | "-h")=>{println!("{USAGE}");return std::process::ExitCode::SUCCESS;} _=>{} }')
            # The help branch returns before any following command.
        else:
            c.expect('let args=std::env::args().skip(1).collect::<Vec<_>>();'
                     'let daemon=args.first().is_some_and(|value|value=="serve"); *serving=daemon;'
                     'if daemon {kasumi_server::logging::install_panic_hook();}'
                     'match run(&args).await { Ok(())=>{if daemon {kasumi_server::logging::daemon_stopped();}'
                     'std::process::ExitCode::SUCCESS} Err(error)=>{if daemon {match &error {'
                     'CommandFailure::Operation(original)=>{kasumi_server::logging::daemon_failed(original)}'
                     'CommandFailure::Enrollment(_)=>kasumi_server::logging::daemon_failed('
                     '&anyhow::anyhow!("authority enrollment failed"),),}}else{eprintln!("{error:#}");}'
                     'std::process::ExitCode::FAILURE}}')
            c.done()
    # The complete authority matcher is also translated by authority.py. The
    # error produced there is printed via this anyhow Display implementation.
    checked(body(authority, 'fn from(original: anyhow::Error)'), 'Self::Operation(original)')
    checked(body(authority, 'fn fmt('), 'match self {Self::Operation(original)=>std::fmt::Display::fmt(original,f),'
            'Self::Enrollment(original)=>std::fmt::Display::fmt(original,f),}')
    c = Cursor(body(client, 'async fn async_main('))
    c.expect('if let Err(error)=kasumi_server::process_limits::disable_core_files(){'
             'eprintln!("Error: core files could not be disabled: {error}");return std::process::ExitCode::FAILURE;}'
             'let arguments=std::env::args_os().skip(1).collect::<Vec<_>>();'
             'if !selects_profile_administration(&arguments)&&arguments.first()'
             '.is_some_and(|first|kasumi_server::data_cli::selects_data(first)){'
             'let status=kasumi_server::data_cli::run(arguments,&mut std::io::stdout().lock()).await;'
             'return std::process::ExitCode::from(status);}'
             'let Some(arguments)=arguments.into_iter().map(|argument|argument.into_string().ok())'
             '.collect::<Option<Vec<_>>>()else{eprintln!("Error: arguments must be UTF-8");'
             'return std::process::ExitCode::FAILURE;};match run(&arguments).await{'
             'Ok(())=>std::process::ExitCode::SUCCESS,Err(error)=>{eprintln!("Error: {error:?}");'
             'std::process::ExitCode::FAILURE}}')
    c.done()
    c = Cursor(body(client, 'async fn run('))
    c.expect('if matches!(arguments.first().map(String::as_str),Some("help" | "--help" | "-h")){'
             'println!("{USAGE}\\n\\nData commands:\\n{}",kasumi_server::data_cli::USAGE);return Ok(());}')
    checked(body(read(SERVER + 'process_drain.rs'), 'pub async fn finish('),
            'use crate::startup_progress::{RETAINED_GRACE,Retained,exit_with_retained_owners};'
            'match drain(RETAINED_GRACE).await{ ProcessDrain::Clean=>{if daemon{crate::logging::process_drained();}'
            'status} ProcessDrain::Failed=>std::process::ExitCode::FAILURE,'
            'ProcessDrain::Retained=>exit_with_retained_owners(Retained::Exit,RETAINED_GRACE),}')
    # Reuse the reviewed retained-exit function already checked by the daemon
    # extractor; it calls process::exit(1) after emitting a diagnostic.
    from daemon_routes import check_entry_policy
    check_entry_policy()
    return {'client': usage(client) + '\n\nData commands:\n' + usage(data) + '\n',
            'daemon': usage(daemon) + '\n', 'authority': usage(authority) + '\n'}


def contents(text):
    lines = ['-- Generated by scripts/help.py from the binaries and data_cli.rs.',
             'namespace Kasumi.Help.Rust', '']
    for key, value in text.items():
        lines += [f'def {key}Usage : String :=', '  ' + json.dumps(value, ensure_ascii=False), '']
    return '\n'.join(lines + ['end Kasumi.Help.Rust', ''])


def compare_bins(directory, text):
    # Only local first-word help, including suffixes and a non-UTF-8 OS
    # argument. No configuration, profiles or database handles are opened.
    for key, name in [('client','kasumictl'), ('daemon','kasumid'), ('authority','kasumi-authority')]:
        path = os.fsencode(directory.resolve() / name)
        for alias in (b'help', b'--help', b'-h'):
            for tail in ([], [b'extra'], [b'\xff']):
                p = subprocess.run([path, alias, *tail], capture_output=True, timeout=30)
                if tail == [b'\xff'] and key != 'client':
                    ok = p.returncode != 0 and p.stdout == b'' and p.stderr != b''
                else:
                    err = b''
                    if tail == [b'\xff']:
                        err = b'Error: arguments must be UTF-8\n'
                    elif tail and key == 'authority':
                        err = text[key].encode()
                    ok = ((p.returncode, p.stdout, p.stderr) ==
                          (1, b'', err) if err else
                          (p.returncode, p.stdout) == (0, text[key].encode()))
                if not ok:
                    raise SystemExit(f'{name} {alias!r} {tail!r}: status {p.returncode}, '
                                     f'stdout {len(p.stdout)}, stderr {p.stderr[:160]!r}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument('--check', action='store_true')
    group.add_argument('--write', action='store_true')
    group.add_argument('--binaries', type=Path, metavar='DIR')
    args = parser.parse_args()
    text = projection()
    source = contents(text)
    if args.write:
        OUTPUT.write_text(source)
    elif args.binaries:
        compare_bins(args.binaries, text)
    elif OUTPUT.read_text() != source:
        raise SystemExit('stale HelpSource.lean: run help.py --write and review')
