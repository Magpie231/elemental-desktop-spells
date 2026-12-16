/* Pyre | x86-64 SysV ABI, GNU assembler, Intel syntax.
 * Cell = {horizontal velocity, vertical velocity, heat, soot}.
 * Positions are in grid pixels, velocities in grid pixels per 1/60 s.
 * The host owns the zero-valued one-cell border and splits rows across cores.
 */
.intel_syntax noprefix
.section .rodata
.p2align 5
.one:       .float 1,1,1,1
.decay:     .float 0.965,0.965,0.972,0.974
.cool:      .float 0,0,0.014,0.0025
.minCell:   .float -36,-36,0,0
.maxCell:   .float 36,36,2.85,1.7
.hotLift:   .float 0,-0.36,0,0.011
.sootLift:  .float 0,-0.105,0,0
.stir:      .float 0.66,0.66,0,0
.grav:      .float 0.082
.red:       .float 4.1
.green:     .float 0.286
.blue:      .float 0.0035
.text
.p2align 5
.globl pyre_advect
.type pyre_advect,@function
/* void pyre_advect(const Cell *src, Cell *dstRow, const Cell *curlRow,
 *                   int width, int height, int y, float scale)
 * Semi-Lagrangian backtrace. Fetch four cells at the departure point and
 * apply combustion, buoyancy and the divergence-free forcing field.
 */
pyre_advect:
    movsxd rcx, ecx
    movsxd r9, r9d
    mov rax, r9
    imul rax, rcx
    shl rax, 4
    lea r10, [rdi+rax]
    vmovd xmm1, ecx
    vpinsrd xmm1, xmm1, r8d, 1
    vcvtdq2ps xmm1, xmm1
    vsubps xmm1, xmm1, XMMWORD PTR .one[rip]
    vsubps xmm1, xmm1, XMMWORD PTR .one[rip]
    vbroadcastss xmm0, xmm0
    vmulps xmm12, xmm0, XMMWORD PTR .hotLift[rip]
    vblendps xmm12, xmm12, XMMWORD PTR .hotLift[rip], 8
    vmulps xmm13, xmm0, XMMWORD PTR .sootLift[rip]
    vmulps xmm14, xmm0, XMMWORD PTR .stir[rip]
    mov r8, rcx
    shl r8, 4
    sub r8, 16
    mov rax, 16
    vxorps xmm15, xmm15, xmm15
    vmovd xmm11, r9d
    vpslldq xmm11, xmm11, 4
    vcvtdq2ps xmm11, xmm11
    mov r9d, 1
    vmovd xmm10, r9d
    vcvtdq2ps xmm10, xmm10
.p2align 5
.cell:
    vaddps xmm11, xmm11, xmm10
    vsubps xmm2, xmm11, XMMWORD PTR [r10+rax]
    vmaxps xmm2, xmm2, xmm15
    vminps xmm2, xmm2, xmm1
    vcvttps2dq xmm3, xmm2
    vpextrd r9d, xmm3, 1
    imul r9, rcx
    vmovd r11d, xmm3
    add r9, r11
    shl r9, 4
    add r9, rdi
    vcvtdq2ps xmm3, xmm3
    vsubps xmm2, xmm2, xmm3
    vpermilps xmm3, xmm2, 0
    vpermilps xmm2, xmm2, 0x55
    vmovups xmm4, XMMWORD PTR [r9]
    vmovups xmm5, XMMWORD PTR [r9+16]
    vmovups xmm6, XMMWORD PTR [r9+r8+16]
    vmovups xmm7, XMMWORD PTR [r9+r8+32]
    vsubps xmm5, xmm5, xmm4
    vsubps xmm7, xmm7, xmm6
    vfmadd231ps xmm4, xmm5, xmm3
    vfmadd231ps xmm6, xmm7, xmm3
    vsubps xmm6, xmm6, xmm4
    vfmadd231ps xmm4, xmm6, xmm2
    vpermilps xmm5, xmm4, 0xaa
    vpermilps xmm6, xmm4, 0xff
    vmulps xmm4, xmm4, XMMWORD PTR .decay[rip]
    vsubps xmm4, xmm4, XMMWORD PTR .cool[rip]
    vfmadd231ps xmm4, xmm5, xmm12
    vfmadd231ps xmm4, xmm6, xmm13
    vfmadd231ps xmm4, xmm14, XMMWORD PTR [rdx+rax]
    vmaxps xmm4, xmm4, XMMWORD PTR .minCell[rip]
    vminps xmm4, xmm4, XMMWORD PTR .maxCell[rip]
    vmovups XMMWORD PTR [rsi+rax], xmm4
    add rax, 16
    cmp rax, r8
    jb .cell
    ret
