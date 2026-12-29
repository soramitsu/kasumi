#include H
#include <stdio.h>
#include <string.h>
int main(void) { static uint8_t a[64], b[64]; uint64_t (*f[])(const makoto_2rv_slice_uint8_t *, const makoto_2rv_slice_uint8_t *, uint64_t) = { (void *)makoto_2rv_4main_h1, (void *)makoto_2rv_4main_h5, (void *)makoto_2rv_4main_h6, (void *)makoto_2rv_4main_h7 };
 for (int k = 0; k < 4; k++) for (int n = k == 1; n < 12; n++) for (int d = 0; d <= n; d++) { memset(b, 0, 64); if (d < n) b[d] = 1; makoto_2rv_slice_uint8_t x = { a, 12 }, y = { b, 12 }; printf("h%d n %d difference %d: %d\n", k ? k + 4 : 1, n, d, (int)f[k](&x, &y, n)); } }
