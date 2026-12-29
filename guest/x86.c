// Freestanding test of what only x86_64 Linux has (no libc): arch_prctl's FS and GS, and
// a signal's frame, whose saved registers and vector state the handler may read and
// change. ART keeps its Thread in GS.

typedef unsigned long u64;
typedef unsigned int u32;
typedef unsigned char u8;
typedef long i64;

#include "arch.h"
#define sys(...) sys6_(__VA_ARGS__, 0, 0, 0, 0, 0, 0)
#define sys6_(n, a, b, c, d, e, f, ...) sys6(n, (i64)(a), (i64)(b), (i64)(c), (i64)(d), (i64)(e), (i64)(f))
#define NR_write 64
#define NR_exit_group 94
#define NR_futex 98
#define NR_kill 129
#define NR_rt_sigaction 134
#define NR_getpid 172
#define NR_mmap 222
#define NR_clone 220
#define NR_wait4 260

static int failures;
static void puts_(const char *s) { u64 n = 0; while (s[n]) n++; sys(NR_write, 1, s, n); }
static void check(int ok, const char *name) { puts_(ok ? "ok   " : "FAIL "), puts_(name), puts_("\n"); failures += !ok; }

#define SET_GS 0x1001
#define SET_FS 0x1002
#define GET_FS 0x1003
#define GET_GS 0x1004
static i64 arch_prctl(int what, void *p) { return x86_64_syscall(158, what, (i64)p, 0, 0, 0, 0); }
static u64 gs_word(void) { u64 v; __asm__ volatile("movq %%gs:8, %0" : "=r"(v)); return v; }
static u64 fs_word(void) { u64 v; __asm__ volatile("movq %%fs:8, %0" : "=r"(v)); return v; }

static u64 a[4] = {1, 0xaaaa}, b[4] = {2, 0xbbbb};
static char stack[65536] __attribute__((aligned(16)));
static int tid;
static volatile u64 thread_saw, thread_kept;
static void thread(void *arg) {
    (void)arg;
    thread_saw = gs_word();
    arch_prctl(SET_GS, b);
    sys(NR_getpid);
    thread_kept = gs_word();
}

static int has_avx(void) {
    u32 ax = 1, bx, cx = 0, dx;
    __asm__ volatile("cpuid" : "+a"(ax), "=b"(bx), "+c"(cx), "=d"(dx));
    return (cx >> 28 & 1) && (cx >> 27 & 1);
}

// What the handler found in its frame: offsets of uapi's struct ucontext and sigcontext.
static volatile u64 seen_rbx, seen_magic1, seen_magic2, seen_xmm, seen_trap;
static volatile int handled;
static int avx;
#define UC(uc, off) (*(u64 *)((u8 *)(uc) + (off)))
static void on_usr1(int sig, void *info, void *uc) {
    (void)sig, (void)info;
    u8 *fp = (u8 *)UC(uc, 40 + 184);
    seen_rbx = UC(uc, 40 + 11 * 8);
    seen_magic1 = *(u32 *)(fp + 464);
    seen_magic2 = seen_magic1 == 0x46505853 ? *(u32 *)(fp + *(u32 *)(fp + 480)) : 0;
    seen_xmm = *(u64 *)(fp + 160 + 7 * 16);
    *(u64 *)(fp + 160 + 6 * 16) = 0x6666; // xmm6, as the program finds it afterwards
    UC(uc, 40 + 4 * 8) = 0x1212;          // and r12
    if (avx) __asm__ volatile("vzeroall" ::: "memory");
    else __asm__ volatile("pxor %%xmm6, %%xmm6\n pxor %%xmm7, %%xmm7" ::: "memory");
    handled++;
}

static char *bad = (char *)0x1000;
static void on_segv(int sig, void *info, void *uc) {
    (void)sig;
    seen_trap = *(u64 *)((u8 *)info + 16);
    UC(uc, 40 + 16 * 8) += 3; // past the 3-byte mov
    handled++;
}