.size pyre_advect,.-pyre_advect

/* Radiance from eight temperatures at a time. Increasing powers shift
 * the spectrum from red coals to amber, lemon and near-white ignition.
 * No clamping before bloom. n must be a positive multiple of eight.
 * void pyre_radiance(const float *heat, float *r, float *g, float *b, int n) */
.p2align 5
.globl pyre_radiance
.type pyre_radiance,@function
pyre_radiance:
    vbroadcastss ymm8, DWORD PTR .red[rip]
    vbroadcastss ymm9, DWORD PTR .green[rip]
    vbroadcastss ymm10, DWORD PTR .blue[rip]
    xor eax,eax
.rad:
    vmovups ymm0,YMMWORD PTR [rdi+rax*4]
    vmulps ymm1,ymm0,ymm0
    vmulps ymm2,ymm1,ymm1
    vmulps ymm3,ymm2,ymm1
    vmulps ymm1,ymm1,ymm8
    vmulps ymm2,ymm2,ymm9
    vmulps ymm3,ymm3,ymm10
    vmovups YMMWORD PTR [rsi+rax*4],ymm1
    vmovups YMMWORD PTR [rdx+rax*4],ymm2
    vmovups YMMWORD PTR [rcx+rax*4],ymm3
    add eax,8
    cmp eax,r8d
    jb .rad
    vzeroupper
    ret
.size pyre_radiance,.-pyre_radiance

/* Cinders in reference pixels. Each vector holds x,y,vx,vy. Air drag
 * entrains them in the local flow, while heavy fragments fall sooner.
 * void pyre_cinder(float *state, const float *air, float coupling, float weight) */
.p2align 5
.globl pyre_cinder
.type pyre_cinder,@function
pyre_cinder:
    vmovups xmm2, XMMWORD PTR [rdi]
    vmovq xmm3, QWORD PTR [rsi]
    vmovhlps xmm4, xmm2, xmm2
    vsubps xmm3, xmm3, xmm4
    vbroadcastss xmm0, xmm0
    vfmadd231ps xmm4, xmm0, xmm3
    vmulss xmm1, xmm1, DWORD PTR .grav[rip]
    vpslldq xmm1, xmm1, 4
    vaddps xmm4, xmm4, xmm1
    vaddps xmm2, xmm2, xmm4
    vmovlhps xmm2, xmm2, xmm4
    vmovups XMMWORD PTR [rdi], xmm2
    ret
.size pyre_cinder,.-pyre_cinder

.section .rodata
.quarter: .float 0.25
.push:    .float 0.24
.feed:    .float 0.041
.hotCap:  .float 2.8
.ashCap:  .float 1.5
.text
/* Jacobi pressure solve. Inputs point at the first interior pixel.
 * Pressure and output are distinct. Overlap the last vector by two
 * values to leave the boundary cells untouched, including at small sizes.
 * void pyre_pressure(const float *p,const float *div,float *out,int width) */
.p2align 5
.globl pyre_pressure
.type pyre_pressure,@function
pyre_pressure:
    vbroadcastss ymm5,DWORD PTR .quarter[rip]
    movsxd rcx,ecx
    shl rcx,2
    mov r8,rdi
    sub r8,rcx
    lea r9,[rdi+rcx]
    sub rcx,40
    xor eax,eax
.jacobi:
    vmovups ymm0,YMMWORD PTR [rdi+rax-4]
    vaddps ymm0,ymm0,YMMWORD PTR [rdi+rax+4]
    vmovups ymm1,YMMWORD PTR [r8+rax]
    vaddps ymm1,ymm1,YMMWORD PTR [r9+rax]
    vaddps ymm2,ymm0,ymm1
    vsubps ymm2,ymm2,YMMWORD PTR [rsi+rax]
    vmulps ymm2,ymm2,ymm5
    vmovups YMMWORD PTR [rdx+rax],ymm2
    cmp rax,rcx
    je .pressure_done
    add rax,32
    cmp rax,rcx
    cmova rax,rcx
    jmp .jacobi
.pressure_done:
    vzeroupper
    ret
.size pyre_pressure,.-pyre_pressure

/* Compact vortex emitter. Rotate the normalized radius by a quarter
 * turn for tangential momentum and weight it by max(1-r^2,0)^2.
 * void pyre_inject(Cell *row,int count,const Cell *source,
 *                  float u,float v,float du,float spin) */
