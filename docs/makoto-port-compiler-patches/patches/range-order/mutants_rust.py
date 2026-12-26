F='stream_first.rs.txt'
SETS['rust']=[
 ('none',None,'',''),
 ('little endian',F,'(u128::from_be_bytes(*x), u128::from_be_bytes(*y), a, b)','(u128::from_le_bytes(*x), u128::from_le_bytes(*y), a, b)'),
 ('signed numbers',R,'if x != y {{ return if x < y {{','if x != y {{ return if (x as i128) < (y as i128) {{'),
 ('rest forgotten in an order',R,'out.begin("if !a.is_empty()");','out.begin("if false && !a.is_empty()");'),
 ('rest forgotten in an equality',R,'if x != y || (!a.is_empty() && a != b) {{','if x != y {{'),
 ('rest compared the other way',R,'let order = a.cmp(b);','let order = b.cmp(a);'),
 ('second word forgotten',F,'return u128::from(u64::from_be_bytes(*x)) << 64 | u128::from(u64::from_be_bytes(*y));','return u128::from(u64::from_be_bytes(*x)) << 64 | u128::from(u64::from_be_bytes(*y)) * 0;'),
 ('words exchanged',F,'return u128::from(u32::from_be_bytes(*x)) << 32 | u128::from(u32::from_be_bytes(*y));','return u128::from(u32::from_be_bytes(*y)) << 32 | u128::from(u32::from_be_bytes(*x));'),
 ('middle byte forgotten',F,'u128::from(s[0]) << 16 | u128::from(s[n / 2]) << 8 | u128::from(s[n - 1])','u128::from(s[0]) << 16 | u128::from(s[n - 1])'),
 ('bytes of three exchanged',F,'u128::from(s[0]) << 16 | u128::from(s[n / 2]) << 8 | u128::from(s[n - 1])','u128::from(s[0]) << 16 | u128::from(s[n - 1]) << 8 | u128::from(s[n / 2])'),
 ('results exchanged',R,'if x != y {{ return if x < y {{ {less} }} else {{ {greater} }}; }}','if x != y {{ return if x < y {{ {greater} }} else {{ {less} }}; }}'),
 ('results of the rest exchanged',R,'if order.is_lt() {{ {less} }} else {{ {greater} }}','if order.is_lt() {{ {greater} }} else {{ {less} }}'),
 ('range cut to the slice',R,'.and_then(|s| s.get(..shared))','.map(|s| &s[..shared.min(s.len())])'),
 ('skip without a comparison',R,'let ranges = {both};','let ranges = {both}.filter(|_| shared < 24).or(Some((&[][..], &[][..])));'),
]
