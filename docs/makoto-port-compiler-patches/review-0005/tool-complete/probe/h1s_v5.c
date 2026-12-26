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

/* Bytes of two streams compared a word at a time. Every caller has checked that both
 * streams hold n bytes. A final word can overlap bytes that already compared equal. */
#if defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_BIG_ENDIAN__
#define MK_LITTLE_WORD(word) __builtin_bswap64(word)
#define MK_LITTLE_HALF(word) __builtin_bswap32(word)
#else
#define MK_LITTLE_WORD(word) (word)
#define MK_LITTLE_HALF(word) (word)
#endif
static inline __attribute__((unused)) uint64_t mk_stream_word(const uint8_t *p) {
    uint64_t word;
    __builtin_memcpy(&word, p, sizeof word);
    return word;
}
/* All n < 8 bytes of a short stream, with the first byte least significant. */
static inline __attribute__((unused)) uint64_t mk_stream_tail(const uint8_t *p, uint64_t n) {
    if (n >= 4) {
        uint32_t first, last;
        __builtin_memcpy(&first, p, sizeof first);
        __builtin_memcpy(&last, p + (n - 4), sizeof last);
        return (uint64_t)MK_LITTLE_HALF(first) | (uint64_t)MK_LITTLE_HALF(last) << (8 * (n - 4));
    }
    if (!n) return 0;
    return (uint64_t)p[0] | (uint64_t)p[n / 2] << (8 * (n / 2)) | (uint64_t)p[n - 1] << (8 * (n - 1));
}
/* Nonzero if one of four words at p and q differs. */
static inline __attribute__((unused)) uint64_t mk_stream_block(const uint8_t *p, const uint8_t *q) {
    uint64_t different = 0;
    for (unsigned k = 0; k < 32; k += 8) different |= mk_stream_word(p + k) ^ mk_stream_word(q + k);
    return different;
}
/* Negative, zero or positive, as the first different bytes are ordered. C compares them as
 * unsigned char, like the source loop, whose elements are u8. */
static inline __attribute__((unused)) int mk_order_bytes(const uint8_t *a, const uint8_t *b, uint64_t n) {
    return memcmp(a, b, n);
}
static inline __attribute__((unused)) int mk_same_bytes(const uint8_t *a, const uint8_t *b, uint64_t n) {
    if (n < 8) return mk_stream_tail(a, n) == mk_stream_tail(b, n);
    if (mk_stream_word(a) != mk_stream_word(b)) return 0;
    if (n >= 32) {
        for (uint64_t i = 0; i < n - 32; i += 32)
            if (mk_stream_block(a + i, b + i)) return 0;
        return !mk_stream_block(a + (n - 32), b + (n - 32));
    }
    uint64_t different = mk_stream_word(a + (n - 8)) ^ mk_stream_word(b + (n - 8));
    if (n > 16) {
        different |= mk_stream_word(a + 8) ^ mk_stream_word(b + 8);
        different |= mk_stream_word(a + (n - 16)) ^ mk_stream_word(b + (n - 16));
    }
    return !different;
}
/* The number of equal bytes before the first difference, at most n. */
static inline __attribute__((unused)) uint64_t mk_shared_bytes(const uint8_t *a, const uint8_t *b, uint64_t n) {
    uint64_t i = 0, different;
    if (n < 8) {
        different = mk_stream_tail(a, n) ^ mk_stream_tail(b, n);
        return different ? (uint64_t)__builtin_ctzll(different) / 8 : n;
    }
    while (n - i > 32 && !mk_stream_block(a + i, b + i)) i += 32;
    /* The blocks can leave less than a word. Step back over equal bytes. */
    if (n - i < 8) i = n - 8;
    for (;; i = n - i > 16 ? i + 8 : n - 8) {
        different = MK_LITTLE_WORD(mk_stream_word(a + i) ^ mk_stream_word(b + i));
        if (different) return i + (uint64_t)__builtin_ctzll(different) / 8;
        if (i == n - 8) return n;
    }
}
#if defined(__clang__) || defined(__GNUC__)
#define MK_UNUSED_LOCAL __attribute__((unused))
#else
#define MK_UNUSED_LOCAL
#endif


typedef struct { uint8_t *data; uint64_t len; } mk_slice_uint8_t;
_Static_assert(offsetof(mk_slice_uint8_t, data) == 0 && offsetof(mk_slice_uint8_t, len) == 8 && sizeof(mk_slice_uint8_t) == 16, "mk_slice_uint8_t layout");
typedef struct { uint8_t sentinel; } mk_unit;
_Static_assert(sizeof(mk_unit) == 1, "mk_unit layout");

static uint64_t mk_fn5(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2);
static uint64_t mk_fn6(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2);
static uint64_t mk_fn7(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2);
static uint64_t mk_fn8(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2);
static mk_unit mk_fn9(void);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}



