# Admin console

`kasumi-console` is a web page for administering a running Kasumi instance. It
runs on the operator's machine, next to the credential files, and calls the same
administrative endpoint as `kasumictl`.

```
cargo build --locked --release -p kasumi-console
target/release/kasumi-console --profiles /var/lib/kasumi
```

It prints an address such as `http://127.0.0.1:9460/#4f1c…`. Open it in a browser
on the same machine. The part after `#` is this run's access token, so do not
share the address. Press Ctrl-C to stop.

The browser must support exact JSON numbers (`JSON.rawJSON`), because Kasumi
keeps the exact text of every number. The page says so if yours does not.

## Choosing an instance

| Option | Opens |
| --- | --- |
| `--profiles DIRECTORY` | An installation, or its `profiles` directory. Uses every client profile in it, so each page gets the identity it needs |
| `--profile FILE` | One installed client profile |
| `--config FILE` | One administrative client file (`kasumictl example-config`) |

Give an option more than once to switch between instances in the page. You can
also open one from the page itself.

Each page uses one of two identities:

- **Control administrator** (`control.json`): overview, compaction, credentials
  and the service audit log.
- **Tenant administrator** (`operator.json`): data, collections, access, limits,
  backups, the tenant audit log and the remaining operations.

`mcp.json` is skipped, because the native and administrative endpoints refuse MCP
tokens. The console reads profile files again for every call, so keep
`kasumid credential watch` running for each one; the console does not renew them.
The top of the page names the identity that the open page uses. With a profile
that names several members, choose the node there too.
The console never forwards a request to another node by itself. When a request
needs a leader that is on another node, the page offers a button that switches to
it. If the chosen node does not answer at all, the console asks the profile's other
nodes who leads now. Unsaved edits stay when you switch.

On a replicated deployment, only the node that leads Control reports its health,
accepts a compaction, and serves the service audit log. The overview therefore
works on that node only; the others answer `CONTROL_QUORUM`. See
[Protected node observations](observability.md). Tokens come from an external
issuer there, so the Credentials page has nothing to look up or revoke.

A profile names several administrative nodes but only one data address, its
`native_endpoint`. **Data** always reads documents from that address, whichever
node is chosen, and Kasumi serves them only while that node leads the tenant. To
search after a change of leader, keep one profile per node in the directory, each
with that node's `native_endpoint` and `native_certificate_pin`, and choose the one
for the leader at the top of the page.

### Reusing data connections

The default build opens a fresh authenticated connection for each query and
document lookup. To share a connection across reads with the same identity,
build with `cargo build --locked --release -p kasumi-console --features reuse-data-channel`.
The console still reads the profile and credential files for every call.
Changes to the profile, bearer, CA or client certificate chain select a new
connection. A failed call is never automatically replayed.

With reuse enabled, certificate validity is checked at the TLS handshake.
A busy connection can remain open past certificate expiry. The server still
checks the bearer on every request. Administrative calls are unchanged.

## What it does

| Page | Reads | Changes |
| --- | --- | --- |
| Overview | Health, readiness, memory, disk, audit space, database groups | |
| Data | Queries and documents | |
| Collections | Schemas and indexes | Create; replace, fenced on the schema and data epochs |
| Access | The policy | Replace the policy |
| Limits | The limits | Replace the limits |
| Backups | Session state; verify a backup | Create, abort, delete an aborted session's files |
| Audit | Tenant and service logs and their space | |
| Credentials | A credential family's state | Revoke |
| Operations | Status, the tenant's leader and Control's leader | Suspend, resume, compact, rotate and rewrap keys, `manage` commands |

Every change is shown before it is sent. Suspending a tenant, revoking a
credential, deleting backup files and cluster commands also ask you to type a
name. A change of access is shown as who gains and who loses what, and a change of
limits as the old and the new values; the exact JSON is one click away.

**Overview** starts with what needs attention: a database group whose last check
did not confirm a quorum or whose store is closed, refused work, an audit log that
cannot write, and memory, disk, audit space or a tenant's data at 80% or more of
its limit. A check waits one second, so a busy node can miss one.

