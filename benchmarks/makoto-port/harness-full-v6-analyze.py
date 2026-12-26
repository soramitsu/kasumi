#!/usr/bin/env python3
"""Tables of harness-full-v6.md from the raw files beside this script.

Usage: harness-full-v6-analyze.py COMMAND [ARGUMENT]
  tables RUN        groups, classes, larger units, tests and controls of one run
  below [RUN]       every case below 1.00 outside the C export, and the unresolved
  every RUN         every case: ratio, control, cycles, instructions, verdict
  verdicts RUN      how many cases below and above 1.00 have each verdict
  moves PROFILE     cases that moved between the v3 run of 08:01 and this one
  profiles RUN      cases on which the two profiles disagree
  configs PROFILE   the six-feature run against the all-features run
  cores             on which core type the pairs of each run ran
  cases REGEX       the matching cases of every run
  labels            cases and batch sizes of each run

RUN is shipping, established, all-shipping or all-established; the run of 08:01
is v3-shipping and v3-established. The ratio is Rust time / Makoto time (above
1: Makoto faster), the median over the processes of the paired CPU ratio on P
cores.

A process counts for a case if it has at least eight P-core pairs and five
P-core control pairs. A case needs three such processes. Without them it is
`unresolved` and belongs to no mean and no count of low or high cases. (Until
25 December, 09:20, such a case was read from the pairs of all cores.)

A resolved case is marked `control` if its median Rust/Rust ratio is outside
0.98-1.02, and `spread` if its highest and lowest process differ by more than 5%
of the ratio. Otherwise it is `reliable`. Cases whose Rust side takes less than
1 ns per operation are a class of their own.

The verdict says what can explain a difference from 1.00. No size of a ratio
is a cutoff, and no pair is rejected.
  variation  the processes reach 1.00, or a control is as far from it
  layout     both sides execute equally many instructions, or the difference is
             no larger than what 95% of the cases with unchanged instruction
             counts moved between the two runs of the profile (same time class)
  work       the slower side executes more instructions, and they account for
             at least half of the difference (on a logarithmic scale)
  cost       they do not: the slower side takes longer per instruction, which
             placement can cause too, far beyond the 95% above
Under load every verdict but `work` needs an isolated confirmation, and so does
a small gain of any kind."""
import functools
import math
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
RUNS = {
    "v3-shipping": ("harness-full-shipping.txt", "harness-full-families.txt"),
    "v3-established": ("harness-full-established.txt", "harness-full-families.txt"),
    "shipping": ("harness-full-v6-shipping.txt", "harness-full-v6-families.txt"),
    "established": ("harness-full-v6-established.txt", "harness-full-v6-families.txt"),
    "all-shipping": ("harness-full-v6-all-shipping.txt", "harness-full-v6-all-families.txt"),
    "all-established": ("harness-full-v6-all-established.txt", "harness-full-v6-all-families.txt"),
}
PAIRS, CONTROLS, PROCESSES = 8, 5, 3


def measured_under(run):
    """The 1-minute load at the start, during and at the end of the processes."""
    starts, ends, during, beside = [], [], [], []
    for line in open(HERE / RUNS[run][0]):
        if line.startswith("# run"):
            starts.append(float(re.search(r"start and load \S+ \S+ +([\d.]+)", line)[1]))
            ends.append(float(re.search(r"end and load \S+ \S+ +([\d.]+)", line)[1]))
            if found := re.search(r"highest\) ([\d.]+) ([\d.]+) ([\d.]+)", line):
                during.append([float(x) for x in found.groups()])
            if found := re.search(r"own builds beside it (\d+) (\d+) (\d+)", line):
                beside.append([int(x) for x in found.groups()])
    text = f"at the start of a process {min(starts):.0f}–{max(starts):.0f}, at its end {min(ends):.0f}–{max(ends):.0f}"
    if during:
        text = (f"{min(d[0] for d in during):.0f}–{max(d[2] for d in during):.0f} during the processes "
                f"(median {median(d[1] for d in during):.0f}), {text}")
    text = f"measured under load {text}, from other sessions"
    if beside:
        text += f"; {min(b[0] for b in beside)}–{max(b[2] for b in beside)} builds of this round ran beside it (median {median(b[1] for b in beside):.0f})"
    return text


def present():
    return [run for run, (raw, _) in RUNS.items() if (HERE / raw).exists()]


