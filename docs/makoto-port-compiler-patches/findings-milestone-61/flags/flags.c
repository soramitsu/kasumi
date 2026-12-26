// The column fold of a flat table as makotoc emits it, with one difference: `flags`
// computes its limits in `uint8_t` variables, as the C of an `||` is emitted, and
// `branches` tests them in one C condition. Clang adds in pairs only in `branches`.
#include <stdint.h>
typedef struct { uint64_t *data; uint64_t len; } S;
#define IDX(i,n) ((i) < (n) ? (i) : (i) % ((n) + ((n)==0)))
static uint64_t both(uint64_t a,uint64_t b){return a+b;}
static uint64_t width(uint64_t x){return x?64-__builtin_clzll(x):0;}
#define LOOP uint32_t end=rows; for(uint32_t r=0;;){ if(!(r<end)) break; uint64_t i=(uint64_t)(uint32_t)(9*r+(uint32_t)cl); if(i>=t->len) return 0; bins[r%64]=both(bins[r%64],t->data[IDX(i,t->len)]); r++; }
#define ARGS const S*t0,uint64_t rows,uint64_t mask,uint64_t*bins
#define HEAD S v=*t0; S*t=&v; uint64_t size=width(mask); if(size==0) return 0; uint64_t cl=size-1;
uint64_t branches(ARGS){ HEAD if(cl>7||rows>64||9*rows>t->len) return 0; LOOP return 1; }
uint64_t flags(ARGS){ HEAD uint8_t a; if(cl>7) a=1; else a=rows>64; uint8_t b; if(a) b=1; else b=9*rows>t->len; if(b) return 0; LOOP return 1; }
