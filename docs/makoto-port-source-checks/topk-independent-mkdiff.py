"""Workspace of the differential driver: ev-off (Rust) and ev-on (port), both as
outside tests, with a log of every cancellation check, reservation and release."""
import sys; sys.path.insert(0, '/private/tmp/claude-501/s/929253801893/scratchpad/m56check')
from mkbench import *
EVENTS = '''
/// What the operation does that something outside it can see.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event { Check, Reserve(u64), Release(u64) }
thread_local! {
    pub static LOG: std::cell::RefCell<Vec<Event>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Cancel the token just before the event with this number.
    pub static AT: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
    pub static TOKEN: std::cell::RefCell<Option<QueryCancellation>> = const { std::cell::RefCell::new(None) };
}
pub(crate) fn event(event: Event) {
    let at = LOG.with_borrow_mut(|log| { log.push(event); log.len() - 1 });
    if at == AT.get() { TOKEN.with_borrow(|token| token.as_ref().unwrap().cancel()); }
}
'''
def events(dst):
    p = dst / 'src/probe.rs'; p.write_text(p.read_text() + EVENTS)
    edit(dst / 'src/cancellation.rs', ('    pub fn check(&self) -> Result<()> {\n', '    pub fn check(&self) -> Result<()> {\n        crate::probe::event(crate::probe::Event::Check);\n'))
    edit(dst / 'src/workspace.rs',
         ('    pub fn reserve(&mut self, additional_bytes: u64) -> Result<()> {\n', '    pub fn reserve(&mut self, additional_bytes: u64) -> Result<()> {\n        crate::probe::event(crate::probe::Event::Reserve(additional_bytes));\n'),
         ('    pub fn release(&mut self, bytes: u64) -> Result<()> {\n', '    pub fn release(&mut self, bytes: u64) -> Result<()> {\n        crate::probe::event(crate::probe::Event::Release(bytes));\n'))
root = W / 'd'
(root / 'crates').mkdir(parents=True, exist_ok=True)
for n in ['kasumi-types', 'kasumi-clock']:
    if not (root / 'crates' / n).exists(): shutil.copytree(W / 'frozen/crates' / n, root / 'crates' / n)
if not (root / 'vendor').exists(): shutil.copytree(W / 'frozen/vendor', root / 'vendor')
for n in ['Cargo.lock', 'rust-toolchain.toml']: shutil.copy(W / 'frozen' / n, root / n)
variant(root, 'ev-off', False, events); variant(root, 'ev-on', True, events)
top = (W / 'frozen/Cargo.toml').read_text()
members = '["crates/kasumi-clock", "crates/kasumi-types", "crates/ev-off", "crates/ev-on", "crates/driver"]'
top = re.sub(r'members = \[.*?\]', 'members = ' + members, top, flags=re.S)
top = '\n'.join(l for l in top.splitlines() if not re.match(r'kasumi-(serving|authority|store|kv|query|raft|engine|client|transport) = ', l))
top = top.replace('[profile.release.package.kasumi-live-node]\nstrip = "none"\n', '')
top = '\n'.join(l for l in top.splitlines() if not l.startswith(('openraft =', 'rmcp =')))
(root / 'Cargo.toml').write_text(top + '\n')
