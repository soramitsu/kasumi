// The generated C alone against a reference written from the Rust: BinaryHeap's
// sift_up and sift_down_range on (key, place) pairs, and the bottom-up heapsort of
// cancellation.rs. Buffers have the exact size, so ASan sees any stray access.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef struct { uint64_t *data; uint64_t len; } S64;
typedef struct { uint32_t *data; uint64_t len; } S32;
typedef struct { uint64_t limit, descending, len, left, used, placed; } Scan;
typedef struct { uint64_t build, end, rest; } Drain;
uint8_t makoto_6kasumi_4topk_offer(S64 *, const S64 *, S32 *, Scan *);
uint64_t makoto_6kasumi_4topk_drain(S64 *, Drain *, uint64_t);
static uint64_t state;
static uint64_t next(void) { state = state * 6364136223846793005u + 1442695040888963407u; uint64_t x = (state ^ state >> 32) * 0xd6e8feb86659fd93u; return x ^ x >> 32; }
static uint64_t below(uint64_t n) { return (uint64_t)((unsigned __int128)next() * n >> 64); }
#define CHECK(c) do { if (!(c)) { printf("line %d seed case %llu: %s\n", __LINE__, (unsigned long long)cases, #c); exit(1); } } while (0)
static unsigned long long cases, comparisons, garbage;
typedef struct { uint64_t key, place; } Pair;
static int le(Pair a, Pair b) { return a.key < b.key || (a.key == b.key && a.place <= b.place); }
static void push(Pair *h, uint64_t n, Pair x) { uint64_t i = n; while (i > 0) { uint64_t p = (i - 1) / 2; if (le(x, h[p])) break; h[i] = h[p]; i = p; } h[i] = x; }
static void top(Pair *h, uint64_t n, Pair x) { // sift_down_range(0, n)
  uint64_t i = 0, c = 1, last = n >= 2 ? n - 2 : 0;
  while (c <= last) { c += le(h[c], h[c + 1]); if (le(h[c], x)) { h[i] = x; return; } h[i] = h[c]; i = c; c = 2 * i + 1; }
  if (c == n - 1 && !le(h[c], x)) { h[i] = h[c]; i = c; }
  h[i] = x;
}
static void select_case(void) {
  uint64_t n = 1 + below(below(6) ? 90 : 900), limit = below(12) ? 1 + below(below(3) ? n + 2 : 9) : 65536 - below(3), down = below(2) ? 1 + below(3) : 0;
  uint64_t range = 1 + below(below(2) ? 4 : 1000), base = below(8) ? 0 : (1u << 28) - 1 - range;
  uint64_t *offers = malloc(n * 8), sum = 0, place = below(1000);
  for (uint64_t i = 0; i < n; i++) { uint64_t c = base + below(range + 1); if (below(200) == 0) c = (1u << 28) + below(3); offers[i] = c << 32 | place; sum += c; place += 1 + below(3) * below(40); if (below(400) == 0) place += 1u << 20; }
  uint64_t left = below(3) ? sum : below(2) ? UINT64_MAX : below(sum + 2);
  Pair *ref = malloc((limit + 1) * sizeof(Pair)); uint64_t *won = malloc(n * 8), rl = 0, rleft = left, *winner = malloc(limit * 8);
  uint64_t slots = below(2) ? limit : below(limit + 1);
  uint64_t *heap = malloc(slots * 8); for (uint64_t i = 0; i < slots; i++) heap[i] = next();
  Scan s = { limit, down, 0, left, 0, next() };
  uint64_t at = 0, over = 0, ri = 0;
  while (at < n && !over) {
    uint64_t batch = 1 + below(n - at); if (batch > 65536) batch = 65536;
    uint64_t *part = malloc(batch * 8); memcpy(part, offers + at, batch * 8);
    uint64_t room = batch + below(3); uint32_t *notes = malloc(room * 4);
    s.used = 0;
    for (;;) {
      for (uint64_t i = 0; i < room; i++) notes[i] = (uint32_t)next();
      uint64_t first = s.used;
      S64 h = { heap, slots }, o = { part, batch }; S32 m = { notes, room };
      uint8_t code = makoto_6kasumi_4topk_offer(&h, &o, &m, &s);
      // The reference takes the same offers one at a time.
      uint8_t want = 0;
      for (;;) {
        int full = rl == limit;
        uint64_t worst = full ? ref[0].key : 0, cut = down ? (1u << 28) - 1 - worst : worst;
        if (rleft == 0 || (full && (down ? rleft <= cut : cut == 1))) { want = 1; break; }
        if (ri == at + batch) break;
        uint64_t c = offers[ri] >> 32, p = offers[ri] & 0xffffffff;
        if (c > rleft) { want = 3; break; }
        if (c >> 28 || p >> 20) { want = 5; break; }
        uint64_t key = down ? (1u << 28) - 1 - c : c;
        if (!full) { if (rl == slots) { want = 2; break; } push(ref, rl, (Pair){ key, p }); winner[rl] = ri; rl++; rleft -= c; }
        else if (key < worst) { uint64_t gone = ref[0].place, k = 0; while ((offers[winner[k]] & 0xffffffff) != gone) k++; winner[k] = ri; top(ref, rl, (Pair){ key, p }); rleft -= c; }
        else if (!down) rleft -= c;
        ri++;
      }
      CHECK(code == want); CHECK(s.len == rl); CHECK(s.left == rleft); CHECK(at + s.used == ri); CHECK(s.limit == limit && s.descending == down);
      CHECK(s.placed <= s.used - first);
      for (uint64_t i = 0; i < s.placed; i++) { uint64_t slot = notes[i] & 0xffff, k = notes[i] >> 16; CHECK(slot < rl && k >= first && k < s.used); if (slot < limit) won[slot < n ? slot : 0] = at + k; }
      for (uint64_t i = 0; i < rl; i++) { uint64_t w = heap[i]; CHECK(w >> 36 == ref[i].key && (w >> 16 & 0xfffff) == ref[i].place); CHECK((offers[won[w & 0xffff]] & 0xffffffff) == ref[i].place); }
      comparisons++;
      if (code == 0) break;
      if (code == 2) { uint64_t more = slots + 1 + below(limit - slots); uint64_t *g = malloc(more * 8); memcpy(g, heap, rl * 8); for (uint64_t i = rl; i < more; i++) g[i] = next(); free(heap); heap = g; slots = more; continue; }
      over = 1; break;
    }
    free(part); free(notes); at += batch;
  }
  free(offers); free(ref); free(won); free(winner); free(heap);
}
static uint64_t steps;
static void sift(uint64_t *a, uint64_t root, uint64_t end) {
  uint64_t node = root;
  while (2 * node + 1 < end) { uint64_t l = 2 * node + 1; if (l + 1 < end) { steps++; node = a[l] < a[l + 1] ? l + 1 : l; } else node = l; }
  while (node > root) { steps++; if (a[root] < a[node]) break; node = (node - 1) / 2; }
  while (node > root) { uint64_t t = a[root]; a[root] = a[node]; a[node] = t; node = (node - 1) / 2; }
}
static void drain_case(void) {
  uint64_t n = below(below(5) ? 40 : 3000), rest = below(4) ? below(n + 2) : 1, mask = below(3) ? UINT64_MAX : 7;
  uint64_t *a = malloc(n * 8), *b = malloc(n * 8);
  for (uint64_t i = 0; i < n; i++) a[i] = b[i] = next() & mask;
  steps = 0;
  for (uint64_t r = n / 2; r-- > 0;) sift(b, r, n);
  for (uint64_t e = n; e > rest && e > 1;) { e--; steps++; uint64_t t = b[0]; b[0] = b[e]; b[e] = t; sift(b, 0, e); }
  Drain s = { n / 2, n, rest }; uint64_t total = 0, budget = below(3) ? 1 + below(50) : below(2) ? 1024 : 1ull << 32;
  for (;;) {
    S64 w = { a, n }; Drain old = s;
    uint64_t spent = makoto_6kasumi_4topk_drain(&w, &s, budget);
    if (!spent) { CHECK(!memcmp(&old, &s, sizeof s)); break; }
    CHECK(s.rest == rest && s.build <= old.build && s.end <= old.end && (s.build < old.build || s.end < old.end));
    uint64_t level = 0; while (n >> level) level++;
    CHECK(spent < budget + 2 * level + 2);
    total += spent; comparisons++;
  }
  CHECK(total == steps); CHECK(!memcmp(a, b, n * 8));
  free(a); free(b);
}
// Any words and any state: total, in bounds, and code 4 or 0 without an effect.
static uint64_t odd(uint64_t near) { switch (below(6)) { case 0: return near; case 1: return near + 1; case 2: return near - 1; case 3: return next(); case 4: return 0; default: return below(near + 2); } }
static void garbage_case(void) {
  uint64_t h = below(20), o = below(20), m = below(24);
  uint64_t *heap = malloc(h * 8), *offers = malloc(o * 8), *h2 = malloc(h * 8); uint32_t *notes = malloc(m * 4), *n2 = malloc(m * 4);
  for (uint64_t i = 0; i < h; i++) heap[i] = below(2) ? next() : next() >> below(60);
  for (uint64_t i = 0; i < o; i++) offers[i] = below(2) ? next() : below(9) << 32 | i;
  for (uint64_t i = 0; i < m; i++) notes[i] = (uint32_t)next();
  if (h) memcpy(h2, heap, h * 8); if (m) memcpy(n2, notes, m * 4);
  Scan s = { odd(h), below(3) ? below(2) : next(), odd(h), odd(100), odd(o), next() }, t = s;
  S64 a = { heap, h }, b = { offers, o }; S32 c = { notes, m };
  int valid = s.limit > 0 && s.limit <= 65536 && s.len <= s.limit && s.len <= h && h <= s.limit && s.used <= o && o <= m;
  uint8_t code = makoto_6kasumi_4topk_offer(&a, &b, &c, &s);
  CHECK(code <= 5 && (code == 4) == !valid);
  if (code == 4) CHECK(!memcmp(&s, &t, sizeof s) && (!h || !memcmp(heap, h2, h * 8)) && (!m || !memcmp(notes, n2, m * 4)));
  Drain d = { odd(h / 2), odd(h), next() >> below(64) }, e = d; uint64_t budget = odd(8); if (h) memcpy(h2, heap, h * 8);
  int ready = d.end <= h && d.build <= d.end / 2 && budget > 0 && budget <= 1ull << 32, over = d.build == 0 && (d.end <= d.rest || d.end <= 1);
  uint64_t spent = makoto_6kasumi_4topk_drain(&a, &d, budget);
  CHECK((spent == 0) == (!ready || over));
  if (!spent) CHECK(!memcmp(&d, &e, sizeof d) && (!h || !memcmp(heap, h2, h * 8)));
  if (ready) for (uint64_t i = e.end; i < h; i++) CHECK(heap[i] == h2[i]);
  garbage++;
  free(heap); free(offers); free(h2); free(notes); free(n2);
}
int main(int argc, char **argv) {
  state = strtoull(argv[1], 0, 10); unsigned long long n = strtoull(argv[2], 0, 10); (void)argc;
  for (cases = 0; cases < n; cases++) { select_case(); drain_case(); garbage_case(); garbage_case(); }
  printf("seed %s: %llu selections and %llu sorts, %llu calls compared, %llu arbitrary states\n", argv[1], n, n, comparisons, garbage);
}
