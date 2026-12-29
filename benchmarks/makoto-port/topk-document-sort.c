#include <stdint.h>
#include <string.h>
#include <stddef.h>
typedef struct { const uint8_t *data; uint64_t len; } bytes;
typedef struct { const uint32_t *data; uint64_t len; } u32s;
typedef struct { const uint64_t *data; uint64_t len; } u64s;
static inline int less(const uint8_t *k, const uint32_t *ends, uint32_t a, uint32_t b) {
    uint32_t sa = ends[a], ea = ends[a + 1], sb = ends[b], eb = ends[b + 1];
    uint32_t la = ea - sa, lb = eb - sb; uint32_t n = la < lb ? la : lb;
    int c = memcmp(k + sa, k + sb, n);
    if (c) return c < 0;
    if (la != lb) return la < lb;
    return a < b;
}
#define SIFT(NAME, LESS, ...) \
static uint64_t NAME(uint32_t *o, uint64_t root, uint64_t end, __VA_ARGS__) { \
    uint64_t node = root, child = 2 * root + 1, steps = 0; \
    while (child + 1 < end) { node = LESS(o[child], o[child + 1]) ? child + 1 : child; child = 2 * node + 1; steps++; } \
    if (child < end) node = child; \
    uint32_t x = o[root]; \
    while (node > root) { steps++; if (LESS(x, o[node])) break; node = (node - 1) / 2; } \
    uint32_t held = x; \
    while (node > root) { uint32_t up = o[node]; o[node] = held; held = up; node = (node - 1) / 2; } \
    o[root] = held; return steps; }
#define L1(a, b) less(k, ends, a, b)
SIFT(sift1, L1, const uint8_t *k, const uint32_t *ends)
static inline int less2(const uint64_t *p, const uint8_t *k, const uint32_t *ends, uint32_t a, uint32_t b) {
    uint64_t x = p[a], y = p[b];
    if (x != y) return x < y;
    return less(k, ends, a, b);
}
#define L2(a, b) less2(p, k, ends, a, b)
SIFT(sift2, L2, const uint64_t *p, const uint8_t *k, const uint32_t *ends)
uint64_t arrange(uint32_t *o, uint64_t n, const uint8_t *k, const uint32_t *ends) {
    uint64_t s = 0;
    for (uint64_t r = n / 2; r-- > 0;) s += sift1(o, r, n, k, ends);
    for (uint64_t e = n; e-- > 1;) { uint32_t t = o[0]; o[0] = o[e]; o[e] = t; s += 1 + sift1(o, 0, e, k, ends); }
    return s;
}
uint64_t arrange2(uint32_t *o, uint64_t n, const uint64_t *p, const uint8_t *k, const uint32_t *ends) {
    uint64_t s = 0;
    for (uint64_t r = n / 2; r-- > 0;) s += sift2(o, r, n, p, k, ends);
    for (uint64_t e = n; e-- > 1;) { uint32_t t = o[0]; o[0] = o[e]; o[e] = t; s += 1 + sift2(o, 0, e, p, k, ends); }
    return s;
}
