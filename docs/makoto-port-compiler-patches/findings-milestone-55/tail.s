	.build_version macos, 27, 3	sdk_version 27, 3
	.section	__TEXT,__text,regular,pure_instructions
	.globl	_makoto_5repro_4tail_direct     ; -- Begin function makoto_5repro_4tail_direct
	.p2align	2
_makoto_5repro_4tail_direct:            ; @makoto_5repro_4tail_direct
	.cfi_startproc
; %bb.0:
	ldp	x8, x9, [x0]
	cmp	x1, x9
	b.hs	LBB0_4
; %bb.1:
	ldrb	w10, [x8, x1]
	cbz	w10, LBB0_3
LBB0_2:
	mov	w0, #0                          ; =0x0
	ret
LBB0_3:
	add	x1, x1, #1
	sub	x10, x9, x1
	cmp	x10, #17
	b.hs	LBB0_10
LBB0_4:
	cmp	x1, x9
	csel	x9, x1, x9, hi
	b.hs	LBB0_8
; %bb.5:
	add	x8, x8, x1
	sub	x9, x9, x1
LBB0_6:                                 ; =>This Inner Loop Header: Depth=1
	ldrb	w10, [x8], #1
	cbnz	w10, LBB0_2
; %bb.7:                                ;   in Loop: Header=BB0_6 Depth=1
	subs	x9, x9, #1
	b.ne	LBB0_6
LBB0_8:
	mov	w0, #1                          ; =0x1
	ret
LBB0_9:                                 ;   in Loop: Header=BB0_10 Depth=1
	cmp	x10, #16
	b.ls	LBB0_4
LBB0_10:                                ; =>This Loop Header: Depth=1
                                        ;     Child Loop BB0_12 Depth 2
	add	x10, x8, x1
	ldp	x11, x10, [x10]
	orr	x10, x10, x11
	cbnz	x10, LBB0_4
; %bb.11:                               ;   in Loop: Header=BB0_10 Depth=1
	add	x1, x1, #16
	sub	x10, x9, x1
	cmp	x10, #65
	b.lo	LBB0_9
LBB0_12:                                ;   Parent Loop BB0_10 Depth=1
                                        ; =>  This Inner Loop Header: Depth=2
	add	x11, x8, x1
	ldp	q0, q1, [x11, #32]
	ldp	q2, q3, [x11]
	orr.16b	v1, v3, v1
	orr.16b	v0, v2, v0
	orr.16b	v0, v0, v1
	ext.16b	v1, v0, v0, #8
	orr.8b	v0, v0, v1
	fmov	x11, d0
	cbnz	x11, LBB0_9
; %bb.13:                               ;   in Loop: Header=BB0_12 Depth=2
	add	x1, x1, #64
	sub	x10, x10, #64
	cmp	x10, #65
	b.hs	LBB0_12
	b	LBB0_9
	.cfi_endproc
                                        ; -- End function
	.globl	_makoto_5repro_4tail_local      ; -- Begin function makoto_5repro_4tail_local
	.p2align	2
_makoto_5repro_4tail_local:             ; @makoto_5repro_4tail_local
	.cfi_startproc
; %bb.0:
	ldr	x8, [x0, #8]
	cmp	x1, x8
	csel	x9, x1, x8, hi
	b.hs	LBB1_4
; %bb.1:
	ldr	x8, [x0]
	add	x8, x8, x1
	sub	x9, x9, x1
LBB1_2:                                 ; =>This Inner Loop Header: Depth=1
	ldrb	w10, [x8], #1
	cbnz	w10, LBB1_5
; %bb.3:                                ;   in Loop: Header=BB1_2 Depth=1
	subs	x9, x9, #1
	b.ne	LBB1_2
LBB1_4:
	mov	w0, #1                          ; =0x1
	ret
LBB1_5:
	mov	w0, #0                          ; =0x0
	ret
	.cfi_endproc
                                        ; -- End function
.subsections_via_symbols
