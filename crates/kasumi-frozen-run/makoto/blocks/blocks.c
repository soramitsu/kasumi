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

static void mk_bulk_copy8_chunk(void *out, const void *in, size_t first, size_t count, const uint64_t *args) {
    (void)args; __builtin_memcpy((uint8_t *)out + first, (const uint8_t *)in + first, count * sizeof(uint8_t));
}
static inline int mk_bulk_copy8(uint8_t *out, const uint8_t *in, size_t count, const uint64_t *args) {
    if (count > SIZE_MAX / sizeof(uint8_t)) return 0;
    uintptr_t d = (uintptr_t)out;
    uintptr_t s = (uintptr_t)in;
    if (d == s) return 1;
    if ((d > s ? d - s : s - d) < count * sizeof(uint8_t)) {
        if (d > s) return 0;
        __builtin_memmove(out, in, count * sizeof(uint8_t));
        return 1;
    }
    mk_bulk_copy8_chunk(out, in, 0, count, args);
    return 1;
}

typedef struct { uint8_t sentinel; } mk_unit;
_Static_assert(sizeof(mk_unit) == 1, "mk_unit layout");
typedef struct { uint8_t *data; uint64_t len; } mk_slice_uint8_t;
_Static_assert(offsetof(mk_slice_uint8_t, data) == 0 && offsetof(mk_slice_uint8_t, len) == 8 && sizeof(mk_slice_uint8_t) == 16, "mk_slice_uint8_t layout");
typedef struct { uint16_t *data; uint64_t len; } mk_slice_uint16_t;
_Static_assert(offsetof(mk_slice_uint16_t, data) == 0 && offsetof(mk_slice_uint16_t, len) == 8 && sizeof(mk_slice_uint16_t) == 16, "mk_slice_uint16_t layout");
typedef struct { uint32_t *data; uint64_t len; } mk_slice_uint32_t;
_Static_assert(offsetof(mk_slice_uint32_t, data) == 0 && offsetof(mk_slice_uint32_t, len) == 8 && sizeof(mk_slice_uint32_t) == 16, "mk_slice_uint32_t layout");

static mk_unit mk_fn5(void);
static uint64_t mk_fn6(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2, mk_slice_uint16_t *v3);
static uint64_t mk_fn7(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1);
static uint64_t mk_fn8(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2, mk_slice_uint8_t *v3, mk_slice_uint16_t *v4);
static uint64_t mk_fn9(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, mk_slice_uint32_t *v2);
static uint64_t mk_fn10(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, mk_slice_uint32_t *v2, uint64_t v3, mk_slice_uint8_t *v4);
static inline __attribute__((always_inline)) uint64_t mk_fn11(mk_slice_uint8_t *v0, uint64_t v1);
static inline __attribute__((always_inline)) uint64_t mk_fn12(mk_slice_uint8_t *v0, uint64_t v1);
static inline __attribute__((always_inline)) uint64_t mk_fn13(mk_slice_uint8_t *v0, uint64_t v1);
static inline __attribute__((always_inline)) uint64_t mk_fn14(mk_slice_uint8_t *v0, uint64_t v1);
static inline __attribute__((always_inline)) mk_unit mk_fn15(mk_slice_uint8_t *v0, uint64_t v1, uint8_t v2, uint8_t v3, uint8_t v4, uint8_t v5);
static inline __attribute__((always_inline)) mk_unit mk_fn16(mk_slice_uint8_t *v0, uint64_t v1, mk_slice_uint8_t *v2, uint64_t v3);
static inline __attribute__((always_inline)) mk_unit mk_fn17(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2);
static inline __attribute__((always_inline)) mk_unit mk_fn18(mk_slice_uint8_t *v0, uint32_t v1, mk_slice_uint8_t *v2, uint32_t v3, uint32_t v4);
static inline __attribute__((always_inline)) mk_unit mk_fn19(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3);
static inline __attribute__((always_inline)) uint32_t mk_fn20(mk_slice_uint8_t *v0, uint32_t v1, mk_slice_uint8_t *v2, uint32_t v3, uint32_t v4);
static uint32_t mk_fn21(mk_slice_uint8_t *v0, uint32_t v1, mk_slice_uint8_t *v2, uint32_t v3, uint32_t v4);
static inline __attribute__((always_inline)) uint32_t mk_fn22(mk_slice_uint8_t *v0, uint32_t v1, mk_slice_uint8_t *v2, uint32_t v3, uint32_t v4);
static inline __attribute__((always_inline)) uint8_t mk_fn23(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, mk_slice_uint8_t *v3, uint32_t v4, uint32_t v5);
static inline __attribute__((always_inline)) uint8_t mk_fn24(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, mk_slice_uint8_t *v3, uint32_t v4, uint32_t v5);
static inline __attribute__((always_inline)) uint8_t mk_fn25(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, mk_slice_uint8_t *v3);
static inline __attribute__((always_inline)) mk_unit mk_fn26(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, uint64_t v2, uint32_t v3);
static inline __attribute__((always_inline)) uint32_t mk_fn27(mk_slice_uint8_t *v0, uint32_t v1, uint64_t v2);
static inline __attribute__((always_inline)) uint32_t mk_fn28(mk_slice_uint8_t *v0, uint32_t v1, uint64_t v2);
static inline __attribute__((always_inline)) uint8_t mk_fn29(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint32_t v2);
static inline __attribute__((always_inline)) uint8_t mk_fn30(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint32_t v2, uint32_t v3, uint32_t v4, uint32_t v5);
static inline __attribute__((always_inline)) uint64_t mk_fn31(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2, mk_slice_uint16_t *v3, uint32_t v4, uint32_t v5);
static inline __attribute__((always_inline)) uint64_t mk_fn32(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2, mk_slice_uint16_t *v3);
static inline __attribute__((always_inline)) mk_unit mk_fn33(mk_slice_uint8_t *v0, uint64_t v1, uint32_t v2, uint32_t v3, mk_slice_uint8_t *v4, uint32_t v5);
static inline __attribute__((always_inline)) uint32_t mk_fn34(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint32_t v3, uint32_t v4, uint32_t v5, uint32_t v6, uint32_t v7, uint32_t v8);
static inline __attribute__((always_inline)) uint64_t mk_fn35(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1);
static inline __attribute__((always_inline)) uint32_t mk_fn36(mk_slice_uint8_t *v0, uint32_t v1, uint64_t v2);
static inline __attribute__((always_inline)) uint32_t mk_fn37(mk_slice_uint8_t *v0, uint32_t v1, uint64_t v2);
static inline __attribute__((always_inline)) uint32_t mk_fn38(mk_slice_uint8_t *v0, uint32_t v1, uint64_t v2);
static inline __attribute__((always_inline)) mk_unit mk_fn39(mk_slice_uint8_t *v0, uint64_t v1, uint32_t v2, mk_slice_uint8_t *v3, uint64_t v4);
static inline __attribute__((always_inline)) uint8_t mk_fn40(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2, uint64_t v3, uint32_t v4, uint32_t v5, uint32_t v6, uint32_t v7, uint32_t v8, uint32_t v9);
static inline __attribute__((always_inline)) mk_unit mk_fn41(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint32_t v3, uint32_t v4, uint32_t v5, uint32_t v6, uint32_t v7, uint32_t v8, uint32_t v9);
static inline __attribute__((always_inline)) mk_unit mk_fn42(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, uint64_t v2, uint32_t v3);
static inline __attribute__((always_inline)) uint64_t mk_fn43(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2, mk_slice_uint8_t *v3, mk_slice_uint16_t *v4);
static inline __attribute__((always_inline)) uint32_t mk_fn44(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3);
static inline __attribute__((always_inline)) uint32_t mk_fn45(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2);
static inline __attribute__((always_inline)) uint8_t mk_fn46(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2);
static inline __attribute__((always_inline)) uint64_t mk_fn47(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, mk_slice_uint32_t *v2, uint32_t v3);
static inline __attribute__((always_inline)) uint64_t mk_fn48(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, mk_slice_uint32_t *v2, uint32_t v3);
static inline __attribute__((always_inline)) uint64_t mk_fn49(mk_slice_uint32_t *v0, uint64_t v1, uint64_t v2);
static inline __attribute__((always_inline)) uint64_t mk_fn50(mk_slice_uint32_t *v0, uint32_t v1, uint64_t v2);
static inline __attribute__((always_inline)) uint32_t mk_fn51(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, mk_slice_uint8_t *v3, uint32_t v4, uint32_t v5);
static inline __attribute__((always_inline)) uint64_t mk_fn52(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, uint32_t v2, mk_slice_uint8_t *v3, uint64_t v4, uint64_t v5);
static inline __attribute__((always_inline)) uint64_t mk_fn53(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, mk_slice_uint32_t *v2, uint32_t v3, mk_slice_uint8_t *v4, uint32_t v5, uint64_t v6);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}

static inline uint64_t mk_i_shr(uint64_t x, uint64_t k, unsigned width, int is_signed) {
    k &= (width - 1U) & 63U;
    if (!is_signed) return x >> k;
    uint64_t mask = mk_i_mask(width);
    uint64_t sign = (mask >> 1) + 1;
    // x ^ sign biases the signed value by 2^(width-1), a multiple of 2^k.
    // Subtracting the shifted bias recovers the floor quotient, modulo the word width.
    return (((x ^ sign) >> k) - (sign >> k)) & mask;
}

