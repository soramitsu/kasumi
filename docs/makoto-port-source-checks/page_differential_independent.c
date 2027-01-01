/* Run the generated page decoder alone on the inputs that
 * page_differential_independent.rs writes, and compare it with the result of
 * the Rust decoder on each. Every buffer has exactly the size that the
 * contract promises, so that a sanitizer sees any access beyond it.
 *
 * cc -std=c11 -O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all \
 *    page_differential_independent.c page.c -o harness && ./harness STREAM
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { const uint8_t *data; uint64_t len; } Bytes;
typedef struct { uint32_t *data; uint64_t len; } Offsets;
uint32_t makoto_6kasumi_4page_header(const Bytes *, const uint8_t (*)[16], uint8_t);
uint32_t makoto_6kasumi_4page_entries(const Bytes *, uint8_t, uint64_t, uint64_t, Offsets *);

static FILE *in;
static void get(void *p, size_t n) {
    if (n && fread(p, 1, n, in) != n) { fprintf(stderr, "short stream\n"); exit(3); }
}
static uint8_t base[1 << 20];
static uint32_t base_len;

int main(int argc, char **argv) {
    if (argc != 2 || !(in = fopen(argv[1], "rb"))) return 2;
    setvbuf(in, 0, _IOFBF, 1 << 20);
    uint64_t cases = 0, accepted = 0, seen[256] = {0};
    for (;;) {
        uint8_t op, value = 0, level, tree[16];
        uint32_t at = 0, len, status, n, want[128];
        uint64_t count, total;
        get(&op, 1);
        if (op == 'E') break;
        len = base_len;
        if (op == 'F') {
            get(&base_len, 4);
            if (base_len > sizeof base) return 3;
            get(base, base_len);
            len = base_len;
        } else if (op == 'P') { get(&at, 4); get(&value, 1); }
        else if (op == 'T') get(&len, 4);
        else return 3;
        get(tree, 16); get(&level, 1); get(&count, 8); get(&total, 8); get(&status, 4); get(&n, 4);
        if (n > 128 || len > base_len) return 3;
        get(want, 4 * (size_t)n);

        /* An odd start, so that alignment of the page is never given. */
        uint8_t *block = malloc((size_t)len + 1), *page = block + 1;
        memcpy(page, base, len);
        if (op == 'P') page[at] = value;
        uint8_t (*named)[16] = malloc(16);
        memcpy(named, tree, 16);
        Bytes view = {page, len};
        uint32_t got = makoto_6kasumi_4page_header(&view, (const uint8_t (*)[16])named, level);
        uint32_t *offsets = 0, held = 0;
        if (got >= 1 && got <= 128) {
            held = got;
            offsets = malloc(4 * (size_t)held);
            memset(offsets, 0xEE, 4 * (size_t)held);
            Offsets out = {offsets, held};
            got = makoto_6kasumi_4page_entries(&view, level, count, total, &out);
            if (out.data != offsets || out.len != held) { fprintf(stderr, "descriptor changed\n"); return 1; }
        }
        int same = got == status && (got || (held == n && !memcmp(offsets, want, 4 * (size_t)n)));
        uint8_t patched = op == 'P' ? base[at] : 0;
        if (op == 'P') { if (page[at] != value) same = 0; page[at] = patched; }
        if (memcmp(page, base, len) || memcmp(named, tree, 16)) same = 0;
        if (!same) {
            fprintf(stderr, "case %llu op %c at %u value %u len %u level %u count %llu total %llu: C %u Rust %u\n",
                (unsigned long long)cases, op, at, value, len, level, (unsigned long long)count,
                (unsigned long long)total, got, status);
            for (uint32_t i = 0; i < len; i++) fprintf(stderr, "%02x", i == at && op == 'P' ? value : page[i]);
            fprintf(stderr, "\n");
            return 1;
        }
        accepted += status == 0;
        seen[status & 255]++;
        cases++;
        free(block); free(named); free(offsets);
    }
    printf("equal on %llu inputs, %llu accepted\n", (unsigned long long)cases, (unsigned long long)accepted);
    for (int i = 0; i < 256; i++) if (seen[i]) printf("status %d: %llu\n", i, (unsigned long long)seen[i]);
    return 0;
}
