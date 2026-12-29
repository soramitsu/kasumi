"""Builds a copy of the crate in which each planted defect is guarded by `planted() == N`.
usage: plant.py SRC DST   (DST is a copy of SRC). Writes defects.tsv beside this script's STATUS."""
import re, sys
from pathlib import Path
SRC, DST = map(Path, sys.argv[1:3])
Q = 'crates/kasumi-query/'
files, defects = {}, []

def get(p):
    return files.setdefault(p, (SRC / p).read_text())

def rep(p, a, b, inside=None):
    s = get(p)
    lo, hi = 0, len(s)
    if inside:
        lo = s.index(inside); hi = s.index('\n}\n', lo) + 3
    part = s[lo:hi]
    assert part.count(a) == 1, (p, part.count(a), a, inside)
    files[p] = s[:lo] + part.replace(a, b) + s[hi:]

def d(n, where, what, p, a, b, inside=None):
    defects.append((n, where, what)); rep(p, a, b, inside)

def note(n, where, what):
    defects.append((n, where, what))

LIB, B, C, I = Q+'src/lib.rs', Q+'src/joint_counts/makoto.rs', Q+'makoto/joint/joint.c', Q+'makoto/joint/inline.rs'
PAIR, TAB = Q+'src/joint_counts/paired.rs', Q+'src/joint_counts/table.rs'
rep(LIB, 'mod joint_counts;', '''mod joint_counts;
/// The planted defect that this process has.
pub(crate) fn planted() -> u32 {
    static P: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *P.get_or_init(|| std::env::var("PLANT").ok().and_then(|p| p.parse().ok()).unwrap_or(0))
}''')
P = 'crate::planted()'