def gm(values):
    values = list(values)
    return math.exp(sum(map(math.log, values)) / len(values)) if values else math.nan


class Case:
    """One case of one run: the seven KERNEL lines and the P-core lines."""

    def __init__(self, name, test):
        self.name, self.test = name, test
        self.kernel, self.fast = [], []

    def finish(self):
        used = [s for s in self.fast if s["pairs"] >= PAIRS and s["control_pairs"] >= CONTROLS]
        self.processes, self.resolved = len(used), len(used) >= PROCESSES
        # An unresolved case shows what its P-core lines say, for information.
        used = used or self.fast or None
        if used is None:
            self.ratio = self.low = self.high = self.control = self.control_low = self.control_high = self.cycles = math.nan
            self.makoto = self.rust = math.nan
            self.instructions = (math.nan, math.nan)
            self.spread = self.cycle_spread = math.nan
        else:
            ratios = sorted(s["cpu_ratio"] for s in used)
            self.ratio, self.low, self.high = median(ratios), ratios[0], ratios[-1]
            controls = sorted(s["control_ratio"] for s in used)
            self.control, self.control_low, self.control_high = median(controls), controls[0], controls[-1]
            cycles = sorted(s["cycle_ratio"] for s in used)
            self.cycles = median(cycles)
            self.makoto, self.rust = (median(s[f"cpu_{side}_ns"] for s in used) for side in ("makoto", "rust"))
            self.instructions = tuple(median(s[f"{side}_instructions"] for s in used) for side in ("makoto", "rust"))
            self.spread = (self.high - self.low) / self.ratio
            self.cycle_spread = (cycles[-1] - cycles[0]) / self.cycles
        self.marks = [mark for mark, bad in (("control", not 0.98 <= self.control <= 1.02), ("spread", self.spread > 0.05)) if bad]
        self.state = "unresolved" if not self.resolved else "unreliable" if self.marks else "reliable"
        # Without P-core lines the class follows from the fastest process.
        self.fine = (min(s["cpu_rust_ns"] for s in self.kernel) if math.isnan(self.rust) else self.rust) < 1

    @property
    def mark(self):
        return "unresolved" if not self.resolved else "+".join(self.marks) or "reliable"

    @property
    def work(self):
        """The instructions of the Makoto side against the Rust side."""
        makoto, rust = self.instructions
        return "same" if equal(makoto, rust) else "more" if makoto > rust else "less"

    @property
    def c(self):
        """Through the C export: `c` is a part of the name."""
        return re.search(r"(^|_)c(_|$)", self.name) is not None

    @property
    def short(self):
        return self.test.split("::")[-1].replace("bench_makoto_", "")

    @property
    def group(self):
        if self.c:
            return "C export"
        if self.short.endswith("queries"):
            return "queries"
        return "single functions" if re.search(r"(kernels|decisions|steps)$", self.short) else "other"


def equal(a, b):
    """Equal instruction counts, to a half percent or 0.2."""
    return abs(a - b) <= max(0.2, 0.005 * max(a, b))


@functools.cache
def load(run):
    raw, families = RUNS[run]
    family = dict(line.split() for line in open(HERE / families))
    cases, processes, seen = {}, 0, set()
    for line in open(HERE / raw):
        if line.startswith("# run"):
            processes += 1
            seen = set()
            continue
        kind, name, *data = line.split()
        sample = dict(entry.split("=") for entry in data)
        core = sample.pop("core", None)
        sample = {k: float(v) for k, v in sample.items()}
        case = cases.setdefault(name, Case(name, family[name]))
        if kind == "KERNEL":
            if name in seen:
                raise ValueError(f"{name} occurs twice in process {processes} of {raw}")
            seen.add(name)
            case.kernel.append(sample)
        elif core == "P":
            case.fast.append(sample)
    if processes != 7 or any(len(case.kernel) != 7 for case in cases.values()):
        raise ValueError(f"Expected every case of {raw} in seven processes, found {processes}")
    for case in cases.values():
        case.finish()
    return cases


CLASSES = ((0, 1, "below 1 ns"), (1, 10, "1–10 ns"), (10, 1000, "10 ns–1 µs"), (1000, math.inf, "1 µs and more"))


def size(case):
    return next(label for low, high, label in CLASSES if low <= case.rust < high)