static int cmain(void) {
    u64 got = 0;
    check(arch_prctl(SET_GS, a) == 0 && gs_word() == 0xaaaa, "ARCH_SET_GS");
    check(arch_prctl(GET_GS, &got) == 0 && got == (u64)a, "ARCH_GET_GS");
    check(arch_prctl(SET_FS, b) == 0 && fs_word() == 0xbbbb && gs_word() == 0xaaaa, "ARCH_SET_FS leaves GS alone");
    check(arch_prctl(GET_FS, &got) == 0 && got == (u64)b, "ARCH_GET_FS");
    check(arch_prctl(SET_GS, (void *)(1ul << 47)) == -1 && arch_prctl(SET_FS, (void *)-4096l) == -1, "an address past user space is EPERM");
    check(arch_prctl(GET_GS, (void *)8) == -14 && arch_prctl(0x9999, 0) == -22, "a bad pointer is EFAULT, an unknown code EINVAL");
    char *page = (char *)sys(NR_mmap, 0, 4096, 3, 0x22, -1, 0);
    page[0] = 1;
    check(gs_word() == 0xaaaa && fs_word() == 0xbbbb, "both survive a syscall and a page fault");

    i64 pid = sys(NR_clone, 17 /* SIGCHLD */);
    if (pid == 0) sys(NR_exit_group, gs_word() != 0xaaaa || fs_word() != 0xbbbb);
    int st = -1;
    check(sys(NR_wait4, pid, &st) == pid && st == 0, "a forked child has them");
    tid = 1;
    start_thread(0x100 | 0x200 | 0x400 | 0x800 | 0x10000 | 0x40000 | 0x200000, stack + sizeof stack, thread, 0, &tid);
    for (int t; (t = __atomic_load_n(&tid, __ATOMIC_ACQUIRE));) sys(NR_futex, &tid, 0, t);
    check(thread_saw == 0xaaaa && thread_kept == 0xbbbb && gs_word() == 0xaaaa, "a new thread starts with GS, and its own changes stay its own");

    avx = has_avx();
    puts_(avx ? "     with AVX\n" : "     without AVX\n");
    u64 act[4] = {(u64)on_usr1, 4 /* SA_SIGINFO */, 0, 0};
    sys(NR_rt_sigaction, 10, act, 0, 8);
    u64 in[4] = {0x7777, 0x7878, 0x7979, 0x7a7a}, out7[4] = {0}, out6[2] = {0}, rbx = 0, r12 = 0;
    // kill(getpid(), SIGUSR1) with values in the registers, all in one piece so that the
    // compiler's own code can't touch them in between.
    i64 self = sys(NR_getpid), ret = 62;
    if (avx)
        __asm__ volatile("lea -128(%%rsp), %%rsp\n vmovdqu (%[in]), %%ymm7\n mov $0xb0b0, %%ebx\n mov $0xc0c0, %%r12d\n syscall\n"
                         "vmovdqu %%ymm7, (%[o7])\n vmovdqu %%xmm6, (%[o6])\n mov %%rbx, %[bx]\n mov %%r12, %[r]\n lea 128(%%rsp), %%rsp"
                         : "+a"(ret), [bx] "=&r"(rbx), [r] "=&r"(r12) : [in] "r"(in), [o7] "r"(out7), [o6] "r"(out6), "D"(self), "S"(10L)
                         : "rcx", "r11", "rbx", "r12", "xmm6", "xmm7", "memory", "cc");
    else
        __asm__ volatile("lea -128(%%rsp), %%rsp\n movdqu (%[in]), %%xmm7\n mov $0xb0b0, %%ebx\n mov $0xc0c0, %%r12d\n syscall\n"
                         "movdqu %%xmm7, (%[o7])\n movdqu %%xmm6, (%[o6])\n mov %%rbx, %[bx]\n mov %%r12, %[r]\n lea 128(%%rsp), %%rsp"
                         : "+a"(ret), [bx] "=&r"(rbx), [r] "=&r"(r12) : [in] "r"(in), [o7] "r"(out7), [o6] "r"(out6), "D"(self), "S"(10L)
                         : "rcx", "r11", "rbx", "r12", "xmm6", "xmm7", "memory", "cc");
    check(handled == 1 && ret == 0, "a signal's handler runs, and kill returns 0");
    check(seen_rbx == 0xb0b0 && seen_xmm == 0x7777, "its frame has the program's registers");
    check(!avx || (seen_magic1 == 0x46505853 && seen_magic2 == 0x46505845), "and both marks of extended vector state");
    check(out7[0] == in[0] && out7[1] == in[1] && (!avx || (out7[2] == in[2] && out7[3] == in[3])), "vector registers survive a handler that clears them");
    check(rbx == 0xb0b0 && r12 == 0x1212 && out6[0] == 0x6666, "what the handler writes in the frame is what the program has after");

    act[0] = (u64)on_segv;
    sys(NR_rt_sigaction, 11, act, 0, 8);
    __asm__ volatile("movq %%rcx, (%%rax)" : : "a"(bad), "c"(1L) : "memory");
    check(handled == 2 && seen_trap == (u64)bad, "a handler steps over a faulting instruction");

    puts_(failures ? "SOME CHECKS FAILED\n" : "all checks passed\n");
    return failures;
}

void __attribute__((noreturn)) cstart(void) {
    sys(NR_exit_group, cmain());
    __builtin_unreachable();
}