.p2align 5
.globl pyre_inject
.type pyre_inject,@function
pyre_inject:
    vmovups xmm4,XMMWORD PTR [rdx]
    vxorps xmm15,xmm15,xmm15
    vmovss xmm5,DWORD PTR .one[rip]
    vfnmadd231ss xmm5,xmm1,xmm1
    vdivss xmm3,xmm3,DWORD PTR .push[rip]  /* spin is added independently of drag */
    vmulss xmm6,xmm1,xmm3
    vsubss xmm6,xmm4,xmm6
    vpermilps xmm7,xmm4,0x55
    vpermilps xmm8,xmm4,0xaa
    vpermilps xmm9,xmm4,0xff
.emit_pixel:
    vmovaps xmm10,xmm5
    vfnmadd231ss xmm10,xmm0,xmm0
    vucomiss xmm10,xmm15
    jbe .outside
    vmulss xmm10,xmm10,xmm10
    vmovaps xmm11,xmm7
    vfmadd231ss xmm11,xmm0,xmm3
    vunpcklps xmm11,xmm6,xmm11
    vmovups xmm12,XMMWORD PTR [rdi]
    vsubps xmm11,xmm11,xmm12
    vmulss xmm13,xmm10,DWORD PTR .push[rip]
    vbroadcastss xmm13,xmm13
    vfmadd213ps xmm11,xmm13,xmm12
    vpermilps xmm13,xmm12,0xaa
    vmulss xmm14,xmm8,xmm10
    vmaxss xmm13,xmm13,xmm14
    vfmadd231ss xmm13,xmm14,DWORD PTR .feed[rip]
    vminss xmm13,xmm13,DWORD PTR .hotCap[rip]
    vpermilps xmm12,xmm12,0xff
    vfmadd231ss xmm12,xmm9,xmm10
    vminss xmm12,xmm12,DWORD PTR .ashCap[rip]
    vunpcklps xmm13,xmm13,xmm12
    vmovlhps xmm11,xmm11,xmm13
    vmovups XMMWORD PTR [rdi],xmm11
.outside:
    vaddss xmm0,xmm0,xmm2
    add rdi,16
    dec esi
    jg .emit_pixel
    ret
.size pyre_inject,.-pyre_inject

.section .rodata
.half: .float 0.5
.byteMax: .float 255
.minAlpha: .float 0.001960784314
.text
/* Scene-linear RGB and minimum opacity -> straight RGBA8.
 * Compress highlights before display encoding. Alpha must be at least
 * the brightest component for the unassociated colour to fit in a byte.
 * void pyre_resolve(const Composite *row, uint8_t *rgba, int count) */
.p2align 5
.globl pyre_resolve
.type pyre_resolve,@function
pyre_resolve:
    vmovups xmm8,XMMWORD PTR .one[rip]
    vbroadcastss xmm9,DWORD PTR .half[rip]
    vbroadcastss xmm10,DWORD PTR .byteMax[rip]
    vbroadcastss xmm11,DWORD PTR .minAlpha[rip]
    test edx,edx
    jle .resolved
.resolve:
    vmovups xmm0,XMMWORD PTR [rdi]
    vaddps xmm1,xmm0,xmm8
    vdivps xmm1,xmm0,xmm1
    vsqrtps xmm1,xmm1
    vblendps xmm1,xmm1,xmm0,8
    vpermilps xmm2,xmm1,0x4e
    vmaxps xmm2,xmm1,xmm2
    vpermilps xmm3,xmm2,0xb1
    vmaxps xmm2,xmm2,xmm3
    vcmpps xmm3,xmm11,xmm2,2     /* round-to-zero alpha implies transparent black */
    vmaxps xmm2,xmm2,xmm11
    vblendps xmm1,xmm1,xmm2,8
    vblendps xmm2,xmm2,xmm8,8
    vdivps xmm1,xmm1,xmm2
    vfmadd213ps xmm1,xmm10,xmm9
    vandps xmm1,xmm1,xmm3
    vcvttps2dq xmm1,xmm1
    vpackusdw xmm1,xmm1,xmm1
    vpackuswb xmm1,xmm1,xmm1
    vmovd DWORD PTR [rsi],xmm1
    add rsi,4
    add rdi,16
    dec edx
    jnz .resolve
.resolved:
    ret
.size pyre_resolve,.-pyre_resolve
.section .note.GNU-stack,"",@progbits
