#include H
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
/* The slices end at an inaccessible page and start after one, for every length and difference. */
int main(void) { uint64_t (*f[])(const makoto_2rv_slice_uint8_t *, const makoto_2rv_slice_uint8_t *, uint64_t, uint64_t *) = { makoto_2rv_4main_l1, makoto_2rv_4main_l2, makoto_2rv_4main_l3, makoto_2rv_4main_l4 };
 long g = sysconf(_SC_PAGESIZE); uint8_t *m[2]; for (int i = 0; i < 2; i++) { m[i] = mmap(0, 3 * g, PROT_NONE, MAP_PRIVATE | MAP_ANON, -1, 0); mprotect(m[i] + g, g, PROT_READ | PROT_WRITE); }
 for (int s = 0; s < 4; s++) for (int z = 0; z < 4; z++) for (int n = 0; n < 140; n++) for (int d = 0; d <= n; d++) { uint8_t *a = m[0] + (s & 1 ? g : 2 * g - n), *b = m[1] + (s & 2 ? g : 2 * g - n); memset(a, 7, n); memset(b, 7, n); if (d < n) b[d] = d & 1 ? 0 : 200;
  makoto_2rv_slice_uint8_t x = { a, n }, y = { b, n }; uint64_t w = 99; uint64_t r = f[z](&x, &y, n, &w); printf("%d %d %d %d %llu %llu\n", s, z, n, d, (unsigned long long)r, (unsigned long long)w); } }
