/* Counts the blocks that a generated Makoto library keeps allocated.
   GENERATED is the emitted C file and SAME the exported name of `ranges::same`. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static long live;
static void *counted_calloc(size_t n, size_t size) {
    void *p = calloc(n, size);
    live += p != 0;
    return p;
}
static void counted_free(void *p) {
    live -= p != 0;
    free(p);
}
#define calloc counted_calloc
#define free counted_free
#include GENERATED

enum { CALLS = 100000, COUNT = 64 };

static long after(uint32_t *b, uint64_t len, uint8_t expected) {
    static uint32_t a[COUNT];
    mk_slice_uint32_t x = {a, COUNT}, y = {b, len};
    const long before = live;
    for (uint64_t i = 1; i <= CALLS; i++)
        if (SAME(&x, &y, i) != expected) {
            puts("wrong result");
            exit(2);
        }
    return live - before;
}

int main(void) {
    static uint32_t equal[COUNT], first[COUNT] = {1}, middle[COUNT], last[COUNT];
    middle[20] = 1;
    last[COUNT - 1] = 1;
    const struct { const char *name; long live; } cases[] = {
        {"equal", after(equal, COUNT, 1)},
        {"different length", after(equal, COUNT - 1, 0)},
        {"different element 0", after(first, COUNT, 0)},
        {"different element 20", after(middle, COUNT, 0)},
        {"different element 63", after(last, COUNT, 0)},
    };
    int leaked = 0;
    for (size_t i = 0; i < sizeof(cases) / sizeof(*cases); i++) {
        printf("%-22s %7ld blocks live after %d calls\n", cases[i].name, cases[i].live, CALLS);
        leaked |= cases[i].live != 0;
    }
    puts(leaked ? "LEAK" : "OK");
    return leaked;
}
