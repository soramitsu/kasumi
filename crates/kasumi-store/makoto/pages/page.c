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
typedef struct { uint32_t *data; uint64_t len; } mk_slice_uint32_t;
_Static_assert(offsetof(mk_slice_uint32_t, data) == 0 && offsetof(mk_slice_uint32_t, len) == 8 && sizeof(mk_slice_uint32_t) == 16, "mk_slice_uint32_t layout");

static mk_unit mk_fn5(void);
static uint32_t mk_fn6(mk_slice_uint8_t *v0, mk_a16_uint8_t *v1, uint8_t v2);
static uint32_t mk_fn7(mk_slice_uint8_t *v0, uint8_t v1, uint64_t v2, uint64_t v3, mk_slice_uint32_t *v4);
static inline __attribute__((always_inline)) uint64_t mk_fn8(mk_slice_uint8_t *v0, uint64_t v1);
static inline __attribute__((always_inline)) uint64_t mk_fn9(mk_slice_uint8_t *v0, uint64_t v1);
static inline __attribute__((always_inline)) uint64_t mk_fn10(mk_slice_uint8_t *v0, uint64_t v1);
static inline __attribute__((always_inline)) uint8_t mk_fn11(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3, uint32_t v4);
static inline __attribute__((always_inline)) uint32_t mk_fn12(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3);
static inline __attribute__((always_inline)) mk_unit mk_fn13(mk_slice_uint8_t *v0, uint8_t v1, mk_slice_uint32_t *v2, uint64_t v3, uint32_t v4, uint32_t v5, uint32_t v6, uint32_t v7);
static uint32_t mk_fn14(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2, mk_slice_uint32_t *v3);
static uint32_t mk_fn15(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2, mk_slice_uint32_t *v3);
static inline __attribute__((always_inline)) uint32_t mk_fn16(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2, uint64_t v3);
static inline __attribute__((always_inline)) uint8_t mk_fn17(mk_slice_uint8_t *v0, mk_a16_uint8_t *v1);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint32_t mk_fn6(mk_slice_uint8_t *v0, mk_a16_uint8_t *v1, uint8_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v36;
    MK_UNUSED_LOCAL uint64_t v3, v6, v10, v14, v18, v25, v32;
    MK_UNUSED_LOCAL uint8_t v4, v5, v7, v8, v9, v11, v12, v13, v15, v16, v17, v19, v20, v21, v22, v23;
    MK_UNUSED_LOCAL uint8_t v24, v26, v27, v28, v29, v30, v33, v34, v35;
    v3 = (*v0).len;
    v4 = ((uint64_t)(v3) > (uint64_t)(UINT64_C(32768)));
    if (v4) {
        return UINT64_C(200);
    }
    v5 = ((uint64_t)(v3) < (uint64_t)(UINT64_C(4)));
    if (v5) {
        return UINT64_C(201);
    }
    v6 = ((UINT64_C(0)) < (*v0).len ? (UINT64_C(0)) : (UINT64_C(0)) % ((*v0).len + ((*v0).len == 0)));
    v7 = (*v0).data[v6];
    v8 = !(((v7) == (UINT64_C(75))));
    if (v8) {
        v9 = 1;
    }
    else {
        v10 = ((UINT64_C(1)) < (*v0).len ? (UINT64_C(1)) : (UINT64_C(1)) % ((*v0).len + ((*v0).len == 0)));
        v11 = (*v0).data[v10];
        v12 = !(((v11) == (UINT64_C(79))));
        v9 = v12;
    }
    if (v9) {
        v13 = 1;
    }
    else {
        v14 = ((UINT64_C(2)) < (*v0).len ? (UINT64_C(2)) : (UINT64_C(2)) % ((*v0).len + ((*v0).len == 0)));
        v15 = (*v0).data[v14];
        v16 = !(((v15) == (UINT64_C(80))));
        v13 = v16;
    }
    if (v13) {
        v17 = 1;
    }
    else {
        v18 = ((UINT64_C(3)) < (*v0).len ? (UINT64_C(3)) : (UINT64_C(3)) % ((*v0).len + ((*v0).len == 0)));
        v19 = (*v0).data[v18];
        v20 = !(((v19) == (UINT64_C(49))));
        v17 = v20;
    }
    if (v17) {
        return UINT64_C(202);
    }
    v21 = ((uint64_t)(v3) < (uint64_t)(UINT64_C(20)));
    if (v21) {
        return UINT64_C(201);
    }
    v22 = mk_fn17(&((*v0)), &((*v1)));
    v23 = !(v22);
    if (v23) {
        return UINT64_C(203);
    }
    v24 = ((uint64_t)(v3) < (uint64_t)(UINT64_C(21)));
    if (v24) {
        return UINT64_C(201);
    }
    v25 = ((UINT64_C(20)) < (*v0).len ? (UINT64_C(20)) : (UINT64_C(20)) % ((*v0).len + ((*v0).len == 0)));
    v26 = (*v0).data[v25];
    v27 = !(((v26) == (v2)));
    if (v27) {
        v28 = 1;
    }
    else {
        v29 = ((uint64_t)(v2) >= (uint64_t)(UINT64_C(16)));
        v28 = v29;
    }
    if (v28) {
        return UINT64_C(204);
    }
    v30 = ((uint64_t)(v3) < (uint64_t)(UINT64_C(23)));
    if (v30) {
        return UINT64_C(201);
    }
    v32 = mk_fn8(&((*v0)), UINT64_C(21));
    v33 = ((v32) == (UINT64_C(0)));
    if (v33) {
        v34 = 1;
    }
    else {
        v35 = ((uint64_t)(v32) > (uint64_t)(UINT64_C(128)));
        v34 = v35;
    }
    if (v34) {
        return UINT64_C(205);
    }
    v36 = mk_i_narrow((uint64_t)(v32), 32);
    return v36;
}
static uint32_t mk_fn7(mk_slice_uint8_t *v0, uint8_t v1, uint64_t v2, uint64_t v3, mk_slice_uint32_t *v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint32_t view4 = *v4;
    v4 = &view4;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint32_t v6;
    (void)&v6;
    v5 = ((v1) == (UINT64_C(0)));
    if (v5) {
        v6 = mk_fn14(&((*v0)), v2, v3, &((*v4)));
    }
    else {
        v6 = mk_fn15(&((*v0)), v2, v3, &((*v4)));
    }
    return v6;
}
static inline __attribute__((always_inline)) uint64_t mk_fn8(mk_slice_uint8_t *v0, uint64_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v4, v5, v6, v7, v9, v10;
    MK_UNUSED_LOCAL uint8_t v3, v8;
    v2 = ((v1) < (*v0).len ? (v1) : (v1) % ((*v0).len + ((*v0).len == 0)));
    v3 = (*v0).data[v2];
    v4 = mk_i_narrow((uint64_t)(v3), 64);
    v5 = mk_i_narrow((uint64_t)(v4) << ((uint64_t)(UINT64_C(8)) & 63U), 64);
    v6 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
    v7 = ((v6) < (*v0).len ? (v6) : (v6) % ((*v0).len + ((*v0).len == 0)));
    v8 = (*v0).data[v7];
    v9 = mk_i_narrow((uint64_t)(v8), 64);
    v10 = mk_i_narrow((uint64_t)(v5) | (uint64_t)(v9), 64);
    return v10;
}
static inline __attribute__((always_inline)) uint64_t mk_fn9(mk_slice_uint8_t *v0, uint64_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v4, v5, v6, v7, v9, v10, v11, v12, v14, v15, v16, v17, v19, v20, v21;
    MK_UNUSED_LOCAL uint64_t v22;
    MK_UNUSED_LOCAL uint8_t v3, v8, v13, v18;
    v2 = ((v1) < (*v0).len ? (v1) : (v1) % ((*v0).len + ((*v0).len == 0)));
    v3 = (*v0).data[v2];
    v4 = mk_i_narrow((uint64_t)(v3), 64);
    v5 = mk_i_narrow((uint64_t)(v4) << ((uint64_t)(UINT64_C(24)) & 63U), 64);
    v6 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
    v7 = ((v6) < (*v0).len ? (v6) : (v6) % ((*v0).len + ((*v0).len == 0)));
    v8 = (*v0).data[v7];
    v9 = mk_i_narrow((uint64_t)(v8), 64);
    v10 = mk_i_narrow((uint64_t)(v9) << ((uint64_t)(UINT64_C(16)) & 63U), 64);
    v11 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(2)), 64);
    v12 = ((v11) < (*v0).len ? (v11) : (v11) % ((*v0).len + ((*v0).len == 0)));
    v13 = (*v0).data[v12];
    v14 = mk_i_narrow((uint64_t)(v13), 64);
    v15 = mk_i_narrow((uint64_t)(v14) << ((uint64_t)(UINT64_C(8)) & 63U), 64);
    v16 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(3)), 64);
    v17 = ((v16) < (*v0).len ? (v16) : (v16) % ((*v0).len + ((*v0).len == 0)));
    v18 = (*v0).data[v17];
    v19 = mk_i_narrow((uint64_t)(v18), 64);
    v20 = mk_i_narrow((uint64_t)(v15) | (uint64_t)(v19), 64);
    v21 = mk_i_narrow((uint64_t)(v10) | (uint64_t)(v20), 64);
    v22 = mk_i_narrow((uint64_t)(v5) | (uint64_t)(v21), 64);
    return v22;
}
static inline __attribute__((always_inline)) uint64_t mk_fn10(mk_slice_uint8_t *v0, uint64_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    v2 = mk_fn9(&((*v0)), v1);
    v3 = mk_i_narrow((uint64_t)(v2) << ((uint64_t)(UINT64_C(32)) & 63U), 64);
    v4 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(4)), 64);
    v5 = mk_fn9(&((*v0)), v4);
    v6 = mk_i_narrow((uint64_t)(v3) | (uint64_t)(v5), 64);
    return v6;
}
static inline __attribute__((always_inline)) uint8_t mk_fn11(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3, uint32_t v4) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint32_t v8, v9;
    MK_UNUSED_LOCAL uint64_t v5, v10, v11, v12, v13, v16, v18, v20, v21, v23, v24, v28, v29;
    MK_UNUSED_LOCAL uint8_t v6, v7, v14, v15, v17, v19, v22, v25, v26, v27;
    v5 = (*v0).len;
    v6 = ((uint64_t)(v2) < (uint64_t)(v4));
    v7 = ((uint64_t)(v2) < (uint64_t)(v4));
    if (v7) {
        v8 = v2;
    }
    else {
        v8 = v4;
    }
    v9 = v8;
    v10 = mk_i_narrow((uint64_t)(v1), 64);
    v11 = mk_i_narrow((uint64_t)(v3), 64);
    v12 = mk_i_narrow((uint64_t)(v9), 64);
    v13 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(v12), 64);
    v14 = ((uint64_t)(v13) > (uint64_t)(v5));
    if (v14) {
        v15 = 1;
    }
    else {
        v16 = mk_i_narrow((uint64_t)(v11) + (uint64_t)(v12), 64);
        v17 = ((uint64_t)(v16) > (uint64_t)(v5));
        v15 = v17;
    }
    if (v15) {
        return 0;
    }
    v18 = UINT64_C(0);
    {
        uint64_t shared = v18 < v12 ? v12 - v18 : 0;
        const uint64_t left = (v10 + v18);
        const uint64_t right = (v11 + v18);
        if (shared && left <= (*v0).len && shared <= (*v0).len - left && right <= (*v0).len && shared <= (*v0).len - right) {
            const int order = mk_order_bytes((*v0).data + left, (*v0).data + right, shared);
            if (order) return order < 0 ? 1 : 0;
            v18 += shared;
        }
    }
    for (;;) {
        v19 = ((uint64_t)(v18) < (uint64_t)(v12));
        if (!(v19)) break;
        v20 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(v18), 64);
        v21 = ((v20) < (*v0).len ? (v20) : (v20) % ((*v0).len + ((*v0).len == 0)));
        v22 = (*v0).data[v21];
        v23 = mk_i_narrow((uint64_t)(v11) + (uint64_t)(v18), 64);
        v24 = ((v23) < (*v0).len ? (v23) : (v23) % ((*v0).len + ((*v0).len == 0)));
        v25 = (*v0).data[v24];
        v26 = !(((v22) == (v25)));
        if (v26) {
            v27 = ((uint64_t)(v22) < (uint64_t)(v25));
            return v27;
        }
        v28 = v18;
        v29 = mk_i_narrow((uint64_t)(v28) + (uint64_t)(UINT64_C(1)), 64);
        v18 = v29;
    }
    return v6;
}
static inline __attribute__((always_inline)) uint32_t mk_fn12(mk_slice_uint8_t *v0, uint32_t v1, uint32_t v2, uint32_t v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint32_t v17, v18;
    MK_UNUSED_LOCAL uint64_t v4, v5, v6, v9, v11, v12, v13;
    MK_UNUSED_LOCAL uint8_t v7, v10, v14, v15, v16, v19, v20;
    v4 = (*v0).len;
    v5 = mk_i_narrow((uint64_t)(v1), 64);
    v6 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(2)), 64);
    v7 = ((uint64_t)(v6) > (uint64_t)(v4));
    if (v7) {
        return UINT64_C(201);
    }
    v9 = mk_fn8(&((*v0)), v5);
    v10 = ((uint64_t)(v9) > (uint64_t)(UINT64_C(1024)));
    if (v10) {
        return UINT64_C(206);
    }
    v11 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(2)), 64);
    v12 = mk_i_narrow((uint64_t)(v9), 64);
    v13 = mk_i_narrow((uint64_t)(v11) + (uint64_t)(v12), 64);
    v14 = ((uint64_t)(v13) > (uint64_t)(v4));
    if (v14) {
        return UINT64_C(201);
    }
    v15 = !(((v2) == (UINT64_C(0))));
    if (v15) {
        v17 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(2)), 32);
        v18 = mk_i_narrow((uint64_t)(v9), 32);
        v19 = mk_fn11(&((*v0)), v2, v3, v17, v18);
        v20 = !(v19);
        v16 = v20;
    }
    else {
        v16 = 0;
    }
    if (v16) {
        return UINT64_C(207);
    }
    return UINT64_C(0);
}
static inline __attribute__((always_inline)) mk_unit mk_fn13(mk_slice_uint8_t *v0, uint8_t v1, mk_slice_uint32_t *v2, uint64_t v3, uint32_t v4, uint32_t v5, uint32_t v6, uint32_t v7) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint32_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    (void)&v7;
    uint64_t v8;
    (void)&v8;
    v8 = ((v3) < (*v2).len ? (v3) : (v3) % ((*v2).len + ((*v2).len == 0)));
    (*v2).data[v8] = v4;
    return (mk_unit){0};
}
static uint32_t mk_fn14(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2, mk_slice_uint32_t *v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint32_t view3 = *v3;
    v3 = &view3;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint32_t v6, v9, v10, v13, v39, v40, v41, v56, v57, v58;
    MK_UNUSED_LOCAL uint64_t v4, v5, v7, v8, v15, v17, v18, v19, v20, v21, v23, v26, v28, v30, v32, v33;
    MK_UNUSED_LOCAL uint64_t v34, v36, v37, v38, v42, v43, v44, v45, v47, v49, v51, v55, v59, v60, v61, v62;
    MK_UNUSED_LOCAL uint64_t v63, v65;
    MK_UNUSED_LOCAL uint8_t v11, v14, v22, v24, v25, v27, v31, v35, v46, v48, v52, v53, v54, v64, v66, v67;
    MK_UNUSED_LOCAL uint8_t v68;
    v4 = (*v0).len;
    v5 = (*v3).len;
    v6 = UINT64_C(23);
    v7 = UINT64_C(0);
    v8 = UINT64_C(0);
    v9 = UINT64_C(0);
    v10 = UINT64_C(0);
    for (;;) {
        v11 = ((uint64_t)(v7) < (uint64_t)(v5));
        if (!(v11)) break;
        v13 = mk_fn12(&((*v0)), v6, v9, v10);
        v14 = !(((v13) == (UINT64_C(0))));
        if (v14) {
            return v13;
        }
        v15 = mk_i_narrow((uint64_t)(v6), 64);
        v17 = mk_fn8(&((*v0)), v15);
        v18 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(UINT64_C(2)), 64);
        v19 = mk_i_narrow((uint64_t)(v17), 64);
        v20 = mk_i_narrow((uint64_t)(v18) + (uint64_t)(v19), 64);
        v21 = mk_i_narrow((uint64_t)(v20) + (uint64_t)(UINT64_C(1)), 64);
        v22 = ((uint64_t)(v21) > (uint64_t)(v4));
        if (v22) {
            return UINT64_C(201);
        }
        v23 = ((v20) < (*v0).len ? (v20) : (v20) % ((*v0).len + ((*v0).len == 0)));
        v24 = (*v0).data[v23];
        v25 = ((v24) == (UINT64_C(0)));
        if (v25) {
            v26 = mk_i_narrow((uint64_t)(v20) + (uint64_t)(UINT64_C(5)), 64);
            v27 = ((uint64_t)(v26) > (uint64_t)(v4));
            if (v27) {
                return UINT64_C(201);
            }
            v28 = mk_i_narrow((uint64_t)(v20) + (uint64_t)(UINT64_C(1)), 64);
            v30 = mk_fn9(&((*v0)), v28);
            v31 = ((uint64_t)(v30) > (uint64_t)(UINT64_C(2048)));
            if (v31) {
                return UINT64_C(208);
            }
            v32 = mk_i_narrow((uint64_t)(v20) + (uint64_t)(UINT64_C(5)), 64);
            v33 = mk_i_narrow((uint64_t)(v30), 64);
            v34 = mk_i_narrow((uint64_t)(v32) + (uint64_t)(v33), 64);
            v35 = ((uint64_t)(v34) > (uint64_t)(v4));
            if (v35) {
                return UINT64_C(201);
            }
            v36 = mk_i_narrow((uint64_t)(v20) + (uint64_t)(UINT64_C(5)), 64);
            v37 = mk_i_narrow((uint64_t)(v30), 64);
            v38 = mk_i_narrow((uint64_t)(v36) + (uint64_t)(v37), 64);
            v39 = mk_i_narrow((uint64_t)(v38), 32);
            (void)mk_fn13(&((*v0)), 1, &((*v3)), v7, v6, v39, v9, v10);
            v40 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(2)), 32);
            v9 = v40;
            v41 = mk_i_narrow((uint64_t)(v17), 32);
            v10 = v41;
            v42 = mk_i_narrow((uint64_t)(v8) + (uint64_t)(v17), 64);
            v43 = mk_i_narrow((uint64_t)(v42) + (uint64_t)(v30), 64);
            v8 = v43;
            v6 = v39;
            v44 = v7;
            v45 = mk_i_narrow((uint64_t)(v44) + (uint64_t)(UINT64_C(1)), 64);
            v7 = v45;
        }
        else {
            v46 = !(((v24) == (UINT64_C(1))));
            if (v46) {
                return UINT64_C(210);
            }
            v47 = mk_i_narrow((uint64_t)(v20) + (uint64_t)(UINT64_C(57)), 64);
            v48 = ((uint64_t)(v47) > (uint64_t)(v4));
            if (v48) {
                return UINT64_C(201);
            }
            v49 = mk_i_narrow((uint64_t)(v20) + (uint64_t)(UINT64_C(17)), 64);
            v51 = mk_fn10(&((*v0)), v49);
            v52 = ((uint64_t)(v51) <= (uint64_t)(UINT64_C(2048)));
            if (v52) {
                v53 = 1;
            }
            else {
                v54 = ((uint64_t)(v51) > (uint64_t)(UINT64_C(33554432)));
                v53 = v54;
            }
            if (v53) {
                return UINT64_C(209);
            }
            v55 = mk_i_narrow((uint64_t)(v20) + (uint64_t)(UINT64_C(57)), 64);
            v56 = mk_i_narrow((uint64_t)(v55), 32);
            (void)mk_fn13(&((*v0)), 1, &((*v3)), v7, v6, v56, v9, v10);
            v57 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(2)), 32);
            v9 = v57;
            v58 = mk_i_narrow((uint64_t)(v17), 32);
            v10 = v58;
            v59 = mk_i_narrow((uint64_t)(v8) + (uint64_t)(v17), 64);
            v60 = mk_i_narrow((uint64_t)(v59) + (uint64_t)(v51), 64);
            v8 = v60;
            v6 = v56;
            v61 = v7;
            v62 = mk_i_narrow((uint64_t)(v61) + (uint64_t)(UINT64_C(1)), 64);
            v7 = v62;
        }
    }
    v63 = mk_i_narrow((uint64_t)(v6), 64);
    v64 = !(((v63) == (v4)));
    if (v64) {
        return UINT64_C(214);
    }
    v65 = mk_i_narrow((uint64_t)(v5), 64);
    v66 = !(((v65) == (v1)));
    if (v66) {
        v67 = 1;
    }
    else {
        v68 = !(((v8) == (v2)));
        v67 = v68;
    }
    if (v67) {
        return UINT64_C(215);
    }
    return UINT64_C(0);
}
static uint32_t mk_fn15(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2, mk_slice_uint32_t *v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint32_t view3 = *v3;
    v3 = &view3;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint32_t v6, v10, v11, v14, v23, v26, v27, v28;
    MK_UNUSED_LOCAL uint64_t v4, v5, v7, v8, v9, v16, v18, v19, v20, v21, v25, v29, v30, v31, v32, v33;
    MK_UNUSED_LOCAL uint64_t v34, v35, v36, v37, v38, v39;
    MK_UNUSED_LOCAL uint8_t v12, v15, v24, v40, v41, v42, v43;
    v4 = (*v0).len;
    v5 = (*v3).len;
    v6 = UINT64_C(23);
    v7 = UINT64_C(0);
    v8 = UINT64_C(0);
    v9 = UINT64_C(0);
    v10 = UINT64_C(0);
    v11 = UINT64_C(0);
    for (;;) {
        v12 = ((uint64_t)(v7) < (uint64_t)(v5));
        if (!(v12)) break;
        v14 = mk_fn12(&((*v0)), v6, v10, v11);
        v15 = !(((v14) == (UINT64_C(0))));
        if (v15) {
            return v14;
        }
        v16 = mk_i_narrow((uint64_t)(v6), 64);
        v18 = mk_fn8(&((*v0)), v16);
        v19 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(UINT64_C(2)), 64);
        v20 = mk_i_narrow((uint64_t)(v18), 64);
        v21 = mk_i_narrow((uint64_t)(v19) + (uint64_t)(v20), 64);
        v23 = mk_fn16(&((*v0)), v21, v8, v9);
        v24 = !(((v23) == (UINT64_C(0))));
        if (v24) {
            return v23;
        }
        v25 = mk_i_narrow((uint64_t)(v21) + (uint64_t)(UINT64_C(64)), 64);
        v26 = mk_i_narrow((uint64_t)(v25), 32);
        (void)mk_fn13(&((*v0)), 0, &((*v3)), v7, v6, v26, v10, v11);
        v27 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(2)), 32);
        v10 = v27;
        v28 = mk_i_narrow((uint64_t)(v18), 32);
        v11 = v28;
        v29 = v8;
        v30 = mk_i_narrow((uint64_t)(v21) + (uint64_t)(UINT64_C(48)), 64);
        v31 = mk_fn10(&((*v0)), v30);
        v32 = mk_i_narrow((uint64_t)(v29) + (uint64_t)(v31), 64);
        v8 = v32;
        v33 = v9;
        v34 = mk_i_narrow((uint64_t)(v21) + (uint64_t)(UINT64_C(56)), 64);
        v35 = mk_fn10(&((*v0)), v34);
        v36 = mk_i_narrow((uint64_t)(v33) + (uint64_t)(v35), 64);
        v9 = v36;
        v6 = v26;
        v37 = v7;
        v38 = mk_i_narrow((uint64_t)(v37) + (uint64_t)(UINT64_C(1)), 64);
        v7 = v38;
    }
    v39 = mk_i_narrow((uint64_t)(v6), 64);
    v40 = !(((v39) == (v4)));
    if (v40) {
        return UINT64_C(214);
    }
    v41 = !(((v8) == (v1)));
    if (v41) {
        v42 = 1;
    }
    else {
        v43 = !(((v9) == (v2)));
        v42 = v43;
    }
    if (v42) {
        return UINT64_C(215);
    }
    return UINT64_C(0);
}
static inline __attribute__((always_inline)) uint32_t mk_fn16(mk_slice_uint8_t *v0, uint64_t v1, uint64_t v2, uint64_t v3) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v4, v5, v7, v9, v11, v13, v14, v15;
    MK_UNUSED_LOCAL uint8_t v6, v10, v12, v16;
    v4 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(64)), 64);
    v5 = (*v0).len;
    v6 = ((uint64_t)(v4) > (uint64_t)(v5));
    if (v6) {
        return UINT64_C(201);
    }
    v7 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(48)), 64);
    v9 = mk_fn10(&((*v0)), v7);
    v10 = ((v9) == (UINT64_C(0)));
    if (v10) {
        return UINT64_C(211);
    }
    v11 = mk_i_narrow((uint64_t)(UINT64_C(18446744073709551615)) - (uint64_t)(v2), 64);
    v12 = ((uint64_t)(v9) > (uint64_t)(v11));
    if (v12) {
        return UINT64_C(212);
    }
    v13 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(56)), 64);
    v14 = mk_fn10(&((*v0)), v13);
    v15 = mk_i_narrow((uint64_t)(UINT64_C(18446744073709551615)) - (uint64_t)(v3), 64);
    v16 = ((uint64_t)(v14) > (uint64_t)(v15));
    if (v16) {
        return UINT64_C(213);
    }
    return UINT64_C(0);
}
static inline __attribute__((always_inline)) uint8_t mk_fn17(mk_slice_uint8_t *v0, mk_a16_uint8_t *v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v4, v5, v7, v10, v11;
    MK_UNUSED_LOCAL uint8_t v3, v6, v8, v9;
    v2 = UINT64_C(0);
    {
        uint64_t shared = v2 < UINT64_C(16) ? UINT64_C(16) - v2 : 0;
        const uint64_t left = (v2 + UINT64_C(4));
        const uint64_t right = v2;
        if (shared && left <= (*v0).len && shared <= (*v0).len - left && right <= UINT64_C(16) && shared <= UINT64_C(16) - right) {
            if (!mk_same_bytes((*v0).data + left, (*v1).data + right, shared)) return 0;
            v2 += shared;
        }
    }
    for (;;) {
        v3 = ((uint64_t)(v2) < (uint64_t)(UINT64_C(16)));
        if (!(v3)) break;
        v4 = mk_i_narrow((uint64_t)(UINT64_C(4)) + (uint64_t)(v2), 64);
        v5 = ((v4) < (*v0).len ? (v4) : (v4) % ((*v0).len + ((*v0).len == 0)));
        v6 = (*v0).data[v5];
        v7 = (v2) % UINT64_C(16);
        v8 = (*v1).data[v7];
        v9 = !(((v6) == (v8)));
        if (v9) {
            return 0;
        }
        v10 = v2;
        v11 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(UINT64_C(1)), 64);
        v2 = v11;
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
    (void)&mk_fn16;
    (void)&mk_fn17;
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_4page_header(const mk_slice_uint8_t *v0, const mk_a16_uint8_t *v1, uint8_t v2) {
    return mk_fn6((mk_slice_uint8_t *)v0, (mk_a16_uint8_t *)v1, v2);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_4page_entries(const mk_slice_uint8_t *v0, uint8_t v1, uint64_t v2, uint64_t v3, mk_slice_uint32_t *v4) {
    return mk_fn7((mk_slice_uint8_t *)v0, v1, v2, v3, v4);
}
