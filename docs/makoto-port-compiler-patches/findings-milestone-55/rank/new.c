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


typedef struct { uint8_t sentinel; } mk_unit;
_Static_assert(sizeof(mk_unit) == 1, "mk_unit layout");
typedef struct { uint8_t *data; uint64_t len; } mk_slice_uint8_t;
_Static_assert(offsetof(mk_slice_uint8_t, data) == 0 && offsetof(mk_slice_uint8_t, len) == 8 && sizeof(mk_slice_uint8_t) == 16, "mk_slice_uint8_t layout");
typedef struct { uint8_t data[16]; } mk_a16_uint8_t;
_Static_assert(offsetof(mk_a16_uint8_t, data) == 0 && sizeof(mk_a16_uint8_t) == 16 * sizeof(uint8_t), "mk_a16_uint8_t layout");

static mk_unit mk_fn5(void);
static uint64_t mk_fn6(mk_slice_uint8_t *v0, mk_a16_uint8_t *v1, uint64_t v2);
static uint64_t mk_fn7(mk_slice_uint8_t *v0, uint64_t v1, mk_slice_uint8_t *v2, mk_slice_uint8_t *v3, uint8_t v4, uint8_t v5);
static uint64_t mk_fn8(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2);
static uint64_t mk_fn9(mk_slice_uint8_t *v0, uint64_t *v1);
static uint64_t mk_fn10(mk_slice_uint8_t *v0, uint64_t v1);
static uint64_t mk_fn11(mk_slice_uint8_t *v0, uint64_t v1, mk_slice_uint8_t *v2, mk_slice_uint8_t *v3);
static inline __attribute__((always_inline)) uint64_t mk_fn12(mk_slice_uint8_t *v0, uint64_t v1);
static inline __attribute__((always_inline)) uint64_t mk_fn13(mk_slice_uint8_t *v0, uint64_t v1);
static inline __attribute__((always_inline)) uint64_t mk_fn14(mk_slice_uint8_t *v0, uint64_t v1);
static inline __attribute__((always_inline)) uint32_t mk_fn15(mk_slice_uint8_t *v0, uint32_t v1);
static inline __attribute__((always_inline)) uint8_t mk_fn16(uint8_t v0);
static inline __attribute__((always_inline)) uint64_t mk_fn17(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2);
static uint8_t mk_fn18(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2);
static inline __attribute__((always_inline)) uint8_t mk_fn19(mk_slice_uint8_t *v0, uint32_t v1, mk_slice_uint8_t *v2, uint32_t v3, uint32_t v4);
static inline __attribute__((always_inline)) uint32_t mk_fn20(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, mk_slice_uint8_t *v3, uint32_t v4, uint32_t v5);
static inline __attribute__((always_inline)) uint32_t mk_fn21(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3, mk_slice_uint8_t *v4, uint32_t v5, uint32_t v6, mk_slice_uint8_t *v7, uint32_t v8, uint32_t v9, uint32_t v10, uint8_t v11);
static inline __attribute__((always_inline)) uint8_t mk_fn22(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1);
static inline __attribute__((always_inline)) uint8_t mk_fn23(mk_slice_uint8_t *v0, uint64_t v1);
static inline __attribute__((always_inline)) uint32_t mk_fn24(mk_slice_uint8_t *v0, uint64_t v1, uint32_t v2, uint64_t v3);
static inline __attribute__((always_inline)) uint32_t mk_fn25(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2);
static inline __attribute__((always_inline)) uint32_t mk_fn26(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3, uint32_t v4, uint32_t v5, uint8_t v6);
static inline __attribute__((always_inline)) uint8_t mk_fn27(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3, uint32_t v4, uint32_t v5, uint32_t v6, uint32_t v7, uint8_t v8);
static inline __attribute__((always_inline)) uint32_t mk_fn28(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint64_t v3, uint32_t v4, uint32_t v5, uint32_t v6, uint64_t v7, uint32_t v8, uint8_t v9);
static uint64_t mk_fn29(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint64_t v3, uint64_t v4, uint64_t v5);
static inline __attribute__((always_inline)) uint64_t mk_fn30(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2);
static inline __attribute__((always_inline)) uint8_t mk_fn31(mk_slice_uint8_t *v0, uint64_t v1, uint8_t v2, uint64_t v3, uint64_t v4, uint64_t v5);
static inline __attribute__((always_inline)) uint32_t mk_fn32(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3, mk_slice_uint8_t *v4, mk_slice_uint8_t *v5, uint32_t v6);
static inline __attribute__((always_inline)) uint64_t mk_fn33(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint32_t v3, uint32_t v4, uint32_t v5, mk_slice_uint8_t *v6, mk_slice_uint8_t *v7, uint32_t v8, uint32_t v9, uint64_t v10);
static inline __attribute__((always_inline)) uint32_t mk_fn34(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint32_t v3, mk_slice_uint8_t *v4, mk_slice_uint8_t *v5, uint32_t v6);
static inline __attribute__((always_inline)) uint32_t mk_fn35(uint64_t v0, uint32_t v1);
static inline __attribute__((always_inline)) uint64_t mk_fn36(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint32_t v3, uint32_t v4, uint32_t v5, uint8_t v6, uint32_t v7, mk_slice_uint8_t *v8, mk_slice_uint8_t *v9, uint32_t v10, uint32_t v11);
static inline __attribute__((always_inline)) uint64_t mk_fn37(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint32_t v3, uint32_t v4, uint32_t v5, uint32_t v6, uint32_t v7, uint8_t v8, uint32_t v9, mk_slice_uint8_t *v10, mk_slice_uint8_t *v11, uint32_t v12, uint32_t v13);
static inline __attribute__((always_inline)) uint64_t mk_fn38(mk_slice_uint8_t *v0, uint64_t v1, mk_slice_uint8_t *v2, mk_slice_uint8_t *v3, uint32_t v4, uint32_t v5, uint32_t v6, uint8_t v7, uint32_t v8);
static inline __attribute__((always_inline)) uint32_t mk_fn39(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint32_t v3);
static inline __attribute__((always_inline)) uint64_t mk_fn40(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2);
static inline __attribute__((always_inline)) uint64_t mk_fn41(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint32_t v3, uint32_t v4);
static inline __attribute__((always_inline)) uint64_t mk_fn42(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2, uint32_t v3, uint8_t v4, uint64_t v5);
static inline __attribute__((always_inline)) uint8_t mk_fn43(mk_slice_uint8_t *v0);
static inline __attribute__((always_inline)) uint8_t mk_fn44(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3, mk_slice_uint8_t *v4);
static inline __attribute__((always_inline)) uint8_t mk_fn45(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1);
static inline __attribute__((always_inline)) uint64_t mk_fn46(mk_slice_uint8_t *v0, uint32_t v1, mk_slice_uint8_t *v2, uint32_t v3, uint8_t v4);
static inline __attribute__((always_inline)) uint64_t mk_fn47(mk_slice_uint8_t *v0, uint32_t v1, mk_slice_uint8_t *v2, mk_slice_uint8_t *v3, uint32_t v4, uint8_t v5);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}

