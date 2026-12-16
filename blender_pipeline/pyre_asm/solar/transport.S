/* SIMD arithmetic over packed XY velocity + temperature and optical depth.
 * One input row contains a multiple of 16 cells. System V AMD64. */
.intel_syntax noprefix
.text
.p2align 5
.globl solar_pack8
.type solar_pack8,@function
solar_pack8:
    test edx,edx
    jz 2f
1:
    vmovups ymm0,[rdi]
    vmovups ymm1,[rdi+32]
    vmovups ymm2,[rdi+64]
    vmovups ymm3,[rdi+96]
    vcvtps2ph XMMWORD PTR [rsi],ymm0,0
    vcvtps2ph XMMWORD PTR [rsi+16],ymm1,0
    vcvtps2ph XMMWORD PTR [rsi+32],ymm2,0
    vcvtps2ph XMMWORD PTR [rsi+48],ymm3,0
    add rdi,128
    add rsi,64
    sub edx,8
    ja 1b
2:  vzeroupper
    ret
.size solar_pack8,.-solar_pack8

.p2align 5
.globl solar_pack16
.type solar_pack16,@function
solar_pack16:
    test edx,edx
    jz 2f
1:
    vmovups zmm0,[rdi]
    vmovups zmm1,[rdi+64]
    vmovups zmm2,[rdi+128]
    vmovups zmm3,[rdi+192]
    vcvtps2ph YMMWORD PTR [rsi],zmm0,0
    vcvtps2ph YMMWORD PTR [rsi+32],zmm1,0
    vcvtps2ph YMMWORD PTR [rsi+64],zmm2,0
    vcvtps2ph YMMWORD PTR [rsi+96],zmm3,0
    add rdi,256
    add rsi,128
    sub edx,16
    ja 1b
2:  vzeroupper
    ret
.size solar_pack16,.-solar_pack16

/* Unclamped HDR export for FFmpeg's planar RGB float input. Packed RGBA16F
 * to G, B and R float planes. The opaque pass guarantees alpha is one.
 * rdi input, rsi/rdx/rcx output planes, r8d pixels (multiple of 16).
 * The 256-bit path pairs half pixels before permuting complete dwords. */
.section .rodata
.p2align 6
.gb_words:
    .short 1,5,9,13,17,21,25,29,33,37,41,45,49,53,57,61
    .short 2,6,10,14,18,22,26,30,34,38,42,46,50,54,58,62
.r_words:
    .short 0,4,8,12,16,20,24,28,32,36,40,44,48,52,56,60
    .zero 32
.gbr_bytes:
    .byte 2,3,10,11,4,5,12,13,0,1,8,9,6,7,14,15
    .byte 2,3,10,11,4,5,12,13,0,1,8,9,6,7,14,15
.pair_order:
    .long 0,4,1,5,2,6,3,7
.text
.p2align 5
.globl solar_gbr8
.type solar_gbr8,@function
solar_gbr8:
    test r8d,r8d
    jz 2f
    vmovdqa ymm7,[rip+.gbr_bytes]
    vmovdqa ymm6,[rip+.pair_order]
1:
    vmovdqu ymm0,[rdi]
    vmovdqu ymm1,[rdi+32]
    vpshufb ymm0,ymm0,ymm7
    vpshufb ymm1,ymm1,ymm7
    vpunpckldq ymm2,ymm0,ymm1
    vpunpckhdq ymm3,ymm0,ymm1
    vpermd ymm2,ymm6,ymm2
    vpermd ymm3,ymm6,ymm3
    vextracti128 xmm4,ymm2,1
    vcvtph2ps ymm0,xmm2
    vcvtph2ps ymm1,xmm4
    vcvtph2ps ymm5,xmm3
    vmovups [rsi],ymm0
    vmovups [rdx],ymm1
    vmovups [rcx],ymm5
    add rdi,64
    add rsi,32
    add rdx,32
    add rcx,32
    sub r8d,8
    ja 1b