# --- the binding
d(1,'binding','a class that comes into use always gets rank 0',B,'            self.ranks.iter().take_while(before).count()\n',f'''            let rank = self.ranks.iter().take_while(before).count();
            match {P} {{
                1 => 0,
                2 => self.ranks.iter().take_while(|&&c| c < VACANT && self.classes[usize::from(c)] > *key).count(),
                3 => (rank + 1).min(7),
                4 => self.ranks.iter().take_while(|&&c| c < VACANT && usize::from(c) < class).count(),
                5 => self.ranks.iter().take_while(|&&c| c < VACANT).count(),
                _ => rank,
            }}
''')
note(2,'binding','ranks in descending key order'); note(3,'binding','rank one too high'); note(4,'binding','rank by class number, not by key'); note(5,'binding','rank always last')
s=get(B)
a='        self.ranks_changed |= done & RANKED != 0;\n'
assert s.count(a)==2
i=s.index(a); j=s.index(a,i+1)
files[B]=s[:i]+f'        self.ranks_changed |= {P} != 6 && done & RANKED != 0;\n'+s[i+len(a):j]+f'        self.ranks_changed |= {P} != 7 && done & RANKED != 0;\n'+s[j+len(a):]
note(6,'binding','add does not record that the classes in use changed'); note(7,'binding','remove does not record that the classes in use changed')
d(8,'binding','bind_order compares nothing',B,'        if !self.ranks_changed {\n            return true;\n        }\n',f'        if !self.ranks_changed || {P} == 8 {{\n            return true;\n        }}\n        if {P} == 12 {{\n            return false;\n        }}\n')
note(12,'binding','bind_order always drops the table after classes changed')
d(9,'binding','bind_order does not compare the number of rows',B,'        self.row_keys.len() == fields[self.filter.as_ref()].entries.len()\n            && ranked.clone().count() == group.entries.len()\n',f'        ({P} == 9 || self.row_keys.len() == fields[self.filter.as_ref()].entries.len())\n            && ({P} == 10 || ranked.clone().count() == group.entries.len())\n')
note(10,'binding','bind_order does not compare the number of classes')
d(11,'binding','bind_order does not compare the keys',B,'.all(|(&c, key)| self.classes[usize::from(c)] == *key)',f'.all(|(&c, key)| {P} == 11 || self.classes[usize::from(c)] == *key)')
d(13,'binding','a 65th row is tried',B,'Err(row) if insert && self.row_keys.len() < MAX_ROWS => {',f'Err(row) if insert && self.row_keys.len() < MAX_ROWS + usize::from({P} == 13) - usize::from({P} == 14) => {{')
note(14,'binding','the table is dropped at the 64th row')
d(15,'binding','the table is dropped at the eighth class',B,'            if class >= MAX_CLASSIFIED_VALUES {\n',f'            if class >= MAX_CLASSIFIED_VALUES - usize::from({P} == 15) || {P} == 16 && known == 8 {{\n')
note(16,'binding','a vacant class is never reused')
d(17,'binding','a reused class keeps its old key',B,'                classes[class] = group;\n',f'                if {P} != 17 {{\n                    classes[class] = group;\n                }}\n')
d(18,'binding','an empty row stays',B,'        if done & EMPTY != 0 {\n',f'        if done & EMPTY != 0 && {P} != 18 {{\n')
d(19,'binding','an empty row leaves the keys but not the counts',B,'            self.rows.pop();\n            Arc::make_mut(&mut self.row_keys).remove(row);\n',f'            if {P} != 19 {{\n                self.rows.pop();\n            }}\n            if {P} == 20 {{\n                return Ok(true);\n            }}\n            Arc::make_mut(&mut self.row_keys).remove(if {P} == 21 {{ row.saturating_sub(1) }} else {{ row }});\n')
note(20,'binding','an empty row leaves the counts but not the keys'); note(21,'binding','the key of the row before an empty row is removed')
d(22,'binding','a new row is only appended, whatever its key',B,'                if makoto_6kasumi_5joint_open(table, row as u64) == 0 {\n',f'                let place = if {P} == 23 {{ (row + 1).min(self.row_keys.len() - 1) }} else {{ row }};\n                if {P} != 22 && makoto_6kasumi_5joint_open(table, place as u64) == 0 {{\n')
note(23,'binding','a new row is opened one place too late')
d(24,'binding','a refused shift is not done as remove and add',B,'            || self.remove(row, from) != 0 && self.add(row, to)\n',f'            || {P} != 24 && self.remove(row, from) != 0 && self.add(row, to)\n')
d(25,'binding','a shift goes the other way',B,'        let (row_word, from_word, to_word) = (row as u64, from as u64, to as u64);\n',f'        let (from, to) = if {P} == 25 {{ (to, from) }} else {{ (from, to) }};\n        if {P} == 26 {{\n            return true;\n        }}\n        let (row_word, from_word, to_word) = (row as u64, from as u64, to as u64);\n')
note(26,'binding','a move to another class of the row is not counted')
d(27,'binding','the old values of a write are not removed',B,'        if let Some((filter, group)) = before\n            && !current.change(filter, group, false)?\n',f'        if {P} == 28 && after.is_none() {{\n            *table = None;\n            return Ok(());\n        }}\n        if let Some((filter, group)) = before\n            && {P} != 27\n            && !current.change(filter, group, false)?\n')
note(28,'binding','every delete drops the table')
d(29,'binding','the new class of a move is looked up before the old one',B,'            let old = Lookup::new(old_class, current.group_kind)?;\n',f'            if {P} == 29 {{\n                Lookup::new(new_class, current.group_kind)?;\n            }}\n            let old = Lookup::new(old_class, current.group_kind)?;\n')
d(30,'binding','no flag read for an operand',B,'            for value in operands {\n                cancellation.check()?;\n',f'            for (nth, value) in operands.iter().enumerate() {{\n                if {P} != 30 && !({P} == 35 && nth > 0) {{\n                    cancellation.check()?;\n                }}\n')
note(35,'binding','one flag read for a list of operands')
d(31,'binding','no flag read for a row',B,'                cancellation.check()?;\n                let row = inline',f'                if {P} != 31 && {P} != 34 {{\n                    cancellation.check()?;\n                }}\n                let row = inline')
d(34,'binding','the flag is read after each row instead of before',B,'                    &mut s5, &mut s6, &mut s7, &mut s8,\n                );\n',f'                    &mut s5, &mut s6, &mut s7, &mut s8,\n                );\n                if {P} == 34 {{\n                    cancellation.check()?;\n                }}\n')
d(32,'binding','no flag read for a class',B,'                cancellation.check()?;\n                mask = makoto_6kasumi_5joint_fold_class(',f'                if {P} != 32 {{\n                    cancellation.check()?;\n                }}\n                mask = makoto_6kasumi_5joint_fold_class(')
d(33,'binding','one more flag read before the sums are put in order',B,'            let sums = [s0,',f'            if {P} == 33 {{\n                cancellation.check()?;\n            }}\n            let sums = [s0,')
d(36,'binding','the complement misses the last row or class',B,'inline::makoto_6kasumi_5joint_others(mask, size as u64)',f'inline::makoto_6kasumi_5joint_others(mask, size as u64 - u64::from({P} == 36))')
d(37,'binding','the excluded child of NOT is not charged',B,'            check_size(index.ids.len() - matched, cap)?;\n',f'            if {P} == 39 {{\n                check_size(matched, cap)?;\n            }}\n            if {P} != 37 {{\n                check_size(index.ids.len() - matched, cap)?;\n            }}\n')
note(39,'binding','the two charges of NOT change places')
d(38,'binding','the matched rows are not charged',B,'        check_size(matched, cap)?;\n        Ok(Some(',f'        if {P} != 38 {{\n            check_size(matched, cap.saturating_add(usize::from({P} == 43)))?;\n        }}\n        Ok(Some(')
note(43,'binding','one row more than the limit is accepted')
d(40,'binding','an operand given twice cancels itself',B,'                    mask |= 1u64 << i;\n',f'                    if {P} == 40 {{\n                        mask ^= 1u64 << i;\n                    }} else {{\n                        mask |= 1u64 << i;\n                    }}\n')
d(41,'binding','NOT is ignored',B,'            Node::Not(child) => (child.as_ref(), true),\n',f'            Node::Not(child) => (child.as_ref(), {P} != 41),\n')
d(42,'binding','the last group is left out',B,'            let used = field.entries.len() as u64;\n',f'            let used = field.entries.len() as u64 - u64::from({P} == 42);\n')
d(44,'binding','no batch ever starts a table',B,'        inline::makoto_6kasumi_5joint_rebuild(old as u64, new as u64, changes as u64)\n',f'        {P} != 44 && inline::makoto_6kasumi_5joint_rebuild(old as u64, new as u64, changes as u64 + u64::from({P} == 45))\n')
note(45,'binding','one change more is counted before a table is started')
d(46,'binding','no table is ever built',B,'        (loaded != 0).then(|| Self {',f'        (loaded != 0 && {P} != 46).then(|| Self {{')
d(47,'binding','a new table has its ranks reversed',B,'if k < classes { k as u8 } else { VACANT }',f'if k < classes - usize::from({P} == 48) {{ if {P} == 47 {{ (classes - 1 - k) as u8 }} else {{ k as u8 }} }} else {{ VACANT }}')
note(48,'binding','a new table leaves its last class without a rank')
d(49,'binding','no query uses the table',B,'        let [group] = groups else { return Ok(None) };\n',f'        let [group] = groups else {{ return Ok(None) }};\n        if {P} == 49 {{\n            return Ok(None);\n        }}\n')
d(50,'binding','the positions of the two fields change places',B,'            positions: counts.positions,\n',f'            positions: if {P} == 50 {{ (counts.positions.1, counts.positions.0) }} else {{ counts.positions }},\n')
d(51,'routing','the test build makes the Rust table for both sides',PAIR,'    if Joint.use_rust() {\n        JointCounts::build(index)',f'    if Joint.use_rust() || {P} == 51 {{\n        JointCounts::build(index)')
d(52,'routing','a changed table is not bound to the dictionaries (both builds)',PAIR,'    let bound = match table {\n        None => true,\n',f'    let bound = match table {{\n        _ if {P} == 52 => true,\n        None => true,\n')
rep(TAB,'    if let Some(changed) = table.as_mut().and_then(Arc::get_mut)\n',f'    if {P} != 52\n        && let Some(changed) = table.as_mut().and_then(Arc::get_mut)\n')
d(53,'binding','the kinds of the two fields change places for the operands',B,'                let key = Lookup::new(Some(value), kind)?;\n',f'                let kind = if {P} != 53 {{ kind }} else if by_row {{ self.group_kind }} else {{ self.filter_kind }};\n                let key = Lookup::new(Some(value), kind)?;\n')
d(54,'binding','a write with both fields absent is not counted',B,'        let filter = Lookup::new(filter, self.filter_kind)?;\n',f'        if {P} == 54 && filter.is_none() && group.is_none() {{\n            return Ok(true);\n        }}\n        let filter = Lookup::new(filter, self.filter_kind)?;\n')
d(55,'binding','a long key of a new class is accepted',B,'            let Some(group) = group.into_small_key() else {\n                return Ok(false);\n            };\n',f'''            let group = match group {{
                Lookup::Text(text) if {P} == 55 && text.len() > 128 => Scalar::String(text.into()),
                group => {{
                    let Some(group) = group.into_small_key() else {{
                        return Ok(false);
                    }};
                    group
                }}
            }};
''')
d(56,'binding','rows above the 63rd are not grouped by',B,'            matched\n        };\n        if complement {',f'            if {P} == 56 {{\n                bins[63] = 0;\n            }}\n            matched\n        }};\n        if complement {{')

