// The largest admissible place and count, and the first ones above them, offered to an empty page.
#include <stdint.h>
#include <stdio.h>
typedef struct { uint64_t *data; uint64_t len; } S64;
typedef struct { uint32_t *data; uint64_t len; } S32;
typedef struct { uint64_t limit, descending, len, left, used, placed; } Scan;
uint8_t makoto_6kasumi_4topk_offer(S64 *, const S64 *, S32 *, Scan *);
int main(void) {
  uint64_t top = (1u << 28) - 1, last = (1u << 20) - 1, cases[][2] = {{top, last}, {top, 0}, {1, last}, {top + 1, 0}, {1, last + 1}};
  for (int down = 0; down < 2; down++) for (int i = 0; i < 5; i++) {
    uint64_t heap[2] = {0}, o = cases[i][0] << 32 | cases[i][1]; uint32_t note[1] = {0};
    Scan s = {2, down, 0, UINT64_MAX, 0, 0}; S64 h = {heap, 2}; S64 offers = {&o, 1}; S32 n = {note, 1};
    int code = makoto_6kasumi_4topk_offer(&h, &offers, &n, &s);
    printf("%d%s%llu ", code, i == 4 ? "  len " : " len ", (unsigned long long)s.len);
  }
  puts("");
}