2:  vzeroupper
    ret
.size solar_gbr8,.-solar_gbr8

.p2align 5
.globl solar_gbr16
.type solar_gbr16,@function
solar_gbr16:
    test r8d,r8d
    jz 2f
    vmovdqa64 zmm4,[rip+.gb_words]
    vmovdqa64 zmm6,[rip+.r_words]
1:
    vmovdqu64 zmm0,[rdi]
    vmovdqu64 zmm1,[rdi+64]
    vmovdqa64 zmm3,zmm4
    vpermi2w zmm3,zmm0,zmm1
    vpermt2w zmm0,zmm6,zmm1
    vextracti64x4 ymm5,zmm3,1
    vcvtph2ps zmm2,ymm3
    vcvtph2ps zmm1,ymm5
    vcvtph2ps zmm3,ymm0
    vmovups [rsi],zmm2
    vmovups [rdx],zmm1
    vmovups [rcx],zmm3
    add rdi,128
    add rsi,64
    add rdx,64
    add rcx,64
    sub r8d,16
    ja 1b
2:  vzeroupper
    ret
.size solar_gbr16,.-solar_gbr16

/* A travelling blast front entrains gas and clears its wake. Input is the
 * interior of one row (aligned width, border is restored by the host).
 * rdi cells, esi count, xmm0 initial dx, xmm1 dy, xmm2 front radius,
 * xmm3 pixels per reference pixel. Per cell compute:
 *   w = max(0, 1 - ((d-R)/(58*s))^2)^2
 *   keep = clamp(1 + (d-R)/(78*s), 0, 1)
 *   velocity += 11*s*w * delta/d, heat & soot *= keep.
 * Four lanes per cell keep the entire operation contiguous. */
.section .rodata
.p2align 6
.inc: .float 0,0,0,0, 1,1,1,1, 2,2,2,2, 3,3,3,3
.xy:  .float 1,1,0,0, 1,1,0,0, 1,1,0,0, 1,1,0,0
.ones: .float 1
.two: .float 2
.four: .float 4
.width: .float 58
.wake: .float 78
.kick: .float 11
.text
.macro FRONT name, reg, stride, inc
.p2align 5
.globl \name
.type \name,@function
\name:
    test esi,esi
    jle 2f
    vbroadcastss \reg\()0,xmm0
    vbroadcastss \reg\()1,xmm1
    vbroadcastss \reg\()2,xmm2
    vbroadcastss \reg\()3,xmm3
    vbroadcastss \reg\()4,DWORD PTR .ones[rip]
    vbroadcastss \reg\()5,DWORD PTR .width[rip]
    vbroadcastss \reg\()6,DWORD PTR .wake[rip]
    vbroadcastss \reg\()7,DWORD PTR .kick[rip]
    vbroadcastss \reg\()8,DWORD PTR \inc[rip]
    vmulps \reg\()5,\reg\()5,\reg\()3
    vmulps \reg\()6,\reg\()6,\reg\()3
    vdivps \reg\()5,\reg\()4,\reg\()5
    vdivps \reg\()6,\reg\()4,\reg\()6
    vmulps \reg\()7,\reg\()7,\reg\()3
    vaddps \reg\()0,\reg\()0,[rip+.inc]
    vxorps \reg\()9,\reg\()9,\reg\()9
    vmovaps \reg\()10,[rip+.xy]
    vmulps \reg\()11,\reg\()1,\reg\()1
    vaddps \reg\()11,\reg\()11,\reg\()4