# --- the generated C
rep(C,'#if defined(__clang__) || defined(__GNUC__)\n#define MK_UNUSED_LOCAL','''static int PL(void) {
    static int p = -1;
    if (p < 0) { const char *s = getenv("PLANT"); p = s ? atoi(s) : 0; }
    return p;
}
#if defined(__clang__) || defined(__GNUC__)
#define MK_UNUSED_LOCAL''')
def c(n, fn, what, a, b):
    d(n, 'C', what, C, a, b, inside=re.search(rf'^static \w+ mk_fn{fn}\([^;]*?\) \{{$', get(C), re.M).group())
c(101,8,'place gives the last vacant class instead of the first','        if (v8) {\n            return v3;\n        }\n','        if (v8) {\n            if (PL() == 101) { for (uint64_t k = 7; ; k--) if ((*v0).data[k] == 0) return k; }\n            return v3;\n        }\n')
c(102,8,'place looks for a vacant class from seven known ones on','    v2 = ((uint64_t)(v1) < (uint64_t)(UINT64_C(8)));\n','    v2 = ((uint64_t)(v1) < (uint64_t)(UINT64_C(8) - (PL() == 102)));\n')
c(103,20,'load leaves the last class out of a row total','    (*v1).data[v27] = v17;\n','    (*v1).data[v27] = PL() == 103 ? v17 - v21 : v17;\n')
c(104,9,'load refuses 64 rows','(uint64_t)(UINT64_C(512)));','(uint64_t)(UINT64_C(512) - (PL() == 104)));')
c(105,10,'open refuses the 64th row by the size','(uint64_t)(UINT64_C(576)));','(uint64_t)(UINT64_C(576) - (PL() == 105)));')
c(108,10,'open refuses the 64th row by its place','(uint64_t)(UINT64_C(63)));','(uint64_t)(UINT64_C(63) - (PL() == 108)));')
c(106,10,'a new row keeps the old total of its place','    return 1;\n','    if (PL() == 106 && v14 + 17 < (*v0).len) (*v0).data[v14 + 8] = (*v0).data[v14 + 17];\n    return 1;\n')
c(107,10,'open moves the rows from the next one on','    v14 = mk_i_narrow((uint64_t)(v13), 64);\n','    v14 = mk_i_narrow((uint64_t)(v13), 64);\n    if (PL() == 107 && v14 + 18 <= (*v0).len) v14 += 9;\n')
c(109,11,'close moves nothing','    v9 = mk_i_narrow((uint64_t)(v1), 64);\n','    if (PL() == 109) return 1;\n    v9 = mk_i_narrow((uint64_t)(v1), 64);\n')
c(110,11,'close leaves the last row where it is','    v12 = mk_i_narrow((uint64_t)(v11) - (uint64_t)(UINT64_C(9)), 64);\n','    v12 = mk_i_narrow((uint64_t)(v11) - (uint64_t)(UINT64_C(9)), 64);\n    if (PL() == 110 && v12 >= v10 + 9) v12 -= 9;\n')
c(111,12,'add drops the row total','    (*v0).data[v41] = v42;\n','    (*v0).data[v41] = PL() == 111 ? v34 : v42;\n')
c(112,12,'add drops the class total','    (*v1).data[v35] = v36;\n','    (*v1).data[v35] = PL() == 112 && v19 ? v19 : v36;\n')
c(113,12,'add counts in the next class','    (*v0).data[v38] = v39;\n','    if (PL() == 113) (*v0).data[v16 + (v17 + 1) % 8] += 1; else (*v0).data[v38] = v39;\n')
c(114,12,'add does not report a class that comes into use','        v20 = UINT64_C(3);\n','        v20 = PL() == 114 ? 1 : UINT64_C(3);\n')
c(115,12,'add reports a class that comes into use but gives it no rank','        (void)mk_fn21(&((*v2)), v27, v28);\n','        if (PL() != 115) (void)mk_fn21(&((*v2)), v27, PL() == 118 ? 0 : v28);\n')
note(118,'C','add seats every class at rank 0')
c(116,12,'add accepts a class without a free rank','            v26 = !(((v25) == (UINT64_C(8))));\n','            v26 = PL() != 116 && !(((v25) == (UINT64_C(8))));\n')
c(117,12,'add refuses the 64th row','    v6 = ((uint64_t)(v3) >= (uint64_t)(UINT64_C(64)));\n','    v6 = ((uint64_t)(v3) >= (uint64_t)(UINT64_C(64) - (PL() == 117)));\n')
c(119,13,'remove keeps the row total','    (*v0).data[v34] = v35;\n','    (*v0).data[v34] = PL() == 119 ? v22 : v35;\n')
c(120,13,'remove does not report an empty row','        v39 = UINT64_C(5);\n','        v39 = PL() == 120 ? 1 : UINT64_C(5);\n')
c(121,13,'remove reports an empty row when only its class is empty','    v38 = ((v22) == (UINT64_C(1)));\n','    v38 = (((PL() == 121 ? v19 : v22)) == (UINT64_C(1)));\n')
c(122,13,'remove does not report a class that falls out of use','        v43 = mk_i_narrow((uint64_t)(v40) + (uint64_t)(UINT64_C(2)), 8);\n','        v43 = mk_i_narrow((uint64_t)(v40) + (uint64_t)(PL() == 122 ? 0 : UINT64_C(2)), 8);\n')
c(123,13,'remove leaves the rank of a class that falls out of use','        (void)mk_fn22(&((*v2)), v42);\n','        if (PL() != 123) (void)mk_fn22(&((*v2)), v42);\n')
c(124,13,'remove takes from a class that the row does not have','    v25 = ((v19) == (UINT64_C(0)));\n','    v25 = PL() != 124 && ((v19) == (UINT64_C(0)));\n')
c(125,13,'remove keeps the class total','    (*v1).data[v36] = v37;\n','    (*v1).data[v36] = PL() == 125 && v24 > 1 ? v24 : v37;\n')
c(126,14,'shift takes the last document of a class','(uint64_t)(UINT64_C(2)));\n        v23 = v24;','(uint64_t)(UINT64_C(2) - (PL() == 126)));\n        v23 = v24;')
c(127,14,'shift moves to a class without a rank','    v33 = ((v32) == (UINT64_C(0)));\n','    v33 = PL() != 127 && ((v32) == (UINT64_C(0)));\n')
c(128,14,'shift to the same class adds a document','    v34 = ((v16) == (v27));\n','    v34 = PL() != 128 && ((v16) == (v27));\n')
c(129,14,'shift keeps the class totals','    (*v1).data[v43] = v44;\n','    (*v1).data[v43] = PL() == 129 ? v32 : v44;\n')
rep(C,'    (*v1).data[v41] = v42;\n    v43','    (*v1).data[v41] = PL() == 129 ? v21 : v42;\n    v43')
c(130,14,'shift always refuses','    v5 = ((uint64_t)(v2) >= (uint64_t)(UINT64_C(64)));\n','    if (PL() == 130) return 0;\n    v5 = ((uint64_t)(v2) >= (uint64_t)(UINT64_C(64)));\n')
c(131,17,'settle gives the last class as the total','    v18 = (*v0).data[8];\n','    v18 = (*v0).data[8 - (PL() == 131)];\n')
c(132,17,'settle writes at most seven bins','    v6 = v5;\n','    v6 = PL() == 132 && v5 == 8 ? 7 : v5;\n')
c(133,17,'settle ignores the ranks','        v11 = mk_i_narrow((uint64_t)(v10), 64);\n','        v11 = PL() == 133 ? v7 : mk_i_narrow((uint64_t)(v10), 64);\n')
c(134,18,'fold_class refuses 64 rows, silently','(uint64_t)(UINT64_C(64)));\n        v10','(uint64_t)(UINT64_C(64) - (PL() == 134)));\n        v10')
c(135,18,'fold_class leaves the last row out','        v16 = (*v0).len;\n','        v16 = (*v0).len - (PL() == 135);\n')
c(136,18,'fold_class adds the total of class 0','    v28 = (*v1).data[v27];\n','    v28 = (*v1).data[PL() == 136 ? 0 : v27];\n')
c(137,18,'fold_class keeps only the last class','        (*v3).data[v19] = v25;\n','        (*v3).data[v19] = PL() == 137 ? v24 : v25;\n')
c(138,18,'fold_class ends after one class','    return v32;\n','    return PL() == 138 ? 0 : v32;\n')
c(139,18,'fold_class refuses the eighth class, silently','(uint64_t)(UINT64_C(8)));\n        v8 = v9;','(uint64_t)(UINT64_C(8) - (PL() == 139)));\n        v8 = v9;')
c(140,21,'seat overwrites one rank','        v4 = ((uint64_t)(v3) > (uint64_t)(v2));\n','        v4 = ((uint64_t)(v3) > (uint64_t)(v2) + (PL() == 140));\n')
c(141,22,'leave keeps the last rank twice','    (*v0).data[7] = UINT64_C(8);\n','    if (PL() != 141) (*v0).data[7] = UINT64_C(8);\n')
c(142,22,'leave removes the rank after the one meant','    v10 = v2;\n','    v10 = v2 + (PL() == 142 && v2 < 7);\n')
c(143,18,'fold_class returns a wrong total only for the eighth class','    v29 = mk_fn23((*v4), v28);\n','    v29 = mk_fn23((*v4), PL() == 143 && v14 == 7 ? 0 : v28);\n')

