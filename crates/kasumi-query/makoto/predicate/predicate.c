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
typedef struct { uint64_t *data; uint64_t len; } mk_slice_uint64_t;
_Static_assert(offsetof(mk_slice_uint64_t, data) == 0 && offsetof(mk_slice_uint64_t, len) == 8 && sizeof(mk_slice_uint64_t) == 16, "mk_slice_uint64_t layout");

static mk_unit mk_fn5(void);
static uint64_t mk_fn6(mk_slice_uint8_t *v0);
static uint64_t mk_fn7(mk_slice_uint64_t *v0, uint64_t v1, mk_slice_uint8_t *v2, mk_slice_uint8_t *v3, uint32_t v4, uint64_t v5);
static uint64_t mk_fn8(mk_slice_uint64_t *v0, uint64_t v1, uint64_t v2, uint8_t v3);
static uint64_t mk_fn9(uint64_t v0, uint64_t v1, uint8_t v2);
static inline __attribute__((always_inline)) uint8_t mk_fn10(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint64_t v3);
static inline __attribute__((always_inline)) uint32_t mk_fn11(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint64_t v3);
static inline __attribute__((always_inline)) uint32_t mk_fn12(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2);
static uint8_t mk_fn13(mk_slice_uint64_t *v0, uint64_t v1, uint64_t v2, uint64_t v3);
static uint8_t mk_fn14(mk_slice_uint8_t *v0, mk_slice_uint64_t *v1, mk_slice_uint8_t *v2, uint64_t v3, uint64_t v4);
static inline __attribute__((always_inline)) uint8_t mk_fn15(mk_slice_uint64_t *v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2, uint32_t v3, uint64_t v4, uint64_t v5);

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
static uint64_t mk_fn6(mk_slice_uint8_t *v0) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    MK_UNUSED_LOCAL uint64_t v1, v4, v6, v9, v10, v11, v12, v13, v14, v16, v21, v23, v24, v25, v31, v33;
    MK_UNUSED_LOCAL uint64_t v34, v40;
    MK_UNUSED_LOCAL uint8_t v2, v3, v5, v7, v8, v15, v17, v18, v19, v20, v22, v26, v27, v28, v29, v30;
    MK_UNUSED_LOCAL uint8_t v32, v35, v36, v37, v38, v39;
    v1 = (*v0).len;
    v2 = ((v1) == (UINT64_C(0)));
    if (v2) {
        v3 = 1;
    }
    else {
        v4 = (*v0).len;
        v5 = ((uint64_t)(v4) > (uint64_t)(UINT64_C(19)));
        v3 = v5;
    }
    if (v3) {
        return UINT64_C(0);
    }
    v6 = ((UINT64_C(0)) < (*v0).len ? (UINT64_C(0)) : (UINT64_C(0)) % ((*v0).len + ((*v0).len == 0)));
    v7 = (*v0).data[v6];
    v8 = ((v7) == (UINT64_C(45)));
    if (v8) {
        v9 = UINT64_C(1);
    }
    else {
        v9 = UINT64_C(0);
    }
    v10 = v9;
    v11 = UINT64_C(0);
    v12 = UINT64_C(0);
    v13 = UINT64_C(0);
    for (;;) {
        v14 = (*v0).len;
        v15 = ((uint64_t)(v10) < (uint64_t)(v14));
        if (!(v15)) break;
        v16 = ((v10) < (*v0).len ? (v10) : (v10) % ((*v0).len + ((*v0).len == 0)));
        v17 = (*v0).data[v16];
        v18 = ((uint64_t)(v17) >= (uint64_t)(UINT64_C(48)));
        if (v18) {
            v20 = ((uint64_t)(v17) <= (uint64_t)(UINT64_C(57)));
            v19 = v20;
        }
        else {
            v19 = 0;
        }
        if (v19) {
            v21 = mk_i_narrow((uint64_t)(v11) * (uint64_t)(UINT64_C(10)), 64);
            v22 = mk_i_narrow((uint64_t)(v17) - (uint64_t)(UINT64_C(48)), 8);
            v23 = mk_i_narrow((uint64_t)(v22), 64);
            v24 = mk_i_narrow((uint64_t)(v21) + (uint64_t)(v23), 64);
            v11 = v24;
            v25 = mk_i_narrow((uint64_t)(v12) + (uint64_t)(UINT64_C(1)), 64);
            v12 = v25;
        }
        else {
            v26 = ((v17) == (UINT64_C(46)));
            if (v26) {
                v28 = ((v13) == (UINT64_C(0)));
                v27 = v28;
            }
            else {
                v27 = 0;
            }
            if (v27) {
                v30 = ((uint64_t)(v12) > (uint64_t)(UINT64_C(0)));
                v29 = v30;
            }
            else {
                v29 = 0;
            }
            if (v29) {
                v13 = v12;
            }
            else {
                return UINT64_C(0);
            }
        }
        v31 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(UINT64_C(1)), 64);
        v10 = v31;
    }
    v32 = ((v13) == (UINT64_C(0)));
    if (v32) {
        v33 = UINT64_C(0);
    }
    else {
        v33 = mk_i_narrow((uint64_t)(v12) - (uint64_t)(v13), 64);
    }
    v34 = v33;
    v35 = ((v13) == (v12));
    if (v35) {
        v36 = 1;
    }
    else {
        v37 = ((uint64_t)(v34) > (uint64_t)(UINT64_C(16)));
        v36 = v37;
    }
    if (v36) {
        v38 = 1;
    }
    else {
        v39 = ((uint64_t)(v11) >= (uint64_t)(UINT64_C(100000000000000000)));
        v38 = v39;
    }
    if (v38) {
        return UINT64_C(0);
    }
    v40 = mk_fn9(v11, v34, v8);
    return v40;
}
static uint64_t mk_fn7(mk_slice_uint64_t *v0, uint64_t v1, mk_slice_uint8_t *v2, mk_slice_uint8_t *v3, uint32_t v4, uint64_t v5) {
    mk_slice_uint64_t view0 = *v0;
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
    MK_UNUSED_LOCAL uint32_t v21;
    MK_UNUSED_LOCAL uint64_t v10, v11, v12, v14, v16, v22, v23, v24, v28;
    MK_UNUSED_LOCAL uint8_t v6, v7, v8, v9, v13, v15, v17, v18, v19, v20, v26, v27;
    v6 = ((uint64_t)(v5) >= (uint64_t)(v1));
    if (v6) {
        v7 = 1;
    }
    else {
        v8 = ((uint64_t)(v1) > (uint64_t)(UINT64_C(65536)));
        v7 = v8;
    }
    if (v7) {
        v9 = 1;
    }
    else {
        v10 = (*v0).len;
        v11 = mk_i_narrow((uint64_t)(v10), 64);
        v12 = mk_i_udivrem(v11, UINT64_C(7), 0);
        v13 = ((uint64_t)(v1) > (uint64_t)(v12));
        v9 = v13;
    }
    if (v9) {
        return UINT64_C(0);
    }
    v14 = UINT64_C(3);
    v15 = ((v4) == (UINT64_C(4)));
    if (v15) {
        v16 = mk_fn6(&((*v3)));
        v14 = v16;
        v17 = ((v14) == (UINT64_C(0)));
        if (v17) {
            return UINT64_C(0);
        }
    }
    else {
        v18 = ((uint64_t)(v4) >= (uint64_t)(UINT64_C(1)));
        if (v18) {
            v20 = ((uint64_t)(v4) <= (uint64_t)(UINT64_C(3)));
            v19 = v20;
        }
        else {
            v19 = 0;
        }
        if (v19) {
            v21 = mk_i_narrow((uint64_t)(v4) - (uint64_t)(UINT64_C(1)), 32);
            v22 = mk_i_narrow((uint64_t)(v21), 64);
            v14 = v22;
        }
    }
    v23 = mk_i_narrow((uint64_t)(v5), 64);
    v24 = mk_i_narrow((uint64_t)(UINT64_C(7)) * (uint64_t)(v23), 64);
    v26 = mk_fn15(&((*v0)), &((*v2)), &((*v3)), v4, v14, v24);
    if (v26) {
        v27 = UINT64_C(1);
    }
    else {
        v27 = UINT64_C(0);
    }
    v28 = mk_fn8(&((*v0)), v1, v5, v27);
    return v28;
}
static uint64_t mk_fn8(mk_slice_uint64_t *v0, uint64_t v1, uint64_t v2, uint8_t v3) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v8, v9, v10, v12, v13, v15, v16, v17, v18, v19, v20, v21, v24, v26, v27, v28;
    MK_UNUSED_LOCAL uint8_t v4, v5, v6, v7, v11, v14, v22, v23, v25;
    v4 = ((uint64_t)(v2) >= (uint64_t)(v1));
    if (v4) {
        v5 = 1;
    }
    else {
        v6 = ((uint64_t)(v1) > (uint64_t)(UINT64_C(65536)));
        v5 = v6;
    }
    if (v5) {
        v7 = 1;
    }
    else {
        v8 = (*v0).len;
        v9 = mk_i_narrow((uint64_t)(v8), 64);
        v10 = mk_i_udivrem(v9, UINT64_C(7), 0);
        v11 = ((uint64_t)(v1) > (uint64_t)(v10));
        v7 = v11;
    }
    if (v7) {
        return UINT64_C(0);
    }
    v12 = mk_i_narrow((uint64_t)(v2), 64);
    v13 = mk_i_narrow((uint64_t)(UINT64_C(7)) * (uint64_t)(v12), 64);
    v14 = !(((v3) == (UINT64_C(0))));
    if (v14) {
        v16 = mk_i_narrow((uint64_t)(v13) + (uint64_t)(UINT64_C(5)), 64);
        v17 = ((v16) < (*v0).len ? (v16) : (v16) % ((*v0).len + ((*v0).len == 0)));
        v15 = (*v0).data[v17];
    }
    else {
        v18 = mk_i_narrow((uint64_t)(v13) + (uint64_t)(UINT64_C(6)), 64);
        v19 = ((v18) < (*v0).len ? (v18) : (v18) % ((*v0).len + ((*v0).len == 0)));
        v15 = (*v0).data[v19];
    }
    v20 = v15;
    v21 = mk_i_udivrem(v20, UINT64_C(65536), 0);
    v22 = ((uint64_t)(v21) <= (uint64_t)(v2));
    if (v22) {
        v23 = 1;
    }
    else {
        v24 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
        v25 = ((uint64_t)(v21) > (uint64_t)(v24));
        v23 = v25;
    }
    if (v23) {
        return UINT64_C(0);
    }
    v26 = mk_i_narrow((uint64_t)(v21) * (uint64_t)(UINT64_C(4294967296)), 64);
    v27 = mk_i_udivrem(v20, UINT64_C(65536), 1);
    v28 = mk_i_narrow((uint64_t)(v26) + (uint64_t)(v27), 64);
    return v28;
}
static uint64_t mk_fn9(uint64_t v0, uint64_t v1, uint8_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v4, v5, v7, v8, v10, v11, v13, v14, v16, v17, v19, v20, v21, v22, v23, v24;
    MK_UNUSED_LOCAL uint8_t v3, v6, v9, v12, v15, v18;
    v3 = ((v0) == (UINT64_C(0)));
    if (v3) {
        return UINT64_C(9223372036854775808);
    }
    v4 = v0;
    v5 = v1;
    v6 = ((uint64_t)(v4) < (uint64_t)(UINT64_C(1000000000)));
    if (v6) {
        v7 = mk_i_narrow((uint64_t)(v4) * (uint64_t)(UINT64_C(100000000)), 64);
        v4 = v7;
        v8 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(8)), 64);
        v5 = v8;
    }
    v9 = ((uint64_t)(v4) < (uint64_t)(UINT64_C(10000000000000)));
    if (v9) {
        v10 = mk_i_narrow((uint64_t)(v4) * (uint64_t)(UINT64_C(10000)), 64);
        v4 = v10;
        v11 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(4)), 64);
        v5 = v11;
    }
    v12 = ((uint64_t)(v4) < (uint64_t)(UINT64_C(1000000000000000)));
    if (v12) {
        v13 = mk_i_narrow((uint64_t)(v4) * (uint64_t)(UINT64_C(100)), 64);
        v4 = v13;
        v14 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(2)), 64);
        v5 = v14;
    }
    v15 = ((uint64_t)(v4) < (uint64_t)(UINT64_C(10000000000000000)));
    if (v15) {
        v16 = mk_i_narrow((uint64_t)(v4) * (uint64_t)(UINT64_C(10)), 64);
        v4 = v16;
        v17 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(1)), 64);
        v5 = v17;
    }
    v18 = ((uint64_t)(v4) < (uint64_t)(UINT64_C(10000000000000000)));
    if (v18) {
        v19 = mk_i_narrow((uint64_t)(v4) * (uint64_t)(UINT64_C(10)), 64);
        v4 = v19;
        v20 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(1)), 64);
        v5 = v20;
    }
    v21 = mk_i_narrow((uint64_t)(UINT64_C(32)) - (uint64_t)(v5), 64);
    v22 = mk_i_narrow((uint64_t)(v21) * (uint64_t)(UINT64_C(144115188075855872)), 64);
    v23 = mk_i_narrow((uint64_t)(v22) + (uint64_t)(v4), 64);
    if (v2) {
        v24 = mk_i_narrow((uint64_t)(UINT64_C(9223372036854775808)) - (uint64_t)(v23), 64);
    }
    else {
        v24 = mk_i_narrow((uint64_t)(UINT64_C(9223372036854775808)) + (uint64_t)(v23), 64);
    }
    return v24;
}
static inline __attribute__((always_inline)) uint8_t mk_fn10(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint64_t v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v4, v5, v7, v8, v10, v12, v13, v16;
    MK_UNUSED_LOCAL uint8_t v6, v9, v11, v14, v15;
    v4 = (*v0).len;
    v5 = mk_i_narrow((uint64_t)(v3) - (uint64_t)(v2), 64);
    v6 = !(((v4) == (v5)));
    if (v6) {
        return 0;
    }
    v7 = UINT64_C(0);
    {
        uint64_t shared = v7 < (*v0).len ? (*v0).len - v7 : 0;
        const uint64_t left = v7;
        const uint64_t right = (v2 + v7);
        if (shared && right <= (*v1).len && shared <= (*v1).len - right) {
            if (!mk_same_bytes((*v0).data + left, (*v1).data + right, shared)) return 0;
            v7 += shared;
        }
    }
    for (;;) {
        v8 = (*v0).len;
        v9 = ((uint64_t)(v7) < (uint64_t)(v8));
        if (!(v9)) break;
        v10 = ((v7) < (*v0).len ? (v7) : (v7) % ((*v0).len + ((*v0).len == 0)));
        v11 = (*v0).data[v10];
        v12 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(v7), 64);
        v13 = ((v12) < (*v1).len ? (v12) : (v12) % ((*v1).len + ((*v1).len == 0)));
        v14 = (*v1).data[v13];
        v15 = !(((v11) == (v14)));
        if (v15) {
            return 0;
        }
        v16 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(UINT64_C(1)), 64);
        v7 = v16;
    }
    return 1;
}
static inline __attribute__((always_inline)) uint32_t mk_fn11(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2, uint64_t v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint32_t v7, v10, v11, v25;
    MK_UNUSED_LOCAL uint64_t v4, v5, v8, v12, v14, v15, v16, v18, v20, v21, v26;
    MK_UNUSED_LOCAL uint8_t v6, v9, v13, v17, v19, v22, v23, v24;
    v4 = mk_i_narrow((uint64_t)(v3) - (uint64_t)(v2), 64);
    v5 = (*v0).len;
    v6 = ((uint64_t)(v5) < (uint64_t)(v4));
    if (v6) {
        v7 = UINT64_C(0);
    }
    else {
        v8 = (*v0).len;
        v9 = ((v8) == (v4));
        if (v9) {
            v10 = UINT64_C(1);
        }
        else {
            v10 = UINT64_C(2);
        }
        v7 = v10;
    }
    v11 = v7;
    v12 = (*v0).len;
    v13 = ((uint64_t)(v12) < (uint64_t)(v4));
    if (v13) {
        v14 = (*v0).len;
    }
    else {
        v14 = v4;
    }
    v15 = v14;
    v16 = UINT64_C(0);
    {
        uint64_t shared = v16 < v15 ? v15 - v16 : 0;
        const uint64_t left = v16;
        const uint64_t right = (v2 + v16);
        if (shared && left <= (*v0).len && shared <= (*v0).len - left && right <= (*v1).len && shared <= (*v1).len - right) {
            const int order = mk_order_bytes((*v0).data + left, (*v1).data + right, shared);
            if (order) return order < 0 ? UINT64_C(0) : UINT64_C(2);
            v16 += shared;
        }
    }
    for (;;) {
        v17 = ((uint64_t)(v16) < (uint64_t)(v15));
        if (!(v17)) break;
        v18 = ((v16) < (*v0).len ? (v16) : (v16) % ((*v0).len + ((*v0).len == 0)));
        v19 = (*v0).data[v18];
        v20 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(v16), 64);
        v21 = ((v20) < (*v1).len ? (v20) : (v20) % ((*v1).len + ((*v1).len == 0)));
        v22 = (*v1).data[v21];
        v23 = !(((v19) == (v22)));
        if (v23) {
            v24 = ((uint64_t)(v19) < (uint64_t)(v22));
            if (v24) {
                v25 = UINT64_C(0);
            }
            else {
                v25 = UINT64_C(2);
            }
            return v25;
        }
        v26 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(UINT64_C(1)), 64);
        v16 = v26;
    }
    return v11;
}
static inline __attribute__((always_inline)) uint32_t mk_fn12(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint64_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v11;
    MK_UNUSED_LOCAL uint64_t v3, v4, v5, v6, v9;
    MK_UNUSED_LOCAL uint8_t v7, v8, v10;
    v3 = mk_i_udivrem(v2, UINT64_C(4294967296), 0);
    v4 = mk_i_narrow((uint64_t)(v3), 64);
    v5 = mk_i_udivrem(v2, UINT64_C(4294967296), 1);
    v6 = mk_i_narrow((uint64_t)(v5), 64);
    v7 = ((uint64_t)(v4) > (uint64_t)(v6));
    if (v7) {
        v8 = 1;
    }
    else {
        v9 = (*v1).len;
        v10 = ((uint64_t)(v6) > (uint64_t)(v9));
        v8 = v10;
    }
    if (v8) {
        return UINT64_C(3);
    }
    v11 = mk_fn11(&((*v0)), &((*v1)), v4, v6);
    return v11;
}
static uint8_t mk_fn13(mk_slice_uint64_t *v0, uint64_t v1, uint64_t v2, uint64_t v3) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v6, v7, v9, v10, v12, v13, v14, v15, v16, v18, v19, v22, v23;
    MK_UNUSED_LOCAL uint8_t v4, v5, v8, v11, v17, v20, v21, v24;
    v4 = ((uint64_t)(v1) >= (uint64_t)(v2));
    if (v4) {
        v5 = 1;
    }
    else {
        v6 = (*v0).len;
        v7 = mk_i_narrow((uint64_t)(v6), 64);
        v8 = ((uint64_t)(v2) > (uint64_t)(v7));
        v5 = v8;
    }
    if (v5) {
        return 0;
    }
    v9 = mk_i_narrow((uint64_t)(v1), 64);
    v10 = mk_i_narrow((uint64_t)(v2), 64);
    if (v10 <= (*v0).len) {
        for (;;) {
            v11 = ((uint64_t)(v9) < (uint64_t)(v10));
            if (!(v11)) break;
            v12 = mk_i_narrow((uint64_t)(v10) - (uint64_t)(v9), 64);
            v13 = mk_i_udivrem(v12, UINT64_C(2), 0);
            v14 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(v13), 64);
            v15 = v14;
            v16 = (*v0).data[v15];
            v17 = ((uint64_t)(v16) < (uint64_t)(v3));
            if (v17) {
                v18 = mk_i_narrow((uint64_t)(v14) + (uint64_t)(UINT64_C(1)), 64);
                v9 = v18;
            }
            else {
                v10 = v14;
            }
        }
    }
    else {
        for (;;) {
            v11 = ((uint64_t)(v9) < (uint64_t)(v10));
            if (!(v11)) break;
            v12 = mk_i_narrow((uint64_t)(v10) - (uint64_t)(v9), 64);
            v13 = mk_i_udivrem(v12, UINT64_C(2), 0);
            v14 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(v13), 64);
            v15 = ((v14) < (*v0).len ? (v14) : (v14) % ((*v0).len + ((*v0).len == 0)));
            v16 = (*v0).data[v15];
            v17 = ((uint64_t)(v16) < (uint64_t)(v3));
            if (v17) {
                v18 = mk_i_narrow((uint64_t)(v14) + (uint64_t)(UINT64_C(1)), 64);
                v9 = v18;
            }
            else {
                v10 = v14;
            }
        }
    }
    v19 = mk_i_narrow((uint64_t)(v2), 64);
    v20 = ((uint64_t)(v9) < (uint64_t)(v19));
    if (v20) {
        v22 = ((v9) < (*v0).len ? (v9) : (v9) % ((*v0).len + ((*v0).len == 0)));
        v23 = (*v0).data[v22];
        v24 = ((v23) == (v3));
        v21 = v24;
    }
    else {
        v21 = 0;
    }
    return v21;
}
static uint8_t mk_fn14(mk_slice_uint8_t *v0, mk_slice_uint64_t *v1, mk_slice_uint8_t *v2, uint64_t v3, uint64_t v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint64_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint32_t v19;
    MK_UNUSED_LOCAL uint64_t v7, v8, v10, v11, v13, v14, v15, v16, v17, v22;
    MK_UNUSED_LOCAL uint8_t v5, v6, v9, v12, v20, v21;
    v5 = ((uint64_t)(v3) >= (uint64_t)(v4));
    if (v5) {
        v6 = 1;
    }
    else {
        v7 = (*v1).len;
        v8 = mk_i_narrow((uint64_t)(v7), 64);
        v9 = ((uint64_t)(v4) > (uint64_t)(v8));
        v6 = v9;
    }
    if (v6) {
        return 0;
    }
    v10 = mk_i_narrow((uint64_t)(v3), 64);
    v11 = mk_i_narrow((uint64_t)(v4), 64);
    if (v11 <= (*v1).len) {
        for (;;) {
            v12 = ((uint64_t)(v10) < (uint64_t)(v11));
            if (!(v12)) break;
            v13 = mk_i_narrow((uint64_t)(v11) - (uint64_t)(v10), 64);
            v14 = mk_i_udivrem(v13, UINT64_C(2), 0);
            v15 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(v14), 64);
            v16 = v15;
            v17 = (*v1).data[v16];
            v19 = mk_fn12(&((*v0)), &((*v2)), v17);
            v20 = ((v19) == (UINT64_C(1)));
            if (v20) {
                return 1;
            }
            v21 = ((v19) == (UINT64_C(0)));
            if (v21) {
                v11 = v15;
            }
            else {
                v22 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(UINT64_C(1)), 64);
                v10 = v22;
            }
        }
    }
    else {
        for (;;) {
            v12 = ((uint64_t)(v10) < (uint64_t)(v11));
            if (!(v12)) break;
            v13 = mk_i_narrow((uint64_t)(v11) - (uint64_t)(v10), 64);
            v14 = mk_i_udivrem(v13, UINT64_C(2), 0);
            v15 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(v14), 64);
            v16 = ((v15) < (*v1).len ? (v15) : (v15) % ((*v1).len + ((*v1).len == 0)));
            v17 = (*v1).data[v16];
            v19 = mk_fn12(&((*v0)), &((*v2)), v17);
            v20 = ((v19) == (UINT64_C(1)));
            if (v20) {
                return 1;
            }
            v21 = ((v19) == (UINT64_C(0)));
            if (v21) {
                v11 = v15;
            }
            else {
                v22 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(UINT64_C(1)), 64);
                v10 = v22;
            }
        }
    }
    return 0;
}
static inline __attribute__((always_inline)) uint8_t mk_fn15(mk_slice_uint64_t *v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2, uint32_t v3, uint64_t v4, uint64_t v5) {
    mk_slice_uint64_t view0 = *v0;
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
    MK_UNUSED_LOCAL uint32_t v48, v57;
    MK_UNUSED_LOCAL uint64_t v6, v7, v8, v9, v10, v11, v12, v13, v26, v27, v28, v29, v30, v31, v33, v34;
    MK_UNUSED_LOCAL uint64_t v35, v36, v39;
    MK_UNUSED_LOCAL uint8_t v14, v15, v16, v17, v18, v19, v20, v21, v22, v23, v24, v32, v37, v38, v40, v41;
    MK_UNUSED_LOCAL uint8_t v43, v44, v45, v46, v49, v50, v51, v52, v53, v54, v55, v58, v59, v60, v61, v62;
    MK_UNUSED_LOCAL uint8_t v63;
    v6 = ((v5) < (*v0).len ? (v5) : (v5) % ((*v0).len + ((*v0).len == 0)));
    v7 = (*v0).data[v6];
    v8 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(1)), 64);
    v9 = ((v8) < (*v0).len ? (v8) : (v8) % ((*v0).len + ((*v0).len == 0)));
    v10 = (*v0).data[v9];
    v11 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(2)), 64);
    v12 = ((v11) < (*v0).len ? (v11) : (v11) % ((*v0).len + ((*v0).len == 0)));
    v13 = (*v0).data[v12];
    v14 = ((v7) == (UINT64_C(1)));
    if (v14) {
        v15 = ((uint64_t)(v10) <= (uint64_t)(v4));
        if (v15) {
            v17 = ((uint64_t)(v4) <= (uint64_t)(v13));
            v16 = v17;
        }
        else {
            v16 = 0;
        }
        return v16;
    }
    v18 = ((v7) == (UINT64_C(0)));
    if (v18) {
        v19 = !(((v3) == (UINT64_C(0))));
        v20 = !(((v10) == (UINT64_C(0))));
        v21 = ((v19) == (v20));
        return v21;
    }
    v22 = !(((v3) == (UINT64_C(5))));
    if (v22) {
        v23 = ((v7) == (UINT64_C(4)));
        if (v23) {
            v24 = mk_fn13(&((*v0)), v10, v13, v4);
        }
        else {
            v24 = 0;
        }
        return v24;
    }
    v26 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(3)), 64);
    v27 = ((v26) < (*v0).len ? (v26) : (v26) % ((*v0).len + ((*v0).len == 0)));
    v28 = (*v0).data[v27];
    v29 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(4)), 64);
    v30 = ((v29) < (*v0).len ? (v29) : (v29) % ((*v0).len + ((*v0).len == 0)));
    v31 = (*v0).data[v30];
    v32 = ((v7) == (UINT64_C(2)));
    if (v32) {
        v33 = mk_i_udivrem(v28, UINT64_C(4294967296), 0);
        v34 = mk_i_narrow((uint64_t)(v33), 64);
        v35 = mk_i_udivrem(v28, UINT64_C(4294967296), 1);
        v36 = mk_i_narrow((uint64_t)(v35), 64);
        v37 = ((uint64_t)(v34) <= (uint64_t)(v36));
        if (v37) {
            v39 = (*v1).len;
            v40 = ((uint64_t)(v36) <= (uint64_t)(v39));
            v38 = v40;
        }
        else {
            v38 = 0;
        }
        if (v38) {
            v41 = mk_fn10(&((*v2)), &((*v1)), v34, v36);
        }
        else {
            v41 = 0;
        }
        return v41;
    }
    v43 = ((v7) == (UINT64_C(4)));
    if (v43) {
        v44 = mk_fn14(&((*v2)), &((*v0)), &((*v1)), v28, v31);
        return v44;
    }
    v45 = !(((v7) == (UINT64_C(3))));
    if (v45) {
        return 0;
    }
    v46 = !(((v10) == (UINT64_C(0))));
    if (v46) {
        v48 = mk_fn12(&((*v2)), &((*v1)), v28);
        v49 = !(((v48) == (UINT64_C(2))));
        if (v49) {
            v51 = ((v48) == (UINT64_C(1)));
            if (v51) {
                v53 = ((v10) == (UINT64_C(1)));
                v52 = v53;
            }
            else {
                v52 = 0;
            }
            v54 = !(v52);
            v50 = v54;
        }
        else {
            v50 = 0;
        }
        if (v50) {
            return 0;
        }
    }
    v55 = !(((v13) == (UINT64_C(0))));
    if (v55) {
        v57 = mk_fn12(&((*v2)), &((*v1)), v31);
        v58 = !(((v57) == (UINT64_C(0))));
        if (v58) {
            v60 = ((v57) == (UINT64_C(1)));
            if (v60) {
                v62 = ((v13) == (UINT64_C(1)));
                v61 = v62;
            }
            else {
                v61 = 0;
            }
            v63 = !(v61);
            v59 = v63;
        }
        else {
            v59 = 0;
        }
        if (v59) {
            return 0;
        }
    }
    return 1;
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
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_9predicate_number(const mk_slice_uint8_t *v0) {
    return mk_fn6((mk_slice_uint8_t *)v0);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_9predicate_step(const mk_slice_uint64_t *v0, uint64_t v1, const mk_slice_uint8_t *v2, const mk_slice_uint8_t *v3, uint32_t v4, uint64_t v5) {
    return mk_fn7((mk_slice_uint64_t *)v0, v1, (mk_slice_uint8_t *)v2, (mk_slice_uint8_t *)v3, v4, v5);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_9predicate_decide(const mk_slice_uint64_t *v0, uint64_t v1, uint64_t v2, uint8_t v3) {
    return mk_fn8((mk_slice_uint64_t *)v0, v1, v2, v3);
}