**Data** builds a filter from conditions that must all hold. A value takes the
type of its field: text for `string` and `decimal` fields, a number for `number`
fields. For a field that neither an index nor the schema describes, `10` is a
number and `"10"` is text. Choose **Write as JSON** for `or`, `not` and other
filters of the [query language](query-language.md) that conditions cannot
express. A column heading in the results sorts by that field. Each collection
keeps its own search.

**Limits** accepts sizes such as `64 MiB` or `1.5 GiB` as well as a number of
bytes. It refuses `MB`, and a size that is not a whole number of bytes. Kasumi
has a ceiling for some limits, and several start at theirs. The page shows it, and
it does not send a value that Kasumi would refuse.

**Access** does not send a policy that leaves a grant without a permission or the
tenant without an administrator for all collections. It warns you before you take
that permission from the identity you are using.

**Audit** reads the log from its oldest record, because that is how Kasumi serves
it. The page says how far it has read.

It does not write documents, create credentials, restore backups or retire a
tenant. Use `kasumictl` and `kasumid` for those.

## Unsaved edits

Edits on the Access and Limits pages, and the text of a collection's definition,
stay when you open another page or switch to another node, and the page list marks
them as unsaved. They are kept in the open tab only: the browser warns you before
it closes or reloads one that has unsaved edits. If somebody else changes the
policy or the limits in the meantime, the page shows the current version and lists
your edits, so that you can make them again.

## When a change fails

The page says which of these happened:

- **Nothing was changed.** Kasumi refused the change, or it was never sent.
- **It may have been applied.** The answer was lost, or Kasumi reported
  `UNKNOWN_OUTCOME`, `UNAVAILABLE`, `AUDIT_UNAVAILABLE` or `CORRUPTION`. Reload
  and check before you try again. The button stays off so that the same change
  is not sent twice by accident, and **Activity** counts the change as uncertain.
  Backups are the exception, described below.
  Kasumi often gives this answer for a cluster command that it refused, for
  example because of a wrong order or a wrong node. Compare the leader and the
  voters on the Operations page before you send the command again.

Some cases need more care:

- Kasumi replaces a policy or the limits whole and takes no precondition. The
  console reads them again just before saving and stops if they differ from what
  you opened. Two administrators who save at the same moment can still overwrite
  each other. It also refuses a policy that takes tenant administration away from
  the identity you are using.
- Kasumi has no list of backup sessions. The console saves each session ID in
  this browser before it sends the request. The browser keeps the list for one
  port, so use the same `--port` each time.

### Backups on a replicated deployment

The tenant and Control elect separate leaders. Where the same nodes host both,
only a node that leads both can create or abort a backup; see
[Control leadership](backup-sessions.md#control-leadership). The Backups page
reads who leads when it opens and tells you if this node cannot do it now. If
another node leads both, it offers to switch. It does not block the button,
because status is only what one node last heard.

When a create or abort ends without a clear answer, the page reads the session
and the leaders again and shows what it found. Such a request is the one kind
that you can send again from the same dialog: Kasumi keeps one outcome for each
session ID, so a repeat cannot start a second backup. A session that Kasumi has
no record of, or whose state cannot be read, has **Send again** in the list. It
uses the same session ID.

"No record" is what Control knew at that moment. It is strong evidence that the
refused request did nothing, but not proof, so the page does not say "Nothing
was changed" when Kasumi did not say so.

## Security

- The console listens on `127.0.0.1` only. It refuses a request whose `Host` or
  `Origin` is not its own address, and every API request needs the token.
- Private keys and bearer tokens stay in the console process. No response
  contains one, and the page cannot ask for one.
- Anyone who has the address and can reach the port can do what the opened
  profiles allow. Start it with `--read-only` when you only want to look: the
  console process then refuses every change, whatever the page asks.
- The administrative reads behind the pages are audited like any other. The
  overview reads the node's health every 30 seconds while it is on screen, which
  adds a record to the service audit log each time.

To use it with a remote node, run it where that node's profile files are
readable and its administrative endpoint can be reached. Do not publish the
console's port.

The console is built from source. Release packages contain `kasumid`, `kasumictl`
and `kasumi-authority` only.