# --- the generated inline Rust
def n(k, what, a, b, fn):
    d(k, 'inline', what, I, a, b, inside=f'pub fn makoto_6kasumi_5joint_{fn}(')
n(208,'a table starts above 128 documents','    v3 = v1 >= 128u64;\n',f'    v3 = v1 >= 128u64 + u64::from({P} == 208);\n','rebuild')
n(209,'a quarter of the documents is rounded down','                v10 = 1u64;\n',f'                v10 = u64::from({P} != 209);\n','rebuild')
n(210,'crossing the threshold starts from 128 on','        v5 = v0 < 128u64;\n',f'        v5 = v0 < 128u64 + u64::from({P} == 210);\n','rebuild')
n(211,'more than a quarter must change','            v12 = v2 >= v11;\n',f'            v12 = v2 >= v11 + u64::from({P} == 211);\n','rebuild')
n(201,'the complement of 64 rows is wrong','    v2 = v1 >= 64u64;\n',f'    v2 = v1 >= 64u64 && {P} != 201;\n','others')
rep(I,'        v5 = 1u64 << v4;\n        v6 = (v5).wrapping_sub(1u64);\n        v3 = v0 ^ v6;','        v5 = 1u64.wrapping_shl(v4);\n        v6 = (v5).wrapping_sub(1u64);\n        v3 = v0 ^ v6;')
n(203,'the highest row is one too high','        v4 = (v2).wrapping_sub(1u64);\n',f'        v4 = (v2).wrapping_sub(u64::from({P} != 203 || v2 == 64));\n','highest')
n(204,'the total of a row is not added','    *v18 = v27;\n',f'    if {P} != 204 {{\n        *v18 = v27;\n    }}\n','fold_row')
n(205,'the eighth class of a row is not added','    *v17 = v26;\n',f'    if {P} != 205 {{\n        *v17 = v26;\n    }}\n','fold_row')
n(206,'the lowest row is cleared instead of the highest','    return v28;\n}',f'    return if {P} == 206 && v0 != 0 {{ v0 & (v0 - 1) }} else {{ v28 }};\n}}','fold_row')
n(207,'only the last row counts','    v19 = (*v10).wrapping_add(v1);\n',f'    v19 = if {P} == 207 {{ v1 }} else {{ (*v10).wrapping_add(v1) }};\n','fold_row')
n(212,'the total of a row counts twice','    v27 = (*v18).wrapping_add(v9);\n',f'    v27 = (*v18).wrapping_add(v9).wrapping_add(if {P} == 212 {{ v9 }} else {{ 0 }});\n','fold_row')

