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
typedef unsigned __int128 mk_u128;
_Static_assert(sizeof(mk_u128) == 16 && sizeof(__int128) == 16, "128-bit integer widths");


typedef struct { uint8_t sentinel; } mk_unit;
_Static_assert(sizeof(mk_unit) == 1, "mk_unit layout");

static mk_unit mk_fn5(void);
static mk_u128 mk_fn6(uint64_t v0, uint64_t v1);
static uint32_t mk_fn7(mk_u128 v0, uint64_t v1, mk_u128 *restrict v2);
static uint32_t mk_fn8(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t *restrict v3, uint64_t *restrict v4);
static uint32_t mk_fn9(mk_u128 v0, mk_u128 v1, mk_u128 *restrict v2);
static uint32_t mk_fn10(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4, uint64_t v5, uint64_t *restrict v6, uint64_t *restrict v7);
static uint32_t mk_fn11(mk_u128 v0, mk_u128 v1);
static uint32_t mk_fn12(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4, uint64_t v5);
static uint32_t mk_fn13(mk_u128 v0, mk_u128 v1, mk_u128 *restrict v2);
static uint32_t mk_fn14(mk_u128 v0, mk_u128 v1, mk_u128 v2, mk_u128 *restrict v3);
static uint32_t mk_fn15(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t *restrict v4, uint64_t *restrict v5, uint64_t *restrict v6);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}