1:
    vmovaps \reg\()12,\reg\()11
    vfmadd231ps \reg\()12,\reg\()0,\reg\()0
    vsqrtps \reg\()12,\reg\()12
    vsubps \reg\()13,\reg\()12,\reg\()2
    vmulps \reg\()14,\reg\()13,\reg\()5
    vfmadd132ps \reg\()13,\reg\()4,\reg\()6
    vfnmadd213ps \reg\()14,\reg\()14,\reg\()4
    vmaxps \reg\()13,\reg\()13,\reg\()10
    vminps \reg\()13,\reg\()13,\reg\()4
    vmaxps \reg\()14,\reg\()14,\reg\()9
    vmulps \reg\()13,\reg\()13,[rdi]
    vmulps \reg\()14,\reg\()14,\reg\()14
    vmulps \reg\()14,\reg\()14,\reg\()7
    vdivps \reg\()14,\reg\()14,\reg\()12
    vunpcklps \reg\()15,\reg\()0,\reg\()1
    vmulps \reg\()15,\reg\()15,\reg\()10
    vfmadd231ps \reg\()13,\reg\()14,\reg\()15
    vmovups [rdi],\reg\()13
    vaddps \reg\()0,\reg\()0,\reg\()8
    add rdi,16*\stride
    sub esi,\stride
    jg 1b
2:  vzeroupper
    ret
.size \name,.-\name
.endm
FRONT solar_front8,ymm,2,.two
FRONT solar_front16,zmm,4,.four

/* In-place inclusive scan of 16x16-tile population counts into end offsets.
 * rdi: counts, esi: length, edx: first list word. Return final cursor.
 * Each local scan is independent. Carry only its sum to the next cache line. */
.p2align 5
.globl solar_ends16
.type solar_ends16,@function
solar_ends16:
    vpxord zmm5,zmm5,zmm5
    vpbroadcastd zmm3,edx
    cmp esi,16
    jb 2f
.p2align 5
1:
    vmovdqu32 zmm0,[rdi]
    valignd zmm1,zmm0,zmm5,15
    vpaddd zmm0,zmm0,zmm1
    valignd zmm1,zmm0,zmm5,14
    vpaddd zmm0,zmm0,zmm1
    valignd zmm1,zmm0,zmm5,12
    vpaddd zmm0,zmm0,zmm1
    valignd zmm1,zmm0,zmm5,8
    vpaddd zmm0,zmm0,zmm1
    valignd zmm1,zmm0,zmm0,15
    vpaddd zmm0,zmm0,zmm3
    vpbroadcastd zmm1,xmm1
    vmovdqu32 [rdi],zmm0
    vpaddd zmm3,zmm3,zmm1
    add rdi,64
    sub esi,16
    cmp esi,16
    jae 1b
2:
    vmovd eax,xmm3
    vzeroupper
    test esi,esi
    jz 4f
3:
    add eax,[rdi]
    mov [rdi],eax
    add rdi,4
    sub esi,1
    jnz 3b
4:
    ret
.size solar_ends16,.-solar_ends16

.p2align 5
.globl solar_ends8
.type solar_ends8,@function
solar_ends8:
    vmovd xmm3,edx
    vpbroadcastd ymm3,xmm3
    cmp esi,8
    jb 2f
.p2align 5
1:
    vmovdqu ymm0,[rdi]
    vpslldq ymm1,ymm0,4
    vpaddd ymm0,ymm0,ymm1
    vpslldq ymm1,ymm0,8
    vpaddd ymm0,ymm0,ymm1
    vpshufd ymm1,ymm0,255
    vperm2i128 ymm1,ymm1,ymm1,8
    vpaddd ymm0,ymm0,ymm1
    vpshufd ymm1,ymm0,255
    vpaddd ymm0,ymm0,ymm3
    vperm2i128 ymm1,ymm1,ymm1,17
    vmovdqu [rdi],ymm0
    vpaddd ymm3,ymm3,ymm1
    add rdi,32
    sub esi,8
    cmp esi,8
    jae 1b
2:
    vmovd eax,xmm3
    vzeroupper
    test esi,esi
    jz 4f
3:
    add eax,[rdi]
    mov [rdi],eax
    add rdi,4
    sub esi,1
    jnz 3b
4:
    ret
.size solar_ends8,.-solar_ends8
.section .note.GNU-stack,"",@progbits