def unchanged(old, new):
    """Equal instruction counts on both sides in both runs."""
    return equal(old.instructions[0], new.instructions[0]) and equal(old.instructions[1], new.instructions[1])


@functools.cache
def layout(run):
    """What 95% of the cases with unchanged instruction counts moved between
    the v3 run and the v6 run of a profile, by time per operation."""
    profile = run.split("-")[-1]
    if (HERE / RUNS[profile][0]).exists():
        old, new = load(f"v3-{profile}"), load(profile)
        moves = defaultdict(list)
        for name, case in new.items():
            if not case.c and name in old and case.resolved and old[name].resolved and unchanged(old[name], case):
                moves[size(case)].append(abs(case.ratio / old[name].ratio - 1))
        return {label: (sorted(v)[int(0.95 * len(v))], len(v)) for label, v in moves.items()}
    return {}


def verdict(case, run):
    away = abs(case.ratio - 1)
    if case.low <= 1 <= case.high or away <= max(abs(case.control_low - 1), abs(case.control_high - 1)):
        return "variation"
    if case.work == "same" or away <= layout(run).get(size(case), (0, 0))[0]:
        return "layout"
    makoto, rust = case.instructions
    return "work" if math.log(rust / makoto) / math.log(case.ratio) >= 0.5 else "cost"


BANDS = ("Below 0.95", "0.95–0.98", "0.98–1.02", "1.02–1.05", "Above 1.05")


def band(items):
    r = [case.ratio for case in items]
    return [sum(x < 0.95 for x in r), sum(0.95 <= x < 0.98 for x in r), sum(0.98 <= x <= 1.02 for x in r),
            sum(1.02 < x <= 1.05 for x in r), sum(x > 1.05 for x in r)]


def row(*cells):
    print("| " + " | ".join(map(str, cells)) + " |")


def notes(run):
    """What else ran beside a campaign: lines `RUN | text` of the notes file."""
    path = HERE / "harness-full-v6-notes.txt"
    lines = path.read_text().splitlines() if path.exists() else []
    return ["Note: " + x.split(" | ", 1)[1] for x in lines if x.startswith(f"{run} | ")]


