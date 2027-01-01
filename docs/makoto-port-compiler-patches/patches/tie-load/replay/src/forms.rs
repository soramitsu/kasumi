#![crate_type="lib"]
use std::{cmp::Ordering::{self,*},sync::Arc};
fn first(b:&[u8])->u64{u64::from_be_bytes(*b.first_chunk().unwrap())}
fn last(b:&[u8])->u64{u64::from_be_bytes(*b.last_chunk().unwrap())}
#[inline(always)] fn rust(l:u64,t:u64,b:&[u8])->Ordering{ let r=first(b); l.cmp(&r).then_with(||t.cmp(&last(b))) }
#[inline(always)] fn old(l:u64,t:u64,b:&[u8])->Ordering{ let r=first(b); let tails=(b.len()!=8).then(||(t,last(b)));
 let Some((v1,v3))=tails else {return l.cmp(&r)}; let tied=l==r; let x=if tied{v1}else{l}; let y=if tied{v3}else{r}; x.cmp(&y)}
#[inline(always)] fn late(l:u64,t:u64,b:&[u8])->Ordering{ let r=first(b); let o=l.cmp(&r); if b.len()==8 {return o} if o.is_ne(){return o} t.cmp(&last(b))}
#[inline(always)] fn third(l:u64,t:u64,b:&[u8])->Ordering{ let r=first(b); let w=|a:u64,c:u64|(u128::from(a)<<64)|u128::from(c); w(l,t).cmp(&w(r,last(b)))}
macro_rules! search{($n:ident,$f:ident)=>{#[no_mangle] #[inline(never)] pub fn $n(s:&[(Arc<str>,())],key:&str,l:u64,t:u64)->Result<usize,usize>{
 let mut low=0; let mut high=s.len();
 while low<high { let mid=low+(high-low)/2; let k=&unsafe{s.get_unchecked(mid)}.0; let b=k.as_bytes();
  let c=(if b.len()!=key.len()||!(8..=16).contains(&b.len()) {key.cmp(k)} else {$f(l,t,b)}).reverse();
  low=if c==Less{mid+1}else{low}; high=if c==Greater{mid}else{high}; if c==Equal{return Ok(mid)} }
 Err(low)}}}
search!(s_rust,rust); search!(s_old,old); search!(s_late,late); search!(s_third,third);
