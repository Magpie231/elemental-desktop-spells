/* Confluence. SIMD ray/sphere shading in linear light, in groups of eight.
 * r2 is squared projected radius, field is a moving signed surface potential.
 * Return three independent optical layers so the host can disperse their hues.
 * void orb_layers(r2,field,transmission,filament,limb,int count)
 */
.intel_syntax noprefix
.section .rodata
.one: .float 1
.soft: .float 0.068
.fall: .float 22
.focus: .float 55
.limb: .float 74
.scale: .float 0.38
.key: .float 0.32
.text
.p2align 5
.globl orb_layers
.type orb_layers,@function
orb_layers:
    vbroadcastss ymm15,DWORD PTR .one[rip]
    vbroadcastss ymm14,DWORD PTR .soft[rip]
    vbroadcastss ymm13,DWORD PTR .fall[rip]
    vbroadcastss ymm12,DWORD PTR .focus[rip]
    vbroadcastss ymm11,DWORD PTR .limb[rip]
    vbroadcastss ymm10,DWORD PTR .scale[rip]
    vbroadcastss ymm9,DWORD PTR .key[rip]
    vxorps ymm8,ymm8,ymm8
    xor eax,eax
.Lorb:
    vmovups ymm0,[rdi+rax*4]
    vmovups ymm1,[rsi+rax*4]
    vsubps ymm2,ymm15,ymm0
    vfmadd231ps ymm2,ymm1,ymm14
    vmaxps ymm3,ymm2,ymm8
    vsqrtps ymm3,ymm3
    /* Transmission along the chord. */
    vmulps ymm4,ymm1,ymm1
    vfmadd213ps ymm4,ymm10,ymm9
    vmulps ymm4,ymm4,ymm3
    vmovups [rdx+rax*4],ymm4
    /* High-energy filaments at folds in the distorted potential. */
    vfmadd231ps ymm1,ymm10,ymm3
    vmulps ymm1,ymm1,ymm1
    vfmadd213ps ymm1,ymm12,ymm15
    vdivps ymm4,ymm3,ymm1
    vmovups [rcx+rax*4],ymm4
    /* Narrow chromosphere plus the extended inverse-square halo. */
    vmulps ymm2,ymm2,ymm2
    vmulps ymm4,ymm2,ymm11
    vfmadd213ps ymm4,ymm11,ymm15
    vdivps ymm4,ymm15,ymm4
    vfmadd213ps ymm2,ymm13,ymm15
    vdivps ymm2,ymm9,ymm2
    vaddps ymm4,ymm4,ymm2
    vmovups [r8+rax*4],ymm4
    add eax,8
    cmp eax,r9d
    jb .Lorb
    vzeroupper
    ret
.size orb_layers,.-orb_layers

/* Convert a premultiplied linear pixel to four half floats. Input alpha is
 * a lower bound. Preserve super-white values, compress above reference white
 * towards the selected scRGB peak. peak and white are in 80 nit units.
 * void scene_half(Composite*,half*,int,float peak,float white)
 */
.p2align 5
.globl scene_half
.type scene_half,@function
scene_half:
    vbroadcastss xmm0,xmm0
    vbroadcastss xmm1,xmm1
    vsubps xmm0,xmm0,xmm1
    vxorps xmm8,xmm8,xmm8
    vbroadcastss xmm9,DWORD PTR .one[rip]
.Lhalf:
    vmovups xmm2,[rdi]
    vpermilps xmm3,xmm2,0x4e
    vmaxps xmm3,xmm3,xmm2
    vpermilps xmm4,xmm3,0xb1
    vmaxps xmm3,xmm3,xmm4
    vminps xmm3,xmm3,xmm9
    vmulps xmm2,xmm2,xmm1
    vsubps xmm4,xmm2,xmm1
    vmaxps xmm4,xmm4,xmm8
    vminps xmm2,xmm2,xmm1
    vaddps xmm5,xmm4,xmm0
    vdivps xmm4,xmm4,xmm5
    vfmadd231ps xmm2,xmm4,xmm0
    vblendps xmm2,xmm2,xmm3,8
    vcvtps2ph xmm3,xmm2,0
    vmovq [rsi],xmm3
    add rdi,16
    add rsi,8
    dec edx
    jnz .Lhalf
    ret
.size scene_half,.-scene_half
.section .note.GNU-stack,"",@progbits
