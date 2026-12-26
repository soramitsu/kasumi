#include H
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static uint64_t g = 88172645463325252ull; static uint64_t r(void) { g ^= g << 13; g ^= g >> 7; g ^= g << 17; return g; }
int main(void) { for (int t = 0; t < 60000; t++) { int n = 1 + r() % (r() % 3 ? 4 : 40), c = r() % 9, k = 1 + r() % 3; size_t len = n * c + r() % 5; uint8_t *p = malloc(len + !len), *q = malloc(n + 1); for (size_t i = 0; i < len; i++) p[i] = i / (n ? n : 1) % 2 * (r() % k); if (r() % 2 && n) for (int i = 0; i < c; i++) p[i * n + r() % n] = i; int z = c ? r() % c : 0; for (int i = 0; i < n; i++) q[i] = c ? p[z * n + i] : 0; q[n] = 0; if (r() % 3 == 0 && n) q[r() % n] = r() % 4;
 uint32_t o[9]; for (int i = 0; i < c; i++) o[i] = i * n; uint32_t *out = malloc(4 * (len + 1)); memset(out, 0, 4 * (len + 1)); makoto_2rv_slice_uint8_t P = { p, len }, Q = { q, n }; makoto_2rv_slice_uint32_t O = { o, c }, X = { out, len }; uint64_t w = 77;
 int f = t % 4; if (f < 2 && len < (size_t)n * c + 1) { /* p[at + j] at j < n only */ } uint64_t a = f == 0 ? makoto_2rv_4main_s1(&P, &Q, &O, n, &w) : f == 1 ? makoto_2rv_4main_s2(&P, &Q, &O, n, &w) : f == 2 ? makoto_2rv_4main_s3(&P, &Q, &O, n, &w) : makoto_2rv_4main_s4(&P, &Q, &X, n, &w);
 uint64_t h = 0; for (size_t i = 0; i < len; i++) h = h * 31 + out[i]; printf("%d %llu %llu %llu\n", f, (unsigned long long)a, (unsigned long long)w, (unsigned long long)h); free(p); free(q); free(out); } }
