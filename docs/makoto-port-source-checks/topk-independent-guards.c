// The generated heapsort and selection with and without the index guards.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
typedef struct { uint64_t *data; uint64_t len; } S64; typedef struct { uint32_t *data; uint64_t len; } S32;
typedef struct { uint64_t limit, descending, len, left, used, placed; } Scan; typedef struct { uint64_t build, end, rest; } Drain;
#define DECL(x) uint8_t makoto_6kasumi_4topk_offer##x(S64 *, const S64 *, S32 *, Scan *); uint64_t makoto_6kasumi_4topk_drain##x(S64 *, Drain *, uint64_t);
DECL() DECL(_bare)
static uint64_t st = 7; static uint64_t next(void) { st = st * 6364136223846793005u + 1442695040888963407u; uint64_t x = (st ^ st >> 32) * 0xd6e8feb86659fd93u; return x ^ x >> 32; }
static double now(void) { struct timespec t; clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t); return t.tv_sec * 1e9 + t.tv_nsec; }
static int cmp(const void *a, const void *b) { double x = *(double *)a, y = *(double *)b; return (x > y) - (x < y); }
int main(void) {
  uint64_t sizes[] = {10, 40, 300, 2000, 10000};
  for (int k = 0; k < 5; k++) for (int part = 0; part < 2; part++) {
    uint64_t n = sizes[k], reps = 400000 / n + 1; uint64_t *in = malloc(n * reps * 8), *w = malloc(n * 8); double r[60], a_ns = 0;
    for (uint64_t i = 0; i < n * reps; i++) in[i] = (next() % 1000) << 32 | i % n;
    for (int round = 0; round < 64; round++) { double t[2]; uint64_t sum[2] = {0, 0};
      for (int j = 0; j < 2; j++) { int side = (round + j) & 1; double t0 = now();
        for (uint64_t q = 0; q < reps; q++) { memcpy(w, in + q * n, n * 8); S64 s = {w, n}; Drain d = {n / 2, n, part ? n - n / 10 : 1}; while (side ? makoto_6kasumi_4topk_drain_bare(&s, &d, 1024) : makoto_6kasumi_4topk_drain(&s, &d, 1024)); sum[side] += w[n - 1]; }
        t[side] = now() - t0; }
      if (sum[0] != sum[1]) return 1;
      if (round >= 4) { r[round - 4] = t[0] / t[1]; a_ns += t[0] / 60 / reps; } }
    qsort(r, 60, sizeof *r, cmp); printf("drain n=%llu %s: with guards / without %.3f, %.0f ns\n", n, part ? "tenth" : "all", r[30], a_ns); free(in); free(w);
  }
  for (int shape = 0; shape < 3; shape++) for (int lim = 1; lim <= 1000; lim *= 10) {
    uint64_t n = 4096; uint64_t *o = malloc(n * 8), *h = malloc(lim * 8); uint32_t notes[32]; double r[60], a_ns = 0;
    for (uint64_t i = 0; i < n; i++) o[i] = (shape == 0 ? 1 + next() % 100000 : shape == 1 ? 1 + i : 1 + next() % 4) << 32 | i;
    for (int round = 0; round < 64; round++) { double t[2]; uint64_t sum[2] = {0, 0};
      for (int j = 0; j < 2; j++) { int side = (round + j) & 1; double t0 = now();
        for (int q = 0; q < 60; q++) { Scan s = {lim, 1, 0, UINT64_MAX, 0, 0}; S64 hs = {h, lim}; S32 ns = {notes, 32};
          for (uint64_t i = 0; i < n; i += 32) { S64 os = {o + i, 32}; s.used = 0; if (side ? makoto_6kasumi_4topk_offer_bare(&hs, &os, &ns, &s) : makoto_6kasumi_4topk_offer(&hs, &os, &ns, &s)) break; } sum[side] += h[0]; }
        t[side] = now() - t0; }
      if (sum[0] != sum[1]) return 1;
      if (round >= 4) { r[round - 4] = t[0] / t[1]; a_ns += t[0] / 60 / 60; } }
    qsort(r, 60, sizeof *r, cmp); printf("offer %s limit %d: with guards / without %.3f, %.0f ns\n", shape == 0 ? "wide" : shape == 1 ? "rising" : "four values", lim, r[30], a_ns); free(o); free(h);
  }
}