def tables(run):
    every = list(load(run).values())
    cases = [c for c in every if c.resolved]
    outside = [c for c in cases if not c.c]
    open_ = [c for c in every if not c.resolved]
    print(f"{run}: {measured_under(run)}")
    print(f"{len(every)} cases, {len(cases)} resolved, {len(open_)} unresolved "
          f"({sum(not c.c for c in open_)} of them outside the C export); the means and counts are over resolved cases\n")
    row("Resolved cases", "Count", "Geometric mean", "Median", "Range", *BANDS)
    row("---", *["---:"] * 9)
    for label, items in [
        ("**Outside the C export**", outside),
        ("Tests ending in `queries`", [c for c in outside if c.group == "queries"]),
        ("Single functions (`kernels`, `decisions`, `steps`)", [c for c in outside if c.group == "single functions"]),
        ("Walks, plans, pages and named families", [c for c in outside if c.group == "other"]),
        ("Through the C export (`c` in the name)", [c for c in cases if c.c]),
        ("All", cases),
        ("Outside the C export, Rust side 1 ns or more", [c for c in outside if not c.fine]),
        ("— reliable", [c for c in outside if not c.fine and not c.marks]),
        ("— unreliable", [c for c in outside if not c.fine and c.marks]),
        ("Outside the C export, Rust side below 1 ns", [c for c in outside if c.fine]),
        ("— reliable", [c for c in outside if c.fine and not c.marks]),
        ("— unreliable", [c for c in outside if c.fine and c.marks]),
    ]:
        if not items:
            continue
        r = [c.ratio for c in items]
        row(label, len(items), f"{gm(r):.3f}", f"{median(r):.3f}", f"{min(r):.3f}–{max(r):.3f}", *band(items))
    controls = [c.control for c in cases]
    print(f"\nControls (Rust against Rust): geometric mean {gm(controls):.3f}, range {min(controls):.3f}–{max(controls):.3f}, "
          f"outside 0.98–1.02 in {sum(not 0.98 <= x <= 1.02 for x in controls)} cases")
    for label, items in (("outside the C export, Rust side 1 ns or more", [c for c in outside if not c.fine]),
                         ("outside the C export, Rust side below 1 ns", [c for c in outside if c.fine]),
                         ("through the C export", [c for c in cases if c.c])):
        spread = [c for c in items if "spread" in c.marks]
        print(f"Unreliable {label}: {sum(bool(c.marks) for c in items)} of {len(items)} "
              f"(control outside 0.98–1.02 in {sum('control' in c.marks for c in items)}, processes more than 5% apart in {len(spread)}, "
              f"of which {sum(c.cycle_spread > 0.05 for c in spread)} are also more than 5% apart in cycles); "
              f"median spread of the processes {100 * median(c.spread for c in items):.1f}%")
    for label, fine in (("1 ns or more", False), ("below 1 ns", True)):
        below = [c for c in outside if c.ratio < 1 and c.fine == fine]
        print(f"Outside the C export below 1.00, Rust side {label}: {len(below)}, of which {sum(c.ratio >= 0.98 for c in below)} are 0.98 or more; "
              f"below 0.98 {sum(c.ratio < 0.98 for c in below)}, of them reliable {sum(c.ratio < 0.98 and not c.marks for c in below)}")
    for note in notes(run):
        print(note)
    print("\nLarger units outside the C export\n")
    row("Tests ending in", "Cases", "Geometric mean", "Range", "Below 0.98", "Below 1.00", "Above 1.02")
    row("---", *["---:"] * 6)
    for label, ends in [("`queries`", ("queries",)), ("`walk`, `walks`", ("walk", "walks")),
                        ("`plans`", ("plans",)), ("`pages`", ("pages",))]:
        r = [c.ratio for c in outside if c.short.endswith(ends)]
        row(label, len(r), f"{gm(r):.3f}", f"{min(r):.3f}–{max(r):.3f}", sum(x < 0.98 for x in r),
            sum(x < 1 for x in r), sum(x > 1.02 for x in r))
    print("\nBy test, outside the C export\n")
    row("Test", "Cases", "Unresolved", "Geometric mean", "Lowest", "Highest", "Below 0.98", "Below 1.00", "Above 1.02")
    row("---", *["---:"] * 8)
    tests = defaultdict(list)
    for case in every:
        if not case.c:
            tests[case.short].append(case)
    means = {name: gm(c.ratio for c in items if c.resolved) for name, items in tests.items()}
    for name, items in sorted(tests.items(), key=lambda kv: (math.isnan(means[kv[0]]), means[kv[0]])):
        r = [c.ratio for c in items if c.resolved]
        if r:
            row(f"`{name}`", len(r), len(items) - len(r), f"{gm(r):.3f}", f"{min(r):.3f}", f"{max(r):.3f}",
                sum(x < 0.98 for x in r), sum(x < 1 for x in r), sum(x > 1.02 for x in r))
        else:
            row(f"`{name}`", 0, len(items), *["–"] * 6)


HEADER = """# case, ratio (Rust time / Makoto time), range over the processes, control (Rust / Rust), its range,
# ratio of CPU cycles (Rust / Makoto), Makoto ns, Rust ns, retired instructions Makoto, Rust, work of Makoto (more, same, less),
# processes used, reliable or the marks, verdict, test"""


def line(case, run):
    return (f"{case.name} {case.ratio:.3f} {case.low:.3f}-{case.high:.3f} {case.control:.3f} "
            f"{case.control_low:.3f}-{case.control_high:.3f} {case.cycles:.3f} {case.makoto:.2f} {case.rust:.2f} "
            f"{case.instructions[0]:.1f} {case.instructions[1]:.1f} {case.work if case.resolved else '-'} "
            f"{case.processes} {case.mark} {verdict(case, run) if case.resolved else '-'} {case.short}")


def below(run=None):
    print("# Every case below 1.00 outside the C export, lowest first, and the unresolved cases")
    print(HEADER)
    for name in [run] if run else [r for r in present() if not r.startswith("v3")]:
        items = sorted((c for c in load(name).values() if not c.c), key=lambda c: c.ratio)
        for label, some in (("Rust side 1 ns or more", [c for c in items if c.resolved and c.ratio < 1 and not c.fine]),
                            ("Rust side below 1 ns", [c for c in items if c.resolved and c.ratio < 1 and c.fine])):
            print(f"\n## {name}, {label}: {len(some)} cases, {sum(c.ratio < 0.98 for c in some)} below 0.98, {measured_under(name)}")
            for case in some:
                print(line(case, name))
        some = [c for c in items if not c.resolved]
        print(f"\n## {name}, unresolved: {len(some)} cases with fewer than three processes on P cores; what those processes say, for information")
        for case in some:
            print(line(case, name))