static inline uint64_t mk_i_udivrem(uint64_t a, uint64_t b, int remainder) {
    if (b == 0) return 0;
    return remainder ? a % b : a / b;
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint64_t mk_fn6(mk_slice_uint8_t *v0, mk_a16_uint8_t *v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    uint8_t v7;
    (void)&v7;
    uint64_t v8;
    (void)&v8;
    v3 = (*v0).len;
    v4 = ((uint64_t)(v3) < (uint64_t)(UINT64_C(64)));
    if (v4) {
        v5 = 1;
    }
    else {
        v6 = (*v0).len;
        v7 = ((uint64_t)(v6) > (uint64_t)(UINT64_C(16384)));
        v5 = v7;
    }
    if (v5) {
        return UINT64_C(1);
    }
    v8 = mk_fn30(&((*v0)), &(mk_slice_uint8_t){ .data = (*v1).data, .len = UINT64_C(16) }, v2);
    return v8;
}
static uint64_t mk_fn7(mk_slice_uint8_t *v0, uint64_t v1, mk_slice_uint8_t *v2, mk_slice_uint8_t *v3, uint8_t v4, uint8_t v5) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    mk_slice_uint8_t view3 = *v3;
    v3 = &view3;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL uint32_t v24, v25, v27, v28, v29;
    MK_UNUSED_LOCAL uint64_t v6, v9, v12, v15, v18, v19, v20, v22, v26, v31;
    MK_UNUSED_LOCAL uint8_t v7, v8, v10, v11, v13, v14, v16, v21, v23, v30;
    v6 = (*v0).len;
    v7 = ((uint64_t)(v6) < (uint64_t)(UINT64_C(64)));
    if (v7) {
        v8 = 1;
    }
    else {
        v9 = (*v0).len;
        v10 = ((uint64_t)(v9) > (uint64_t)(UINT64_C(16384)));
        v8 = v10;
    }
    if (v8) {
        v11 = 1;
    }
    else {
        v12 = (*v2).len;
        v13 = ((uint64_t)(v12) > (uint64_t)(UINT64_C(16384)));
        v11 = v13;
    }
    if (v11) {
        v14 = 1;
    }
    else {
        v15 = (*v3).len;
        v16 = ((uint64_t)(v15) > (uint64_t)(UINT64_C(16384)));
        v14 = v16;
    }
    if (v14) {
        return UINT64_C(1);
    }
    v18 = mk_fn13(&((*v0)), UINT64_C(48));
    v19 = (*v0).len;
    v20 = mk_i_narrow((uint64_t)(v19), 64);
    v21 = ((uint64_t)(v18) > (uint64_t)(v20));
    if (v21) {
        return UINT64_C(1);
    }
    v22 = ((UINT64_C(44)) < (*v0).len ? (UINT64_C(44)) : (UINT64_C(44)) % ((*v0).len + ((*v0).len == 0)));
    v23 = (*v0).data[v22];
    if (v5) {
        v24 = UINT64_C(1);
    }
    else {
        v24 = UINT64_C(2);
    }
    v25 = v24;
    v26 = mk_fn12(&((*v0)), UINT64_C(46));
    v27 = mk_i_narrow((uint64_t)(v26), 32);
    v28 = mk_i_narrow((uint64_t)(v4), 32);
    v29 = mk_i_narrow((uint64_t)(v18), 32);
    v30 = ((v23) == (UINT64_C(0)));
    v31 = mk_fn38(&((*v0)), v1, &((*v2)), &((*v3)), v28, v25, v29, v30, v27);
    return v31;
}
static uint64_t mk_fn8(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v15;
    MK_UNUSED_LOCAL uint64_t v3, v6, v9, v10, v11, v13, v17, v18;
    MK_UNUSED_LOCAL uint8_t v4, v5, v7, v12, v14, v16;
    v3 = (*v0).len;
    v4 = ((uint64_t)(v3) < (uint64_t)(UINT64_C(64)));
    if (v4) {
        v5 = 1;
    }
    else {
        v6 = (*v0).len;
        v7 = ((uint64_t)(v6) > (uint64_t)(UINT64_C(16384)));
        v5 = v7;
    }
    if (v5) {
        return UINT64_C(1);
    }
    v9 = mk_fn13(&((*v0)), UINT64_C(48));
    v10 = (*v0).len;
    v11 = mk_i_narrow((uint64_t)(v10), 64);
    v12 = ((uint64_t)(v9) > (uint64_t)(v11));
    if (v12) {
        return UINT64_C(1);
    }
    v13 = ((UINT64_C(44)) < (*v0).len ? (UINT64_C(44)) : (UINT64_C(44)) % ((*v0).len + ((*v0).len == 0)));
    v14 = (*v0).data[v13];
    v15 = mk_i_narrow((uint64_t)(v9), 32);
    v16 = ((v14) == (UINT64_C(0)));
    v17 = mk_fn12(&((*v0)), UINT64_C(46));
    v18 = mk_fn42(&((*v0)), v1, v2, v15, v16, v17);
    return v18;
}
static uint64_t mk_fn9(mk_slice_uint8_t *v0, uint64_t *v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint32_t v8, v13, v16, v17, v20, v31, v32;
    MK_UNUSED_LOCAL uint64_t v2, v5, v7, v9, v10, v12, v14, v15, v23, v25, v26, v27, v28, v29, v30;
    MK_UNUSED_LOCAL uint8_t v3, v4, v6, v11, v18, v21, v24;
    v2 = (*v0).len;
    v3 = ((uint64_t)(v2) < (uint64_t)(UINT64_C(64)));
    if (v3) {
        v4 = 1;
    }
    else {
        v5 = (*v0).len;
        v6 = ((uint64_t)(v5) > (uint64_t)(UINT64_C(16384)));
        v4 = v6;
    }
    if (v4) {
        return UINT64_C(1);
    }
    v7 = mk_fn13(&((*v0)), UINT64_C(48));
    v8 = mk_i_narrow((uint64_t)(v7), 32);
    v9 = mk_i_narrow((uint64_t)(v8), 64);
    v10 = (*v0).len;
    v11 = ((uint64_t)(v9) > (uint64_t)(v10));
    if (v11) {
        return UINT64_C(1);
    }
    v12 = mk_fn12(&((*v0)), UINT64_C(46));
    v13 = mk_i_narrow((uint64_t)(v12), 32);
    v14 = (*v1);
    v15 = v14;
    v16 = UINT64_C(64);
    v17 = UINT64_C(0);
    for (;;) {
        v18 = ((uint64_t)(v17) < (uint64_t)(v13));
        if (!(v18)) break;
        v20 = mk_fn39(&((*v0)), v8, 0, v16);
        v21 = ((v20) == (UINT64_C(0)));
        if (v21) {
            (*v1) = v15;
            return UINT64_C(1);
        }
        v23 = mk_fn40(&((*v0)), v16, v20);
        v24 = ((uint64_t)(v15) < (uint64_t)(v23));
        if (v24) {
            (*v1) = v15;
            v25 = mk_i_narrow((uint64_t)(v16), 64);
            v26 = mk_i_narrow((uint64_t)(v17), 64);
            v27 = mk_i_narrow((uint64_t)(UINT64_C(65536)) * (uint64_t)(v26), 64);
            v28 = mk_i_narrow((uint64_t)(v25) + (uint64_t)(v27), 64);
            return v28;
        }
        v29 = v15;
        v30 = mk_i_narrow((uint64_t)(v29) - (uint64_t)(v23), 64);
        v15 = v30;
        v16 = v20;
        v31 = v17;
        v32 = mk_i_narrow((uint64_t)(v31) + (uint64_t)(UINT64_C(1)), 32);
        v17 = v32;
    }
    (*v1) = v15;
    return UINT64_C(0);
}
static uint64_t mk_fn10(mk_slice_uint8_t *v0, uint64_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint32_t v8, v16, v20;
    MK_UNUSED_LOCAL uint64_t v2, v5, v7, v9, v10, v13, v15, v17, v23, v24, v26, v27, v28, v29;
    MK_UNUSED_LOCAL uint8_t v3, v4, v6, v11, v12, v14, v18, v21, v25;
    v2 = (*v0).len;
    v3 = ((uint64_t)(v2) < (uint64_t)(UINT64_C(64)));
    if (v3) {
        v4 = 1;
    }
    else {
        v5 = (*v0).len;
        v6 = ((uint64_t)(v5) > (uint64_t)(UINT64_C(16384)));
        v4 = v6;
    }
    if (v4) {
        return UINT64_C(18446744073709551615);
    }
    v7 = mk_fn13(&((*v0)), UINT64_C(48));
    v8 = mk_i_narrow((uint64_t)(v7), 32);
    v9 = mk_i_narrow((uint64_t)(v8), 64);
    v10 = (*v0).len;
    v11 = ((uint64_t)(v9) > (uint64_t)(v10));
    if (v11) {
        v12 = 1;
    }
    else {
        v13 = mk_fn12(&((*v0)), UINT64_C(46));
        v14 = ((uint64_t)(v1) > (uint64_t)(v13));
        v12 = v14;
    }
    if (v12) {
        return UINT64_C(18446744073709551615);
    }
    v15 = v1;
    v16 = UINT64_C(64);
    v17 = UINT64_C(0);
    for (;;) {
        v18 = ((uint64_t)(v15) > (uint64_t)(UINT64_C(0)));
        if (!(v18)) break;
        v20 = mk_fn39(&((*v0)), v8, 0, v16);
        v21 = ((v20) == (UINT64_C(0)));
        if (v21) {
            return UINT64_C(18446744073709551615);
        }
        v23 = mk_fn40(&((*v0)), v16, v20);
        v24 = mk_i_narrow((uint64_t)(UINT64_C(18446744073709551615)) - (uint64_t)(v17), 64);
        v25 = ((uint64_t)(v23) >= (uint64_t)(v24));
        if (v25) {
            return UINT64_C(18446744073709551615);
        }
        v26 = v17;
        v27 = mk_i_narrow((uint64_t)(v26) + (uint64_t)(v23), 64);
        v17 = v27;
        v16 = v20;
        v28 = v15;
        v29 = mk_i_narrow((uint64_t)(v28) - (uint64_t)(UINT64_C(1)), 64);
        v15 = v29;
    }
    return v17;
}
static uint64_t mk_fn11(mk_slice_uint8_t *v0, uint64_t v1, mk_slice_uint8_t *v2, mk_slice_uint8_t *v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    mk_slice_uint8_t view3 = *v3;
    v3 = &view3;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint32_t v22, v23;
    MK_UNUSED_LOCAL uint64_t v4, v7, v10, v13, v16, v17, v18, v20, v25;
    MK_UNUSED_LOCAL uint8_t v5, v6, v8, v9, v11, v12, v14, v19, v21, v24;
    v4 = (*v0).len;
    v5 = ((uint64_t)(v4) < (uint64_t)(UINT64_C(64)));
    if (v5) {
        v6 = 1;
    }
    else {
        v7 = (*v0).len;
        v8 = ((uint64_t)(v7) > (uint64_t)(UINT64_C(16384)));
        v6 = v8;
    }
    if (v6) {
        v9 = 1;
    }
    else {
        v10 = (*v2).len;
        v11 = ((uint64_t)(v10) > (uint64_t)(UINT64_C(16384)));
        v9 = v11;
    }
    if (v9) {
        v12 = 1;
    }
    else {
        v13 = (*v3).len;
        v14 = ((uint64_t)(v13) > (uint64_t)(UINT64_C(16384)));
        v12 = v14;
    }
    if (v12) {
        return UINT64_C(1);
    }
    v16 = mk_fn13(&((*v0)), UINT64_C(48));
    v17 = (*v0).len;
    v18 = mk_i_narrow((uint64_t)(v17), 64);
    v19 = ((uint64_t)(v16) > (uint64_t)(v18));
    if (v19) {
        return UINT64_C(1);
    }
    v20 = ((UINT64_C(44)) < (*v0).len ? (UINT64_C(44)) : (UINT64_C(44)) % ((*v0).len + ((*v0).len == 0)));
    v21 = (*v0).data[v20];
    v22 = mk_fn35(v1, UINT64_C(0));
    v23 = mk_i_narrow((uint64_t)(v16), 32);
    v24 = ((v21) == (UINT64_C(0)));
    v25 = mk_fn47(&((*v0)), v22, &((*v2)), &((*v3)), v23, v24);
    return v25;
}
static inline __attribute__((always_inline)) uint64_t mk_fn12(mk_slice_uint8_t *v0, uint64_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v5, v7, v8, v9, v11, v12, v13;
    MK_UNUSED_LOCAL uint8_t v4, v6, v10;
    v2 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(2)), 64);
    v3 = (*v0).len;
    v4 = ((uint64_t)(v2) > (uint64_t)(v3));
    if (v4) {
        return UINT64_C(0);
    }
    v5 = ((v1) < (*v0).len ? (v1) : (v1) % ((*v0).len + ((*v0).len == 0)));
    v6 = (*v0).data[v5];
    v7 = mk_i_narrow((uint64_t)(v6), 64);
    v8 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
    v9 = ((v8) < (*v0).len ? (v8) : (v8) % ((*v0).len + ((*v0).len == 0)));
    v10 = (*v0).data[v9];
    v11 = mk_i_narrow((uint64_t)(v10), 64);
    v12 = mk_i_narrow((uint64_t)(v11) << ((uint64_t)(UINT64_C(8)) & 63U), 64);
    v13 = mk_i_narrow((uint64_t)(v7) | (uint64_t)(v12), 64);
    return v13;
}
static inline __attribute__((always_inline)) uint64_t mk_fn13(mk_slice_uint8_t *v0, uint64_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v5, v6, v7, v8, v9;
    MK_UNUSED_LOCAL uint8_t v4;
    v2 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(4)), 64);
    v3 = (*v0).len;
    v4 = ((uint64_t)(v2) > (uint64_t)(v3));
    if (v4) {
        return UINT64_C(0);
    }
    v5 = mk_fn12(&((*v0)), v1);
    v6 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(2)), 64);
    v7 = mk_fn12(&((*v0)), v6);
    v8 = mk_i_narrow((uint64_t)(v7) << ((uint64_t)(UINT64_C(16)) & 63U), 64);
    v9 = mk_i_narrow((uint64_t)(v5) | (uint64_t)(v8), 64);
    return v9;
}
static inline __attribute__((always_inline)) uint64_t mk_fn14(mk_slice_uint8_t *v0, uint64_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v5, v6, v7, v8, v9;
    MK_UNUSED_LOCAL uint8_t v4;
    v2 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(8)), 64);
    v3 = (*v0).len;
    v4 = ((uint64_t)(v2) > (uint64_t)(v3));
    if (v4) {
        return UINT64_C(0);
    }
    v5 = mk_fn13(&((*v0)), v1);
    v6 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(4)), 64);
    v7 = mk_fn13(&((*v0)), v6);
    v8 = mk_i_narrow((uint64_t)(v7) << ((uint64_t)(UINT64_C(32)) & 63U), 64);
    v9 = mk_i_narrow((uint64_t)(v5) | (uint64_t)(v8), 64);
    return v9;
}
static inline __attribute__((always_inline)) uint32_t mk_fn15(mk_slice_uint8_t *v0, uint32_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint32_t v4;
    (void)&v4;
    v2 = mk_i_narrow((uint64_t)(v1), 64);
    v3 = mk_fn13(&((*v0)), v2);
    v4 = mk_i_narrow((uint64_t)(v3), 32);
    return v4;
}
static inline __attribute__((always_inline)) uint8_t mk_fn16(uint8_t v0) {
    (void)&v0;
    uint8_t v1;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    v1 = ((uint64_t)(UINT64_C(128)) <= (uint64_t)(v0));
    if (v1) {
        v3 = ((uint64_t)(v0) <= (uint64_t)(UINT64_C(191)));
        v2 = v3;
    }
    else {
        v2 = 0;
    }
    return v2;
}
static inline __attribute__((always_inline)) uint64_t mk_fn17(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v10, v13, v14, v19, v20, v22, v25, v26, v38, v41, v42;
    MK_UNUSED_LOCAL uint8_t v4, v5, v6, v7, v8, v9, v11, v12, v15, v16, v17, v18, v21, v23, v24, v27;
    MK_UNUSED_LOCAL uint8_t v28, v29, v30, v31, v32, v33, v34, v35, v36, v37, v39, v40, v43, v44, v45, v46;
    MK_UNUSED_LOCAL uint8_t v47, v48, v49, v50, v51, v52;
    v3 = ((v1) < (*v0).len ? (v1) : (v1) % ((*v0).len + ((*v0).len == 0)));
    v4 = (*v0).data[v3];
    v5 = ((uint64_t)(v4) < (uint64_t)(UINT64_C(128)));
    if (v5) {
        return UINT64_C(1);
    }
    v6 = ((uint64_t)(v4) < (uint64_t)(UINT64_C(194)));
    if (v6) {
        v7 = 1;
    }
    else {
        v8 = ((uint64_t)(v4) > (uint64_t)(UINT64_C(244)));
        v7 = v8;
    }
    if (v7) {
        v9 = 1;
    }
    else {
        v10 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(2)), 64);
        v11 = ((uint64_t)(v10) > (uint64_t)(v2));
        v9 = v11;
    }
    if (v9) {
        v12 = 1;
    }
    else {
        v13 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
        v14 = ((v13) < (*v0).len ? (v13) : (v13) % ((*v0).len + ((*v0).len == 0)));
        v15 = (*v0).data[v14];
        v16 = mk_fn16(v15);
        v17 = !(v16);
        v12 = v17;
    }
    if (v12) {
        return UINT64_C(0);
    }
    v18 = ((uint64_t)(v4) < (uint64_t)(UINT64_C(224)));
    if (v18) {
        return UINT64_C(2);
    }
    v19 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
    v20 = ((v19) < (*v0).len ? (v19) : (v19) % ((*v0).len + ((*v0).len == 0)));
    v21 = (*v0).data[v20];
    v22 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(3)), 64);
    v23 = ((uint64_t)(v22) > (uint64_t)(v2));
    if (v23) {
        v24 = 1;
    }
    else {
        v25 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(2)), 64);
        v26 = ((v25) < (*v0).len ? (v25) : (v25) % ((*v0).len + ((*v0).len == 0)));
        v27 = (*v0).data[v26];
        v28 = mk_fn16(v27);
        v29 = !(v28);
        v24 = v29;
    }
    if (v24) {
        return UINT64_C(0);
    }
    v30 = ((uint64_t)(v4) < (uint64_t)(UINT64_C(240)));
    if (v30) {
        v31 = ((v4) == (UINT64_C(224)));
        if (v31) {
            v33 = ((uint64_t)(v21) < (uint64_t)(UINT64_C(160)));
            v32 = v33;
        }
        else {
            v32 = 0;
        }
        if (v32) {
            v34 = 1;
        }
        else {
            v35 = ((v4) == (UINT64_C(237)));
            if (v35) {
                v37 = ((uint64_t)(v21) >= (uint64_t)(UINT64_C(160)));
                v36 = v37;
            }
            else {
                v36 = 0;
            }
            v34 = v36;
        }
        if (v34) {
            return UINT64_C(0);
        }
        return UINT64_C(3);
    }
    v38 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(4)), 64);
    v39 = ((uint64_t)(v38) > (uint64_t)(v2));
    if (v39) {
        v40 = 1;
    }
    else {
        v41 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(3)), 64);
        v42 = ((v41) < (*v0).len ? (v41) : (v41) % ((*v0).len + ((*v0).len == 0)));
        v43 = (*v0).data[v42];
        v44 = mk_fn16(v43);
        v45 = !(v44);
        v40 = v45;
    }
    if (v40) {
        return UINT64_C(0);
    }
    v46 = ((v4) == (UINT64_C(240)));
    if (v46) {
        v48 = ((uint64_t)(v21) < (uint64_t)(UINT64_C(144)));
        v47 = v48;
    }
    else {
        v47 = 0;
    }
    if (v47) {
        v49 = 1;
    }
    else {
        v50 = ((v4) == (UINT64_C(244)));
        if (v50) {
            v52 = ((uint64_t)(v21) >= (uint64_t)(UINT64_C(144)));
            v51 = v52;
        }
        else {
            v51 = 0;
        }
        v49 = v51;
    }
    if (v49) {
        return UINT64_C(0);
    }
    return UINT64_C(4);
}
static uint8_t mk_fn18(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint64_t v6;
    (void)&v6;
    uint8_t v7;
    (void)&v7;
    uint64_t v8;
    (void)&v8;
    uint64_t v9;
    (void)&v9;
    v3 = v1;
    for (;;) {
        v4 = ((uint64_t)(v3) < (uint64_t)(v2));
        if (!(v4)) break;
        v6 = mk_fn17(&((*v0)), v3, v2);
        v7 = ((v6) == (UINT64_C(0)));
        if (v7) {
            return 0;
        }
        v8 = v3;
        v9 = mk_i_narrow((uint64_t)(v8) + (uint64_t)(v6), 64);
        v3 = v9;
    }
    return 1;
}
static inline __attribute__((always_inline)) uint8_t mk_fn19(mk_slice_uint8_t *v0, uint32_t v1, mk_slice_uint8_t *v2, uint32_t v3, uint32_t v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint64_t v5, v6, v7, v8, v10, v11, v13, v14, v17, v18;
    MK_UNUSED_LOCAL uint8_t v9, v12, v15, v16;
    v5 = mk_i_narrow((uint64_t)(v1), 64);
    v6 = mk_i_narrow((uint64_t)(v3), 64);
    v7 = mk_i_narrow((uint64_t)(v4), 64);
    v8 = UINT64_C(0);
    {
        uint64_t shared = v8 < v7 ? v7 - v8 : 0;
        const uint64_t left = (v5 + v8);
        const uint64_t right = (v6 + v8);
        if (shared && left <= (*v0).len && shared <= (*v0).len - left && right <= (*v2).len && shared <= (*v2).len - right) {
            if (!mk_same_bytes((*v0).data + left, (*v2).data + right, shared)) return 0;
            v8 += shared;
        }
    }
    for (;;) {
        v9 = ((uint64_t)(v8) < (uint64_t)(v7));
        if (!(v9)) break;
        v10 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(v8), 64);
        v11 = ((v10) < (*v0).len ? (v10) : (v10) % ((*v0).len + ((*v0).len == 0)));
        v12 = (*v0).data[v11];
        v13 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(v8), 64);
        v14 = ((v13) < (*v2).len ? (v13) : (v13) % ((*v2).len + ((*v2).len == 0)));
        v15 = (*v2).data[v14];
        v16 = !(((v12) == (v15)));
        if (v16) {
            return 0;
        }
        v17 = v8;
        v18 = mk_i_narrow((uint64_t)(v17) + (uint64_t)(UINT64_C(1)), 64);
        v8 = v18;
    }
    return 1;
}
static inline __attribute__((always_inline)) uint32_t mk_fn20(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, mk_slice_uint8_t *v3, uint32_t v4, uint32_t v5) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view3 = *v3;
    v3 = &view3;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL uint32_t v7, v9, v10, v12, v13, v27;
    MK_UNUSED_LOCAL uint64_t v14, v15, v16, v17, v19, v20, v22, v23, v28, v29;
    MK_UNUSED_LOCAL uint8_t v6, v8, v11, v18, v21, v24, v25, v26;
    v6 = ((uint64_t)(v2) < (uint64_t)(v5));
    if (v6) {
        v7 = UINT64_C(0);
    }
    else {
        v8 = ((v2) == (v5));
        if (v8) {
            v9 = UINT64_C(1);
        }
        else {
            v9 = UINT64_C(2);
        }
        v7 = v9;
    }
    v10 = v7;
    v11 = ((uint64_t)(v2) < (uint64_t)(v5));
    if (v11) {
        v12 = v2;
    }
    else {
        v12 = v5;
    }
    v13 = v12;
    v14 = mk_i_narrow((uint64_t)(v1), 64);
    v15 = mk_i_narrow((uint64_t)(v4), 64);
    v16 = mk_i_narrow((uint64_t)(v13), 64);
    v17 = UINT64_C(0);
    {
        uint64_t shared = v17 < v16 ? v16 - v17 : 0;
        const uint64_t left = (v14 + v17);
        const uint64_t right = (v15 + v17);
        if (shared && left <= (*v0).len && shared <= (*v0).len - left && right <= (*v3).len && shared <= (*v3).len - right) {
            const int order = mk_order_bytes((*v0).data + left, (*v3).data + right, shared);
            if (order) return order < 0 ? UINT64_C(0) : UINT64_C(2);
            v17 += shared;
        }
    }
    for (;;) {
        v18 = ((uint64_t)(v17) < (uint64_t)(v16));
        if (!(v18)) break;
        v19 = mk_i_narrow((uint64_t)(v14) + (uint64_t)(v17), 64);
        v20 = ((v19) < (*v0).len ? (v19) : (v19) % ((*v0).len + ((*v0).len == 0)));
        v21 = (*v0).data[v20];
        v22 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(v17), 64);
        v23 = ((v22) < (*v3).len ? (v22) : (v22) % ((*v3).len + ((*v3).len == 0)));
        v24 = (*v3).data[v23];
        v25 = !(((v21) == (v24)));
        if (v25) {
            v26 = ((uint64_t)(v21) < (uint64_t)(v24));
            if (v26) {
                v27 = UINT64_C(0);
            }
            else {
                v27 = UINT64_C(2);
            }
            return v27;
        }
        v28 = v17;
        v29 = mk_i_narrow((uint64_t)(v28) + (uint64_t)(UINT64_C(1)), 64);
        v17 = v29;
    }
    return v10;
}
static inline __attribute__((always_inline)) uint32_t mk_fn21(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3, mk_slice_uint8_t *v4, uint32_t v5, uint32_t v6, mk_slice_uint8_t *v7, uint32_t v8, uint32_t v9, uint32_t v10, uint8_t v11) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view4 = *v4;
    v4 = &view4;
    mk_slice_uint8_t view7 = *v7;
    v7 = &view7;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    (void)&v7;
    (void)&v8;
    (void)&v9;
    (void)&v10;
    (void)&v11;
    MK_UNUSED_LOCAL uint32_t v12, v13, v15, v21, v24, v25, v26;
    MK_UNUSED_LOCAL uint64_t v17, v18, v19;
    MK_UNUSED_LOCAL uint8_t v16, v20, v22, v23;
    if (v11) {
        v12 = UINT64_C(1);
    }
    else {
        v13 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(5)), 32);
        v12 = mk_fn20(&((*v0)), v13, v2, &((*v4)), v5, v6);
    }
    v15 = v12;
    v16 = !(((v15) == (UINT64_C(1))));
    if (v16) {
        return v15;
    }
    v17 = mk_i_narrow((uint64_t)(v1), 64);
    v18 = mk_i_narrow((uint64_t)(v17) + (uint64_t)(UINT64_C(4)), 64);
    v19 = ((v18) < (*v0).len ? (v18) : (v18) % ((*v0).len + ((*v0).len == 0)));
    v20 = (*v0).data[v19];
    v21 = mk_i_narrow((uint64_t)(v20), 32);
    v22 = ((uint64_t)(v21) < (uint64_t)(v10));
    if (v22) {
        return UINT64_C(0);
    }
    v23 = ((uint64_t)(v21) > (uint64_t)(v10));
    if (v23) {
        return UINT64_C(2);
    }
    v24 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(5)), 32);
    v25 = mk_i_narrow((uint64_t)(v24) + (uint64_t)(v2), 32);
    v26 = mk_fn20(&((*v0)), v25, v3, &((*v7)), v8, v9);
    return v26;
}
static inline __attribute__((always_inline)) uint8_t mk_fn22(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v5, v7, v10, v12;
    MK_UNUSED_LOCAL uint8_t v3, v4, v6, v8, v9, v11, v13, v14, v15;
    v2 = mk_fn14(&((*v0)), UINT64_C(0));
    v3 = !(((v2) == (UINT64_C(5417066523289403723))));
    if (v3) {
        v4 = 1;
    }
    else {
        v5 = mk_fn14(&((*v0)), UINT64_C(8));
        v6 = !(((v5) == (UINT64_C(3616443484875605078))));
        v4 = v6;
    }
    if (v4) {
        return 0;
    }
    v7 = mk_fn13(&((*v0)), UINT64_C(16));
    v8 = !(((v7) == (UINT64_C(2))));
    if (v8) {
        v9 = 1;
    }
    else {
        v10 = mk_fn13(&((*v0)), UINT64_C(60));
        v11 = !(((v10) == (UINT64_C(0))));
        v9 = v11;
    }
    if (v9) {
        return 0;
    }
    v12 = ((UINT64_C(45)) < (*v0).len ? (UINT64_C(45)) : (UINT64_C(45)) % ((*v0).len + ((*v0).len == 0)));
    v13 = (*v0).data[v12];
    v14 = ((v13) == (UINT64_C(0)));
    if (v14) {
        v15 = mk_fn19(&((*v0)), UINT64_C(20), &((*v1)), UINT64_C(0), UINT64_C(16));
    }
    else {
        v15 = 0;
    }
    return v15;
}
static inline __attribute__((always_inline)) uint8_t mk_fn23(mk_slice_uint8_t *v0, uint64_t v1) {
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
static inline __attribute__((always_inline)) uint32_t mk_fn24(mk_slice_uint8_t *v0, uint64_t v1, uint32_t v2, uint64_t v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v4, v5, v8, v9, v11, v12, v14, v20, v21, v23, v25, v32;
    MK_UNUSED_LOCAL uint8_t v6, v15, v16, v17, v18, v19, v22, v26, v27, v28, v29, v30, v31, v33, v34, v35;
    MK_UNUSED_LOCAL uint8_t v36;
    v4 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(32)), 64);
    v5 = (*v0).len;
    v6 = ((uint64_t)(v4) > (uint64_t)(v5));
    if (v6) {
        return UINT64_C(0);
    }
    v8 = mk_fn14(&((*v0)), v1);
    v9 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(8)), 64);
    v11 = mk_fn14(&((*v0)), v9);
    v12 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(16)), 64);
    v14 = mk_fn14(&((*v0)), v12);
    v15 = ((v2) == (UINT64_C(0)));
    if (v15) {
        v16 = !(((v11) == (UINT64_C(0))));
        if (v16) {
            v17 = 1;
        }
        else {
            v18 = !(((v14) == (UINT64_C(0))));
            v17 = v18;
        }
        if (v17) {
            v19 = 1;
        }
        else {
            v20 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(24)), 64);
            v21 = mk_fn14(&((*v0)), v20);
            v22 = !(((v21) == (UINT64_C(0))));
            v19 = v22;
        }
        if (v19) {
            return UINT64_C(9);
        }
    }
    else {
        v23 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(24)), 64);
        v25 = mk_fn13(&((*v0)), v23);
        v26 = ((v11) == (UINT64_C(0)));
        if (v26) {
            v27 = 1;
        }
        else {
            v28 = ((uint64_t)(v25) > (uint64_t)(UINT64_C(41943040)));
            v27 = v28;
        }
        if (v27) {
            v29 = 1;
        }
        else {
            v30 = ((uint64_t)(v14) < (uint64_t)(UINT64_C(116)));
            v29 = v30;
        }
        if (v29) {
            v31 = 1;
        }
        else {
            v32 = mk_i_narrow((uint64_t)(UINT64_C(67108864)) - (uint64_t)(v25), 64);
            v33 = ((uint64_t)(v14) > (uint64_t)(v32));
            v31 = v33;
        }
        if (v31) {
            return UINT64_C(10);
        }
    }
    v34 = ((v8) == (UINT64_C(0)));
    if (v34) {
        v35 = 1;
    }
    else {
        v36 = ((uint64_t)(v8) > (uint64_t)(v3));
        v35 = v36;
    }
    if (v35) {
        return UINT64_C(11);
    }
    return UINT64_C(0);
}
static inline __attribute__((always_inline)) uint32_t mk_fn25(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v4, v7, v12, v13, v15, v17, v19;
    MK_UNUSED_LOCAL uint8_t v5, v8, v9, v10, v11, v14, v18, v20;
    v3 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(56)), 64);
    v4 = (*v0).len;
    v5 = ((uint64_t)(v3) > (uint64_t)(v4));
    if (v5) {
        return UINT64_C(0);
    }
    v7 = mk_fn14(&((*v0)), v1);
    v8 = ((v7) == (UINT64_C(0)));
    if (v8) {
        v9 = 1;
    }
    else {
        v10 = ((v7) == (UINT64_C(18446744073709551615)));
        v9 = v10;
    }
    if (v9) {
        v11 = 1;
    }
    else {
        v12 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(8)), 64);
        v13 = mk_fn14(&((*v0)), v12);
        v14 = ((v13) == (UINT64_C(18446744073709551615)));
        v11 = v14;
    }
    if (v11) {
        return UINT64_C(12);
    }
    v15 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(48)), 64);
    v17 = mk_fn14(&((*v0)), v15);
    v18 = ((v17) == (UINT64_C(0)));
    if (v18) {
        return UINT64_C(13);
    }
    v19 = mk_i_narrow((uint64_t)(UINT64_C(18446744073709551615)) - (uint64_t)(v2), 64);
    v20 = ((uint64_t)(v17) > (uint64_t)(v19));
    if (v20) {
        return UINT64_C(14);
    }
    return UINT64_C(0);
}
static inline __attribute__((always_inline)) uint32_t mk_fn26(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3, uint32_t v4, uint32_t v5, uint8_t v6) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    MK_UNUSED_LOCAL uint32_t v7, v8, v9;
    MK_UNUSED_LOCAL uint64_t v22, v23, v24, v25, v26, v27;
    MK_UNUSED_LOCAL uint8_t v10, v11, v12, v13, v14, v15, v16, v17, v18, v19, v20, v21, v28, v29;
    v7 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(5)), 32);
    v8 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(v3), 32);
    v9 = mk_i_narrow((uint64_t)(v8) + (uint64_t)(v4), 32);
    v10 = ((uint64_t)(v9) > (uint64_t)(v1));
    if (v10) {
        return UINT64_C(5);
    }
    v11 = ((uint64_t)(v3) < (uint64_t)(UINT64_C(1)));
    if (v11) {
        v12 = 1;
    }
    else {
        v13 = ((uint64_t)(v3) > (uint64_t)(UINT64_C(1024)));
        v12 = v13;
    }
    if (v12) {
        v14 = 1;
    }
    else {
        v15 = ((uint64_t)(v4) > (uint64_t)(UINT64_C(4096)));
        v14 = v15;
    }
    if (v14) {
        return UINT64_C(5);
    }
    v16 = ((uint64_t)(v5) > (uint64_t)(UINT64_C(1)));
    if (v16) {
        return UINT64_C(5);
    }
    v17 = ((v5) == (UINT64_C(0)));
    if (v17) {
        v19 = !(((v4) == (UINT64_C(0))));
        v18 = v19;
    }
    else {
        v18 = 0;
    }
    if (v18) {
        return UINT64_C(5);
    }
    v20 = !(v6);
    if (v20) {
        v22 = mk_i_narrow((uint64_t)(v2), 64);
        v23 = mk_i_narrow((uint64_t)(v22) + (uint64_t)(UINT64_C(5)), 64);
        v24 = mk_i_narrow((uint64_t)(v2), 64);
        v25 = mk_i_narrow((uint64_t)(v24) + (uint64_t)(UINT64_C(5)), 64);
        v26 = mk_i_narrow((uint64_t)(v3), 64);
        v27 = mk_i_narrow((uint64_t)(v25) + (uint64_t)(v26), 64);
        v28 = mk_fn18(&((*v0)), v23, v27);
        v29 = !(v28);
        v21 = v29;
    }
    else {
        v21 = 0;
    }
    if (v21) {
        return UINT64_C(6);
    }
    return UINT64_C(0);
}
static inline __attribute__((always_inline)) uint8_t mk_fn27(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3, uint32_t v4, uint32_t v5, uint32_t v6, uint32_t v7, uint8_t v8) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    (void)&v7;
    (void)&v8;
    uint32_t v9;
    (void)&v9;
    uint32_t v10;
    (void)&v10;
    uint32_t v11;
    (void)&v11;
    uint32_t v12;
    (void)&v12;
    uint8_t v13;
    (void)&v13;
    v9 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(5)), 32);
    v10 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(5)), 32);
    v11 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(v5), 32);
    v12 = mk_fn21(&((*v0)), v1, v2, v3, &((*v0)), v9, v5, &((*v0)), v11, v6, v7, v8);
    v13 = ((v12) == (UINT64_C(0)));
    return v13;
}
static inline __attribute__((always_inline)) uint32_t mk_fn28(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint64_t v3, uint32_t v4, uint32_t v5, uint32_t v6, uint64_t v7, uint32_t v8, uint8_t v9) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    (void)&v7;
    (void)&v8;
    (void)&v9;
    MK_UNUSED_LOCAL uint32_t v10, v11, v12, v16, v18;
    MK_UNUSED_LOCAL uint64_t v15, v17;
    MK_UNUSED_LOCAL uint8_t v13, v14;
    if (v2) {
        v10 = UINT64_C(32);
    }
    else {
        v10 = UINT64_C(56);
    }
    v11 = v10;
    v12 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(v11), 32);
    v13 = ((uint64_t)(v12) > (uint64_t)(v1));
    if (v13) {
        return UINT64_C(7);
    }
    v14 = !(v9);
    if (v14) {
        return UINT64_C(8);
    }
    if (v2) {
        v15 = mk_i_narrow((uint64_t)(v5), 64);
        v16 = mk_fn24(&((*v0)), v15, v6, v3);
        return v16;
    }
    v17 = mk_i_narrow((uint64_t)(v5), 64);
    v18 = mk_fn25(&((*v0)), v17, v7);
    return v18;
}
static uint64_t mk_fn29(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint64_t v3, uint64_t v4, uint64_t v5) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL uint32_t v10, v11, v12, v13, v14, v15, v16, v25, v28, v29, v30, v35, v36, v37, v38, v45;
    MK_UNUSED_LOCAL uint32_t v46, v50, v58, v66, v73;
    MK_UNUSED_LOCAL uint64_t v6, v7, v8, v9, v17, v18, v20, v21, v22, v31, v32, v33, v52, v60, v64, v65;
    MK_UNUSED_LOCAL uint64_t v67, v68, v70, v71, v72, v74, v75, v79, v80, v81, v82, v83, v84, v85, v86, v87;
    MK_UNUSED_LOCAL uint64_t v88;
    MK_UNUSED_LOCAL uint8_t v19, v23, v24, v26, v34, v39, v40, v41, v42, v43, v44, v48, v51, v53, v54, v56;
    MK_UNUSED_LOCAL uint8_t v59, v61, v62, v63, v76, v77, v78;
    v6 = mk_i_udivrem(v4, UINT64_C(4), 0);
    v7 = mk_i_udivrem(v4, UINT64_C(2), 0);
    v8 = mk_i_narrow((uint64_t)(UINT64_C(3)) * (uint64_t)(v4), 64);
    v9 = mk_i_udivrem(v8, UINT64_C(4), 0);
    v10 = UINT64_C(0);
    v11 = UINT64_C(0);
    v12 = UINT64_C(0);
    v13 = UINT64_C(64);
    v14 = UINT64_C(0);
    v15 = UINT64_C(0);
    v16 = UINT64_C(0);
    v17 = UINT64_C(0);
    v18 = UINT64_C(0);
    for (;;) {
        v19 = ((uint64_t)(v17) < (uint64_t)(v4));
        if (!(v19)) break;
        v20 = mk_i_narrow((uint64_t)(v13), 64);
        v21 = mk_i_narrow((uint64_t)(v20) + (uint64_t)(UINT64_C(5)), 64);
        v22 = (*v0).len;
        v23 = ((uint64_t)(v21) > (uint64_t)(v22));
        if (v23) {
            v24 = 1;
        }
        else {
            v25 = mk_i_narrow((uint64_t)(v13) + (uint64_t)(UINT64_C(5)), 32);
            v26 = ((uint64_t)(v25) > (uint64_t)(v1));
            v24 = v26;
        }
        if (v24) {
            return UINT64_C(4);
        }
        v28 = mk_fn15(&((*v0)), v13);
        v29 = mk_i_udivrem(v28, UINT64_C(65536), 1);
        v30 = mk_i_udivrem(v28, UINT64_C(65536), 0);
        v31 = mk_i_narrow((uint64_t)(v13), 64);
        v32 = mk_i_narrow((uint64_t)(v31) + (uint64_t)(UINT64_C(4)), 64);
        v33 = ((v32) < (*v0).len ? (v32) : (v32) % ((*v0).len + ((*v0).len == 0)));
        v34 = (*v0).data[v33];
        v35 = mk_i_narrow((uint64_t)(v34), 32);
        v36 = mk_i_narrow((uint64_t)(v13) + (uint64_t)(UINT64_C(5)), 32);
        v37 = mk_i_narrow((uint64_t)(v36) + (uint64_t)(v29), 32);
        v38 = mk_i_narrow((uint64_t)(v37) + (uint64_t)(v30), 32);
        v39 = !(((v14) == (UINT64_C(0))));
        if (v39) {
            v41 = ((v15) == (v29));
            v40 = v41;
        }
        else {
            v40 = 0;
        }
        if (v40) {
            v43 = ((uint64_t)(v38) <= (uint64_t)(v1));
            v42 = v43;
        }
        else {
            v42 = 0;
        }
        if (v42) {
            v45 = mk_i_narrow((uint64_t)(v14) + (uint64_t)(UINT64_C(5)), 32);
            v46 = mk_i_narrow((uint64_t)(v13) + (uint64_t)(UINT64_C(5)), 32);
            v44 = mk_fn19(&((*v0)), v45, &((*v0)), v46, v29);
        }
        else {
            v44 = 0;
        }
        v48 = v44;
        if (v48) {
        }
        v50 = mk_fn26(&((*v0)), v1, v13, v29, v30, v35, v48);
        v51 = !(((v50) == (UINT64_C(0))));
        if (v51) {
            v52 = mk_i_narrow((uint64_t)(v50), 64);
            return v52;
        }
        v53 = ((v14) == (UINT64_C(0)));
        if (v53) {
            v54 = 1;
        }
        else {
            v54 = mk_fn27(&((*v0)), v14, v15, v16, v13, v29, v30, v35, v48);
        }
        v56 = v54;
        v58 = mk_fn28(&((*v0)), v1, v2, v3, v13, v38, v35, v18, v14, v56);
        v59 = !(((v58) == (UINT64_C(0))));
        if (v59) {
            v60 = mk_i_narrow((uint64_t)(v58), 64);
            return v60;
        }
        v61 = ((v17) == (v6));
        if (v61) {
            v10 = v13;
        }
        v62 = ((v17) == (v7));
        if (v62) {
            v11 = v13;
        }
        v63 = ((v17) == (v9));
        if (v63) {
            v12 = v13;
        }
        v14 = v13;
        v15 = v29;
        v16 = v30;
        if (v2) {
            v64 = v18;
            v65 = mk_i_narrow((uint64_t)(v64) + (uint64_t)(UINT64_C(1)), 64);
            v18 = v65;
            v66 = mk_i_narrow((uint64_t)(v38) + (uint64_t)(UINT64_C(32)), 32);
            v13 = v66;
        }
        else {
            v67 = mk_i_narrow((uint64_t)(v38), 64);
            v68 = mk_i_narrow((uint64_t)(v67) + (uint64_t)(UINT64_C(48)), 64);
            v70 = mk_fn14(&((*v0)), v68);
            v71 = v18;
            v72 = mk_i_narrow((uint64_t)(v71) + (uint64_t)(v70), 64);
            v18 = v72;
            v73 = mk_i_narrow((uint64_t)(v38) + (uint64_t)(UINT64_C(56)), 32);
            v13 = v73;
        }
        v74 = v17;
        v75 = mk_i_narrow((uint64_t)(v74) + (uint64_t)(UINT64_C(1)), 64);
        v17 = v75;
    }
    v76 = !(((v13) == (v1)));
    if (v76) {
        v77 = 1;
    }
    else {
        v78 = !(((v18) == (v5)));
        v77 = v78;
    }
    if (v77) {
        return UINT64_C(15);
    }
    v79 = mk_i_narrow((uint64_t)(v14), 64);
    v80 = mk_i_narrow((uint64_t)(v10), 64);
    v81 = mk_i_narrow((uint64_t)(UINT64_C(65536)) * (uint64_t)(v80), 64);
    v82 = mk_i_narrow((uint64_t)(v79) + (uint64_t)(v81), 64);
    v83 = mk_i_narrow((uint64_t)(v11), 64);
    v84 = mk_i_narrow((uint64_t)(UINT64_C(4294967296)) * (uint64_t)(v83), 64);
    v85 = mk_i_narrow((uint64_t)(v82) + (uint64_t)(v84), 64);
    v86 = mk_i_narrow((uint64_t)(v12), 64);
    v87 = mk_i_narrow((uint64_t)(UINT64_C(281474976710656)) * (uint64_t)(v86), 64);
    v88 = mk_i_narrow((uint64_t)(v85) + (uint64_t)(v87), 64);
    return v88;
}
static inline __attribute__((always_inline)) uint64_t mk_fn30(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v15;
    MK_UNUSED_LOCAL uint64_t v6, v7, v10, v12, v17, v18;
    MK_UNUSED_LOCAL uint8_t v3, v4, v8, v13, v14, v16;
    v3 = mk_fn22(&((*v0)), &((*v1)));
    v4 = !(v3);
    if (v4) {
        return UINT64_C(2);
    }
    v6 = mk_fn14(&((*v0)), UINT64_C(36));
    v7 = ((UINT64_C(44)) < (*v0).len ? (UINT64_C(44)) : (UINT64_C(44)) % ((*v0).len + ((*v0).len == 0)));
    v8 = (*v0).data[v7];
    v10 = mk_fn12(&((*v0)), UINT64_C(46));
    v12 = mk_fn13(&((*v0)), UINT64_C(48));
    v13 = mk_fn31(&((*v0)), v6, v8, v10, v12, v2);
    v14 = !(v13);
    if (v14) {
        return UINT64_C(3);
    }
    v15 = mk_i_narrow((uint64_t)(v12), 32);
    v16 = ((v8) == (UINT64_C(0)));
    v17 = mk_fn14(&((*v0)), UINT64_C(52));
    v18 = mk_fn29(&((*v0)), v15, v16, v6, v10, v17);
    return v18;
}
static inline __attribute__((always_inline)) uint8_t mk_fn31(mk_slice_uint8_t *v0, uint64_t v1, uint8_t v2, uint64_t v3, uint64_t v4, uint64_t v5) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL uint64_t v15, v16, v18;
    MK_UNUSED_LOCAL uint8_t v6, v7, v8, v9, v10, v11, v12, v13, v14, v17, v19;
    v6 = ((v1) == (UINT64_C(0)));
    if (v6) {
        v7 = 1;
    }
    else {
        v8 = ((uint64_t)(v1) > (uint64_t)(v5));
        v7 = v8;
    }
    if (v7) {
        v9 = 1;
    }
    else {
        v10 = ((uint64_t)(v2) >= (uint64_t)(UINT64_C(48)));
        v9 = v10;
    }
    if (v9) {
        v11 = 1;
    }
    else {
        v12 = ((v3) == (UINT64_C(0)));
        v11 = v12;
    }
    if (v11) {
        return 0;
    }
    v13 = ((uint64_t)(v4) < (uint64_t)(UINT64_C(64)));
    if (v13) {
        v14 = 1;
    }
    else {
        v15 = (*v0).len;
        v16 = mk_i_narrow((uint64_t)(v15), 64);
        v17 = ((uint64_t)(v4) > (uint64_t)(v16));
        v14 = v17;
    }
    if (v14) {
        return 0;
    }
    v18 = mk_i_narrow((uint64_t)(v4), 64);
    v19 = mk_fn23(&((*v0)), v18);
    return v19;
}
static inline __attribute__((always_inline)) uint32_t mk_fn32(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3, mk_slice_uint8_t *v4, mk_slice_uint8_t *v5, uint32_t v6) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view4 = *v4;
    v4 = &view4;
    mk_slice_uint8_t view5 = *v5;
    v5 = &view5;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    MK_UNUSED_LOCAL uint32_t v8, v10, v13, v16;
    MK_UNUSED_LOCAL uint64_t v7, v9;
    MK_UNUSED_LOCAL uint8_t v11, v12, v15;
    v7 = (*v4).len;
    v8 = mk_i_narrow((uint64_t)(v7), 32);
    v9 = (*v5).len;
    v10 = mk_i_narrow((uint64_t)(v9), 32);
    v11 = ((v2) == (v8));
    if (v11) {
        v13 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(5)), 32);
        v12 = mk_fn19(&((*v0)), v13, &((*v4)), UINT64_C(0), v8);
    }
    else {
        v12 = 0;
    }
    v15 = v12;
    v16 = mk_fn21(&((*v0)), v1, v2, v3, &((*v4)), UINT64_C(0), v8, &((*v5)), UINT64_C(0), v10, v6, v15);
    return v16;
}
static inline __attribute__((always_inline)) uint64_t mk_fn33(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint32_t v3, uint32_t v4, uint32_t v5, mk_slice_uint8_t *v6, mk_slice_uint8_t *v7, uint32_t v8, uint32_t v9, uint64_t v10) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view6 = *v6;
    v6 = &view6;
    mk_slice_uint8_t view7 = *v7;
    v7 = &view7;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    (void)&v7;
    (void)&v8;
    (void)&v9;
    (void)&v10;
    MK_UNUSED_LOCAL uint32_t v11, v12, v13, v14, v17, v20, v21, v22, v23, v24, v25, v26, v29, v37, v38;
    MK_UNUSED_LOCAL uint64_t v15, v30, v31, v32, v33, v36;
    MK_UNUSED_LOCAL uint8_t v16, v18, v27, v34, v35;
    if (v2) {
        v11 = UINT64_C(32);
    }
    else {
        v11 = UINT64_C(56);
    }
    v12 = v11;
    v13 = v3;
    v14 = v4;
    v15 = v10;
    for (;;) {
        v16 = ((uint64_t)(v14) < (uint64_t)(v5));
        if (!(v16)) break;
        v17 = mk_i_narrow((uint64_t)(v13) + (uint64_t)(UINT64_C(5)), 32);
        v18 = ((uint64_t)(v17) > (uint64_t)(v1));
        if (v18) {
            return UINT64_C(1);
        }
        v20 = mk_fn15(&((*v0)), v13);
        v21 = mk_i_udivrem(v20, UINT64_C(65536), 1);
        v22 = mk_i_udivrem(v20, UINT64_C(65536), 0);
        v23 = mk_i_narrow((uint64_t)(v13) + (uint64_t)(UINT64_C(5)), 32);
        v24 = mk_i_narrow((uint64_t)(v23) + (uint64_t)(v21), 32);
        v25 = mk_i_narrow((uint64_t)(v24) + (uint64_t)(v22), 32);
        v26 = mk_i_narrow((uint64_t)(v25) + (uint64_t)(v12), 32);
        v27 = ((uint64_t)(v26) > (uint64_t)(v1));
        if (v27) {
            return UINT64_C(1);
        }
        v29 = mk_fn32(&((*v0)), v13, v21, v22, &((*v6)), &((*v7)), v8);
        v30 = mk_i_narrow((uint64_t)(v13), 64);
        v31 = mk_i_narrow((uint64_t)(v14), 64);
        v32 = mk_i_narrow((uint64_t)(UINT64_C(65536)) * (uint64_t)(v31), 64);
        v33 = mk_i_narrow((uint64_t)(v30) + (uint64_t)(v32), 64);
        v34 = ((uint64_t)(v29) >= (uint64_t)(v9));
        if (v34) {
            return v15;
        }
        v35 = ((v29) == (UINT64_C(1)));
        if (v35) {
            v36 = mk_i_narrow((uint64_t)(v33) + (uint64_t)(UINT64_C(4294967296)), 64);
            return v36;
        }
        v15 = v33;
        v13 = v26;
        v37 = v14;
        v38 = mk_i_narrow((uint64_t)(v37) + (uint64_t)(UINT64_C(1)), 32);
        v14 = v38;
    }
    return v15;
}
static inline __attribute__((always_inline)) uint32_t mk_fn34(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint32_t v3, mk_slice_uint8_t *v4, mk_slice_uint8_t *v5, uint32_t v6) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view4 = *v4;
    v4 = &view4;
    mk_slice_uint8_t view5 = *v5;
    v5 = &view5;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    MK_UNUSED_LOCAL uint32_t v7, v9, v10, v12, v13, v14, v15, v16, v17, v18, v20;
    MK_UNUSED_LOCAL uint8_t v8, v19;
    v7 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(5)), 32);
    v8 = ((uint64_t)(v7) > (uint64_t)(v1));
    if (v8) {
        return UINT64_C(3);
    }
    if (v2) {
        v9 = UINT64_C(32);
    }
    else {
        v9 = UINT64_C(56);
    }
    v10 = v9;
    v12 = mk_fn15(&((*v0)), v3);
    v13 = mk_i_udivrem(v12, UINT64_C(65536), 1);
    v14 = mk_i_udivrem(v12, UINT64_C(65536), 0);
    v15 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(5)), 32);
    v16 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(v13), 32);
    v17 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(v14), 32);
    v18 = mk_i_narrow((uint64_t)(v17) + (uint64_t)(v10), 32);
    v19 = ((uint64_t)(v18) > (uint64_t)(v1));
    if (v19) {
        return UINT64_C(3);
    }
    v20 = mk_fn32(&((*v0)), v3, v13, v14, &((*v4)), &((*v5)), v6);
    return v20;
}
static inline __attribute__((always_inline)) uint32_t mk_fn35(uint64_t v0, uint32_t v1) {
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint32_t v3, v6, v10;
    MK_UNUSED_LOCAL uint64_t v4, v7, v8, v11, v12, v13, v14;
    MK_UNUSED_LOCAL uint8_t v2, v5, v9;
    v2 = ((v1) == (UINT64_C(0)));
    if (v2) {
        v4 = mk_i_udivrem(v0, UINT64_C(65536), 1);
        v3 = mk_i_narrow((uint64_t)(v4), 32);
    }
    else {
        v5 = ((v1) == (UINT64_C(1)));
        if (v5) {
            v7 = mk_i_udivrem(v0, UINT64_C(65536), 0);
            v8 = mk_i_udivrem(v7, UINT64_C(65536), 1);
            v6 = mk_i_narrow((uint64_t)(v8), 32);
        }
        else {
            v9 = ((v1) == (UINT64_C(2)));
            if (v9) {
                v11 = mk_i_udivrem(v0, UINT64_C(4294967296), 0);
                v12 = mk_i_udivrem(v11, UINT64_C(65536), 1);
                v10 = mk_i_narrow((uint64_t)(v12), 32);
            }
            else {
                v13 = mk_i_udivrem(v0, UINT64_C(281474976710656), 0);
                v14 = mk_i_udivrem(v13, UINT64_C(65536), 1);
                v10 = mk_i_narrow((uint64_t)(v14), 32);
            }
            v6 = v10;
        }
        v3 = v6;
    }
    return v3;
}
static inline __attribute__((always_inline)) uint64_t mk_fn36(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint32_t v3, uint32_t v4, uint32_t v5, uint8_t v6, uint32_t v7, mk_slice_uint8_t *v8, mk_slice_uint8_t *v9, uint32_t v10, uint32_t v11) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view8 = *v8;
    v8 = &view8;
    mk_slice_uint8_t view9 = *v9;
    v9 = &view9;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    (void)&v7;
    (void)&v8;
    (void)&v9;
    (void)&v10;
    (void)&v11;
    MK_UNUSED_LOCAL uint32_t v12, v13, v23, v24;
    MK_UNUSED_LOCAL uint64_t v14, v17, v18, v19, v20, v22, v25;
    MK_UNUSED_LOCAL uint8_t v15, v16, v21;
    v12 = v3;
    v13 = v4;
    v14 = UINT64_C(0);
    if (v6) {
        v16 = ((uint64_t)(v4) < (uint64_t)(v5));
        v15 = v16;
    }
    else {
        v15 = 0;
    }
    if (v15) {
        v17 = mk_i_narrow((uint64_t)(v3), 64);
        v18 = mk_i_narrow((uint64_t)(v4), 64);
        v19 = mk_i_narrow((uint64_t)(UINT64_C(65536)) * (uint64_t)(v18), 64);
        v20 = mk_i_narrow((uint64_t)(v17) + (uint64_t)(v19), 64);
        v21 = ((v7) == (UINT64_C(1)));
        if (v21) {
            v22 = mk_i_narrow((uint64_t)(v20) + (uint64_t)(UINT64_C(4294967296)), 64);
            return v22;
        }
        v23 = mk_fn39(&((*v0)), v1, v2, v3);
        v12 = v23;
        v24 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 32);
        v13 = v24;
        v14 = v20;
    }
    v25 = mk_fn33(&((*v0)), v1, v2, v12, v13, v5, &((*v8)), &((*v9)), v10, v11, v14);
    return v25;
}
static inline __attribute__((always_inline)) uint64_t mk_fn37(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint32_t v3, uint32_t v4, uint32_t v5, uint32_t v6, uint32_t v7, uint8_t v8, uint32_t v9, mk_slice_uint8_t *v10, mk_slice_uint8_t *v11, uint32_t v12, uint32_t v13) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view10 = *v10;
    v10 = &view10;
    mk_slice_uint8_t view11 = *v11;
    v11 = &view11;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    (void)&v7;
    (void)&v8;
    (void)&v9;
    (void)&v10;
    (void)&v11;
    (void)&v12;
    (void)&v13;
    MK_UNUSED_LOCAL uint32_t v15, v18, v19, v20, v21, v22, v23, v26, v27;
    MK_UNUSED_LOCAL uint64_t v28;
    MK_UNUSED_LOCAL uint8_t v16, v17, v24, v25;
    v15 = mk_fn34(&((*v0)), v1, v2, v6, &((*v10)), &((*v11)), v12);
    v16 = ((v15) == (UINT64_C(3)));
    if (v16) {
        return UINT64_C(1);
    }
    v17 = ((uint64_t)(v15) < (uint64_t)(v13));
    if (v17) {
        v18 = v6;
    }
    else {
        v18 = v4;
    }
    v19 = v18;
    if (v17) {
        v20 = v5;
    }
    else {
        v20 = v3;
    }
    v21 = v20;
    if (v17) {
        v22 = v7;
    }
    else {
        v22 = v5;
    }
    v23 = v22;
    if (v17) {
        v24 = 1;
    }
    else {
        v24 = v8;
    }
    v25 = v24;
    if (v17) {
        v26 = v15;
    }
    else {
        v26 = v9;
    }
    v27 = v26;
    v28 = mk_fn36(&((*v0)), v1, v2, v19, v21, v23, v25, v27, &((*v10)), &((*v11)), v12, v13);
    return v28;
}
static inline __attribute__((always_inline)) uint64_t mk_fn38(mk_slice_uint8_t *v0, uint64_t v1, mk_slice_uint8_t *v2, mk_slice_uint8_t *v3, uint32_t v4, uint32_t v5, uint32_t v6, uint8_t v7, uint32_t v8) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    mk_slice_uint8_t view3 = *v3;
    v3 = &view3;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    (void)&v7;
    (void)&v8;
    MK_UNUSED_LOCAL uint32_t v14, v16, v19, v20, v21, v22, v23, v24, v25, v26, v28, v29, v30;
    MK_UNUSED_LOCAL uint64_t v12, v31;
    MK_UNUSED_LOCAL uint8_t v9, v10, v11, v17, v18;
    v9 = ((v4) == (UINT64_C(0)));
    if (v9) {
        v10 = 1;
    }
    else {
        v11 = ((uint64_t)(v8) < (uint64_t)(UINT64_C(16)));
        v10 = v11;
    }
    if (v10) {
        v12 = mk_fn33(&((*v0)), v6, v7, UINT64_C(64), UINT64_C(0), v8, &((*v2)), &((*v3)), v4, v5, UINT64_C(0));
        return v12;
    }
    v14 = mk_fn35(v1, UINT64_C(2));
    v16 = mk_fn34(&((*v0)), v6, v7, v14, &((*v2)), &((*v3)), v4);
    v17 = ((v16) == (UINT64_C(3)));
    if (v17) {
        return UINT64_C(1);
    }
    v18 = ((uint64_t)(v16) < (uint64_t)(v5));
    if (v18) {
        v19 = mk_i_udivrem(v8, UINT64_C(2), 0);
    }
    else {
        v19 = UINT64_C(0);
    }
    v20 = v19;
    if (v18) {
        v21 = v14;
    }
    else {
        v21 = UINT64_C(64);
    }
    v22 = v21;
    if (v18) {
        v24 = mk_i_narrow((uint64_t)(UINT64_C(3)) * (uint64_t)(v8), 32);
        v23 = mk_i_udivrem(v24, UINT64_C(4), 0);
    }
    else {
        v23 = mk_i_udivrem(v8, UINT64_C(4), 0);
    }
    v25 = v23;
    if (v18) {
        v26 = UINT64_C(3);
    }
    else {
        v26 = UINT64_C(1);
    }
    v28 = mk_fn35(v1, v26);
    if (v18) {
        v29 = v8;
    }
    else {
        v29 = mk_i_udivrem(v8, UINT64_C(2), 0);
    }
    v30 = v29;
    v31 = mk_fn37(&((*v0)), v6, v7, v20, v22, v25, v28, v30, v18, v16, &((*v2)), &((*v3)), v4, v5);
    return v31;
}
static inline __attribute__((always_inline)) uint32_t mk_fn39(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint32_t v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint32_t v4, v6, v7, v9, v10, v11, v12, v13, v14, v15;
    MK_UNUSED_LOCAL uint8_t v5, v16;
    v4 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(5)), 32);
    v5 = ((uint64_t)(v4) > (uint64_t)(v1));
    if (v5) {
        return UINT64_C(0);
    }
    if (v2) {
        v6 = UINT64_C(32);
    }
    else {
        v6 = UINT64_C(56);
    }
    v7 = v6;
    v9 = mk_fn15(&((*v0)), v3);
    v10 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(5)), 32);
    v11 = mk_i_udivrem(v9, UINT64_C(65536), 1);
    v12 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(v11), 32);
    v13 = mk_i_udivrem(v9, UINT64_C(65536), 0);
    v14 = mk_i_narrow((uint64_t)(v12) + (uint64_t)(v13), 32);
    v15 = mk_i_narrow((uint64_t)(v14) + (uint64_t)(v7), 32);
    v16 = ((uint64_t)(v15) > (uint64_t)(v1));
    if (v16) {
        return UINT64_C(0);
    }
    return v15;
}
static inline __attribute__((always_inline)) uint64_t mk_fn40(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v4, v5, v6, v7, v8, v9;
    MK_UNUSED_LOCAL uint64_t v10, v11;
    v4 = mk_fn15(&((*v0)), v1);
    v5 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(53)), 32);
    v6 = mk_i_udivrem(v4, UINT64_C(65536), 1);
    v7 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(v6), 32);
    v8 = mk_i_udivrem(v4, UINT64_C(65536), 0);
    v9 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(v8), 32);
    v10 = mk_i_narrow((uint64_t)(v9), 64);
    v11 = mk_fn14(&((*v0)), v10);
    return v11;
}
static inline __attribute__((always_inline)) uint64_t mk_fn41(mk_slice_uint8_t *v0, uint32_t v1, uint8_t v2, uint32_t v3, uint32_t v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint32_t v5, v6, v9, v11, v12;
    MK_UNUSED_LOCAL uint64_t v13;
    MK_UNUSED_LOCAL uint8_t v7, v10;
    v5 = v3;
    v6 = v4;
    for (;;) {
        v7 = ((uint64_t)(v6) > (uint64_t)(UINT64_C(0)));
        if (!(v7)) break;
        v9 = mk_fn39(&((*v0)), v1, v2, v5);
        v10 = ((v9) == (UINT64_C(0)));
        if (v10) {
            return UINT64_C(1);
        }
        v5 = v9;
        v11 = v6;
        v12 = mk_i_narrow((uint64_t)(v11) - (uint64_t)(UINT64_C(1)), 32);
        v6 = v12;
    }
    v13 = mk_i_narrow((uint64_t)(v5), 64);
    return v13;
}
static inline __attribute__((always_inline)) uint64_t mk_fn42(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2, uint32_t v3, uint8_t v4, uint64_t v5) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL uint32_t v10, v12, v26, v28, v30;
    MK_UNUSED_LOCAL uint64_t v8, v11, v13, v14, v15, v17, v18, v19, v21, v22, v24, v29, v31;
    MK_UNUSED_LOCAL uint8_t v6, v7, v9, v16, v20, v23, v25;
    v6 = ((uint64_t)(v2) >= (uint64_t)(v5));
    if (v6) {
        return UINT64_C(0);
    }
    v7 = ((v2) == (UINT64_C(0)));
    if (v7) {
        return UINT64_C(64);
    }
    v8 = mk_i_narrow((uint64_t)(v5) - (uint64_t)(UINT64_C(1)), 64);
    v9 = ((v2) == (v8));
    if (v9) {
        v10 = mk_fn35(v1, UINT64_C(0));
        v11 = mk_i_narrow((uint64_t)(v10), 64);
        return v11;
    }
    v12 = UINT64_C(0);
    v13 = UINT64_C(0);
    v14 = mk_i_narrow((uint64_t)(UINT64_C(3)) * (uint64_t)(v5), 64);
    v15 = mk_i_udivrem(v14, UINT64_C(4), 0);
    v16 = ((uint64_t)(v2) >= (uint64_t)(v15));
    if (v16) {
        v12 = UINT64_C(3);
        v17 = mk_i_narrow((uint64_t)(UINT64_C(3)) * (uint64_t)(v5), 64);
        v18 = mk_i_udivrem(v17, UINT64_C(4), 0);
        v13 = v18;
    }
    else {
        v19 = mk_i_udivrem(v5, UINT64_C(2), 0);
        v20 = ((uint64_t)(v2) >= (uint64_t)(v19));
        if (v20) {
            v12 = UINT64_C(2);
            v21 = mk_i_udivrem(v5, UINT64_C(2), 0);
            v13 = v21;
        }
        else {
            v22 = mk_i_udivrem(v5, UINT64_C(4), 0);
            v23 = ((uint64_t)(v2) >= (uint64_t)(v22));
            if (v23) {
                v12 = UINT64_C(1);
                v24 = mk_i_udivrem(v5, UINT64_C(4), 0);
                v13 = v24;
            }
        }
    }
    v25 = ((v12) == (UINT64_C(0)));
    if (v25) {
        v26 = UINT64_C(64);
    }
    else {
        v26 = mk_fn35(v1, v12);
    }
    v28 = v26;
    v29 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(v13), 64);
    v30 = mk_i_narrow((uint64_t)(v29), 32);
    v31 = mk_fn41(&((*v0)), v3, v4, v28, v30);
    return v31;
}
static inline __attribute__((always_inline)) uint8_t mk_fn43(mk_slice_uint8_t *v0) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    MK_UNUSED_LOCAL uint64_t v1, v3, v4, v5, v6, v7, v8;
    MK_UNUSED_LOCAL uint8_t v2, v9;
    v1 = (*v0).len;
    v2 = ((uint64_t)(v1) < (uint64_t)(UINT64_C(5)));
    if (v2) {
        return 0;
    }
    v3 = mk_fn12(&((*v0)), UINT64_C(0));
    v4 = mk_i_narrow((uint64_t)(UINT64_C(5)) + (uint64_t)(v3), 64);
    v5 = mk_fn12(&((*v0)), UINT64_C(2));
    v6 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(v5), 64);
    v7 = (*v0).len;
    v8 = mk_i_narrow((uint64_t)(v7), 64);
    v9 = ((v6) == (v8));
    return v9;
}
static inline __attribute__((always_inline)) uint8_t mk_fn44(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3, mk_slice_uint8_t *v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view4 = *v4;
    v4 = &view4;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint32_t v6, v8, v11, v14, v17, v18;
    MK_UNUSED_LOCAL uint64_t v5, v7, v9;
    MK_UNUSED_LOCAL uint8_t v10, v12, v13, v16, v19;
    v5 = mk_fn12(&((*v4)), UINT64_C(0));
    v6 = mk_i_narrow((uint64_t)(v5), 32);
    v7 = mk_fn12(&((*v4)), UINT64_C(2));
    v8 = mk_i_narrow((uint64_t)(v7), 32);
    v9 = ((UINT64_C(4)) < (*v4).len ? (UINT64_C(4)) : (UINT64_C(4)) % ((*v4).len + ((*v4).len == 0)));
    v10 = (*v4).data[v9];
    v11 = mk_i_narrow((uint64_t)(v10), 32);
    v12 = ((v2) == (v6));
    if (v12) {
        v14 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(5)), 32);
        v13 = mk_fn19(&((*v0)), v14, &((*v4)), UINT64_C(5), v6);
    }
    else {
        v13 = 0;
    }
    v16 = v13;
    v17 = mk_i_narrow((uint64_t)(UINT64_C(5)) + (uint64_t)(v6), 32);
    v18 = mk_fn21(&((*v0)), v1, v2, v3, &((*v4)), UINT64_C(5), v6, &((*v4)), v17, v8, v11, v16);
    v19 = ((v18) == (UINT64_C(0)));
    return v19;
}
static inline __attribute__((always_inline)) uint8_t mk_fn45(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    uint32_t v7;
    (void)&v7;
    uint8_t v8;
    (void)&v8;
    v2 = (*v1).len;
    v3 = mk_i_narrow((uint64_t)(UINT64_C(64)) + (uint64_t)(v2), 64);
    v4 = (*v0).len;
    v5 = ((uint64_t)(v3) > (uint64_t)(v4));
    if (v5) {
        return 0;
    }
    v6 = (*v1).len;
    v7 = mk_i_narrow((uint64_t)(v6), 32);
    v8 = mk_fn19(&((*v0)), UINT64_C(64), &((*v1)), UINT64_C(0), v7);
    return v8;
}
static inline __attribute__((always_inline)) uint64_t mk_fn46(mk_slice_uint8_t *v0, uint32_t v1, mk_slice_uint8_t *v2, uint32_t v3, uint8_t v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint32_t v7, v10, v11, v12;
    MK_UNUSED_LOCAL uint64_t v14;
    MK_UNUSED_LOCAL uint8_t v5, v6, v8, v13;
    v5 = mk_fn43(&((*v2)));
    v6 = !(v5);
    if (v6) {
        return UINT64_C(1);
    }
    v7 = mk_fn39(&((*v0)), v3, v4, v1);
    v8 = ((v7) == (UINT64_C(0)));
    if (v8) {
        return UINT64_C(1);
    }
    v10 = mk_fn15(&((*v0)), v1);
    v11 = mk_i_udivrem(v10, UINT64_C(65536), 1);
    v12 = mk_i_udivrem(v10, UINT64_C(65536), 0);
    v13 = mk_fn44(&((*v0)), v1, v11, v12, &((*v2)));
    if (v13) {
        v14 = UINT64_C(0);
    }
    else {
        v14 = UINT64_C(17);
    }
    return v14;
}
static inline __attribute__((always_inline)) uint64_t mk_fn47(mk_slice_uint8_t *v0, uint32_t v1, mk_slice_uint8_t *v2, mk_slice_uint8_t *v3, uint32_t v4, uint8_t v5) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    mk_slice_uint8_t view3 = *v3;
    v3 = &view3;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL uint64_t v6, v12, v14;
    MK_UNUSED_LOCAL uint8_t v7, v8, v9, v10, v11, v13;
    v6 = (*v2).len;
    v7 = !(((v6) == (UINT64_C(0))));
    if (v7) {
        v8 = mk_fn43(&((*v2)));
        v9 = !(v8);
        if (v9) {
            return UINT64_C(1);
        }
        v10 = mk_fn45(&((*v0)), &((*v2)));
        v11 = !(v10);
        if (v11) {
            return UINT64_C(16);
        }
    }
    v12 = (*v3).len;
    v13 = ((v12) == (UINT64_C(0)));
    if (v13) {
        return UINT64_C(0);
    }
    v14 = mk_fn46(&((*v0)), v1, &((*v3)), v4, v5);
    return v14;
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
    (void)&mk_fn8;
    (void)&mk_fn9;
    (void)&mk_fn10;
    (void)&mk_fn11;
    (void)&mk_fn12;
    (void)&mk_fn13;
    (void)&mk_fn14;
    (void)&mk_fn15;
    (void)&mk_fn16;
    (void)&mk_fn17;
    (void)&mk_fn18;
    (void)&mk_fn19;
    (void)&mk_fn20;
    (void)&mk_fn21;
    (void)&mk_fn22;
    (void)&mk_fn23;
    (void)&mk_fn24;
    (void)&mk_fn25;
    (void)&mk_fn26;
    (void)&mk_fn27;
    (void)&mk_fn28;
    (void)&mk_fn29;
    (void)&mk_fn30;
    (void)&mk_fn31;
    (void)&mk_fn32;
    (void)&mk_fn33;
    (void)&mk_fn34;
    (void)&mk_fn35;
    (void)&mk_fn36;
    (void)&mk_fn37;
    (void)&mk_fn38;
    (void)&mk_fn39;
    (void)&mk_fn40;
    (void)&mk_fn41;
    (void)&mk_fn42;
    (void)&mk_fn43;
    (void)&mk_fn44;
    (void)&mk_fn45;
    (void)&mk_fn46;
    (void)&mk_fn47;
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_9directory_validate(const mk_slice_uint8_t *v0, const mk_a16_uint8_t *v1, uint64_t v2) {
    return mk_fn6((mk_slice_uint8_t *)v0, (mk_a16_uint8_t *)v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_9directory_floor(const mk_slice_uint8_t *v0, uint64_t v1, const mk_slice_uint8_t *v2, const mk_slice_uint8_t *v3, uint8_t v4, uint8_t v5) {
    return mk_fn7((mk_slice_uint8_t *)v0, v1, (mk_slice_uint8_t *)v2, (mk_slice_uint8_t *)v3, v4, v5);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_9directory_nth(const mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2) {
    return mk_fn8((mk_slice_uint8_t *)v0, v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_9directory_pick(const mk_slice_uint8_t *v0, uint64_t *v1) {
    return mk_fn9((mk_slice_uint8_t *)v0, v1);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_9directory_preceding(const mk_slice_uint8_t *v0, uint64_t v1) {
    return mk_fn10((mk_slice_uint8_t *)v0, v1);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_9directory_within(const mk_slice_uint8_t *v0, uint64_t v1, const mk_slice_uint8_t *v2, const mk_slice_uint8_t *v3) {
    return mk_fn11((mk_slice_uint8_t *)v0, v1, (mk_slice_uint8_t *)v2, (mk_slice_uint8_t *)v3);
}
