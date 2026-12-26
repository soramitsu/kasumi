	.build_version macos, 27, 3	sdk_version 27, 3
	.section	__TEXT,__text,regular,pure_instructions
	.globl	_makoto_5repro_6bounds_plain    ; -- Begin function makoto_5repro_6bounds_plain
	.p2align	2
_makoto_5repro_6bounds_plain:           ; @makoto_5repro_6bounds_plain
	.cfi_startproc
; %bb.0:
	ldp	x8, x9, [x0]
	mov	w10, w1
	mov	x11, x10
	cmp	x9, x10
	b.ls	LBB0_3
; %bb.1:
	ldrb	w11, [x8, x11]
	add	x10, x10, #1
	cmp	x10, x9
	b.hs	LBB0_4
LBB0_2:
	ldrb	w8, [x8, x10]
	orr	x0, x11, x8, lsl #8
	ret
LBB0_3:
	cmp	x9, #1
	csinc	x11, x9, xzr, hi
	udiv	w12, w1, w11
	msub	w11, w12, w11, w1
	ldrb	w11, [x8, x11]
	add	x10, x10, #1
	cmp	x10, x9
	b.lo	LBB0_2
LBB0_4:
	cmp	x9, #1
	csinc	x9, x9, xzr, hi
	udiv	x12, x10, x9
	msub	x10, x12, x9, x10
	ldrb	w8, [x8, x10]
	orr	x0, x11, x8, lsl #8
	ret
	.cfi_endproc
                                        ; -- End function
	.globl	_makoto_5repro_6bounds_wrapping ; -- Begin function makoto_5repro_6bounds_wrapping
	.p2align	2
_makoto_5repro_6bounds_wrapping:        ; @makoto_5repro_6bounds_wrapping
	.cfi_startproc
; %bb.0:
	ldr	x9, [x0, #8]
	add	x8, x1, #2
	cmp	x8, x9
	b.ls	LBB1_2
; %bb.1:
	mov	x0, #0                          ; =0x0
	ret
LBB1_2:
	ldr	x8, [x0]
	mov	x10, x1
	cmp	x1, x9
	b.hs	LBB1_5
; %bb.3:
	ldrb	w10, [x8, x10]
	add	x11, x1, #1
	cmp	x11, x9
	b.hs	LBB1_6
LBB1_4:
	ldrb	w8, [x8, x11]
	orr	x0, x10, x8, lsl #8
	ret
LBB1_5:
	cmp	x9, #1
	csinc	x10, x9, xzr, hi
	udiv	x11, x1, x10
	msub	x10, x11, x10, x1
	ldrb	w10, [x8, x10]
	add	x11, x1, #1
	cmp	x11, x9
	b.lo	LBB1_4
LBB1_6:
	cmp	x9, #1
	csinc	x9, x9, xzr, hi
	udiv	x12, x11, x9
	msub	x11, x12, x9, x11
	ldrb	w8, [x8, x11]
	orr	x0, x10, x8, lsl #8
	ret
	.cfi_endproc
                                        ; -- End function
	.globl	_makoto_5repro_6bounds_guarded  ; -- Begin function makoto_5repro_6bounds_guarded
	.p2align	2
_makoto_5repro_6bounds_guarded:         ; @makoto_5repro_6bounds_guarded
	.cfi_startproc
; %bb.0:
	ldr	x9, [x0, #8]
	mov	w8, w1
	add	x10, x8, #2
	cmp	x10, x9
	b.ls	LBB2_2
; %bb.1:
	mov	x0, #0                          ; =0x0
	ret
LBB2_2:
	ldr	x9, [x0]
	ldrh	w0, [x9, x8]
	ret
	.cfi_endproc
                                        ; -- End function
.subsections_via_symbols