static uint64_t mk_fn5(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v4, v5, v7, v9;
    MK_UNUSED_LOCAL uint8_t v6, v8, v10, v11;
    v3 = UINT64_C(0);
    {
        uint64_t shared = (v3 + UINT64_C(1)) < v2 ? v2 - (v3 + UINT64_C(1)) : 0;
        const uint64_t left = (v3 + UINT64_C(1));
        const uint64_t right = (v3 + UINT64_C(1));
        if (shared && left <= (*v0).len && shared <= (*v0).len - left && right <= (*v1).len && shared <= (*v1).len - right) {
            const uint64_t skipped = mk_shared_bytes((*v0).data + left, (*v1).data + right, shared);
            v3 += skipped;
            if (skipped < shared) return (v3 + UINT64_C(1));
        }
    }
    for (;;) {
        v4 = v3;
        v5 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
        v3 = v5;
        v6 = ((uint64_t)(v3) < (uint64_t)(v2));
        if (!(v6)) break;
        v7 = ((v3) < (*v0).len ? (v3) : (v3) % ((*v0).len + ((*v0).len == 0)));
        v8 = (*v0).data[v7];
        v9 = ((v3) < (*v1).len ? (v3) : (v3) % ((*v1).len + ((*v1).len == 0)));
        v10 = (*v1).data[v9];
        v11 = !(((v8) == (v10)));
        if (v11) {
            return v3;
        }
    }
    return v3;
}
static uint64_t mk_fn6(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v4, v5, v7, v9, v12, v13;
    MK_UNUSED_LOCAL uint8_t v6, v8, v10, v11;
    v3 = UINT64_C(0);
    v4 = v2;
    for (;;) {
        v5 = mk_i_narrow((uint64_t)(v4) - (uint64_t)(UINT64_C(1)), 64);
        v4 = v5;
        v6 = !(((v4) == (UINT64_C(0))));
        if (!(v6)) break;
        v7 = ((v3) < (*v0).len ? (v3) : (v3) % ((*v0).len + ((*v0).len == 0)));
        v8 = (*v0).data[v7];
        v9 = ((v3) < (*v1).len ? (v3) : (v3) % ((*v1).len + ((*v1).len == 0)));
        v10 = (*v1).data[v9];
        v11 = !(((v8) == (v10)));
        if (v11) {
            return v3;
        }
        v12 = v3;
        v13 = mk_i_narrow((uint64_t)(v12) + (uint64_t)(UINT64_C(1)), 64);
        v3 = v13;
    }
    return v3;
}
static uint64_t mk_fn7(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v4, v6, v9, v10;
    MK_UNUSED_LOCAL uint8_t v5, v7, v8, v11, v12;
    v3 = UINT64_C(0);
    {
        uint64_t shared = (v3 + UINT64_C(1)) < v2 ? v2 - (v3 + UINT64_C(1)) : 0;
        const uint64_t left = v3;
        const uint64_t right = v3;
        if (shared && left <= (*v0).len && shared <= (*v0).len - left && right <= (*v1).len && shared <= (*v1).len - right) {
            const uint64_t skipped = mk_shared_bytes((*v0).data + left, (*v1).data + right, shared);
            v3 += skipped;
        }
    }
    for (;;) {
        v4 = ((v3) < (*v0).len ? (v3) : (v3) % ((*v0).len + ((*v0).len == 0)));
        v5 = (*v0).data[v4];
        v6 = ((v3) < (*v1).len ? (v3) : (v3) % ((*v1).len + ((*v1).len == 0)));
        v7 = (*v1).data[v6];
        v8 = ((v5) == (v7));
        v9 = v3;
        v10 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(UINT64_C(1)), 64);
        v3 = v10;
        if (v8) {
            v12 = ((uint64_t)(v3) < (uint64_t)(v2));
            v11 = v12;
        }
        else {
            v11 = 0;
        }
        if (!(v11)) break;
    }
    return v3;
}
static uint64_t mk_fn8(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v6, v7, v8, v9, v11, v12;
    MK_UNUSED_LOCAL uint8_t v4, v5, v10, v13, v14;
    v3 = UINT64_C(0);
    {
        uint64_t shared = v3 < v2 ? v2 - v3 : 0;
        const uint64_t left = v3;
        const uint64_t right = v3;
        if (shared && left <= (*v0).len && shared <= (*v0).len - left && right <= (*v1).len && shared <= (*v1).len - right) {
            const uint64_t skipped = mk_shared_bytes((*v0).data + left, (*v1).data + right, shared);
            v3 += skipped;
        }
    }
    for (;;) {
        v4 = ((uint64_t)(v3) < (uint64_t)(v2));
        if (v4) {
            v6 = v3;
            v7 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(1)), 64);
            v3 = v7;
            v8 = mk_i_narrow((uint64_t)(v3) - (uint64_t)(UINT64_C(1)), 64);
            v9 = ((v8) < (*v0).len ? (v8) : (v8) % ((*v0).len + ((*v0).len == 0)));
            v10 = (*v0).data[v9];
            v11 = mk_i_narrow((uint64_t)(v3) - (uint64_t)(UINT64_C(1)), 64);
            v12 = ((v11) < (*v1).len ? (v11) : (v11) % ((*v1).len + ((*v1).len == 0)));
            v13 = (*v1).data[v12];
            v14 = ((v10) == (v13));
            v5 = v14;
        }
        else {
            v5 = 0;
        }
        if (!(v5)) break;
    }
    return v3;
}
static mk_unit mk_fn9(void) {
    return (mk_unit){0};
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
    (void)&mk_fn8;
    (void)&mk_fn9;
}
__attribute__((visibility("default"))) uint64_t makoto_2rv_4main_h1(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1, uint64_t v2) {
    return mk_fn5((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_2rv_4main_h5(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1, uint64_t v2) {
    return mk_fn6((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_2rv_4main_h6(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1, uint64_t v2) {
    return mk_fn7((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_2rv_4main_h7(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1, uint64_t v2) {
    return mk_fn8((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1, v2);
}
