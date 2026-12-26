#![deny(warnings)]
fn order(a:&[u8],b:&[u8])->i32{ // Up to 16 bytes of two streams of the same length, as big-endian numbers, and all later
// bytes. A shorter stream gives two words, and the second can overlap equal bytes.
#[inline(always)]
fn first<'a>(a: &'a [u8], b: &'a [u8]) -> (u128, u128, &'a [u8], &'a [u8]) {
    #[inline(always)]
    fn short(s: &[u8]) -> u128 {
        if let (Some(x), Some(y)) = (s.first_chunk(), s.last_chunk()) {
            return u128::from(u64::from_be_bytes(*x)) << 64 | u128::from(u64::from_be_bytes(*y));
        }
        if let (Some(x), Some(y)) = (s.first_chunk(), s.last_chunk()) {
            return u128::from(u32::from_be_bytes(*x)) << 32 | u128::from(u32::from_be_bytes(*y));
        }
        let n = s.len();
        if n == 0 { return 0; }
        u128::from(s[0]) << 16 | u128::from(s[n / 2]) << 8 | u128::from(s[n - 1])
    }
    if let (Some((x, a)), Some((y, b))) = (a.split_first_chunk(), b.split_first_chunk()) {
        return (u128::from_be_bytes(*x), u128::from_be_bytes(*y), a, b);
    }
    (short(a), short(b), &[], &[])
}
 let (x,y,a,b)=first(a,b); if x!=y { return if x<y {-1} else {1}; } if !a.is_empty(){ let order=a.cmp(b); if order.is_ne(){ return if order.is_lt(){-1}else{1}; } } 0 }
fn same(a:&[u8],b:&[u8])->bool{ // Up to 16 bytes of two streams of the same length, as big-endian numbers, and all later
// bytes. A shorter stream gives two words, and the second can overlap equal bytes.
#[inline(always)]
fn first<'a>(a: &'a [u8], b: &'a [u8]) -> (u128, u128, &'a [u8], &'a [u8]) {
    #[inline(always)]
    fn short(s: &[u8]) -> u128 {
        if let (Some(x), Some(y)) = (s.first_chunk(), s.last_chunk()) {
            return u128::from(u64::from_be_bytes(*x)) << 64 | u128::from(u64::from_be_bytes(*y));
        }
        if let (Some(x), Some(y)) = (s.first_chunk(), s.last_chunk()) {
            return u128::from(u32::from_be_bytes(*x)) << 32 | u128::from(u32::from_be_bytes(*y));
        }
        let n = s.len();
        if n == 0 { return 0; }
        u128::from(s[0]) << 16 | u128::from(s[n / 2]) << 8 | u128::from(s[n - 1])
    }
    if let (Some((x, a)), Some((y, b))) = (a.split_first_chunk(), b.split_first_chunk()) {
        return (u128::from_be_bytes(*x), u128::from_be_bytes(*y), a, b);
    }
    (short(a), short(b), &[], &[])
}
 let (x,y,a,b)=first(a,b); if x != y || (!a.is_empty() && a != b) { return false; } true }
fn slow(a:&[u8],b:&[u8])->i32{ let mut i=0; while i<a.len(){ if a[i]<b[i]{return -1} if a[i]>b[i]{return 1} i+=1; } 0 }
fn check(a:&[u8],b:&[u8]){ let s=slow(a,b); assert_eq!(order(a,b),s,"{a:?} {b:?}"); assert_eq!(same(a,b),s==0,"{a:?} {b:?}"); }
fn main(){ let mut n=0u64; let al=[0u8,0x7f,0x80];
 for l in 0..=7usize { let c=3u64.pow(2*l as u32); for mut k in 0..c { let mut v=[0u8;14]; for x in v.iter_mut().take(2*l){ *x=al[(k%3) as usize]; k/=3; } check(&v[..l],&v[l..2*l]); n+=1; } }
 // every pair of bytes at every position of the lengths with their own path
 for l in 1..=20usize { for d in 0..l { for x in 0..=255u8 { for y in 0..=255u8 { let mut a=vec![0x5a;l]; let mut b=a.clone(); a[d]=x; b[d]=y; if d+1<l { a[l-1]=y; b[l-1]=x; } check(&a,&b); n+=1; } } } }
 let e=[0u8,1,126,127,128,129,254,255];
 for l in 0..=70usize { let base:Vec<u8>=(0..l).map(|i|e[(i*5+l)%8]).collect(); check(&base,&base);
  for d in 0..l { for x in e { for y in e { let mut a=base.clone(); let mut b=base.clone(); a[d]=x; b[d]=y; check(&a,&b); n+=1; for k in d+1..l { let (p,q)=(a[k],b[k]); a[k]=y; b[k]=x; check(&a,&b); a[k]=p; b[k]=q; n+=1; } } } } }
 println!("{n} pairs of ranges agree"); }