static inline int64_t mk_i_signed(uint64_t x, unsigned width) {
    uint64_t mask = mk_i_mask(width);
    x &= mask;
    if (width < 64) {
        // Bias the unsigned word around zero. Both cast operands fit in int64_t.
        uint64_t sign = (mask >> 1) + 1;
        return (int64_t)(x ^ sign) - (int64_t)sign;
    }
    if (x > (mask >> 1)) return -1 - (int64_t)(mask - x);
    return (int64_t)x;
}
static inline int mk_w_lt(mk_u128 a, mk_u128 b, int is_signed) {
    mk_u128 bias = is_signed ? (mk_u128)1 << 127 : 0;
    return (a ^ bias) < (b ^ bias);
}
static inline mk_u128 mk_w_shr(mk_u128 x, uint64_t k, int is_signed) {
    k &= 127U;
    if (!is_signed) return x >> k;
    mk_u128 sign = (mk_u128)1 << 127;
    /* x ^ sign biases the value by 2^127, a multiple of 2^k (see mk_i_shr). */
    return ((x ^ sign) >> k) - (sign >> k);
}
/* Variable-time division of magnitudes, d != 0. All divides fit in 64 bits. */
static inline mk_u128 mk_w_udiv(mk_u128 n, mk_u128 d) {
    if (d > (n >> 1)) return n >= d;
    if (d <= UINT32_MAX) {
        /* Divide the high half, then bring down two 32-bit digits. Each
         * remainder is less than d, so appending a digit fits in 64 bits. */
        uint64_t high = (uint64_t)(n >> 64), divisor = (uint64_t)d;
        uint64_t mid = ((high % divisor) << 32) | (uint32_t)(n >> 32);
        uint64_t low = ((mid % divisor) << 32) | (uint32_t)n;
        return ((mk_u128)(high / divisor) << 64) | ((mk_u128)(mid / divisor) << 32) | (low / divisor);
    }
    if (d >> 96) {
        /* q < 2^32, so the discarded fraction changes the quotient by
         * at most one. Here d <= n/2, making underflow unambiguous. */
        uint64_t q = (uint64_t)(n >> 64) / (uint64_t)(d >> 64);
        mk_u128 r = n - d * q;
        if (r >= d) --q;
        return q;
    }
    /* 2^32 <= d < 2^96. Consume the longest word-sized prefix that
     * leaves whole base-2^32 digits. Below 2^96 only one digit remains.
     * If d exceeds a word, the prefix quotient is zero. */
    int first = n >> 96 ? 32 : 0;
    uint64_t high = (uint64_t)(n >> (first + 32));
    mk_u128 q = 0, r = high;
    unsigned shift = 64;
    if (!(d >> 64)) {
        q = high / (uint64_t)d;
        r = high % (uint64_t)d;
        shift = 32;
    }
    /* Normalize the upper word, ignoring low bits outside the final
     * 32-bit window. At entry this word has between 33 and 64 bits. */
    uint64_t top = (uint64_t)(d >> (shift - 32));
    for (unsigned step = 16; step; step >>= 1) {
        if (!(top >> (64 - step))) { top <<= step; shift -= step; }
    }
    uint64_t den = top >> 32; /* d >> shift, in [2^31, 2^32). */
    for (int i = 32; i >= 0; i -= 32) {
        if (i > first) continue;
        r = (r << 32) | (uint32_t)(n >> i);
        /* r < d * 2^32 so the numerator fits a word and the estimated
         * digit exceeds the true digit by at most 2^32 / den <= 2.
         * The exact difference lies in [-2*d,d), so its sign bit is
         * reliable even when the trial product wraps modulo 2^128. */
        uint64_t digit = (uint64_t)(r >> shift) / den;
        r -= digit * d;
        /* Two fixed corrections. A loop can lower to a 128-bit divide. */
        if (r >> 127) { --digit; r += d; }
        if (r >> 127) { --digit; r += d; }
        q = (q << 32) | digit;
    }
    return q;
}
static inline mk_u128 mk_w_quotient(mk_u128 a, mk_u128 b, int is_signed) {
    int negative_a = is_signed && (a >> 127), negative_b = is_signed && (b >> 127);
    mk_u128 q = mk_w_udiv(negative_a ? (mk_u128)0 - a : a, negative_b ? (mk_u128)0 - b : b);
    return negative_a != negative_b ? (mk_u128)0 - q : q;
}
static inline mk_u128 mk_w_div(mk_u128 a, mk_u128 b, int is_signed) {
    if (b == 0) return 0;
    /* Zero high halves also rule out negative signed operands. */
    if (!((a | b) >> 64)) return (uint64_t)a / (uint64_t)b;
    return mk_w_quotient(a, b, is_signed);
}
static inline mk_u128 mk_w_rem(mk_u128 a, mk_u128 b, int is_signed) {
    if (b == 0) return 0;
    if (!((a | b) >> 64)) return (uint64_t)a % (uint64_t)b;
    /* Compute a - q*b in the unsigned carrier. This recovers the signed
     * remainder too, including zero for MIN / -1. A nearby quotient with
     * the same operands can reuse the single pure division call. */
    return a - b * mk_w_quotient(a, b, is_signed);
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static mk_u128 mk_fn6(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    mk_u128 v2;
    (void)&v2;
    mk_u128 v3;
    (void)&v3;
    mk_u128 v4;
    (void)&v4;
    mk_u128 v5;
    (void)&v5;
    v2 = ((mk_u128)(uint64_t)(v0));
    v3 = (((mk_u128)(v2)) << ((uint64_t)(UINT64_C(64)) & 127U));
    v4 = ((mk_u128)(uint64_t)(v1));
    v5 = (((mk_u128)(v3)) | ((mk_u128)(v4)));
    return v5;
}
static uint32_t mk_fn7(mk_u128 v0, uint64_t v1, mk_u128 *restrict v2) {
    static const struct { mk_u128 low, span, factor; } powers[] = {
        { (((mk_u128)UINT64_C(9223372036854775808) << 64) | (mk_u128)UINT64_C(0)), (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446744073709551615)), ((mk_u128)UINT64_C(1)) },
        { (((mk_u128)UINT64_C(17524406870024074035) << 64) | (mk_u128)UINT64_C(3689348814741910324)), (((mk_u128)UINT64_C(1844674407370955161) << 64) | (mk_u128)UINT64_C(11068046444225730968)), ((mk_u128)UINT64_C(10)) },
        { (((mk_u128)UINT64_C(18354510353341003857) << 64) | (mk_u128)UINT64_C(16971004547812787487)), (((mk_u128)UINT64_C(184467440737095516) << 64) | (mk_u128)UINT64_C(2951479051793528258)), ((mk_u128)UINT64_C(100)) },
        { (((mk_u128)UINT64_C(18437520701672696840) << 64) | (mk_u128)UINT64_C(3541774862152233911)), (((mk_u128)UINT64_C(18446744073709551) << 64) | (mk_u128)UINT64_C(11363194349405083794)), ((mk_u128)UINT64_C(1000)) },
        { (((mk_u128)UINT64_C(18445821736505866138) << 64) | (mk_u128)UINT64_C(7732875115699044038)), (((mk_u128)UINT64_C(1844674407370955) << 64) | (mk_u128)UINT64_C(2980993842311463540)), ((mk_u128)UINT64_C(10000)) },
        { (((mk_u128)UINT64_C(18446651839989183068) << 64) | (mk_u128)UINT64_C(4462636326311814727)), (((mk_u128)UINT64_C(184467440737095) << 64) | (mk_u128)UINT64_C(9521471421085922162)), ((mk_u128)UINT64_C(100000)) },
        { (((mk_u128)UINT64_C(18446734850337514761) << 64) | (mk_u128)UINT64_C(4135612447373091796)), (((mk_u128)UINT64_C(18446744073709) << 64) | (mk_u128)UINT64_C(10175519178963368024)), ((mk_u128)UINT64_C(1000000)) },
        { (((mk_u128)UINT64_C(18446743151372347930) << 64) | (mk_u128)UINT64_C(9636933281592084988)), (((mk_u128)UINT64_C(1844674407370) << 64) | (mk_u128)UINT64_C(17619621584234933256)), ((mk_u128)UINT64_C(10000000)) },
        { (((mk_u128)UINT64_C(18446743981475831247) << 64) | (mk_u128)UINT64_C(8342390957643029146)), (((mk_u128)UINT64_C(184467440737) << 64) | (mk_u128)UINT64_C(1761962158423493324)), ((mk_u128)UINT64_C(100000000)) },
        { (((mk_u128)UINT64_C(18446744064486179579) << 64) | (mk_u128)UINT64_C(2678913503135258077)), (((mk_u128)UINT64_C(18446744073) << 64) | (mk_u128)UINT64_C(13088917067439035462)), ((mk_u128)UINT64_C(1000000000)) },
        { (((mk_u128)UINT64_C(18446744072787214412) << 64) | (mk_u128)UINT64_C(5801914572426391293)), (((mk_u128)UINT64_C(1844674407) << 64) | (mk_u128)UINT64_C(6842914928856769030)), ((mk_u128)UINT64_C(10000000000)) },
        { (((mk_u128)UINT64_C(18446744073617317895) << 64) | (mk_u128)UINT64_C(11648237901468370099)), (((mk_u128)UINT64_C(184467440) << 64) | (mk_u128)UINT64_C(13597012344482363034)), ((mk_u128)UINT64_C(100000000000)) },
        { (((mk_u128)UINT64_C(18446744073700328243) << 64) | (mk_u128)UINT64_C(17766893456485433465)), (((mk_u128)UINT64_C(18446744) << 64) | (mk_u128)UINT64_C(1359701234448236302)), ((mk_u128)UINT64_C(1000000000000)) },
        { (((mk_u128)UINT64_C(18446744073708629278) << 64) | (mk_u128)UINT64_C(14689410197245229478)), (((mk_u128)UINT64_C(1844674) << 64) | (mk_u128)UINT64_C(7514667752928644276)), ((mk_u128)UINT64_C(10000000000000)) },
        { (((mk_u128)UINT64_C(18446744073709459382) << 64) | (mk_u128)UINT64_C(5158289834466433271)), (((mk_u128)UINT64_C(184467) << 64) | (mk_u128)UINT64_C(8130164404776685074)), ((mk_u128)UINT64_C(100000000000000)) },
        { (((mk_u128)UINT64_C(18446744073709542392) << 64) | (mk_u128)UINT64_C(11583875427672374297)), (((mk_u128)UINT64_C(18446) << 64) | (mk_u128)UINT64_C(13725737292074354638)), ((mk_u128)UINT64_C(1000000000000000)) },
        { (((mk_u128)UINT64_C(18446744073709550693) << 64) | (mk_u128)UINT64_C(12226433986992968400)), (((mk_u128)UINT64_C(1844) << 64) | (mk_u128)UINT64_C(12440620173433166432)), ((mk_u128)UINT64_C(10000000000000000)) },
        { (((mk_u128)UINT64_C(18446744073709551523) << 64) | (mk_u128)UINT64_C(14135364250295982972)), (((mk_u128)UINT64_C(184) << 64) | (mk_u128)UINT64_C(8622759646827137288)), ((mk_u128)UINT64_C(100000000000000000)) },
        { (((mk_u128)UINT64_C(18446744073709551606) << 64) | (mk_u128)UINT64_C(14326257276626284429)), (((mk_u128)UINT64_C(18) << 64) | (mk_u128)UINT64_C(8240973594166534374)), ((mk_u128)UINT64_C(1000000000000000000)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(1432625727662628443)), (((mk_u128)UINT64_C(1) << 64) | (mk_u128)UINT64_C(15581492618384294730)), ((mk_u128)UINT64_C(10000000000000000000)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(16745332239104859299)), ((mk_u128)UINT64_C(3402823669209384634)), (((mk_u128)UINT64_C(5) << 64) | (mk_u128)UINT64_C(7766279631452241920)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18276602890249082385)), ((mk_u128)UINT64_C(340282366920938462)), (((mk_u128)UINT64_C(54) << 64) | (mk_u128)UINT64_C(3875820019684212736)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18429729955363504693)), ((mk_u128)UINT64_C(34028236692093846)), (((mk_u128)UINT64_C(542) << 64) | (mk_u128)UINT64_C(1864712049423024128)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18445042661874946924)), ((mk_u128)UINT64_C(3402823669209384)), (((mk_u128)UINT64_C(5421) << 64) | (mk_u128)UINT64_C(200376420520689664)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446573932526091147)), ((mk_u128)UINT64_C(340282366920938)), (((mk_u128)UINT64_C(54210) << 64) | (mk_u128)UINT64_C(2003764205206896640)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446727059591205570)), ((mk_u128)UINT64_C(34028236692092)), (((mk_u128)UINT64_C(542101) << 64) | (mk_u128)UINT64_C(1590897978359414784)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446742372297717012)), ((mk_u128)UINT64_C(3402823669208)), (((mk_u128)UINT64_C(5421010) << 64) | (mk_u128)UINT64_C(15908979783594147840)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446743903568368156)), ((mk_u128)UINT64_C(340282366920)), (((mk_u128)UINT64_C(54210108) << 64) | (mk_u128)UINT64_C(11515845246265065472)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446744056695433270)), ((mk_u128)UINT64_C(34028236692)), (((mk_u128)UINT64_C(542101086) << 64) | (mk_u128)UINT64_C(4477988020393345024)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446744072008139782)), ((mk_u128)UINT64_C(3402823668)), (((mk_u128)UINT64_C(5421010862) << 64) | (mk_u128)UINT64_C(7886392056514347008)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446744073539410433)), ((mk_u128)UINT64_C(340282366)), (((mk_u128)UINT64_C(54210108624) << 64) | (mk_u128)UINT64_C(5076944270305263616)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446744073692537498)), ((mk_u128)UINT64_C(34028236)), (((mk_u128)UINT64_C(542101086242) << 64) | (mk_u128)UINT64_C(13875954555633532928)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446744073707850205)), ((mk_u128)UINT64_C(3402822)), (((mk_u128)UINT64_C(5421010862427) << 64) | (mk_u128)UINT64_C(9632337040368467968)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446744073709381475)), ((mk_u128)UINT64_C(340282)), (((mk_u128)UINT64_C(54210108624275) << 64) | (mk_u128)UINT64_C(4089650035136921600)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446744073709534602)), ((mk_u128)UINT64_C(34028)), (((mk_u128)UINT64_C(542101086242752) << 64) | (mk_u128)UINT64_C(4003012203950112768)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446744073709549915)), ((mk_u128)UINT64_C(3402)), (((mk_u128)UINT64_C(5421010862427522) << 64) | (mk_u128)UINT64_C(3136633892082024448)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446744073709551446)), ((mk_u128)UINT64_C(340)), (((mk_u128)UINT64_C(54210108624275221) << 64) | (mk_u128)UINT64_C(12919594847110692864)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446744073709551599)), ((mk_u128)UINT64_C(34)), (((mk_u128)UINT64_C(542101086242752217) << 64) | (mk_u128)UINT64_C(68739955140067328)) },
        { (((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(18446744073709551615)), ((mk_u128)UINT64_C(2)), (((mk_u128)UINT64_C(5421010862427522170) << 64) | (mk_u128)UINT64_C(687399551400673280)) },
    };
    if (v1 > 38) return 0;
    if ((mk_u128)((mk_u128)v0 - powers[v1].low) > powers[v1].span) return 0;
    *v2 = (mk_u128)((mk_u128)v0 * powers[v1].factor);
    return 1;
}
static uint32_t mk_fn8(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t *restrict v3, uint64_t *restrict v4) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL mk_u128 v6, v7, v11;
    MK_UNUSED_LOCAL uint32_t v8, v9;
    MK_UNUSED_LOCAL uint64_t v12, v13;
    MK_UNUSED_LOCAL uint8_t v5, v10;
    v5 = ((v2) == (UINT64_C(0)));
    if (v5) {
        (*v3) = v0;
        (*v4) = v1;
        return UINT64_C(1);
    }
    v6 = ((mk_u128)UINT64_C(0));
    v7 = mk_fn6(v0, v1);
    v8 = mk_fn7(v7, v2, &(v6));
    v9 = v8;
    v10 = ((v9) == (UINT64_C(0)));
    if (v10) {
        return UINT64_C(0);
    }
    v11 = mk_w_shr(((mk_u128)(v6)), (uint64_t)(UINT64_C(64)), 1);
    v12 = mk_i_narrow((uint64_t)((mk_u128)(v11)), 64);
    (*v3) = v12;
    v13 = mk_i_narrow((uint64_t)((mk_u128)(v6)), 64);
    (*v4) = v13;
    return UINT64_C(1);
}
static uint32_t mk_fn9(mk_u128 v0, mk_u128 v1, mk_u128 *restrict v2) {
    mk_u128 sum = (mk_u128)v0 + (mk_u128)v1;
    if ((((sum ^ v0) & (sum ^ v1)) >> 127) & 1U) return 0;
    *v2 = sum;
    return 1;
}
static uint32_t mk_fn10(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4, uint64_t v5, uint64_t *restrict v6, uint64_t *restrict v7) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    (void)&v7;
    MK_UNUSED_LOCAL mk_u128 v18, v19, v20, v21, v22, v26;
    MK_UNUSED_LOCAL uint32_t v12, v13, v15, v16, v23, v24;
    MK_UNUSED_LOCAL uint64_t v8, v9, v10, v11, v27, v28;
    MK_UNUSED_LOCAL uint8_t v14, v17, v25;
    v8 = UINT64_C(0);
    v9 = UINT64_C(0);
    v10 = UINT64_C(0);
    v11 = UINT64_C(0);
    v12 = mk_fn8(v0, v1, v2, &(v8), &(v9));
    v13 = v12;
    v14 = ((v13) == (UINT64_C(0)));
    if (v14) {
        return UINT64_C(0);
    }
    v15 = mk_fn8(v3, v4, v5, &(v10), &(v11));
    v16 = v15;
    v17 = ((v16) == (UINT64_C(0)));
    if (v17) {
        return UINT64_C(0);
    }
    v18 = mk_fn6(v8, v9);
    v19 = v18;
    v20 = mk_fn6(v10, v11);
    v21 = v20;
    v22 = ((mk_u128)UINT64_C(0));
    v23 = mk_fn9(v19, v21, &(v22));
    v24 = v23;
    v25 = ((v24) == (UINT64_C(0)));
    if (v25) {
        return UINT64_C(0);
    }
    v26 = mk_w_shr(((mk_u128)(v22)), (uint64_t)(UINT64_C(64)), 1);
    v27 = mk_i_narrow((uint64_t)((mk_u128)(v26)), 64);
    (*v6) = v27;
    v28 = mk_i_narrow((uint64_t)((mk_u128)(v22)), 64);
    (*v7) = v28;
    return UINT64_C(1);
}
static uint32_t mk_fn11(mk_u128 v0, mk_u128 v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint32_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint32_t v5;
    (void)&v5;
    v2 = mk_w_lt(((mk_u128)(v0)), ((mk_u128)(v1)), 1);
    if (v2) {
        v3 = UINT64_C(1);
    }
    else {
        v4 = ((v0) == (v1));
        if (v4) {
            v5 = UINT64_C(2);
        }
        else {
            v5 = UINT64_C(3);
        }
        v3 = v5;
    }
    return v3;
}
static uint32_t mk_fn12(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4, uint64_t v5) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL mk_u128 v9, v10, v22, v23, v24, v25;
    MK_UNUSED_LOCAL uint32_t v11, v16, v17, v19, v20, v26;
    MK_UNUSED_LOCAL uint64_t v12, v13, v14, v15;
    MK_UNUSED_LOCAL uint8_t v6, v7, v8, v18, v21;
    v6 = ((v2) == (UINT64_C(0)));
    if (v6) {
        v8 = ((v5) == (UINT64_C(0)));
        v7 = v8;
    }
    else {
        v7 = 0;
    }
    if (v7) {
        v9 = mk_fn6(v0, v1);
        v10 = mk_fn6(v3, v4);
        v11 = mk_fn11(v9, v10);
        return v11;
    }
    v12 = UINT64_C(0);
    v13 = UINT64_C(0);
    v14 = UINT64_C(0);
    v15 = UINT64_C(0);
    v16 = mk_fn8(v0, v1, v2, &(v12), &(v13));
    v17 = v16;
    v18 = ((v17) == (UINT64_C(0)));
    if (v18) {
        return UINT64_C(0);
    }
    v19 = mk_fn8(v3, v4, v5, &(v14), &(v15));
    v20 = v19;
    v21 = ((v20) == (UINT64_C(0)));
    if (v21) {
        return UINT64_C(0);
    }
    v22 = mk_fn6(v12, v13);
    v23 = v22;
    v24 = mk_fn6(v14, v15);
    v25 = v24;
    v26 = mk_fn11(v23, v25);
    return v26;
}
static uint32_t mk_fn13(mk_u128 v0, mk_u128 v1, mk_u128 *restrict v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    mk_u128 v6;
    (void)&v6;
    uint32_t v7;
    (void)&v7;
    uint32_t v8;
    (void)&v8;
    v3 = mk_w_lt(((mk_u128)(v0)), ((mk_u128)((((mk_u128)UINT64_C(17524406870024074035) << 64) | (mk_u128)UINT64_C(3689348814741910324)))), 1);
    if (v3) {
        v4 = 1;
    }
    else {
        v5 = mk_w_lt(((mk_u128)((((mk_u128)UINT64_C(922337203685477580) << 64) | (mk_u128)UINT64_C(14757395258967641292)))), ((mk_u128)(v0)), 1);
        v4 = v5;
    }
    if (v4) {
        return UINT64_C(0);
    }
    v6 = (((mk_u128)(v0)) * ((mk_u128)(((mk_u128)UINT64_C(10)))));
    v7 = mk_fn9(v6, v1, &((*v2)));
    v8 = v7;
    return v8;
}
static uint32_t mk_fn14(mk_u128 v0, mk_u128 v1, mk_u128 v2, mk_u128 *restrict v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL mk_u128 v6, v7, v8, v9, v10, v15, v19, v21;
    MK_UNUSED_LOCAL uint8_t v4, v5, v11, v12, v13, v14, v16, v17, v18, v20;
    v4 = ((v1) == ((((mk_u128)UINT64_C(9223372036854775808) << 64) | (mk_u128)UINT64_C(0))));
    if (v4) {
        return UINT64_C(0);
    }
    v5 = mk_w_lt(((mk_u128)(v1)), ((mk_u128)(((mk_u128)UINT64_C(0)))), 1);
    if (v5) {
        v6 = ((mk_u128)0 - ((mk_u128)(v1)));
    }
    else {
        v6 = v1;
    }
    v7 = v6;
    v8 = ((mk_u128)(v7));
    v9 = (((mk_u128)(v8)) * ((mk_u128)(((mk_u128)UINT64_C(2)))));
    v10 = ((mk_u128)(v2));
    v11 = (((mk_u128)(v9)) > ((mk_u128)(v10)));
    if (v11) {
        v12 = 1;
    }
    else {
        v13 = ((v9) == (v10));
        if (v13) {
            v15 = mk_w_rem(((mk_u128)(v0)), ((mk_u128)(((mk_u128)UINT64_C(2)))), 1);
            v16 = !(((v15) == (((mk_u128)UINT64_C(0)))));
            v14 = v16;
        }
        else {
            v14 = 0;
        }
        v12 = v14;
    }
    if (v12) {
        v17 = mk_w_lt(((mk_u128)(v1)), ((mk_u128)(((mk_u128)UINT64_C(0)))), 1);
        if (v17) {
            v18 = ((v0) == ((((mk_u128)UINT64_C(9223372036854775808) << 64) | (mk_u128)UINT64_C(0))));
            if (v18) {
                return UINT64_C(0);
            }
            v19 = (((mk_u128)(v0)) - ((mk_u128)(((mk_u128)UINT64_C(1)))));
            (*v3) = v19;
        }
        else {
            v20 = ((v0) == ((((mk_u128)UINT64_C(9223372036854775807) << 64) | (mk_u128)UINT64_C(18446744073709551615))));
            if (v20) {
                return UINT64_C(0);
            }
            v21 = (((mk_u128)(v0)) + ((mk_u128)(((mk_u128)UINT64_C(1)))));
            (*v3) = v21;
        }
    }
    else {
        (*v3) = v0;
    }
    return UINT64_C(1);
}
static uint32_t mk_fn15(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t *restrict v4, uint64_t *restrict v5, uint64_t *restrict v6) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    MK_UNUSED_LOCAL mk_u128 v9, v17, v19, v20, v21, v22, v32, v33, v34, v38, v41, v45;
    MK_UNUSED_LOCAL uint32_t v14, v15, v35, v36, v42, v43;
    MK_UNUSED_LOCAL uint64_t v8, v11, v12, v13, v24, v25, v39, v40, v46, v47, v48;
    MK_UNUSED_LOCAL uint8_t v7, v10, v16, v18, v23, v26, v27, v28, v29, v30, v31, v37, v44;
    v7 = ((v2) == (UINT64_C(0)));
    if (v7) {
        return UINT64_C(0);
    }
    v8 = mk_i_narrow((uint64_t)(v3), 64);
    v9 = ((mk_u128)(uint64_t)(v2));
    v10 = (mk_i_signed(v8, 64) < mk_i_signed(UINT64_C(0), 64));
    if (v10) {
        v11 = UINT64_C(0);
        v12 = UINT64_C(0);
        v13 = mk_i_narrow((uint64_t)(UINT64_C(0)) - (uint64_t)(v3), 64);
        v14 = mk_fn8(UINT64_C(0), v2, v13, &(v11), &(v12));
        v15 = v14;
        v16 = ((v15) == (UINT64_C(0)));
        if (v16) {
            return UINT64_C(0);
        }
        v17 = mk_fn6(v11, v12);
        v9 = v17;
    }
    v18 = (!mk_w_lt(((mk_u128)(((mk_u128)UINT64_C(0)))), ((mk_u128)(v9)), 1));
    if (v18) {
        return UINT64_C(0);
    }
    v19 = mk_fn6(v0, v1);
    v20 = v19;
    v21 = mk_w_div(((mk_u128)(v20)), ((mk_u128)(v9)), 1);
    v22 = mk_w_rem(((mk_u128)(v20)), ((mk_u128)(v9)), 1);
    v23 = (mk_i_signed(v8, 64) < mk_i_signed(UINT64_C(0), 64));
    if (v23) {
        v24 = v8;
    }
    else {
        v24 = UINT64_C(0);
    }
    v25 = v24;
    for (;;) {
        v26 = (mk_i_signed(v25, 64) < mk_i_signed(v8, 64));
        if (v26) {
            v28 = !(((v22) == (((mk_u128)UINT64_C(0)))));
            v27 = v28;
        }
        else {
            v27 = 0;
        }
        if (!(v27)) break;
        v29 = mk_w_lt(((mk_u128)(v22)), ((mk_u128)((((mk_u128)UINT64_C(18446744073709551615) << 64) | (mk_u128)UINT64_C(1)))), 1);
        if (v29) {
            v30 = 1;
        }
        else {
            v31 = mk_w_lt(((mk_u128)(((mk_u128)UINT64_C(18446744073709551615)))), ((mk_u128)(v22)), 1);
            v30 = v31;
        }
        if (v30) {
            return UINT64_C(0);
        }
        v32 = (((mk_u128)(v22)) * ((mk_u128)(((mk_u128)UINT64_C(10)))));
        v33 = mk_w_div(((mk_u128)(v32)), ((mk_u128)(v9)), 1);
        v34 = v21;
        v35 = mk_fn13(v34, v33, &(v21));
        v36 = v35;
        v37 = ((v36) == (UINT64_C(0)));
        if (v37) {
            return UINT64_C(0);
        }
        v38 = mk_w_rem(((mk_u128)(v32)), ((mk_u128)(v9)), 1);
        v22 = v38;
        v39 = v25;
        v40 = mk_i_narrow((uint64_t)(v39) + (uint64_t)(UINT64_C(1)), 64);
        v25 = v40;
    }
    v41 = ((mk_u128)UINT64_C(0));
    v42 = mk_fn14(v21, v22, v9, &(v41));
    v43 = v42;
    v44 = ((v43) == (UINT64_C(0)));
    if (v44) {
        return UINT64_C(0);
    }
    v45 = mk_w_shr(((mk_u128)(v41)), (uint64_t)(UINT64_C(64)), 1);
    v46 = mk_i_narrow((uint64_t)((mk_u128)(v45)), 64);
    (*v4) = v46;
    v47 = mk_i_narrow((uint64_t)((mk_u128)(v41)), 64);
    (*v5) = v47;
    v48 = mk_i_narrow((uint64_t)mk_i_signed(v25, 64), 64);
    (*v6) = v48;
    return UINT64_C(1);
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
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_5exact_scaled(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t *v3, uint64_t *v4) {
    return mk_fn8(v0, v1, v2, v3, v4);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_5exact_add(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4, uint64_t v5, uint64_t *v6, uint64_t *v7) {
    return mk_fn10(v0, v1, v2, v3, v4, v5, v6, v7);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_5exact_compare(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4, uint64_t v5) {
    return mk_fn12(v0, v1, v2, v3, v4, v5);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_5exact_average(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t *v4, uint64_t *v5, uint64_t *v6) {
    return mk_fn15(v0, v1, v2, v3, v4, v5, v6);
}