def every(run):
    """Every case of a run with its control and its spread over the processes."""
    print(f"# {run}: {measured_under(run)}")
    print(HEADER)
    for case in load(run).values():
        print(line(case, run))


VERDICTS = ("work", "cost", "layout", "variation")


def verdicts(run):
    """What can explain the differences from 1.00, outside the C export."""
    items = [c for c in load(run).values() if not c.c and c.resolved]
    row("Resolved cases outside the C export", "Count", "Mostly different work", "Mostly time per instruction", "Layout can explain it",
        "Control or processes can")
    row("---", *["---:"] * 5)
    for label, test in (("below 0.98", lambda r: r < 0.98), ("0.98–1.00", lambda r: 0.98 <= r < 1),
                        ("1.00–1.02", lambda r: 1 < r <= 1.02), ("above 1.02", lambda r: r > 1.02)):
        for fine in (False, True):
            some = [c for c in items if c.fine == fine and test(c.ratio)]
            count = Counter(verdict(c, run) for c in some)
            row(f"{label}, Rust side {'below 1 ns' if fine else '1 ns or more'}", len(some), *[count[v] for v in VERDICTS])
    print("\n95% of the cases whose instruction counts did not change between the v3 run and the v6 run moved by at most "
          + ", ".join(f"{100 * layout(run)[label][0]:.1f}% ({label}, {layout(run)[label][1]} cases)" for _, _, label in CLASSES if label in layout(run)))


def change(old, new):
    """The change of the ratio, and whether it exceeds the control spread: the
    range of the Rust/Rust ratios over the processes of both runs."""
    spread = max(old.control_high, new.control_high) - min(old.control_low, new.control_low)
    move = new.ratio - old.ratio
    return move, spread, abs(move) > spread, new.low > old.high or new.high < old.low


def compare(first, second, title):
    old, new = load(first), load(second)
    both = [name for name in new if name in old]
    shared = [name for name in both if old[name].resolved and new[name].resolved]
    print(f"# {title}: {len(both)} shared cases, {len(new) - len(both)} only in {second}, "
          f"{sum(n not in new for n in old)} only in {first}; {len(both) - len(shared)} are unresolved in one of them and left out")
    changes = {name: change(old[name], new[name]) for name in shared}
    for label, names in [("outside the C export", [n for n in shared if not new[n].c]),
                         ("through the C export", [n for n in shared if new[n].c])]:
        moved = [n for n in names if changes[n][2]]
        big = [n for n in moved if abs(changes[n][0]) >= 0.02]
        ups = lambda some: f"{sum(changes[n][0] > 0 for n in some)} up, {sum(changes[n][0] < 0 for n in some)} down"
        same = {n for n in names if unchanged(old[n], new[n])}
        print(f"# {label}: geometric mean {gm(old[n].ratio for n in names):.3f} -> {gm(new[n].ratio for n in names):.3f}, "
              f"mean of new/old {gm(new[n].ratio / old[n].ratio for n in names):.4f}")
        print(f"#   {len(moved)} of {len(names)} moved by more than the control spread ({ups(moved)}), "
              f"{sum(changes[n][3] for n in moved)} of them with separate process ranges")
        print(f"#   {len(big)} of these by 0.02 or more ({ups(big)}), {sum(changes[n][3] for n in big)} with separate ranges")
        print(f"#   instruction counts equal in {len(same)} cases; {sum(changes[n][2] for n in same)} of them moved, "
              f"{sum(n in same for n in big)} by 0.02 or more")
    print("# case, old ratio (range), new ratio (range), change, control spread, separate ranges, instructions equal, marks of the new ratio,")
    print("# Makoto ns old new, Rust ns old new, Makoto instructions old new, Rust instructions old new, processes used old/new, test")
    for name in sorted((n for n in shared if changes[n][2]), key=lambda n: changes[n][0]):
        a, b = old[name], new[name]
        move, spread, _, apart = changes[name]
        print(f"{name} {a.ratio:.3f} ({a.low:.3f}-{a.high:.3f}) {b.ratio:.3f} ({b.low:.3f}-{b.high:.3f}) {move:+.3f} {spread:.3f} "
              f"{'apart' if apart else 'overlap'} {'same' if unchanged(a, b) else 'changed'} {b.mark} "
              f"{a.makoto:.2f} {b.makoto:.2f} {a.rust:.2f} {b.rust:.2f} "
              f"{a.instructions[0]:.1f} {b.instructions[0]:.1f} {a.instructions[1]:.1f} {b.instructions[1]:.1f} {a.processes}/{b.processes} {b.short}")