static inline uint64_t mk_i_udivrem(uint64_t a, uint64_t b, int remainder) {
    if (b == 0) return 0;
    return remainder ? a % b : a / b;
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint64_t mk_fn6(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2, mk_slice_uint16_t *v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    mk_slice_uint16_t view3 = *v3;
    v3 = &view3;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v4, v6, v7, v10, v13, v16, v18;
    MK_UNUSED_LOCAL uint8_t v5, v8, v9, v11, v12, v14, v15, v17;
    v4 = (*v0).len;
    v5 = ((uint64_t)(v4) > (uint64_t)(UINT64_C(32768)));
    if (v5) {
        v6 = UINT64_C(1);
    }
    else {
        v6 = mk_i_udivrem(v4, UINT64_C(6), 0);
    }
    v7 = v6;
    v8 = ((uint64_t)(v4) > (uint64_t)(UINT64_C(67108864)));
    if (v8) {
        v9 = 1;
    }
    else {
        v10 = (*v1).len;
        v11 = ((uint64_t)(v10) > (uint64_t)(UINT64_C(65535)));
        v9 = v11;
    }
    if (v9) {
        v12 = 1;
    }
    else {
        v13 = (*v2).len;
        v14 = ((uint64_t)(v13) > (uint64_t)(UINT64_C(65535)));
        v12 = v14;
    }
    if (v12) {
        v15 = 1;
    }
    else {
        v16 = (*v3).len;
        v17 = ((uint64_t)(v16) < (uint64_t)(v7));
        v15 = v17;
    }
    if (v15) {
        return UINT64_C(7);
    }
    v18 = mk_fn32(&((*v0)), &((*v1)), &((*v2)), &((*v3)));
    return v18;
}
static uint64_t mk_fn7(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v8, v9, v10, v12;
    MK_UNUSED_LOCAL uint8_t v4, v5, v6, v7, v11;
    v2 = (*v0).len;
    v3 = (*v1).len;
    v4 = ((uint64_t)(v2) > (uint64_t)(UINT64_C(65535)));
    if (v4) {
        v5 = 1;
    }
    else {
        v6 = ((uint64_t)(v3) > (uint64_t)(UINT64_C(67108864)));
        v5 = v6;
    }
    if (v5) {
        v7 = 1;
    }
    else {
        v8 = mk_i_udivrem(v2, UINT64_C(6), 0);
        v9 = mk_i_narrow((uint64_t)(UINT64_C(2)) * (uint64_t)(v8), 64);
        v10 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(v9), 64);
        v11 = ((uint64_t)(v3) < (uint64_t)(v10));
        v7 = v11;
    }
    if (v7) {
        return UINT64_C(7);
    }
    v12 = mk_fn35(&((*v0)), &((*v1)));
    return v12;
}
static uint64_t mk_fn8(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2, mk_slice_uint8_t *v3, mk_slice_uint16_t *v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    mk_slice_uint8_t view3 = *v3;
    v3 = &view3;
    mk_slice_uint16_t view4 = *v4;
    v4 = &view4;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint64_t v5, v6, v9, v12, v17, v18, v20;
    MK_UNUSED_LOCAL uint8_t v7, v8, v10, v11, v13, v14, v15, v16, v19;
    v5 = (*v3).len;
    v6 = (*v0).len;
    v7 = ((uint64_t)(v6) > (uint64_t)(UINT64_C(67108864)));
    if (v7) {
        v8 = 1;
    }
    else {
        v9 = (*v1).len;
        v10 = ((uint64_t)(v9) > (uint64_t)(UINT64_C(65535)));
        v8 = v10;
    }
    if (v8) {
        v11 = 1;
    }
    else {
        v12 = (*v2).len;
        v13 = ((uint64_t)(v12) > (uint64_t)(UINT64_C(65535)));
        v11 = v13;
    }
    if (v11) {
        v14 = 1;
    }
    else {
        v15 = ((uint64_t)(v5) > (uint64_t)(UINT64_C(65535)));
        v14 = v15;
    }
    if (v14) {
        v16 = 1;
    }
    else {
        v17 = (*v4).len;
        v18 = mk_i_udivrem(v5, UINT64_C(6), 0);
        v19 = ((uint64_t)(v17) < (uint64_t)(v18));
        v16 = v19;
    }
    if (v16) {
        return UINT64_C(7);
    }
    v20 = mk_fn43(&((*v0)), &((*v1)), &((*v2)), &((*v3)), &((*v4)));
    return v20;
}
static uint64_t mk_fn9(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, mk_slice_uint32_t *v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint16_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint32_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint16_t v15, v19;
    MK_UNUSED_LOCAL uint32_t v16, v20, v27, v30, v32, v33, v34, v35, v37;
    MK_UNUSED_LOCAL uint64_t v3, v4, v11, v12, v14, v17, v18, v25, v26, v28, v29, v38;
    MK_UNUSED_LOCAL uint8_t v5, v6, v7, v8, v9, v10, v13, v21, v22, v23, v24, v31;
    v3 = (*v1).len;
    v4 = (*v0).len;
    v5 = ((uint64_t)(v4) > (uint64_t)(UINT64_C(65535)));
    if (v5) {
        v6 = 1;
    }
    else {
        v7 = ((v3) == (UINT64_C(0)));
        v6 = v7;
    }
    if (v6) {
        v8 = 1;
    }
    else {
        v9 = ((uint64_t)(v3) > (uint64_t)(UINT64_C(65535)));
        v8 = v9;
    }
    if (v8) {
        v10 = 1;
    }
    else {
        v11 = (*v2).len;
        v12 = mk_i_udivrem(v3, UINT64_C(8), 0);
        v13 = !(((v11) == (v12)));
        v10 = v13;
    }
    if (v10) {
        return UINT64_C(65536);
    }
    v14 = ((UINT64_C(0)) < (*v1).len ? (UINT64_C(0)) : (UINT64_C(0)) % ((*v1).len + ((*v1).len == 0)));
    v15 = (*v1).data[v14];
    v16 = mk_i_narrow((uint64_t)(v15), 32);
    v17 = mk_i_narrow((uint64_t)(v3) - (uint64_t)(UINT64_C(1)), 64);
    v18 = ((v17) < (*v1).len ? (v17) : (v17) % ((*v1).len + ((*v1).len == 0)));
    v19 = (*v1).data[v18];
    v20 = mk_i_narrow((uint64_t)(v19), 32);
    v21 = mk_fn46(&((*v0)), v16, UINT64_C(0));
    v22 = !(v21);
    if (v22) {
        return UINT64_C(65536);
    }
    v23 = mk_fn46(&((*v0)), v20, UINT64_C(0));
    v24 = !(v23);
    if (v24) {
        return UINT64_C(65536);
    }
    v25 = mk_i_narrow((uint64_t)(v16), 64);
    v26 = mk_fn11(&((*v0)), v25);
    v27 = mk_i_narrow((uint64_t)(v26), 32);
    v28 = mk_i_narrow((uint64_t)(v20), 64);
    v29 = mk_fn11(&((*v0)), v28);
    v30 = mk_i_narrow((uint64_t)(v29), 32);
    v31 = ((uint64_t)(v27) < (uint64_t)(v30));
    if (v31) {
        v32 = v27;
    }
    else {
        v32 = v30;
    }
    v33 = v32;
    v34 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(UINT64_C(6)), 32);
    v35 = mk_i_narrow((uint64_t)(v20) + (uint64_t)(UINT64_C(6)), 32);
    v37 = mk_fn22(&((*v0)), v34, &((*v0)), v35, v33);
    v38 = mk_fn48(&((*v0)), &((*v1)), &((*v2)), v37);
    return v38;
}
static uint64_t mk_fn10(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, mk_slice_uint32_t *v2, uint64_t v3, mk_slice_uint8_t *v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint16_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint32_t view2 = *v2;
    v2 = &view2;
    mk_slice_uint8_t view4 = *v4;
    v4 = &view4;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint32_t v20, v24, v26;
    MK_UNUSED_LOCAL uint64_t v5, v6, v7, v14, v17, v18, v22, v23, v27, v29, v30;
    MK_UNUSED_LOCAL uint8_t v8, v9, v10, v11, v12, v13, v15, v16, v19, v21;
    v5 = (*v1).len;
    v6 = (*v2).len;
    v7 = (*v0).len;
    v8 = ((uint64_t)(v7) > (uint64_t)(UINT64_C(65535)));
    if (v8) {
        v9 = 1;
    }
    else {
        v10 = ((uint64_t)(v5) > (uint64_t)(UINT64_C(65535)));
        v9 = v10;
    }
    if (v9) {
        v11 = 1;
    }
    else {
        v12 = ((uint64_t)(v6) > (uint64_t)(UINT64_C(8191)));
        v11 = v12;
    }
    if (v11) {
        v13 = 1;
    }
    else {
        v14 = (*v4).len;
        v15 = ((uint64_t)(v14) > (uint64_t)(UINT64_C(65535)));
        v13 = v15;
    }
    if (v13) {
        v16 = 1;
    }
    else {
        v17 = (*v4).len;
        v18 = mk_i_narrow((uint64_t)(v17), 64);
        v19 = ((uint64_t)(v3) > (uint64_t)(v18));
        v16 = v19;
    }
    if (v16) {
        return UINT64_C(65537);
    }
    v20 = mk_i_narrow((uint64_t)(v3), 32);
    v21 = ((v6) == (UINT64_C(0)));
    if (v21) {
        v22 = mk_fn52(&((*v0)), &((*v1)), v20, &((*v4)), UINT64_C(0), v5);
        return v22;
    }
    v23 = (*v4).len;
    v24 = mk_i_narrow((uint64_t)(v23), 32);
    v26 = mk_fn45(&((*v4)), v20, v24);
    v27 = mk_i_narrow((uint64_t)(v26), 64);
    v29 = mk_fn49(&((*v2)), v27, UINT64_C(0));
    v30 = mk_fn53(&((*v0)), &((*v1)), &((*v2)), v20, &((*v4)), v26, v29);
    return v30;
}
static inline __attribute__((always_inline)) uint64_t mk_fn11(mk_slice_uint8_t *v0, uint64_t v1) {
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
static inline __attribute__((always_inline)) uint64_t mk_fn12(mk_slice_uint8_t *v0, uint64_t v1) {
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
    v5 = mk_fn11(&((*v0)), v1);
    v6 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(2)), 64);
    v7 = mk_fn11(&((*v0)), v6);
    v8 = mk_i_narrow((uint64_t)(v7) << ((uint64_t)(UINT64_C(16)) & 63U), 64);
    v9 = mk_i_narrow((uint64_t)(v5) | (uint64_t)(v8), 64);
    return v9;
}
static inline __attribute__((always_inline)) uint64_t mk_fn13(mk_slice_uint8_t *v0, uint64_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v5, v6, v7, v8, v9;
    MK_UNUSED_LOCAL uint8_t v4;
    v2 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(6)), 64);
    v3 = (*v0).len;
    v4 = ((uint64_t)(v2) > (uint64_t)(v3));
    if (v4) {
        return UINT64_C(0);
    }
    v5 = mk_fn11(&((*v0)), v1);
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
    v5 = mk_fn12(&((*v0)), v1);
    v6 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(4)), 64);
    v7 = mk_fn12(&((*v0)), v6);
    v8 = mk_i_narrow((uint64_t)(v7) << ((uint64_t)(UINT64_C(32)) & 63U), 64);
    v9 = mk_i_narrow((uint64_t)(v5) | (uint64_t)(v8), 64);
    return v9;
}
static inline __attribute__((always_inline)) mk_unit mk_fn15(mk_slice_uint8_t *v0, uint64_t v1, uint8_t v2, uint8_t v3, uint8_t v4, uint8_t v5) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL uint64_t v6, v7, v9, v10, v11, v12, v13, v14, v15;
    MK_UNUSED_LOCAL uint8_t v8;
    v6 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(4)), 64);
    v7 = (*v0).len;
    v8 = ((uint64_t)(v6) > (uint64_t)(v7));
    if (v8) {
        return (mk_unit){0};
    }
    v9 = ((v1) < (*v0).len ? (v1) : (v1) % ((*v0).len + ((*v0).len == 0)));
    (*v0).data[v9] = v2;
    v10 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
    v11 = ((v10) < (*v0).len ? (v10) : (v10) % ((*v0).len + ((*v0).len == 0)));
    (*v0).data[v11] = v3;
    v12 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(2)), 64);
    v13 = ((v12) < (*v0).len ? (v12) : (v12) % ((*v0).len + ((*v0).len == 0)));
    (*v0).data[v13] = v4;
    v14 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(3)), 64);
    v15 = ((v14) < (*v0).len ? (v14) : (v14) % ((*v0).len + ((*v0).len == 0)));
    (*v0).data[v15] = v5;
    return (mk_unit){0};
}
static inline __attribute__((always_inline)) mk_unit mk_fn16(mk_slice_uint8_t *v0, uint64_t v1, mk_slice_uint8_t *v2, uint64_t v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v4, v5, v8, v9, v11, v13, v14, v16, v17, v19, v20, v22, v23, v25, v26, v28;
    MK_UNUSED_LOCAL uint64_t v29, v31, v32, v34, v35, v37, v38, v40, v41, v43, v44, v46, v47, v49, v50, v52;
    MK_UNUSED_LOCAL uint64_t v53, v55, v56, v60, v62, v64;
    MK_UNUSED_LOCAL uint8_t v6, v7, v10, v12, v15, v18, v21, v24, v27, v30, v33, v36, v39, v42, v45, v48;
    MK_UNUSED_LOCAL uint8_t v51, v54, v57;
    v4 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(16)), 64);
    v5 = (*v0).len;
    v6 = ((uint64_t)(v4) > (uint64_t)(v5));
    if (v6) {
        v7 = 1;
    }
    else {
        v8 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(16)), 64);
        v9 = (*v2).len;
        v10 = ((uint64_t)(v8) > (uint64_t)(v9));
        v7 = v10;
    }
    if (v7) {
        return (mk_unit){0};
    }
    v11 = ((v1) < (*v0).len ? (v1) : (v1) % ((*v0).len + ((*v0).len == 0)));
    v12 = (*v0).data[v11];
    v13 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
    v14 = ((v13) < (*v0).len ? (v13) : (v13) % ((*v0).len + ((*v0).len == 0)));
    v15 = (*v0).data[v14];
    v16 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(2)), 64);
    v17 = ((v16) < (*v0).len ? (v16) : (v16) % ((*v0).len + ((*v0).len == 0)));
    v18 = (*v0).data[v17];
    v19 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(3)), 64);
    v20 = ((v19) < (*v0).len ? (v19) : (v19) % ((*v0).len + ((*v0).len == 0)));
    v21 = (*v0).data[v20];
    v22 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(4)), 64);
    v23 = ((v22) < (*v0).len ? (v22) : (v22) % ((*v0).len + ((*v0).len == 0)));
    v24 = (*v0).data[v23];
    v25 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(5)), 64);
    v26 = ((v25) < (*v0).len ? (v25) : (v25) % ((*v0).len + ((*v0).len == 0)));
    v27 = (*v0).data[v26];
    v28 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(6)), 64);
    v29 = ((v28) < (*v0).len ? (v28) : (v28) % ((*v0).len + ((*v0).len == 0)));
    v30 = (*v0).data[v29];
    v31 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(7)), 64);
    v32 = ((v31) < (*v0).len ? (v31) : (v31) % ((*v0).len + ((*v0).len == 0)));
    v33 = (*v0).data[v32];
    v34 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(8)), 64);
    v35 = ((v34) < (*v0).len ? (v34) : (v34) % ((*v0).len + ((*v0).len == 0)));
    v36 = (*v0).data[v35];
    v37 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(9)), 64);
    v38 = ((v37) < (*v0).len ? (v37) : (v37) % ((*v0).len + ((*v0).len == 0)));
    v39 = (*v0).data[v38];
    v40 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(10)), 64);
    v41 = ((v40) < (*v0).len ? (v40) : (v40) % ((*v0).len + ((*v0).len == 0)));
    v42 = (*v0).data[v41];
    v43 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(11)), 64);
    v44 = ((v43) < (*v0).len ? (v43) : (v43) % ((*v0).len + ((*v0).len == 0)));
    v45 = (*v0).data[v44];
    v46 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(12)), 64);
    v47 = ((v46) < (*v0).len ? (v46) : (v46) % ((*v0).len + ((*v0).len == 0)));
    v48 = (*v0).data[v47];
    v49 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(13)), 64);
    v50 = ((v49) < (*v0).len ? (v49) : (v49) % ((*v0).len + ((*v0).len == 0)));
    v51 = (*v0).data[v50];
    v52 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(14)), 64);
    v53 = ((v52) < (*v0).len ? (v52) : (v52) % ((*v0).len + ((*v0).len == 0)));
    v54 = (*v0).data[v53];
    v55 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(15)), 64);
    v56 = ((v55) < (*v0).len ? (v55) : (v55) % ((*v0).len + ((*v0).len == 0)));
    v57 = (*v0).data[v56];
    (void)mk_fn15(&((*v2)), v3, v12, v15, v18, v21);
    v60 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(4)), 64);
    (void)mk_fn15(&((*v2)), v60, v24, v27, v30, v33);
    v62 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(8)), 64);
    (void)mk_fn15(&((*v2)), v62, v36, v39, v42, v45);
    v64 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(12)), 64);
    (void)mk_fn15(&((*v2)), v64, v48, v51, v54, v57);
    return (mk_unit){0};
}
static inline __attribute__((always_inline)) mk_unit mk_fn17(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v4, v7, v8, v10, v12, v13, v15, v16, v18, v19, v21, v22, v24, v25, v27;
    MK_UNUSED_LOCAL uint64_t v28, v30, v31, v33, v34, v36, v37, v39, v40, v42, v43, v45, v46, v48, v49, v51;
    MK_UNUSED_LOCAL uint64_t v52, v54, v55, v59, v61, v63;
    MK_UNUSED_LOCAL uint8_t v5, v6, v9, v11, v14, v17, v20, v23, v26, v29, v32, v35, v38, v41, v44, v47;
    MK_UNUSED_LOCAL uint8_t v50, v53, v56;
    v3 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(16)), 64);
    v4 = (*v0).len;
    v5 = ((uint64_t)(v3) > (uint64_t)(v4));
    if (v5) {
        v6 = 1;
    }
    else {
        v7 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(16)), 64);
        v8 = (*v0).len;
        v9 = ((uint64_t)(v7) > (uint64_t)(v8));
        v6 = v9;
    }
    if (v6) {
        return (mk_unit){0};
    }
    v10 = ((v1) < (*v0).len ? (v1) : (v1) % ((*v0).len + ((*v0).len == 0)));
    v11 = (*v0).data[v10];
    v12 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
    v13 = ((v12) < (*v0).len ? (v12) : (v12) % ((*v0).len + ((*v0).len == 0)));
    v14 = (*v0).data[v13];
    v15 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(2)), 64);
    v16 = ((v15) < (*v0).len ? (v15) : (v15) % ((*v0).len + ((*v0).len == 0)));
    v17 = (*v0).data[v16];
    v18 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(3)), 64);
    v19 = ((v18) < (*v0).len ? (v18) : (v18) % ((*v0).len + ((*v0).len == 0)));
    v20 = (*v0).data[v19];
    v21 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(4)), 64);
    v22 = ((v21) < (*v0).len ? (v21) : (v21) % ((*v0).len + ((*v0).len == 0)));
    v23 = (*v0).data[v22];
    v24 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(5)), 64);
    v25 = ((v24) < (*v0).len ? (v24) : (v24) % ((*v0).len + ((*v0).len == 0)));
    v26 = (*v0).data[v25];
    v27 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(6)), 64);
    v28 = ((v27) < (*v0).len ? (v27) : (v27) % ((*v0).len + ((*v0).len == 0)));
    v29 = (*v0).data[v28];
    v30 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(7)), 64);
    v31 = ((v30) < (*v0).len ? (v30) : (v30) % ((*v0).len + ((*v0).len == 0)));
    v32 = (*v0).data[v31];
    v33 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(8)), 64);
    v34 = ((v33) < (*v0).len ? (v33) : (v33) % ((*v0).len + ((*v0).len == 0)));
    v35 = (*v0).data[v34];
    v36 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(9)), 64);
    v37 = ((v36) < (*v0).len ? (v36) : (v36) % ((*v0).len + ((*v0).len == 0)));
    v38 = (*v0).data[v37];
    v39 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(10)), 64);
    v40 = ((v39) < (*v0).len ? (v39) : (v39) % ((*v0).len + ((*v0).len == 0)));
    v41 = (*v0).data[v40];
    v42 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(11)), 64);
    v43 = ((v42) < (*v0).len ? (v42) : (v42) % ((*v0).len + ((*v0).len == 0)));
    v44 = (*v0).data[v43];
    v45 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(12)), 64);
    v46 = ((v45) < (*v0).len ? (v45) : (v45) % ((*v0).len + ((*v0).len == 0)));
    v47 = (*v0).data[v46];
    v48 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(13)), 64);
    v49 = ((v48) < (*v0).len ? (v48) : (v48) % ((*v0).len + ((*v0).len == 0)));
    v50 = (*v0).data[v49];
    v51 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(14)), 64);
    v52 = ((v51) < (*v0).len ? (v51) : (v51) % ((*v0).len + ((*v0).len == 0)));
    v53 = (*v0).data[v52];
    v54 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(15)), 64);
    v55 = ((v54) < (*v0).len ? (v54) : (v54) % ((*v0).len + ((*v0).len == 0)));
    v56 = (*v0).data[v55];
    (void)mk_fn15(&((*v0)), v2, v11, v14, v17, v20);
    v59 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(4)), 64);
    (void)mk_fn15(&((*v0)), v59, v23, v26, v29, v32);
    v61 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(8)), 64);
    (void)mk_fn15(&((*v0)), v61, v35, v38, v41, v44);
    v63 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(12)), 64);
    (void)mk_fn15(&((*v0)), v63, v47, v50, v53, v56);
    return (mk_unit){0};
}
static inline __attribute__((always_inline)) mk_unit mk_fn18(mk_slice_uint8_t *v0, uint32_t v1, mk_slice_uint8_t *v2, uint32_t v3, uint32_t v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint64_t v5, v6, v7, v10, v11, v14, v15, v19, v20, v23, v24, v26, v27, v28, v30, v31;
    MK_UNUSED_LOCAL uint64_t v32, v33, v35, v36;
    MK_UNUSED_LOCAL uint8_t v8, v9, v12, v13, v16, v17, v21, v29, v34;
    v5 = mk_i_narrow((uint64_t)(v1), 64);
    v6 = mk_i_narrow((uint64_t)(v3), 64);
    v7 = mk_i_narrow((uint64_t)(v4), 64);
    v8 = ((uint64_t)(v7) <= (uint64_t)(UINT64_C(64)));
    if (v8) {
        v10 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(64)), 64);
        v11 = (*v0).len;
        v12 = ((uint64_t)(v10) <= (uint64_t)(v11));
        v9 = v12;
    }
    else {
        v9 = 0;
    }
    if (v9) {
        v14 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(64)), 64);
        v15 = (*v2).len;
        v16 = ((uint64_t)(v14) <= (uint64_t)(v15));
        v13 = v16;
    }
    else {
        v13 = 0;
    }
    if (v13) {
        (void)mk_fn16(&((*v0)), v5, &((*v2)), v6);
        v17 = ((uint64_t)(v7) <= (uint64_t)(UINT64_C(16)));
        if (v17) {
            return (mk_unit){0};
        }
        v19 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(16)), 64);
        v20 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(16)), 64);
        (void)mk_fn16(&((*v0)), v19, &((*v2)), v20);
        v21 = ((uint64_t)(v7) <= (uint64_t)(UINT64_C(32)));
        if (v21) {
            return (mk_unit){0};
        }
        v23 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(32)), 64);
        v24 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(32)), 64);
        (void)mk_fn16(&((*v0)), v23, &((*v2)), v24);
        v26 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(48)), 64);
        v27 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(48)), 64);
        (void)mk_fn16(&((*v0)), v26, &((*v2)), v27);
        return (mk_unit){0};
    }
    v28 = UINT64_C(0);
    if (v28 < v7 && v6 <= (*v2).len && v7 <= (*v2).len - v6 && v5 <= (*v0).len && v7 <= (*v0).len - v5 && mk_bulk_copy8(((*v2).data + (v6 + v28)), ((*v0).data + (v5 + v28)), v7 - v28, NULL)) v28 = v7;
    for (;;) {
        v29 = ((uint64_t)(v28) < (uint64_t)(v7));
        if (!(v29)) break;
        v30 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(v28), 64);
        v31 = ((v30) < (*v2).len ? (v30) : (v30) % ((*v2).len + ((*v2).len == 0)));
        v32 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(v28), 64);
        v33 = ((v32) < (*v0).len ? (v32) : (v32) % ((*v0).len + ((*v0).len == 0)));
        v34 = (*v0).data[v33];
        (*v2).data[v31] = v34;
        v35 = v28;
        v36 = mk_i_narrow((uint64_t)(v35) + (uint64_t)(UINT64_C(1)), 64);
        v28 = v36;
    }
    return (mk_unit){0};
}
static inline __attribute__((always_inline)) mk_unit mk_fn19(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v4, v5, v6, v9, v10, v14, v15, v18, v19, v22, v23, v24, v26, v27, v28, v29;
    MK_UNUSED_LOCAL uint64_t v31, v32;
    MK_UNUSED_LOCAL uint8_t v7, v8, v11, v12, v16, v20, v25, v30;
    v4 = mk_i_narrow((uint64_t)(v1), 64);
    v5 = mk_i_narrow((uint64_t)(v2), 64);
    v6 = mk_i_narrow((uint64_t)(v3), 64);
    v7 = ((uint64_t)(v6) <= (uint64_t)(UINT64_C(64)));
    if (v7) {
        v9 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(64)), 64);
        v10 = (*v0).len;
        v11 = ((uint64_t)(v9) <= (uint64_t)(v10));
        v8 = v11;
    }
    else {
        v8 = 0;
    }
    if (v8) {
        (void)mk_fn17(&((*v0)), v4, v5);
        v12 = ((uint64_t)(v6) <= (uint64_t)(UINT64_C(16)));
        if (v12) {
            return (mk_unit){0};
        }
        v14 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(16)), 64);
        v15 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(16)), 64);
        (void)mk_fn17(&((*v0)), v14, v15);
        v16 = ((uint64_t)(v6) <= (uint64_t)(UINT64_C(32)));
        if (v16) {
            return (mk_unit){0};
        }
        v18 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(32)), 64);
        v19 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(32)), 64);
        (void)mk_fn17(&((*v0)), v18, v19);
        v20 = ((uint64_t)(v6) <= (uint64_t)(UINT64_C(48)));
        if (v20) {
            return (mk_unit){0};
        }
        v22 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(48)), 64);
        v23 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(48)), 64);
        (void)mk_fn17(&((*v0)), v22, v23);
        return (mk_unit){0};
    }
    v24 = UINT64_C(0);
    if (v24 < v6 && v5 <= (*v0).len && v6 <= (*v0).len - v5 && v4 <= (*v0).len && v6 <= (*v0).len - v4 && mk_bulk_copy8(((*v0).data + (v5 + v24)), ((*v0).data + (v4 + v24)), v6 - v24, NULL)) v24 = v6;
    for (;;) {
        v25 = ((uint64_t)(v24) < (uint64_t)(v6));
        if (!(v25)) break;
        v26 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(v24), 64);
        v27 = ((v26) < (*v0).len ? (v26) : (v26) % ((*v0).len + ((*v0).len == 0)));
        v28 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(v24), 64);
        v29 = ((v28) < (*v0).len ? (v28) : (v28) % ((*v0).len + ((*v0).len == 0)));
        v30 = (*v0).data[v29];
        (*v0).data[v27] = v30;
        v31 = v24;
        v32 = mk_i_narrow((uint64_t)(v31) + (uint64_t)(UINT64_C(1)), 64);
        v24 = v32;
    }
    return (mk_unit){0};
}
static inline __attribute__((always_inline)) uint32_t mk_fn20(mk_slice_uint8_t *v0, uint32_t v1, mk_slice_uint8_t *v2, uint32_t v3, uint32_t v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint32_t v17;
    MK_UNUSED_LOCAL uint64_t v5, v6, v7, v8, v10, v11, v13, v14, v18, v19;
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
            const uint64_t skipped = mk_shared_bytes((*v0).data + left, (*v2).data + right, shared);
            v8 += skipped;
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
            v17 = mk_i_narrow((uint64_t)(v8), 32);
            return v17;
        }
        v18 = v8;
        v19 = mk_i_narrow((uint64_t)(v18) + (uint64_t)(UINT64_C(1)), 64);
        v8 = v19;
    }
    return v4;
}
static uint32_t mk_fn21(mk_slice_uint8_t *v0, uint32_t v1, mk_slice_uint8_t *v2, uint32_t v3, uint32_t v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    uint32_t v5;
    (void)&v5;
    v5 = mk_fn20(&((*v0)), v1, &((*v2)), v3, v4);
    return v5;
}
static inline __attribute__((always_inline)) uint32_t mk_fn22(mk_slice_uint8_t *v0, uint32_t v1, mk_slice_uint8_t *v2, uint32_t v3, uint32_t v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint32_t v5, v9, v15, v20, v21, v22, v23, v24, v25, v26, v28, v30, v32, v33, v34;
    MK_UNUSED_LOCAL uint64_t v10, v11, v12, v16, v17, v18;
    MK_UNUSED_LOCAL uint8_t v6, v7, v8, v13, v14, v19, v29, v31;
    v5 = UINT64_C(0);
    for (;;) {
        v6 = ((uint64_t)(v5) < (uint64_t)(v4));
        if (!(v6)) break;
        v7 = ((uint64_t)(v5) >= (uint64_t)(UINT64_C(32)));
        if (v7) {
            v8 = 1;
        }
        else {
            v9 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(v5), 32);
            v10 = mk_i_narrow((uint64_t)(v9), 64);
            v11 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(UINT64_C(8)), 64);
            v12 = (*v0).len;
            v13 = ((uint64_t)(v11) > (uint64_t)(v12));
            v8 = v13;
        }
        if (v8) {
            v14 = 1;
        }
        else {
            v15 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(v5), 32);
            v16 = mk_i_narrow((uint64_t)(v15), 64);
            v17 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(UINT64_C(8)), 64);
            v18 = (*v2).len;
            v19 = ((uint64_t)(v17) > (uint64_t)(v18));
            v14 = v19;
        }
        if (v14) {
            v20 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(v5), 32);
            v21 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(v5), 32);
            v22 = mk_i_narrow((uint64_t)(v4) - (uint64_t)(v5), 32);
            v23 = mk_fn21(&((*v0)), v20, &((*v2)), v21, v22);
            v24 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(v23), 32);
            return v24;
        }
        v25 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(v5), 32);
        v26 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(v5), 32);
        v28 = mk_fn20(&((*v0)), v25, &((*v2)), v26, UINT64_C(8));
        v29 = ((uint64_t)(v28) < (uint64_t)(UINT64_C(8)));
        if (v29) {
            v30 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(v28), 32);
            v31 = ((uint64_t)(v30) < (uint64_t)(v4));
            if (v31) {
                v32 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(v28), 32);
            }
            else {
                v32 = v4;
            }
            return v32;
        }
        v33 = v5;
        v34 = mk_i_narrow((uint64_t)(v33) + (uint64_t)(UINT64_C(8)), 32);
        v5 = v34;
    }
    return v4;
}
static inline __attribute__((always_inline)) uint8_t mk_fn23(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, mk_slice_uint8_t *v3, uint32_t v4, uint32_t v5) {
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
    MK_UNUSED_LOCAL uint32_t v7, v8, v10, v13, v15;
    MK_UNUSED_LOCAL uint64_t v14, v16, v17, v20, v22, v24;
    MK_UNUSED_LOCAL uint8_t v6, v12, v18, v19, v21, v23, v25, v26, v27;
    v6 = ((uint64_t)(v2) < (uint64_t)(v5));
    if (v6) {
        v7 = v2;
    }
    else {
        v7 = v5;
    }
    v8 = v7;
    v10 = mk_fn22(&((*v0)), v1, &((*v3)), v4, v8);
    v12 = ((uint64_t)(v10) < (uint64_t)(v8));
    if (v12) {
        v13 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(v10), 32);
        v14 = mk_i_narrow((uint64_t)(v13), 64);
        v15 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(v10), 32);
        v16 = mk_i_narrow((uint64_t)(v15), 64);
        v17 = (*v0).len;
        v18 = ((uint64_t)(v14) >= (uint64_t)(v17));
        if (v18) {
            v19 = 1;
        }
        else {
            v20 = (*v3).len;
            v21 = ((uint64_t)(v16) >= (uint64_t)(v20));
            v19 = v21;
        }
        if (v19) {
            return 0;
        }
        v22 = ((v14) < (*v0).len ? (v14) : (v14) % ((*v0).len + ((*v0).len == 0)));
        v23 = (*v0).data[v22];
        v24 = ((v16) < (*v3).len ? (v16) : (v16) % ((*v3).len + ((*v3).len == 0)));
        v25 = (*v3).data[v24];
        v26 = ((uint64_t)(v23) > (uint64_t)(v25));
        return v26;
    }
    v27 = ((uint64_t)(v2) > (uint64_t)(v5));
    return v27;
}
static inline __attribute__((always_inline)) uint8_t mk_fn24(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, mk_slice_uint8_t *v3, uint32_t v4, uint32_t v5) {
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
    MK_UNUSED_LOCAL uint32_t v8, v9;
    MK_UNUSED_LOCAL uint64_t v10, v11, v12, v13, v14, v17, v18, v21, v23, v24, v26, v27, v31, v32;
    MK_UNUSED_LOCAL uint8_t v6, v7, v15, v16, v19, v22, v25, v28, v29, v30;
    v6 = ((uint64_t)(v2) > (uint64_t)(v5));
    v7 = ((uint64_t)(v2) < (uint64_t)(v5));
    if (v7) {
        v8 = v2;
    }
    else {
        v8 = v5;
    }
    v9 = v8;
    v10 = mk_i_narrow((uint64_t)(v1), 64);
    v11 = mk_i_narrow((uint64_t)(v4), 64);
    v12 = mk_i_narrow((uint64_t)(v9), 64);
    v13 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(v12), 64);
    v14 = (*v0).len;
    v15 = ((uint64_t)(v13) > (uint64_t)(v14));
    if (v15) {
        v16 = 1;
    }
    else {
        v17 = mk_i_narrow((uint64_t)(v11) + (uint64_t)(v12), 64);
        v18 = (*v3).len;
        v19 = ((uint64_t)(v17) > (uint64_t)(v18));
        v16 = v19;
    }
    if (v16) {
        return 0;
    }
    v21 = UINT64_C(0);
    {
        uint64_t shared = v21 < v12 ? v12 - v21 : 0;
        const uint64_t left = (v10 + v21);
        const uint64_t right = (v11 + v21);
        if (shared && left <= (*v0).len && shared <= (*v0).len - left && right <= (*v3).len && shared <= (*v3).len - right) {
            const int order = mk_order_bytes((*v0).data + left, (*v3).data + right, shared);
            if (order) return order < 0 ? 0 : 1;
            v21 += shared;
        }
    }
    for (;;) {
        v22 = ((uint64_t)(v21) < (uint64_t)(v12));
        if (!(v22)) break;
        v23 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(v21), 64);
        v24 = ((v23) < (*v0).len ? (v23) : (v23) % ((*v0).len + ((*v0).len == 0)));
        v25 = (*v0).data[v24];
        v26 = mk_i_narrow((uint64_t)(v11) + (uint64_t)(v21), 64);
        v27 = ((v26) < (*v3).len ? (v26) : (v26) % ((*v3).len + ((*v3).len == 0)));
        v28 = (*v3).data[v27];
        v29 = !(((v25) == (v28)));
        if (v29) {
            v30 = ((uint64_t)(v25) > (uint64_t)(v28));
            return v30;
        }
        v31 = v21;
        v32 = mk_i_narrow((uint64_t)(v31) + (uint64_t)(UINT64_C(1)), 64);
        v21 = v32;
    }
    return v6;
}
static inline __attribute__((always_inline)) uint8_t mk_fn25(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, mk_slice_uint8_t *v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view3 = *v3;
    v3 = &view3;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v4, v5, v7, v8, v9, v10, v12, v14, v15, v17, v20, v21;
    MK_UNUSED_LOCAL uint8_t v6, v11, v13, v16, v18, v19;
    v4 = mk_i_narrow((uint64_t)(v2), 64);
    v5 = (*v3).len;
    v6 = !(((v4) == (v5)));
    if (v6) {
        return 0;
    }
    v7 = mk_i_narrow((uint64_t)(v1), 64);
    v8 = mk_i_narrow((uint64_t)(v2), 64);
    v9 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(v8), 64);
    v10 = (*v0).len;
    v11 = ((uint64_t)(v9) > (uint64_t)(v10));
    if (v11) {
        return 0;
    }
    v12 = UINT64_C(0);
    {
        uint64_t shared = v12 < v8 ? v8 - v12 : 0;
        const uint64_t left = (v7 + v12);
        const uint64_t right = v12;
        if (shared && left <= (*v0).len && shared <= (*v0).len - left && right <= (*v3).len && shared <= (*v3).len - right) {
            if (!mk_same_bytes((*v0).data + left, (*v3).data + right, shared)) return 0;
            v12 += shared;
        }
    }
    for (;;) {
        v13 = ((uint64_t)(v12) < (uint64_t)(v8));
        if (!(v13)) break;
        v14 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(v12), 64);
        v15 = ((v14) < (*v0).len ? (v14) : (v14) % ((*v0).len + ((*v0).len == 0)));
        v16 = (*v0).data[v15];
        v17 = ((v12) < (*v3).len ? (v12) : (v12) % ((*v3).len + ((*v3).len == 0)));
        v18 = (*v3).data[v17];
        v19 = !(((v16) == (v18)));
        if (v19) {
            return 0;
        }
        v20 = v12;
        v21 = mk_i_narrow((uint64_t)(v20) + (uint64_t)(UINT64_C(1)), 64);
        v12 = v21;
    }
    return 1;
}
static inline __attribute__((always_inline)) mk_unit mk_fn26(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, uint64_t v2, uint32_t v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint16_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint16_t v5;
    (void)&v5;
    v4 = ((v2) < (*v1).len ? (v2) : (v2) % ((*v1).len + ((*v1).len == 0)));
    v5 = mk_i_narrow((uint64_t)(v3), 16);
    (*v1).data[v4] = v5;
    return (mk_unit){0};
}
static inline __attribute__((always_inline)) uint32_t mk_fn27(mk_slice_uint8_t *v0, uint32_t v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint32_t v4;
    (void)&v4;
    v3 = mk_i_narrow((uint64_t)(v2) & (uint64_t)(UINT64_C(65535)), 64);
    v4 = mk_i_narrow((uint64_t)(v3), 32);
    return v4;
}
static inline __attribute__((always_inline)) uint32_t mk_fn28(mk_slice_uint8_t *v0, uint32_t v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint32_t v4;
    (void)&v4;
    v3 = mk_i_shr(v2, UINT64_C(16), 64, 0);
    v4 = mk_i_narrow((uint64_t)(v3), 32);
    return v4;
}
static inline __attribute__((always_inline)) uint8_t mk_fn29(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint32_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    v3 = mk_fn25(&((*v0)), UINT64_C(6), v2, &((*v1)));
    return v3;
}
static inline __attribute__((always_inline)) uint8_t mk_fn30(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint32_t v2, uint32_t v3, uint32_t v4, uint32_t v5) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    uint32_t v6;
    (void)&v6;
    uint8_t v7;
    (void)&v7;
    v6 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(6)), 32);
    v7 = mk_fn24(&((*v0)), v6, v3, &((*v0)), v4, v5);
    return v7;
}
static inline __attribute__((always_inline)) uint64_t mk_fn31(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2, mk_slice_uint16_t *v3, uint32_t v4, uint32_t v5) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    mk_slice_uint16_t view3 = *v3;
    v3 = &view3;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL uint32_t v8, v9, v11, v12, v21, v23, v27, v28, v29, v37;
    MK_UNUSED_LOCAL uint64_t v6, v7, v10, v14, v15, v17, v19, v30, v35, v36, v40, v41;
    MK_UNUSED_LOCAL uint8_t v13, v16, v24, v25, v26, v31, v32, v33, v34, v38, v39;
    v6 = (*v0).len;
    v7 = (*v3).len;
    v8 = mk_i_narrow((uint64_t)(v6), 32);
    v9 = v4;
    v10 = UINT64_C(1);
    v11 = UINT64_C(6);
    v12 = v5;
    for (;;) {
        v13 = ((uint64_t)(v9) < (uint64_t)(v8));
        if (!(v13)) break;
        v14 = mk_i_narrow((uint64_t)(v9), 64);
        v15 = mk_i_narrow((uint64_t)(v14) + (uint64_t)(UINT64_C(6)), 64);
        v16 = ((uint64_t)(v15) > (uint64_t)(v6));
        if (v16) {
            return UINT64_C(1);
        }
        v17 = mk_i_narrow((uint64_t)(v9), 64);
        v19 = mk_fn13(&((*v0)), v17);
        v21 = mk_fn27(&((*v0)), v9, v19);
        v23 = mk_fn28(&((*v0)), v9, v19);
        v24 = ((uint64_t)(v21) > (uint64_t)(UINT64_C(4096)));
        if (v24) {
            v25 = 1;
        }
        else {
            v26 = ((uint64_t)(v23) > (uint64_t)(UINT64_C(33554432)));
            v25 = v26;
        }
        if (v25) {
            return UINT64_C(2);
        }
        v27 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(UINT64_C(6)), 32);
        v28 = mk_i_narrow((uint64_t)(v27) + (uint64_t)(v21), 32);
        v29 = mk_i_narrow((uint64_t)(v28) + (uint64_t)(v23), 32);
        v30 = mk_i_narrow((uint64_t)(v29), 64);
        v31 = ((uint64_t)(v30) > (uint64_t)(v6));
        if (v31) {
            return UINT64_C(1);
        }
        v32 = mk_fn30(&((*v0)), &((*v1)), v9, v21, v11, v12);
        v33 = !(v32);
        if (v33) {
            return UINT64_C(4);
        }
        v34 = ((uint64_t)(v10) >= (uint64_t)(v7));
        if (v34) {
            return UINT64_C(7);
        }
        (void)mk_fn26(&((*v0)), &((*v3)), v10, v9);
        v35 = v10;
        v36 = mk_i_narrow((uint64_t)(v35) + (uint64_t)(UINT64_C(1)), 64);
        v10 = v36;
        v37 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(UINT64_C(6)), 32);
        v11 = v37;
        v12 = v21;
        v9 = v29;
    }
    v38 = mk_fn25(&((*v0)), v11, v12, &((*v2)));
    v39 = !(v38);
    if (v39) {
        return UINT64_C(6);
    }
    v40 = mk_i_narrow((uint64_t)(v10), 64);
    v41 = mk_i_narrow((uint64_t)(UINT64_C(8)) + (uint64_t)(v40), 64);
    return v41;
}
static inline __attribute__((always_inline)) uint64_t mk_fn32(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2, mk_slice_uint16_t *v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    mk_slice_uint16_t view3 = *v3;
    v3 = &view3;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint32_t v6, v12, v14, v18, v19;
    MK_UNUSED_LOCAL uint64_t v4, v5, v10, v20, v28;
    MK_UNUSED_LOCAL uint8_t v7, v8, v15, v16, v17, v21, v22, v23, v24, v25, v26, v27;
    v4 = (*v0).len;
    v5 = (*v3).len;
    v6 = mk_i_narrow((uint64_t)(v4), 32);
    v7 = ((v4) == (UINT64_C(0)));
    if (v7) {
        return UINT64_C(6);
    }
    v8 = ((uint64_t)(v4) < (uint64_t)(UINT64_C(6)));
    if (v8) {
        return UINT64_C(1);
    }
    v10 = mk_fn13(&((*v0)), UINT64_C(0));
    v12 = mk_fn27(&((*v0)), UINT64_C(0), v10);
    v14 = mk_fn28(&((*v0)), UINT64_C(0), v10);
    v15 = ((uint64_t)(v12) > (uint64_t)(UINT64_C(4096)));
    if (v15) {
        v16 = 1;
    }
    else {
        v17 = ((uint64_t)(v14) > (uint64_t)(UINT64_C(33554432)));
        v16 = v17;
    }
    if (v16) {
        return UINT64_C(2);
    }
    v18 = mk_i_narrow((uint64_t)(UINT64_C(6)) + (uint64_t)(v12), 32);
    v19 = mk_i_narrow((uint64_t)(v18) + (uint64_t)(v14), 32);
    v20 = mk_i_narrow((uint64_t)(v19), 64);
    v21 = ((uint64_t)(v20) > (uint64_t)(v4));
    if (v21) {
        return UINT64_C(1);
    }
    v22 = mk_fn29(&((*v0)), &((*v1)), v12);
    v23 = !(v22);
    if (v23) {
        return UINT64_C(4);
    }
    v24 = ((v5) == (UINT64_C(0)));
    if (v24) {
        return UINT64_C(7);
    }
    (void)mk_fn26(&((*v0)), &((*v3)), UINT64_C(0), UINT64_C(0));
    v25 = ((uint64_t)(v4) > (uint64_t)(UINT64_C(32768)));
    if (v25) {
        v27 = ((uint64_t)(v19) < (uint64_t)(v6));
        v26 = v27;
    }
    else {
        v26 = 0;
    }
    if (v26) {
        return UINT64_C(5);
    }
    v28 = mk_fn31(&((*v0)), &((*v1)), &((*v2)), &((*v3)), v19, v12);
    return v28;
}
static inline __attribute__((always_inline)) mk_unit mk_fn33(mk_slice_uint8_t *v0, uint64_t v1, uint32_t v2, uint32_t v3, mk_slice_uint8_t *v4, uint32_t v5) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view4 = *v4;
    v4 = &view4;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL uint32_t v25, v27, v29, v31;
    MK_UNUSED_LOCAL uint64_t v6, v7, v8, v11, v12, v14, v16, v17, v19, v20, v22, v23, v34;
    MK_UNUSED_LOCAL uint8_t v9, v10, v13, v15, v18, v21, v24, v26, v28, v30, v32;
    v6 = mk_i_narrow((uint64_t)(v5), 64);
    v7 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(8)), 64);
    v8 = (*v0).len;
    v9 = ((uint64_t)(v7) > (uint64_t)(v8));
    if (v9) {
        v10 = 1;
    }
    else {
        v11 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(4)), 64);
        v12 = (*v4).len;
        v13 = ((uint64_t)(v11) > (uint64_t)(v12));
        v10 = v13;
    }
    if (v10) {
        return (mk_unit){0};
    }
    v14 = ((v6) < (*v4).len ? (v6) : (v6) % ((*v4).len + ((*v4).len == 0)));
    v15 = (*v4).data[v14];
    v16 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(1)), 64);
    v17 = ((v16) < (*v4).len ? (v16) : (v16) % ((*v4).len + ((*v4).len == 0)));
    v18 = (*v4).data[v17];
    v19 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(2)), 64);
    v20 = ((v19) < (*v4).len ? (v19) : (v19) % ((*v4).len + ((*v4).len == 0)));
    v21 = (*v4).data[v20];
    v22 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(3)), 64);
    v23 = ((v22) < (*v4).len ? (v22) : (v22) % ((*v4).len + ((*v4).len == 0)));
    v24 = (*v4).data[v23];
    v25 = mk_i_narrow((uint64_t)(v2) & (uint64_t)(UINT64_C(255)), 32);
    v26 = mk_i_narrow((uint64_t)(v25), 8);
    v27 = mk_i_shr(v2, UINT64_C(8), 32, 0);
    v28 = mk_i_narrow((uint64_t)(v27), 8);
    v29 = mk_i_narrow((uint64_t)(v3) & (uint64_t)(UINT64_C(255)), 32);
    v30 = mk_i_narrow((uint64_t)(v29), 8);
    v31 = mk_i_shr(v3, UINT64_C(8), 32, 0);
    v32 = mk_i_narrow((uint64_t)(v31), 8);
    (void)mk_fn15(&((*v0)), v1, v26, v28, v30, v32);
    v34 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(4)), 64);
    (void)mk_fn15(&((*v0)), v34, v15, v18, v21, v24);
    return (mk_unit){0};
}
static inline __attribute__((always_inline)) uint32_t mk_fn34(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint32_t v3, uint32_t v4, uint32_t v5, uint32_t v6, uint32_t v7, uint32_t v8) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    (void)&v7;
    (void)&v8;
    MK_UNUSED_LOCAL uint32_t v9, v11, v12, v14, v15, v16, v19, v21, v22, v23, v24;
    MK_UNUSED_LOCAL uint64_t v18;
    MK_UNUSED_LOCAL uint8_t v10;
    v9 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(6)), 32);
    v10 = ((uint64_t)(v7) < (uint64_t)(v6));
    if (v10) {
        v11 = v7;
    }
    else {
        v11 = v6;
    }
    v12 = v11;
    v14 = mk_fn22(&((*v0)), v9, &((*v0)), v5, v12);
    v15 = mk_i_narrow((uint64_t)(v7) - (uint64_t)(v14), 32);
    v16 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(8)), 32);
    v18 = mk_i_narrow((uint64_t)(v4), 64);
    v19 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(2)), 32);
    (void)mk_fn33(&((*v1)), v18, v14, v15, &((*v0)), v19);
    v21 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(v14), 32);
    v22 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(v8), 32);
    (void)mk_fn18(&((*v0)), v21, &((*v1)), v16, v22);
    v23 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(v15), 32);
    v24 = mk_i_narrow((uint64_t)(v23) + (uint64_t)(v8), 32);
    return v24;
}
static inline __attribute__((always_inline)) uint64_t mk_fn35(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint32_t v4, v6, v7, v8, v9, v18, v20, v24, v25, v26, v30, v33;
    MK_UNUSED_LOCAL uint64_t v2, v3, v5, v11, v12, v14, v16, v27, v31, v32, v34, v35;
    MK_UNUSED_LOCAL uint8_t v10, v13, v21, v22, v23, v28;
    v2 = (*v0).len;
    v3 = (*v1).len;
    v4 = mk_i_narrow((uint64_t)(v2), 32);
    v5 = UINT64_C(0);
    v6 = UINT64_C(0);
    v7 = UINT64_C(0);
    v8 = UINT64_C(0);
    v9 = UINT64_C(0);
    for (;;) {
        v10 = ((uint64_t)(v6) < (uint64_t)(v4));
        if (!(v10)) break;
        v11 = mk_i_narrow((uint64_t)(v6), 64);
        v12 = mk_i_narrow((uint64_t)(v11) + (uint64_t)(UINT64_C(6)), 64);
        v13 = ((uint64_t)(v12) > (uint64_t)(v2));
        if (v13) {
            return UINT64_C(1);
        }
        v14 = mk_i_narrow((uint64_t)(v6), 64);
        v16 = mk_fn13(&((*v0)), v14);
        v18 = mk_fn27(&((*v0)), v6, v16);
        v20 = mk_fn28(&((*v0)), v6, v16);
        v21 = ((uint64_t)(v18) > (uint64_t)(UINT64_C(4096)));
        if (v21) {
            v22 = 1;
        }
        else {
            v23 = ((uint64_t)(v20) > (uint64_t)(UINT64_C(33554432)));
            v22 = v23;
        }
        if (v22) {
            return UINT64_C(2);
        }
        v24 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(6)), 32);
        v25 = mk_i_narrow((uint64_t)(v24) + (uint64_t)(v18), 32);
        v26 = mk_i_narrow((uint64_t)(v25) + (uint64_t)(v20), 32);
        v27 = mk_i_narrow((uint64_t)(v26), 64);
        v28 = ((uint64_t)(v27) > (uint64_t)(v2));
        if (v28) {
            return UINT64_C(1);
        }
        v30 = mk_fn34(&((*v0)), &((*v1)), v5, v6, v7, v8, v9, v18, v20);
        v31 = v5;
        v32 = mk_i_narrow((uint64_t)(v31) + (uint64_t)(UINT64_C(1)), 64);
        v5 = v32;
        v33 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(6)), 32);
        v8 = v33;
        v9 = v18;
        v6 = v26;
        v7 = v30;
    }
    v34 = mk_i_narrow((uint64_t)(v7), 64);
    v35 = mk_i_narrow((uint64_t)(UINT64_C(8)) + (uint64_t)(v34), 64);
    return v35;
}
static inline __attribute__((always_inline)) uint32_t mk_fn36(mk_slice_uint8_t *v0, uint32_t v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint32_t v4;
    (void)&v4;
    v3 = mk_i_narrow((uint64_t)(v2) & (uint64_t)(UINT64_C(65535)), 64);
    v4 = mk_i_narrow((uint64_t)(v3), 32);
    return v4;
}
static inline __attribute__((always_inline)) uint32_t mk_fn37(mk_slice_uint8_t *v0, uint32_t v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint32_t v5;
    (void)&v5;
    v3 = mk_i_shr(v2, UINT64_C(16), 64, 0);
    v4 = mk_i_narrow((uint64_t)(v3) & (uint64_t)(UINT64_C(65535)), 64);
    v5 = mk_i_narrow((uint64_t)(v4), 32);
    return v5;
}
static inline __attribute__((always_inline)) uint32_t mk_fn38(mk_slice_uint8_t *v0, uint32_t v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint32_t v4;
    (void)&v4;
    v3 = mk_i_shr(v2, UINT64_C(32), 64, 0);
    v4 = mk_i_narrow((uint64_t)(v3), 32);
    return v4;
}
static inline __attribute__((always_inline)) mk_unit mk_fn39(mk_slice_uint8_t *v0, uint64_t v1, uint32_t v2, mk_slice_uint8_t *v3, uint64_t v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view3 = *v3;
    v3 = &view3;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint32_t v23, v25;
    MK_UNUSED_LOCAL uint64_t v5, v6, v9, v10, v12, v14, v15, v17, v18, v20, v21, v27, v28, v29, v31;
    MK_UNUSED_LOCAL uint8_t v7, v8, v11, v13, v16, v19, v22, v24, v26;
    v5 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(6)), 64);
    v6 = (*v0).len;
    v7 = ((uint64_t)(v5) > (uint64_t)(v6));
    if (v7) {
        v8 = 1;
    }
    else {
        v9 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(4)), 64);
        v10 = (*v3).len;
        v11 = ((uint64_t)(v9) > (uint64_t)(v10));
        v8 = v11;
    }
    if (v8) {
        return (mk_unit){0};
    }
    v12 = ((v4) < (*v3).len ? (v4) : (v4) % ((*v3).len + ((*v3).len == 0)));
    v13 = (*v3).data[v12];
    v14 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
    v15 = ((v14) < (*v3).len ? (v14) : (v14) % ((*v3).len + ((*v3).len == 0)));
    v16 = (*v3).data[v15];
    v17 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(2)), 64);
    v18 = ((v17) < (*v3).len ? (v17) : (v17) % ((*v3).len + ((*v3).len == 0)));
    v19 = (*v3).data[v18];
    v20 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(3)), 64);
    v21 = ((v20) < (*v3).len ? (v20) : (v20) % ((*v3).len + ((*v3).len == 0)));
    v22 = (*v3).data[v21];
    v23 = mk_i_narrow((uint64_t)(v2) & (uint64_t)(UINT64_C(255)), 32);
    v24 = mk_i_narrow((uint64_t)(v23), 8);
    v25 = mk_i_shr(v2, UINT64_C(8), 32, 0);
    v26 = mk_i_narrow((uint64_t)(v25), 8);
    v27 = ((v1) < (*v0).len ? (v1) : (v1) % ((*v0).len + ((*v0).len == 0)));
    (*v0).data[v27] = v24;
    v28 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
    v29 = ((v28) < (*v0).len ? (v28) : (v28) % ((*v0).len + ((*v0).len == 0)));
    (*v0).data[v29] = v26;
    v31 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(2)), 64);
    (void)mk_fn15(&((*v0)), v31, v13, v16, v19, v22);
    return (mk_unit){0};
}
static inline __attribute__((always_inline)) uint8_t mk_fn40(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2, uint64_t v3, uint32_t v4, uint32_t v5, uint32_t v6, uint32_t v7, uint32_t v8, uint32_t v9) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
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
    uint8_t v10;
    (void)&v10;
    uint8_t v11;
    (void)&v11;
    uint32_t v13;
    (void)&v13;
    uint32_t v14;
    (void)&v14;
    uint32_t v15;
    (void)&v15;
    v10 = ((v5) == (UINT64_C(0)));
    if (v10) {
        v11 = mk_fn25(&((*v0)), UINT64_C(8), v9, &((*v1)));
    }
    else {
        v13 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(8)), 32);
        v14 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(v8), 32);
        v15 = mk_i_narrow((uint64_t)(v7) - (uint64_t)(v8), 32);
        v11 = mk_fn23(&((*v0)), v13, v9, &((*v2)), v14, v15);
    }
    return v11;
}
static inline __attribute__((always_inline)) mk_unit mk_fn41(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint32_t v3, uint32_t v4, uint32_t v5, uint32_t v6, uint32_t v7, uint32_t v8, uint32_t v9) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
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
    MK_UNUSED_LOCAL uint32_t v10, v13, v18, v19, v20;
    MK_UNUSED_LOCAL uint64_t v12, v14, v15;
    v10 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(6)), 32);
    v12 = mk_i_narrow((uint64_t)(v4), 64);
    v13 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(v8), 32);
    v14 = mk_i_narrow((uint64_t)(v3), 64);
    v15 = mk_i_narrow((uint64_t)(v14) + (uint64_t)(UINT64_C(4)), 64);
    (void)mk_fn39(&((*v1)), v12, v13, &((*v0)), v15);
    (void)mk_fn19(&((*v1)), v5, v10, v7);
    v18 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(8)), 32);
    v19 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(v7), 32);
    v20 = mk_i_narrow((uint64_t)(v8) + (uint64_t)(v9), 32);
    (void)mk_fn18(&((*v0)), v18, &((*v1)), v19, v20);
    return (mk_unit){0};
}
static inline __attribute__((always_inline)) mk_unit mk_fn42(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, uint64_t v2, uint32_t v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint16_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint16_t v5;
    (void)&v5;
    v4 = ((v2) < (*v1).len ? (v2) : (v2) % ((*v1).len + ((*v1).len == 0)));
    v5 = mk_i_narrow((uint64_t)(v3), 16);
    (*v1).data[v4] = v5;
    return (mk_unit){0};
}
static inline __attribute__((always_inline)) uint64_t mk_fn43(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2, mk_slice_uint8_t *v3, mk_slice_uint16_t *v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    mk_slice_uint8_t view3 = *v3;
    v3 = &view3;
    mk_slice_uint16_t view4 = *v4;
    v4 = &view4;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint32_t v8, v10, v11, v12, v13, v22, v24, v26, v27, v33, v34, v35, v38, v39, v40, v48;
    MK_UNUSED_LOCAL uint64_t v5, v6, v7, v9, v15, v16, v18, v20, v36, v41, v46, v47, v49, v54, v55;
    MK_UNUSED_LOCAL uint8_t v14, v17, v28, v29, v30, v31, v32, v37, v42, v43, v44, v45, v50, v51, v52, v53;
    v5 = (*v0).len;
    v6 = (*v3).len;
    v7 = (*v4).len;
    v8 = mk_i_narrow((uint64_t)(v5), 32);
    v9 = UINT64_C(0);
    v10 = UINT64_C(0);
    v11 = UINT64_C(0);
    v12 = UINT64_C(0);
    v13 = UINT64_C(0);
    for (;;) {
        v14 = ((uint64_t)(v10) < (uint64_t)(v8));
        if (!(v14)) break;
        v15 = mk_i_narrow((uint64_t)(v10), 64);
        v16 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(UINT64_C(8)), 64);
        v17 = ((uint64_t)(v16) > (uint64_t)(v5));
        if (v17) {
            return UINT64_C(1);
        }
        v18 = mk_i_narrow((uint64_t)(v10), 64);
        v20 = mk_fn14(&((*v0)), v18);
        v22 = mk_fn36(&((*v0)), v10, v20);
        v24 = mk_fn37(&((*v0)), v10, v20);
        v26 = mk_fn38(&((*v0)), v10, v20);
        v27 = mk_i_narrow((uint64_t)(v22) + (uint64_t)(v24), 32);
        v28 = ((uint64_t)(v22) > (uint64_t)(v13));
        if (v28) {
            v29 = 1;
        }
        else {
            v30 = ((uint64_t)(v27) > (uint64_t)(UINT64_C(4096)));
            v29 = v30;
        }
        if (v29) {
            v31 = 1;
        }
        else {
            v32 = ((uint64_t)(v26) > (uint64_t)(UINT64_C(33554432)));
            v31 = v32;
        }
        if (v31) {
            return UINT64_C(2);
        }
        v33 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(UINT64_C(8)), 32);
        v34 = mk_i_narrow((uint64_t)(v33) + (uint64_t)(v24), 32);
        v35 = mk_i_narrow((uint64_t)(v34) + (uint64_t)(v26), 32);
        v36 = mk_i_narrow((uint64_t)(v35), 64);
        v37 = ((uint64_t)(v36) > (uint64_t)(v5));
        if (v37) {
            return UINT64_C(1);
        }
        v38 = mk_i_narrow((uint64_t)(v11) + (uint64_t)(UINT64_C(6)), 32);
        v39 = mk_i_narrow((uint64_t)(v38) + (uint64_t)(v27), 32);
        v40 = mk_i_narrow((uint64_t)(v39) + (uint64_t)(v26), 32);
        v41 = mk_i_narrow((uint64_t)(v40), 64);
        v42 = ((uint64_t)(v41) > (uint64_t)(v6));
        if (v42) {
            return UINT64_C(3);
        }
        v43 = mk_fn40(&((*v0)), &((*v1)), &((*v3)), v9, v10, v11, v12, v13, v22, v24);
        v44 = !(v43);
        if (v44) {
            return UINT64_C(4);
        }
        v45 = ((uint64_t)(v9) >= (uint64_t)(v7));
        if (v45) {
            return UINT64_C(7);
        }
        (void)mk_fn42(&((*v0)), &((*v4)), v9, v11);
        (void)mk_fn41(&((*v0)), &((*v3)), v9, v10, v11, v12, v13, v22, v24, v26);
        v46 = v9;
        v47 = mk_i_narrow((uint64_t)(v46) + (uint64_t)(UINT64_C(1)), 64);
        v9 = v47;
        v48 = mk_i_narrow((uint64_t)(v11) + (uint64_t)(UINT64_C(6)), 32);
        v12 = v48;
        v13 = v27;
        v11 = v40;
        v10 = v35;
    }
    v49 = mk_i_narrow((uint64_t)(v11), 64);
    v50 = !(((v49) == (v6)));
    if (v50) {
        return UINT64_C(5);
    }
    v51 = ((v9) == (UINT64_C(0)));
    if (v51) {
        return UINT64_C(6);
    }
    v52 = mk_fn25(&((*v3)), v12, v13, &((*v2)));
    v53 = !(v52);
    if (v53) {
        return UINT64_C(6);
    }
    v54 = mk_i_narrow((uint64_t)(v9), 64);
    v55 = mk_i_narrow((uint64_t)(UINT64_C(8)) + (uint64_t)(v54), 64);
    return v55;
}
static inline __attribute__((always_inline)) uint32_t mk_fn44(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    uint32_t v4;
    (void)&v4;
    uint32_t v5;
    (void)&v5;
    uint32_t v6;
    (void)&v6;
    uint32_t v7;
    (void)&v7;
    uint32_t v8;
    (void)&v8;
    uint32_t v9;
    (void)&v9;
    v4 = mk_i_narrow((uint64_t)(v0) << ((uint64_t)(UINT64_C(24)) & 31U), 32);
    v5 = mk_i_narrow((uint64_t)(v1) << ((uint64_t)(UINT64_C(16)) & 31U), 32);
    v6 = mk_i_narrow((uint64_t)(v2) << ((uint64_t)(UINT64_C(8)) & 31U), 32);
    v7 = mk_i_narrow((uint64_t)(v6) | (uint64_t)(v3), 32);
    v8 = mk_i_narrow((uint64_t)(v5) | (uint64_t)(v7), 32);
    v9 = mk_i_narrow((uint64_t)(v4) | (uint64_t)(v8), 32);
    return v9;
}
static inline __attribute__((always_inline)) uint32_t mk_fn45(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v4, v12, v16, v20, v24, v25, v30, v33, v34, v36, v40, v41, v44, v48, v52, v54;
    MK_UNUSED_LOCAL uint32_t v56, v58;
    MK_UNUSED_LOCAL uint64_t v3, v7, v8, v10, v13, v14, v17, v18, v21, v22, v26, v27, v31, v37, v38, v42;
    MK_UNUSED_LOCAL uint64_t v45, v46, v49, v50;
    MK_UNUSED_LOCAL uint8_t v5, v6, v9, v11, v15, v19, v23, v28, v29, v32, v35, v39, v43, v47, v51, v53;
    MK_UNUSED_LOCAL uint8_t v55, v57;
    v3 = mk_i_narrow((uint64_t)(v1), 64);
    v4 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(v1), 32);
    v5 = ((uint64_t)(v4) >= (uint64_t)(UINT64_C(4)));
    if (v5) {
        v7 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(4)), 64);
        v8 = (*v0).len;
        v9 = ((uint64_t)(v7) <= (uint64_t)(v8));
        v6 = v9;
    }
    else {
        v6 = 0;
    }
    if (v6) {
        v10 = ((v3) < (*v0).len ? (v3) : (v3) % ((*v0).len + ((*v0).len == 0)));
        v11 = (*v0).data[v10];
        v12 = mk_i_narrow((uint64_t)(v11), 32);
        v13 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
        v14 = ((v13) < (*v0).len ? (v13) : (v13) % ((*v0).len + ((*v0).len == 0)));
        v15 = (*v0).data[v14];
        v16 = mk_i_narrow((uint64_t)(v15), 32);
        v17 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(2)), 64);
        v18 = ((v17) < (*v0).len ? (v17) : (v17) % ((*v0).len + ((*v0).len == 0)));
        v19 = (*v0).data[v18];
        v20 = mk_i_narrow((uint64_t)(v19), 32);
        v21 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(3)), 64);
        v22 = ((v21) < (*v0).len ? (v21) : (v21) % ((*v0).len + ((*v0).len == 0)));
        v23 = (*v0).data[v22];
        v24 = mk_i_narrow((uint64_t)(v23), 32);
        v25 = mk_fn44(v12, v16, v20, v24);
        return v25;
    }
    v26 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(3)), 64);
    v27 = (*v0).len;
    v28 = ((uint64_t)(v26) > (uint64_t)(v27));
    if (v28) {
        v29 = ((uint64_t)(v1) < (uint64_t)(v2));
        if (v29) {
            v31 = ((v3) < (*v0).len ? (v3) : (v3) % ((*v0).len + ((*v0).len == 0)));
            v32 = (*v0).data[v31];
            v30 = mk_i_narrow((uint64_t)(v32), 32);
        }
        else {
            v30 = UINT64_C(0);
        }
        v33 = v30;
        v34 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 32);
        v35 = ((uint64_t)(v34) < (uint64_t)(v2));
        if (v35) {
            v37 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
            v38 = ((v37) < (*v0).len ? (v37) : (v37) % ((*v0).len + ((*v0).len == 0)));
            v39 = (*v0).data[v38];
            v36 = mk_i_narrow((uint64_t)(v39), 32);
        }
        else {
            v36 = UINT64_C(0);
        }
        v40 = v36;
        v41 = mk_fn44(v33, v40, UINT64_C(0), UINT64_C(0));
        return v41;
    }
    v42 = ((v3) < (*v0).len ? (v3) : (v3) % ((*v0).len + ((*v0).len == 0)));
    v43 = (*v0).data[v42];
    v44 = mk_i_narrow((uint64_t)(v43), 32);
    v45 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
    v46 = ((v45) < (*v0).len ? (v45) : (v45) % ((*v0).len + ((*v0).len == 0)));
    v47 = (*v0).data[v46];
    v48 = mk_i_narrow((uint64_t)(v47), 32);
    v49 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(2)), 64);
    v50 = ((v49) < (*v0).len ? (v49) : (v49) % ((*v0).len + ((*v0).len == 0)));
    v51 = (*v0).data[v50];
    v52 = mk_i_narrow((uint64_t)(v51), 32);
    v53 = ((v4) == (UINT64_C(3)));
    if (v53) {
        v54 = mk_fn44(v44, v48, v52, UINT64_C(0));
        return v54;
    }
    v55 = ((v4) == (UINT64_C(2)));
    if (v55) {
        v56 = mk_fn44(v44, v48, UINT64_C(0), UINT64_C(0));
        return v56;
    }
    v57 = ((v4) == (UINT64_C(1)));
    if (v57) {
        v58 = mk_fn44(v44, UINT64_C(0), UINT64_C(0), UINT64_C(0));
        return v58;
    }
    return UINT64_C(0);
}
static inline __attribute__((always_inline)) uint8_t mk_fn46(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v9, v10, v11;
    MK_UNUSED_LOCAL uint64_t v3, v4, v5, v7, v8, v12;
    MK_UNUSED_LOCAL uint8_t v6, v13, v14, v15;
    v3 = (*v0).len;
    v4 = mk_i_narrow((uint64_t)(v1), 64);
    v5 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(6)), 64);
    v6 = ((uint64_t)(v5) > (uint64_t)(v3));
    if (v6) {
        return 0;
    }
    v7 = mk_i_narrow((uint64_t)(v1), 64);
    v8 = mk_fn11(&((*v0)), v7);
    v9 = mk_i_narrow((uint64_t)(v8), 32);
    v10 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(6)), 32);
    v11 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(v9), 32);
    v12 = mk_i_narrow((uint64_t)(v11), 64);
    v13 = ((uint64_t)(v12) <= (uint64_t)(v3));
    if (v13) {
        v15 = ((uint64_t)(v9) >= (uint64_t)(v2));
        v14 = v15;
    }
    else {
        v14 = 0;
    }
    return v14;
}
static inline __attribute__((always_inline)) uint64_t mk_fn47(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, mk_slice_uint32_t *v2, uint32_t v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint16_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint32_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint16_t v12;
    MK_UNUSED_LOCAL uint32_t v13, v19, v20, v21, v28, v29, v30;
    MK_UNUSED_LOCAL uint64_t v4, v5, v6, v7, v9, v11, v14, v15, v17, v18, v22, v27, v31, v32, v33, v34;
    MK_UNUSED_LOCAL uint64_t v35;
    MK_UNUSED_LOCAL uint8_t v8, v10, v16, v23, v24, v25;
    v4 = (*v0).len;
    v5 = (*v2).len;
    v6 = UINT64_C(0);
    v7 = UINT64_C(7);
    for (;;) {
        v8 = ((uint64_t)(v6) < (uint64_t)(v5));
        if (!(v8)) break;
        v9 = (*v1).len;
        v10 = ((uint64_t)(v7) >= (uint64_t)(v9));
        if (v10) {
            return UINT64_C(65536);
        }
        v11 = ((v7) < (*v1).len ? (v7) : (v7) % ((*v1).len + ((*v1).len == 0)));
        v12 = (*v1).data[v11];
        v13 = mk_i_narrow((uint64_t)(v12), 32);
        v14 = mk_i_narrow((uint64_t)(v13), 64);
        v15 = mk_i_narrow((uint64_t)(v14) + (uint64_t)(UINT64_C(6)), 64);
        v16 = ((uint64_t)(v15) > (uint64_t)(v4));
        if (v16) {
            return UINT64_C(65536);
        }
        v17 = mk_i_narrow((uint64_t)(v13), 64);
        v18 = mk_fn11(&((*v0)), v17);
        v19 = mk_i_narrow((uint64_t)(v18), 32);
        v20 = mk_i_narrow((uint64_t)(v13) + (uint64_t)(UINT64_C(6)), 32);
        v21 = mk_i_narrow((uint64_t)(v20) + (uint64_t)(v19), 32);
        v22 = mk_i_narrow((uint64_t)(v21), 64);
        v23 = ((uint64_t)(v22) > (uint64_t)(v4));
        if (v23) {
            v24 = 1;
        }
        else {
            v25 = ((uint64_t)(v19) < (uint64_t)(v3));
            v24 = v25;
        }
        if (v24) {
            return UINT64_C(65536);
        }
        v27 = ((v6) < (*v2).len ? (v6) : (v6) % ((*v2).len + ((*v2).len == 0)));
        v28 = mk_i_narrow((uint64_t)(v13) + (uint64_t)(UINT64_C(6)), 32);
        v29 = mk_i_narrow((uint64_t)(v28) + (uint64_t)(v3), 32);
        v30 = mk_fn45(&((*v0)), v29, v21);
        (*v2).data[v27] = v30;
        v31 = v6;
        v32 = mk_i_narrow((uint64_t)(v31) + (uint64_t)(UINT64_C(1)), 64);
        v6 = v32;
        v33 = v7;
        v34 = mk_i_narrow((uint64_t)(v33) + (uint64_t)(UINT64_C(8)), 64);
        v7 = v34;
    }
    v35 = mk_i_narrow((uint64_t)(v3), 64);
    return v35;
}
static inline __attribute__((always_inline)) uint64_t mk_fn48(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, mk_slice_uint32_t *v2, uint32_t v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint16_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint32_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    uint64_t v5;
    (void)&v5;
    v5 = mk_fn47(&((*v0)), &((*v1)), &((*v2)), v3);
    return v5;
}
static inline __attribute__((always_inline)) uint64_t mk_fn49(mk_slice_uint32_t *v0, uint64_t v1, uint64_t v2) {
    mk_slice_uint32_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v11;
    MK_UNUSED_LOCAL uint64_t v3, v4, v5, v7, v8, v9, v10, v12, v14;
    MK_UNUSED_LOCAL uint8_t v6, v13;
    v3 = (*v0).len;
    v4 = v2;
    v5 = v3;
    if (v5 <= (*v0).len) {
        for (;;) {
            v6 = ((uint64_t)(v4) < (uint64_t)(v5));
            if (!(v6)) break;
            v7 = mk_i_narrow((uint64_t)(v5) - (uint64_t)(v4), 64);
            v8 = mk_i_udivrem(v7, UINT64_C(2), 0);
            v9 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(v8), 64);
            v10 = v9;
            v11 = (*v0).data[v10];
            v12 = mk_i_narrow((uint64_t)(v11), 64);
            v13 = ((uint64_t)(v12) < (uint64_t)(v1));
            if (v13) {
                v14 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(UINT64_C(1)), 64);
                v4 = v14;
            }
            else {
                v5 = v9;
            }
        }
    }
    else {
        for (;;) {
            v6 = ((uint64_t)(v4) < (uint64_t)(v5));
            if (!(v6)) break;
            v7 = mk_i_narrow((uint64_t)(v5) - (uint64_t)(v4), 64);
            v8 = mk_i_udivrem(v7, UINT64_C(2), 0);
            v9 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(v8), 64);
            v10 = ((v9) < (*v0).len ? (v9) : (v9) % ((*v0).len + ((*v0).len == 0)));
            v11 = (*v0).data[v10];
            v12 = mk_i_narrow((uint64_t)(v11), 64);
            v13 = ((uint64_t)(v12) < (uint64_t)(v1));
            if (v13) {
                v14 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(UINT64_C(1)), 64);
                v4 = v14;
            }
            else {
                v5 = v9;
            }
        }
    }
    return v4;
}
static inline __attribute__((always_inline)) uint64_t mk_fn50(mk_slice_uint32_t *v0, uint32_t v1, uint64_t v2) {
    mk_slice_uint32_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v6, v13;
    MK_UNUSED_LOCAL uint64_t v3, v5, v8, v10, v11, v12, v15, v16, v17, v18, v19;
    MK_UNUSED_LOCAL uint8_t v4, v7, v9, v14;
    v3 = (*v0).len;
    v4 = ((uint64_t)(v2) >= (uint64_t)(v3));
    if (v4) {
        return v2;
    }
    v5 = ((v2) < (*v0).len ? (v2) : (v2) % ((*v0).len + ((*v0).len == 0)));
    v6 = (*v0).data[v5];
    v7 = !(((v6) == (v1)));
    if (v7) {
        return v2;
    }
    v8 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(1)), 64);
    v9 = ((uint64_t)(v8) >= (uint64_t)(v3));
    if (v9) {
        v10 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(1)), 64);
        return v10;
    }
    v11 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(1)), 64);
    v12 = ((v11) < (*v0).len ? (v11) : (v11) % ((*v0).len + ((*v0).len == 0)));
    v13 = (*v0).data[v12];
    v14 = !(((v13) == (v1)));
    if (v14) {
        v15 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(1)), 64);
        return v15;
    }
    v16 = mk_i_narrow((uint64_t)(v1), 64);
    v17 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(UINT64_C(1)), 64);
    v18 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(2)), 64);
    v19 = mk_fn49(&((*v0)), v17, v18);
    return v19;
}
static inline __attribute__((always_inline)) uint32_t mk_fn51(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, mk_slice_uint8_t *v3, uint32_t v4, uint32_t v5) {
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
    MK_UNUSED_LOCAL uint32_t v7, v9, v10, v12, v13, v34;
    MK_UNUSED_LOCAL uint64_t v14, v15, v16, v17, v18, v21, v22, v24, v26, v27, v29, v30, v35, v36;
    MK_UNUSED_LOCAL uint8_t v6, v8, v11, v19, v20, v23, v25, v28, v31, v32, v33;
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
    v17 = mk_i_narrow((uint64_t)(v14) + (uint64_t)(v16), 64);
    v18 = (*v0).len;
    v19 = ((uint64_t)(v17) > (uint64_t)(v18));
    if (v19) {
        v20 = 1;
    }
    else {
        v21 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(v16), 64);
        v22 = (*v3).len;
        v23 = ((uint64_t)(v21) > (uint64_t)(v22));
        v20 = v23;
    }
    if (v20) {
        return UINT64_C(0);
    }
    v24 = UINT64_C(0);
    {
        uint64_t shared = v24 < v16 ? v16 - v24 : 0;
        const uint64_t left = (v14 + v24);
        const uint64_t right = (v15 + v24);
        if (shared && left <= (*v0).len && shared <= (*v0).len - left && right <= (*v3).len && shared <= (*v3).len - right) {
            const int order = mk_order_bytes((*v0).data + left, (*v3).data + right, shared);
            if (order) return order < 0 ? UINT64_C(0) : UINT64_C(2);
            v24 += shared;
        }
    }
    for (;;) {
        v25 = ((uint64_t)(v24) < (uint64_t)(v16));
        if (!(v25)) break;
        v26 = mk_i_narrow((uint64_t)(v14) + (uint64_t)(v24), 64);
        v27 = ((v26) < (*v0).len ? (v26) : (v26) % ((*v0).len + ((*v0).len == 0)));
        v28 = (*v0).data[v27];
        v29 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(v24), 64);
        v30 = ((v29) < (*v3).len ? (v29) : (v29) % ((*v3).len + ((*v3).len == 0)));
        v31 = (*v3).data[v30];
        v32 = !(((v28) == (v31)));
        if (v32) {
            v33 = ((uint64_t)(v28) < (uint64_t)(v31));
            if (v33) {
                v34 = UINT64_C(0);
            }
            else {
                v34 = UINT64_C(2);
            }
            return v34;
        }
        v35 = v24;
        v36 = mk_i_narrow((uint64_t)(v35) + (uint64_t)(UINT64_C(1)), 64);
        v24 = v36;
    }
    return v10;
}
static inline __attribute__((always_inline)) uint64_t mk_fn52(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, uint32_t v2, mk_slice_uint8_t *v3, uint64_t v4, uint64_t v5) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint16_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint8_t view3 = *v3;
    v3 = &view3;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL uint16_t v15;
    MK_UNUSED_LOCAL uint32_t v7, v16, v21, v22, v23, v24, v25, v27;
    MK_UNUSED_LOCAL uint64_t v6, v8, v9, v11, v12, v13, v14, v19, v20, v29, v31;
    MK_UNUSED_LOCAL uint8_t v10, v17, v18, v28, v30;
    v6 = (*v3).len;
    v7 = mk_i_narrow((uint64_t)(v6), 32);
    v8 = v4;
    v9 = v5;
    if (v9 <= (*v1).len) {
        for (;;) {
            v10 = ((uint64_t)(v8) < (uint64_t)(v9));
            if (!(v10)) break;
            v11 = mk_i_narrow((uint64_t)(v9) - (uint64_t)(v8), 64);
            v12 = mk_i_udivrem(v11, UINT64_C(2), 0);
            v13 = mk_i_narrow((uint64_t)(v8) + (uint64_t)(v12), 64);
            v14 = v13;
            v15 = (*v1).data[v14];
            v16 = mk_i_narrow((uint64_t)(v15), 32);
            v17 = mk_fn46(&((*v0)), v16, v2);
            v18 = !(v17);
            if (v18) {
                return UINT64_C(65537);
            }
            v19 = mk_i_narrow((uint64_t)(v16), 64);
            v20 = mk_fn11(&((*v0)), v19);
            v21 = mk_i_narrow((uint64_t)(v20), 32);
            v22 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(UINT64_C(6)), 32);
            v23 = mk_i_narrow((uint64_t)(v22) + (uint64_t)(v2), 32);
            v24 = mk_i_narrow((uint64_t)(v21) - (uint64_t)(v2), 32);
            v25 = mk_i_narrow((uint64_t)(v7) - (uint64_t)(v2), 32);
            v27 = mk_fn51(&((*v0)), v23, v24, &((*v3)), v2, v25);
            v28 = ((v27) == (UINT64_C(1)));
            if (v28) {
                v29 = mk_i_narrow((uint64_t)(v16), 64);
                return v29;
            }
            v30 = ((v27) == (UINT64_C(0)));
            if (v30) {
                v31 = mk_i_narrow((uint64_t)(v13) + (uint64_t)(UINT64_C(1)), 64);
                v8 = v31;
            }
            else {
                v9 = v13;
            }
        }
    }
    else {
        for (;;) {
            v10 = ((uint64_t)(v8) < (uint64_t)(v9));
            if (!(v10)) break;
            v11 = mk_i_narrow((uint64_t)(v9) - (uint64_t)(v8), 64);
            v12 = mk_i_udivrem(v11, UINT64_C(2), 0);
            v13 = mk_i_narrow((uint64_t)(v8) + (uint64_t)(v12), 64);
            v14 = ((v13) < (*v1).len ? (v13) : (v13) % ((*v1).len + ((*v1).len == 0)));
            v15 = (*v1).data[v14];
            v16 = mk_i_narrow((uint64_t)(v15), 32);
            v17 = mk_fn46(&((*v0)), v16, v2);
            v18 = !(v17);
            if (v18) {
                return UINT64_C(65537);
            }
            v19 = mk_i_narrow((uint64_t)(v16), 64);
            v20 = mk_fn11(&((*v0)), v19);
            v21 = mk_i_narrow((uint64_t)(v20), 32);
            v22 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(UINT64_C(6)), 32);
            v23 = mk_i_narrow((uint64_t)(v22) + (uint64_t)(v2), 32);
            v24 = mk_i_narrow((uint64_t)(v21) - (uint64_t)(v2), 32);
            v25 = mk_i_narrow((uint64_t)(v7) - (uint64_t)(v2), 32);
            v27 = mk_fn51(&((*v0)), v23, v24, &((*v3)), v2, v25);
            v28 = ((v27) == (UINT64_C(1)));
            if (v28) {
                v29 = mk_i_narrow((uint64_t)(v16), 64);
                return v29;
            }
            v30 = ((v27) == (UINT64_C(0)));
            if (v30) {
                v31 = mk_i_narrow((uint64_t)(v13) + (uint64_t)(UINT64_C(1)), 64);
                v8 = v31;
            }
            else {
                v9 = v13;
            }
        }
    }
    return UINT64_C(65536);
}
static inline __attribute__((always_inline)) uint64_t mk_fn53(mk_slice_uint8_t *v0, mk_slice_uint16_t *v1, mk_slice_uint32_t *v2, uint32_t v3, mk_slice_uint8_t *v4, uint32_t v5, uint64_t v6) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint16_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint32_t view2 = *v2;
    v2 = &view2;
    mk_slice_uint8_t view4 = *v4;
    v4 = &view4;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    MK_UNUSED_LOCAL uint64_t v7, v9, v10, v12, v13, v15, v16, v17;
    MK_UNUSED_LOCAL uint8_t v11, v14;
    v7 = (*v1).len;
    v9 = mk_fn50(&((*v2)), v5, v6);
    v10 = mk_i_narrow((uint64_t)(UINT64_C(8)) * (uint64_t)(v6), 64);
    v11 = ((uint64_t)(v10) > (uint64_t)(v7));
    if (v11) {
        return UINT64_C(65537);
    }
    v12 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(UINT64_C(1)), 64);
    v13 = mk_i_narrow((uint64_t)(UINT64_C(8)) * (uint64_t)(v12), 64);
    v14 = ((uint64_t)(v13) < (uint64_t)(v7));
    if (v14) {
        v15 = v13;
    }
    else {
        v15 = v7;
    }
    v16 = v15;
    v17 = mk_fn52(&((*v0)), &((*v1)), v3, &((*v4)), v10, v16);
    return v17;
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
    (void)&mk_fn48;
    (void)&mk_fn49;
    (void)&mk_fn50;
    (void)&mk_fn51;
    (void)&mk_fn52;
    (void)&mk_fn53;
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6blocks_index(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1, const mk_slice_uint8_t *v2, mk_slice_uint16_t *v3) {
    return mk_fn6((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1, (mk_slice_uint8_t *)v2, v3);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6blocks_encode(const mk_slice_uint8_t *v0, mk_slice_uint8_t *v1) {
    return mk_fn7((mk_slice_uint8_t *)v0, v1);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6blocks_decode(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1, const mk_slice_uint8_t *v2, mk_slice_uint8_t *v3, mk_slice_uint16_t *v4) {
    return mk_fn8((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1, (mk_slice_uint8_t *)v2, v3, v4);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6blocks_heads(const mk_slice_uint8_t *v0, const mk_slice_uint16_t *v1, mk_slice_uint32_t *v2) {
    return mk_fn9((mk_slice_uint8_t *)v0, (mk_slice_uint16_t *)v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6blocks_find(const mk_slice_uint8_t *v0, const mk_slice_uint16_t *v1, const mk_slice_uint32_t *v2, uint64_t v3, const mk_slice_uint8_t *v4) {
    return mk_fn10((mk_slice_uint8_t *)v0, (mk_slice_uint16_t *)v1, (mk_slice_uint32_t *)v2, v3, (mk_slice_uint8_t *)v4);
}
