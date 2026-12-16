/* Eight radial coordinates per pass at 2x sample density.
 * The signed distance to the sector bisector is positive on the
 * horizontal pair and negative on the vertical pair.
 * wheel_geometry(float* radius,float* diagonal,int count,float x,float y)
 * count is a multiple of eight. x,y denote the first sample centre. */
.intel_syntax noprefix
.section .rodata
.p2align 5
.lanes: .float 0,.5,1,1.5,2,2.5,3,3.5
.stride: .float 4
.abs: .long 0x7fffffff
.diagonal: .float 0.7071067812
.text
.p2align 5
.globl wheel_geometry
.type wheel_geometry,@function
wheel_geometry:
    vbroadcastss ymm0,xmm0
    vbroadcastss ymm1,xmm1
    vaddps ymm0,ymm0,[rip+.lanes]
    vbroadcastss ymm2,[rip+.stride]
    vbroadcastss ymm3,[rip+.abs]
    vbroadcastss ymm4,[rip+.diagonal]
    vmulps ymm5,ymm1,ymm1
    vandps ymm1,ymm1,ymm3
    xor eax,eax
.Lbatch:
    vmovaps ymm6,ymm0
    vfmadd213ps ymm6,ymm0,ymm5
    vsqrtps ymm6,ymm6
    vandps ymm7,ymm0,ymm3
    vsubps ymm7,ymm7,ymm1
    vmulps ymm7,ymm7,ymm4
    vmovups [rdi+rax*4],ymm6
    vmovups [rsi+rax*4],ymm7
    vaddps ymm0,ymm0,ymm2
    add eax,8
    cmp eax,edx
    jb .Lbatch
    vzeroupper
    ret
.size wheel_geometry,.-wheel_geometry
.section .note.GNU-stack,"",@progbits