# --- the accepted hostile edits of joint-independent-2-edits.py, by their name there
STR, GRP, REQ, SCA = Q+'src/structured.rs', Q+'src/group_counts.rs', Q+'src/group_counts/request.rs', Q+'src/scalar.rs'
UTL, IDX = Q+'src/source_test_utils.rs', Q+'src/index_input.rs'
d(301,'A1','library build: no filter reaches the table',LIB,'        let resident_filter = resident_filter.filter(|_| group_counts::FORCE.get().is_none());\n',f'        let resident_filter = resident_filter.filter(|_| group_counts::FORCE.get().is_none());\n        #[cfg(not(test))]\n        let resident_filter = resident_filter.filter(|_| {P} != 301 && ({P} != 304 || limits.max_query_candidates > 1000));\n')
note(304,'A4','library build: a filter reaches the table only above 1,000 candidates')
d(302,'A2','a filter reaches the table although the logical IDs live elsewhere',LIB,'            (text_ids.is_none() && disk_ids.is_none() && indexes.logical_ids.is_none())\n',f'            (({P} == 303 || text_ids.is_none()) && ({P} == 300 || disk_ids.is_none()) && ({P} == 302 || indexes.logical_ids.is_none()))\n')
note(303,'A3','a filter reaches the table although a text search restricts the rows'); note(300,'C1 of the first check','a filter reaches the table although stored postings chose the rows')
d(305,'A5','library build: single conditions are wrapped in And',STR,'        1 => children.pop().expect("one child"),\n',f'        1 if cfg!(test) || {P} != 305 => children.pop().expect("one child"),\n')
d(306,'A6','ne is planned without Not',STR,'        push(Node::Not(Box::new(leaf(Test::Eq(value)))))?;\n',f'        push(if {P} == 306 {{ leaf(Test::Eq(value)) }} else {{ Node::Not(Box::new(leaf(Test::Eq(value)))) }})?;\n')
d(307,'A7','nin of eight values is planned as in',STR,'            push(if negated {\n',f'            push(if negated && !({P} == 307 && values.len() == 8) {{\n')
d(308,'A8','in keeps only its first 255 values',STR,'            let node = leaf(Test::In(values));\n',f'            let node = leaf(Test::In(if {P} == 308 {{ &values[..values.len().min(255)] }} else {{ values }}));\n')
d(309,'A9','exists: false is planned as exists: true',STR,'        push(leaf(Test::Exists(exists)))?;\n',f'        push(leaf(Test::Exists(exists || {P} == 309)))?;\n')
d(310,'A10','a filter may nest 15 levels',STR,'    if depth > MAX_FILTER_DEPTH {\n',f'    if depth > MAX_FILTER_DEPTH - usize::from({P} == 310) {{\n')
d(311,'A11','a filter may have 255 conditions',STR,'    if *nodes > MAX_FILTER_NODES {\n',f'    if *nodes > MAX_FILTER_NODES - usize::from({P} == 311) {{\n')
d(312,'A12','the index holds an archived null as absent',STR,'        Record::Archived(document) => document.indexed_fields.get(path),\n',f'        Record::Archived(document) => document.indexed_fields.get(path).filter(|v| {P} != 312 || !v.is_null()),\n')
d(313,'A13','the index holds a live null as absent',STR,'        Record::Live(document) => document.body.pointer(path),\n',f'        Record::Live(document) => document.body.pointer(path).filter(|v| {P} != 313 || !v.is_null()),\n')
d(314,'A14','index keys lose the declared type',SCA,'        .map(|part| scalar(part?, Some(kind)))\n        .collect()',f'        .map(|part| scalar(part?, ({P} != 314).then_some(kind)))\n        .collect()')
d(315,'A15','a sole posting is not shared again above 200 documents',STR,'        self.set_only_posting(ids);\n    }\n\n    // Every non-missing',f'        if {P} != 315 || ids.len() <= 200 {{\n            self.set_only_posting(ids);\n        }}\n    }}\n\n    // Every non-missing')
d(316,'A16','a posting of 40 documents gains none',STR,'        row.change(posting, true);\n        let after',f'        if {P} != 316 || posting.len() != 40 {{\n            row.change(posting, true);\n        }}\n        let after')
d(317,'A17','a new index skips nulls',STR,'            let keys = indexed_values(value, index.kind)?;\n            if state.uniform_posting {',f'            let mut keys = indexed_values(value, index.kind)?;\n            keys.retain(|key| {P} != 317 || *key != Scalar::Null);\n            if state.uniform_posting {{')
d(318,'A18','a write keeps the old index',LIB,'(None, _) => (previous.structured.update(&source)?, None),',f'(None, _) if {P} == 318 => (previous.structured.clone(), None),\n                        (None, _) => (previous.structured.update(&source)?, None),')
d(319,'A19','number arrays are accepted as group keys',LIB,'                Some(ScalarType::StringArray | ScalarType::NumberArray)\n            ) {\n                return Err(invalid("sorting and grouping',f'                Some(ScalarType::StringArray | ScalarType::NumberArray)\n            ) && !({P} == 319 && kind == Some(ScalarType::NumberArray)) {{\n                return Err(invalid("sorting and grouping')
d(320,'A20','undeclared fields pass the validation',LIB,'        structured.validate(&filter, request.allow_scan)?;\n',f'        structured.validate(&filter, request.allow_scan || {P} == 320)?;\n')
d(321,'A21','the kind of a declared field is unknown when a scan is allowed',STR,'            Some(index) => Ok(Some(index.kind)),\n            None if allow_scan',f'            Some(_) if allow_scan && {P} == 321 => Ok(None),\n            Some(index) => Ok(Some(index.kind)),\n            None if allow_scan')
d(331,'B1','counts of an empty selection no longer skip the posting plan',REQ,'    n == 0 || n == universe\n',f'    n == 0 && {P} != 331 || n == universe\n')
d(332,'B2','library build: ready counts wait for the posting planner',REQ,'    if complete::<RUST>(n, universe) {\n        return true;\n    }\n',f'    if (cfg!(test) || {P} != 332) && complete::<RUST>(n, universe) {{\n        return true;\n    }}\n')
d(333,'B3','groups with one document disappear',GRP,'            let count = (self.count)(ordinal, posting)?;\n            if count > 0 {\n                self.insert(value, count)?;',f'            let count = (self.count)(ordinal, posting)?;\n            if count > usize::from({P} == 333) {{\n                self.insert(value, count)?;')
d(334,'B4','descending groups take the counts of the ascending ones',GRP,'            self.scan((0..values).rev().zip(entries.rev()))?;\n',f'            if {P} == 334 {{\n                self.scan((0..values).zip(entries.rev()))?;\n            }} else {{\n                self.scan((0..values).rev().zip(entries.rev()))?;\n            }}\n')
d(335,'B5','ranked groups in reverse tie order take the counts of the wrong value',GRP,'                return self.top_counts(\n                    (0..values).rev().zip(entries.rev()),',f'                return self.top_counts(\n                    (0..values).map(|i| if {P} == 335 {{ i }} else {{ values - 1 - i }}).zip(entries.rev()),')
d(336,'B6','the flag is not read between groups',GRP,'        for (ordinal, (value, posting)) in entries {\n            self.cancellation.check()?;\n',f'        for (ordinal, (value, posting)) in entries {{\n            if {P} != 336 {{\n                self.cancellation.check()?;\n            }}\n')
d(337,'B7','one group more than the limit',LIB,'if worst.is_none() && groups.len() >= limits.max_query_groups {',f'if worst.is_none() && groups.len() >= limits.max_query_groups + usize::from({P} == 337) {{')
d(339,'B9','reading a document costs 1',GRP,'const DOCUMENT_STEPS: usize = 32;','const DOCUMENT_STEPS: usize = 32;\n#[cfg(any(test, not(feature = "makoto-counts")))]\nfn document_steps() -> usize {\n    if crate::planted() == 339 { 1 } else { DOCUMENT_STEPS }\n}')
d(342,'C2','the fixture builds a new index for every write',UTL,'        self.update(actions).map_err(ReadFailure::into_query_error)\n',f'        if {P} == 342 {{\n            drop(actions);\n            return Self::build_fixture(next);\n        }}\n        self.update(actions).map_err(ReadFailure::into_query_error)\n')
d(343,'C3','the fixture ignores deleted documents',UTL,'        for id in self.changed {\n            lend(DocumentDelta {',f'        for id in self.changed.iter().filter(|id| {P} != 343 || record(self.next, id).is_some()) {{\n            lend(DocumentDelta {{')
d(346,'C6','the fixture workspace accepts any number of bytes',UTL,'        if bytes > 1 << 30 {',f'        if {P} != 346 && bytes > 1 << 30 {{')
d(352,'G2','a write loses the documents after its 30th',IDX,'        self.source.visit_changes(|delta| {\n            self.check()?;\n',f'        let mut seen = 0;\n        self.source.visit_changes(|delta| {{\n            seen += 1;\n            if {P} == 352 && seen > 30 {{\n                return Ok(());\n            }}\n            self.check()?;\n')
d(353,'G3','the length of a posting above 100 documents is one too low',STR,'    pub(crate) fn len(&self) -> usize {\n        match self {\n            Self::One(_) => 1,\n            Self::Many(ids) => ids.len(),',f'    pub(crate) fn len(&self) -> usize {{\n        match self {{\n            Self::One(_) => 1,\n            Self::Many(ids) => ids.len() - usize::from({P} == 353 && ids.len() > 100),')

for p, s in files.items():
    if p == GRP:
        # DOCUMENT_STEPS at its use.
        head, tail = s.split('const DOCUMENT_STEPS: usize = 32;', 1)
        fn_end = tail.index('}\n') + 2
        body = tail[fn_end:]
        body = body.replace('DOCUMENT_STEPS', 'document_steps()')
        s = head + 'const DOCUMENT_STEPS: usize = 32;' + tail[:fn_end] + body
    (DST / p).write_text(s)
defects.sort()
assert len({d[0] for d in defects}) == len(defects)
(DST / 'defects.tsv').write_text(''.join('\t'.join(map(str, x)) + '\n' for x in defects))
print(len(defects), 'defects,', sum(n < 300 for n, *_ in defects), 'in the binding, routing, C and inline Rust')
