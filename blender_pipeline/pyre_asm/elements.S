/* System V AMD64. Each optical model reads eight adjacent pixels of
 * advected density and the rows above and below. Arguments:
 * (center, above, below, red, green, blue, width). Width divisible by 8.
 * The scanline pointers alias at the image boundaries. No masked overreads.
 */
.intel_syntax noprefix
.section .rodata
.one: .float 1
.waterSlope: .float 24
.waterKey: .float -0.16
.waterSharp: .float 15
.waterDeep: .float 0.016, 0.24, 0.56
.waterEdge: .float 0.06, 0.79, 1.4
.waterSun:  .float 3.8, 5.8, 7.5
.galeSide: .float 3.4
.galeWrap: .float 0.38
.galeShade: .float 0.065,0.16,0.21
.galeSilver: .float 0.61,0.84,0.94
.galeLight: .float 0.52,1.7,1.19
.riftViolet: .float 0.28,0.009,1.68
.riftIce: .float 0.002,0.13,0.29
.riftCore: .float 0.0008,0.009,0.012
.text
.macro begin name
.p2align 5
.globl \name
.type \name,@function
\name:
    xor eax,eax
    vbroadcastss ymm15,DWORD PTR .one[rip]
    .Lread_\name:
    vmovups ymm0,YMMWORD PTR [rdi+rax*4]
    vmovups ymm1,YMMWORD PTR [rsi+rax*4]
    vmovups ymm2,YMMWORD PTR [rdx+rax*4]
.endm
/* Three spectral basis functions in ymm3..5. Keep linear highlights for bloom. */
.macro channel dst,index,a,b,c
    vbroadcastss ymm6,DWORD PTR \a+\index[rip]
    vbroadcastss ymm7,DWORD PTR \b+\index[rip]
    vbroadcastss ymm8,DWORD PTR \c+\index[rip]
    vmulps ymm6,ymm6,ymm3
    vfmadd231ps ymm6,ymm7,ymm4
    vfmadd231ps ymm6,ymm8,ymm5
    vmovups YMMWORD PTR [\dst+rax*4],ymm6
.endm
.macro finish name,a,b,c
    channel rcx,0,\a,\b,\c
    channel r8,4,\a,\b,\c
    channel r9,8,\a,\b,\c
    add eax,8
    cmp eax,DWORD PTR [rsp+8]
    jb .Lread_\name
    vzeroupper
    ret
.size \name,.-\name
.endm

/* Tidal glass. A self-shadowed transmissive body, slope-dependent
 * Fresnel approximation and a narrow overhead softbox reflection. */
begin tide_surface
    vsubps ymm1,ymm1,ymm2
    vmulps ymm2,ymm1,ymm1
    vbroadcastss ymm6,DWORD PTR .waterSlope[rip]
    vmulps ymm2,ymm2,ymm6
    vaddps ymm6,ymm2,ymm15
    vdivps ymm4,ymm2,ymm6
    vminps ymm3,ymm0,ymm15
    vmulps ymm3,ymm3,ymm3
    vbroadcastss ymm6,DWORD PTR .waterKey[rip]
    vsubps ymm1,ymm1,ymm6
    vmulps ymm1,ymm1,ymm1
    vbroadcastss ymm6,DWORD PTR .waterSharp[rip]
    vfnmadd213ps ymm1,ymm6,ymm15
    vxorps ymm7,ymm7,ymm7
    vmaxps ymm1,ymm1,ymm7
    vmulps ymm1,ymm1,ymm1
    vmulps ymm1,ymm1,ymm1
    vmulps ymm1,ymm1,ymm1
    vmulps ymm5,ymm4,ymm4
    vfmadd213ps ymm5,ymm5,ymm1
    vmulps ymm5,ymm5,ymm4
    vminps ymm0,ymm0,ymm15
    vmulps ymm5,ymm5,ymm0
    vmulps ymm4,ymm4,ymm0
    finish tide_surface,.waterDeep,.waterEdge,.waterSun

/* Silver mist. Use the signed directional derivative for grazing light
 * on sheared folds and the curvature for a cool rim. */
begin gale_scatter
    vaddps ymm5,ymm1,ymm2
    vsubps ymm5,ymm5,ymm0
    vsubps ymm5,ymm5,ymm0
    vmulps ymm5,ymm5,ymm5
    vsubps ymm1,ymm2,ymm1
    vbroadcastss ymm6,DWORD PTR .galeSide[rip]
    vbroadcastss ymm7,DWORD PTR .galeWrap[rip]
    vfmadd213ps ymm1,ymm6,ymm7
    vxorps ymm7,ymm7,ymm7
    vmaxps ymm1,ymm1,ymm7
    vminps ymm1,ymm1,ymm15
    vmulps ymm3,ymm0,ymm0
    vmulps ymm4,ymm1,ymm0
    vmulps ymm5,ymm5,ymm0
    finish gale_scatter,.galeShade,.galeSilver,.galeLight

/* Arcane discharge. Violet afterglow gives way to a blue-white core
 * at the seam. A fourth-power response confines cyan to the inner arc. */
begin rift_emission
    vmulps ymm3,ymm0,ymm0
    vmulps ymm4,ymm3,ymm3
    vmulps ymm5,ymm4,ymm4
    vsubps ymm1,ymm1,ymm2
    vfmadd231ps ymm3,ymm1,ymm1
    finish rift_emission,.riftViolet,.riftIce,.riftCore
.section .note.GNU-stack,"",@progbits
