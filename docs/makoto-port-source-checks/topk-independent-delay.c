// The most work between two reads of the cancellation flag: steps and time of one call.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
typedef struct { uint64_t *data; uint64_t len; } S64; typedef struct { uint32_t *data; uint64_t len; } S32;
typedef struct { uint64_t limit, descending, len, left, used, placed; } Scan; typedef struct { uint64_t build, end, rest; } Drain;
uint8_t makoto_6kasumi_4topk_offer(S64 *, const S64 *, S32 *, Scan *); uint64_t makoto_6kasumi_4topk_drain(S64 *, Drain *, uint64_t);
static uint64_t st = 9; static uint64_t next(void) { st = st * 6364136223846793005u + 1442695040888963407u; uint64_t x = (st ^ st >> 32) * 0xd6e8feb86659fd93u; return x ^ x >> 32; }
static double now(void) { struct timespec t; clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t); return t.tv_sec * 1e9 + t.tv_nsec; }
int main(void) {
  for (uint64_t n = 1000; n <= 1u << 20; n = n < 10000 ? 10000 : n < 100000 ? 100000 : n == 100000 ? 1u << 20 : n + 1) {
    uint64_t *in = malloc(n * 8), *w = malloc(n * 8), most = 0, calls = 0, total = 0; for (uint64_t i = 0; i < n; i++) in[i] = (next() % 1000) << 32 | i;
    double *best = calloc(n * 60 / 1024 + 64, 8), slow = 0, build = 1e18;
    for (int rep = 0; rep < 15; rep++) { memcpy(w, in, n * 8); S64 s = {w, n}; Drain d = {n / 2, n, 1}; calls = total = 0;
      for (;;) { double t = now(); uint64_t k = makoto_6kasumi_4topk_drain(&s, &d, 1024); t = now() - t; if (!k) break; if (k > most) most = k; total += k; if (!rep || t < best[calls]) best[calls] = t; calls++; }
      double t = now(); for (uint64_t i = 0; i < n; i++) { __asm__ volatile("" : : "r"(in[i]) : "memory"); w[i] = ~((uint64_t)(~(uint32_t)in[i]) << 32 | i); } t = now() - t; if (t < build) build = t; }
    for (uint64_t i = 0; i < calls; i++) if (best[i] > slow) slow = best[i];
    printf("drain n=%llu: %llu steps in %llu calls, at most %llu steps and %.1f us between two reads; building the words alone about %.1f us\n", n, total, calls, most, slow / 1000, build / 1000); free(in); free(w); free(best); }
  for (int lim = 32; lim <= 65536; lim = lim == 32 ? 1000 : lim == 1000 ? 10000 : lim == 10000 ? 65536 : lim + 1) { // every offer enters a full page
    uint64_t n = lim + 32 * 400; uint64_t *o = malloc(n * 8), *h = malloc(lim * 8ull); uint32_t notes[32]; double slow = 0; double *best = calloc(400, 8);
    for (uint64_t i = 0; i < n; i++) o[i] = (1 + i) << 32 | i;
    for (int rep = 0; rep < 15; rep++) { Scan s = {lim, 1, 0, UINT64_MAX, 0, 0}; S64 hs = {h, lim}; S32 ns = {notes, 32};
      for (uint64_t i = 0, c = 0; i + 32 <= n; i += 32) { S64 os = {o + i, 32}; s.used = 0; double t = now(); makoto_6kasumi_4topk_offer(&hs, &os, &ns, &s); t = now() - t; if (i >= lim && c < 400) { if (!rep || t < best[c]) best[c] = t; c++; } } }
    for (int i = 0; i < 399; i++) if (best[i] > slow) slow = best[i];
    printf("offer page of %d, 32 offers that all enter: at most %.2f us between two reads\n", lim, slow / 1000); free(o); free(h); free(best); }
}