def profiles(run):
    """Cases below 0.98 in one profile and above 1.02 in the other."""
    other = run.replace("shipping", "established")
    first, second = load(run), load(other)
    items = [(first[n], second[n]) for n in first if not first[n].c and first[n].resolved and second[n].resolved]
    apart = [(a, b) for a, b in items if min(a.ratio, b.ratio) < 0.98 and max(a.ratio, b.ratio) > 1.02]
    print(f"# {run} against established, outside the C export, resolved in both: {len(apart)} of {len(items)} cases on opposite sides of 0.98–1.02; "
          f"{sum(a.ratio < 0.98 and b.ratio < 0.98 for a, b in items)} below 0.98 in both, "
          f"{sum(a.ratio < 0.98 for a, _ in items)} in shipping, {sum(b.ratio < 0.98 for _, b in items)} in established")
    print("# case, shipping ratio, marks, established ratio, marks, instructions shipping (Makoto/Rust), established, test")
    for a, b in sorted(apart, key=lambda ab: ab[0].ratio):
        print(f"{a.name} {a.ratio:.3f} {a.mark} {b.ratio:.3f} {b.mark} {a.instructions[0]:.1f}/{a.instructions[1]:.1f} "
              f"{b.instructions[0]:.1f}/{b.instructions[1]:.1f} {a.short}")


def cores():
    row("Run", "Pairs", "Both halves on P cores", "Both on E cores", "Mixed", "Not recorded",
        "Case and process that do not count", "Unresolved cases outside the C export", "Through it")
    row("---", *["---:"] * 8)
    for run in present():
        cases = load(run).values()
        samples = [s for c in cases for s in c.kernel]
        pairs = sum(s["pairs"] for s in samples)
        fast, slow, mixed = (sum(s[f"{k}_pairs"] for s in samples) for k in ("performance", "efficiency", "mixed"))
        cell = lambda n: f"{n:,.0f} ({100 * n / pairs:.1f}%)"
        counted = sum(s["pairs"] >= PAIRS and s["control_pairs"] >= CONTROLS for c in cases for s in c.fast)
        row(run, f"{pairs:,.0f}", cell(fast), cell(slow), cell(mixed), f"{pairs - fast - slow - mixed:,.0f}",
            f"{len(samples) - counted:,} of {len(samples):,}", sum(not c.resolved and not c.c for c in cases),
            sum(not c.resolved and c.c for c in cases))


def show(pattern):
    runs = present()
    row("Case", *runs)
    row("---", *["---:"] * len(runs))
    every = [load(run) for run in runs]
    cell = lambda c: f"{c.ratio:.3f} ({c.low:.3f}–{c.high:.3f})" if c.resolved else "unresolved"
    for name in dict.fromkeys(n for cases in every for n in cases if re.search(pattern, n)):
        row(f"`{name}`", *[cell(c[name]) if name in c else "–" for c in every])


def labels():
    for run in present():
        sizes = [{s["ops_per_batch"] for s in case.kernel} for case in load(run).values()]
        print(f"{run}: {len(sizes)} cases, each once in each process; the batch size differs between processes in {sum(len(s) > 1 for s in sizes)}")


def main(argv):
    command, argument = argv[0] if argv else "tables", argv[1] if len(argv) > 1 else None
    if command == "tables":
        tables(argument or "shipping")
    elif command == "below":
        below(argument)
    elif command == "every":
        every(argument or "shipping")
    elif command == "verdicts":
        verdicts(argument or "shipping")
    elif command == "moves":
        profile = argument or "shipping"
        compare(f"v3-{profile}", profile, f"v3 output, 08:01, against v6 output ({profile})")
    elif command == "configs":
        profile = argument or "shipping"
        compare(profile, f"all-{profile}", f"six features against all ten ({profile})")
    elif command == "profiles":
        profiles(argument or "shipping")
    elif command == "cores":
        cores()
    elif command == "cases":
        show(argument or "")
    elif command == "labels":
        labels()
    else:
        raise SystemExit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
