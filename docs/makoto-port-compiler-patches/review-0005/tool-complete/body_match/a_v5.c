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

static uint64_t mk_fn5(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint64_t *restrict v3);
static uint64_t mk_fn6(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint64_t *restrict v3);
static uint64_t mk_fn7(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint64_t *restrict v3);
static uint64_t mk_fn8(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint64_t *restrict v3);
static mk_unit mk_fn9(void);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}



static uint64_t mk_fn5(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint64_t *restrict v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v4, v6, v8, v11, v12;
    MK_UNUSED_LOCAL uint8_t v5, v7, v9, v10, v13;
    v4 = UINT64_C(0);
    for (;;) {
        v5 = !(((v4) == (v2)));
        if (!(v5)) break;
        v6 = ((v4) < ((*v0)).len ? (v4) : (v4) % (((*v0)).len + (((*v0)).len == 0)));
        v7 = (*v0).data[v6];
        v8 = ((v4) < ((*v1)).len ? (v4) : (v4) % (((*v1)).len + (((*v1)).len == 0)));
        v9 = (*v1).data[v8];
        v10 = !(((v7) == (v9)));
        if (v10) {
            return v4;
        }
        v11 = v4;
        v12 = mk_i_narrow((uint64_t)(v11) + (uint64_t)(UINT64_C(1)), 64);
        v4 = v12;
        v13 = ((uint64_t)(v4) > (uint64_t)(v2));
        if (v13) {
            return UINT64_C(77);
        }
    }
    (*v3) = v4;
    return v4;
}
static uint64_t mk_fn6(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint64_t *restrict v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v4, v6, v7, v9, v10, v13, v14;
    MK_UNUSED_LOCAL uint8_t v5, v8, v11, v12;
    v4 = v2;
    for (;;) {
        v5 = !(((v4) == (UINT64_C(0))));
        if (!(v5)) break;
        v6 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(v4), 64);
        v7 = ((v6) < ((*v0)).len ? (v6) : (v6) % (((*v0)).len + (((*v0)).len == 0)));
        v8 = (*v0).data[v7];
        v9 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(v4), 64);
        v10 = ((v9) < ((*v1)).len ? (v9) : (v9) % (((*v1)).len + (((*v1)).len == 0)));
        v11 = (*v1).data[v10];
        v12 = !(((v8) == (v11)));
        if (v12) {
            return v4;
        }
        v13 = v4;
        v14 = mk_i_narrow((uint64_t)(v13) - (uint64_t)(UINT64_C(1)), 64);
        v4 = v14;
    }
    (*v3) = v4;
    return UINT64_C(0);
}
static uint64_t mk_fn7(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint64_t *restrict v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v4, v5, v7, v8, v10, v11, v14, v15, v16;
    MK_UNUSED_LOCAL uint8_t v6, v9, v12, v13;
    v4 = v2;
    v5 = UINT64_C(18446744073709551615);
    {
        uint64_t shared = UINT64_C(0) < v4 ? v4 - UINT64_C(0) : 0;
        const uint64_t left = (v5 + UINT64_C(1));
        const uint64_t right = (v5 + UINT64_C(1));
        if (shared && left <= ((*v0)).len && shared <= ((*v0)).len - left && right <= ((*v1)).len && shared <= ((*v1)).len - right) {
            const uint64_t skipped = mk_shared_bytes((*v0).data + left, (*v1).data + right, shared);
            v4 -= skipped;
            v5 += skipped;
            if (skipped < shared) return v5;
        }
    }
    for (;;) {
        v6 = ((uint64_t)(v4) > (uint64_t)(UINT64_C(0)));
        if (!(v6)) break;
        v7 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(1)), 64);
        v8 = ((v7) < ((*v0)).len ? (v7) : (v7) % (((*v0)).len + (((*v0)).len == 0)));
        v9 = (*v0).data[v8];
        v10 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(1)), 64);
        v11 = ((v10) < ((*v1)).len ? (v10) : (v10) % (((*v1)).len + (((*v1)).len == 0)));
        v12 = (*v1).data[v11];
        v13 = !(((v9) == (v12)));
        if (v13) {
            return v5;
        }
        v14 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(1)), 64);
        v5 = v14;
        v15 = v4;
        v16 = mk_i_narrow((uint64_t)(v15) - (uint64_t)(UINT64_C(1)), 64);
        v4 = v16;
    }
    (*v3) = v5;
    return v4;
}
static uint64_t mk_fn8(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint64_t *restrict v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v4, v6, v8, v11, v12, v13;
    MK_UNUSED_LOCAL uint8_t v5, v7, v9, v10;
    v4 = UINT64_C(0);
    {
        uint64_t shared = v4 < v2 ? v2 - v4 : 0;
        const uint64_t left = v4;
        const uint64_t right = v4;
        if (shared && left <= ((*v0)).len && shared <= ((*v0)).len - left && right <= ((*v1)).len && shared <= ((*v1)).len - right) {
            const uint64_t skipped = mk_shared_bytes((*v0).data + left, (*v1).data + right, shared);
            v4 += skipped;
            if (skipped < shared) return (v4 + UINT64_C(5));
        }
    }
    for (;;) {
        if (!(1)) break;
        v5 = ((uint64_t)(v4) >= (uint64_t)(v2));
        if (v5) {
            goto mk_break_s1;
        }
        v6 = ((v4) < ((*v0)).len ? (v4) : (v4) % (((*v0)).len + (((*v0)).len == 0)));
        v7 = (*v0).data[v6];
        v8 = ((v4) < ((*v1)).len ? (v4) : (v4) % (((*v1)).len + (((*v1)).len == 0)));
        v9 = (*v1).data[v8];
        v10 = !(((v7) == (v9)));
        if (v10) {
            v11 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(5)), 64);
            return v11;
        }
        v12 = v4;
        v13 = mk_i_narrow((uint64_t)(v12) + (uint64_t)(UINT64_C(1)), 64);
        v4 = v13;
    }
    mk_break_s1: ;
    (*v3) = v4;
    return v4;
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
__attribute__((visibility("default"))) uint64_t makoto_2rv_4main_l1(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1, uint64_t v2, uint64_t *v3) {
    return mk_fn5((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1, v2, v3);
}
__attribute__((visibility("default"))) uint64_t makoto_2rv_4main_l2(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1, uint64_t v2, uint64_t *v3) {
    return mk_fn6((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1, v2, v3);
}
__attribute__((visibility("default"))) uint64_t makoto_2rv_4main_l3(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1, uint64_t v2, uint64_t *v3) {
    return mk_fn7((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1, v2, v3);
}
__attribute__((visibility("default"))) uint64_t makoto_2rv_4main_l4(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1, uint64_t v2, uint64_t *v3) {
    return mk_fn8((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1, v2, v3);
}
