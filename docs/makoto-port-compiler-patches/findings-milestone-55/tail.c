/* Generated from Makoto Core. */
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <limits.h>
#include <string.h>
_Static_assert(CHAR_BIT == 8 && UCHAR_MAX == 255, "byte width");
_Static_assert(sizeof(uint8_t) == 1 && sizeof(uint16_t) == 2 &&
               sizeof(uint32_t) == 4 && sizeof(uint64_t) == 8, "word widths");
_Static_assert(INT64_MIN == -INT64_MAX - 1, "signed interpretation");
_Static_assert(sizeof(unsigned int) <= sizeof(uint64_t), "unsigned arithmetic promotions");
_Static_assert(sizeof(void *) == 8 && sizeof(uintptr_t) == 8 &&
               sizeof(size_t) == 8, "target pointer and length widths");

#if defined(__clang__) || defined(__GNUC__)
#define MK_UNUSED_LOCAL __attribute__((unused))
#else
#define MK_UNUSED_LOCAL
#endif


typedef struct { uint8_t sentinel; } mk_unit;
_Static_assert(sizeof(mk_unit) == 1, "mk_unit layout");
typedef struct { uint8_t *data; uint64_t len; } mk_slice_uint8_t;
_Static_assert(offsetof(mk_slice_uint8_t, data) == 0 && offsetof(mk_slice_uint8_t, len) == 8 && sizeof(mk_slice_uint8_t) == 16, "mk_slice_uint8_t layout");

static mk_unit mk_fn5(void);
static uint8_t mk_fn6(mk_slice_uint8_t *v0, uint64_t v1);
static uint8_t mk_fn7(mk_slice_uint8_t *v0, uint64_t v1);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint8_t mk_fn6(mk_slice_uint8_t *v0, uint64_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v5, v7, v8;
    MK_UNUSED_LOCAL uint8_t v4, v6, v9;
    v2 = v1;
    if (v2 < v0->len) {
        v3 = (*v0).len;
        v4 = ((uint64_t)(v2) < (uint64_t)(v3));
        v5 = ((v2) < (*v0).len ? (v2) : (v2) % ((*v0).len + ((*v0).len == 0)));
        v6 = (*v0).data[v5];
        v7 = v2;
        v8 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(UINT64_C(1)), 64);
        v2 = v8;
        v9 = !(((v6) == (UINT64_C(0))));
        if (v9) {
            return 0;
        }
        uint64_t delimiter = UINT64_C(0x0101010101010101) * UINT64_C(0);
        while (v0->len - v2 > 16) {
            uint64_t words[2];
            __builtin_memcpy(words, v0->data + v2, sizeof words);
            for (unsigned j = 0; j < 2; ++j) words[j] ^= delimiter;
            if (words[0] | words[1]) break;
            v2 += 16;
            while (v0->len - v2 > 64) {
                uint64_t words[8];
                __builtin_memcpy(words, v0->data + v2, sizeof words);
                for (unsigned j = 0; j < 8; ++j) words[j] ^= delimiter;
                if (words[0] | words[1] | words[2] | words[3] | words[4] | words[5] | words[6] | words[7]) break;
                v2 += 64;
            }
        }
    }
    for (;;) {
        v3 = (*v0).len;
        v4 = ((uint64_t)(v2) < (uint64_t)(v3));
        if (!(v4)) break;
        v5 = ((v2) < (*v0).len ? (v2) : (v2) % ((*v0).len + ((*v0).len == 0)));
        v6 = (*v0).data[v5];
        v7 = v2;
        v8 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(UINT64_C(1)), 64);
        v2 = v8;
        v9 = !(((v6) == (UINT64_C(0))));
        if (v9) {
            return 0;
        }
    }
    return 1;
}
static uint8_t mk_fn7(mk_slice_uint8_t *v0, uint64_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v5, v7, v8;
    MK_UNUSED_LOCAL uint8_t v4, v6, v9;
    v2 = (*v0).len;
    v3 = v1;
    for (;;) {
        v4 = ((uint64_t)(v3) < (uint64_t)(v2));
        if (!(v4)) break;
        v5 = ((v3) < (*v0).len ? (v3) : (v3) % ((*v0).len + ((*v0).len == 0)));
        v6 = (*v0).data[v5];
        v7 = v3;
        v8 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(UINT64_C(1)), 64);
        v3 = v8;
        v9 = !(((v6) == (UINT64_C(0))));
        if (v9) {
            return 0;
        }
    }
    return 1;
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
}
__attribute__((visibility("default"))) uint8_t makoto_5repro_4tail_direct(const mk_slice_uint8_t *v0, uint64_t v1) {
    return mk_fn6((mk_slice_uint8_t *)v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_5repro_4tail_local(const mk_slice_uint8_t *v0, uint64_t v1) {
    return mk_fn7((mk_slice_uint8_t *)v0, v1);
}
