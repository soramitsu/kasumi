#include H
#include <stdio.h>
#include <string.h>
int main(void) { uint64_t (*f[])(const makoto_2rv_slice_uint8_t *, const makoto_2rv_slice_uint8_t *, uint64_t, uint8_t, uint64_t *) = { makoto_2rv_4main_t1, makoto_2rv_4main_t2, makoto_2rv_4main_t3, makoto_2rv_4main_t4, makoto_2rv_4main_t5, makoto_2rv_4main_t6 };
 static uint8_t a[80], b[80]; for (int z = 0; z < 6; z++) for (int k = 0; k < 5; k++) for (int n = 0; n < 70; n++) for (int d = 0; d <= n; d++) for (int e = d; e <= n; e += 1 + (n > 20) * 7) { memset(b, 0, 80); if (d < n) b[d] = 1; if (e < n) b[e] = 200; makoto_2rv_slice_uint8_t x = { a, n }, y = { b, n }; uint64_t w = 99; uint64_t r = f[z](&x, &y, n, k == 4 ? 220 : k, &w); printf("%d %d %d %d %d: %llu %llu\n", z, k, n, d, e, (unsigned long long)r, (unsigned long long)w); } }
