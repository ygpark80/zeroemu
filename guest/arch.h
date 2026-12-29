// The CPU's part of a test guest: system calls, new threads and the entry point.
//
// The guests are written for arm64 Linux: its system call numbers, open flags, struct
// stat and struct epoll_event. On x86_64 this turns those into x86_64's own and back,
// so the same checks run there.

#ifndef ENTRY
#define ENTRY "cstart"
#endif

#if defined(__aarch64__)

static inline long sys6(long n, long a, long b, long c, long d, long e, long f) {
    register long x8 __asm__("x8") = n;
    register long x0 __asm__("x0") = a;
    register long x1 __asm__("x1") = b;
    register long x2 __asm__("x2") = c;
    register long x3 __asm__("x3") = d;
    register long x4 __asm__("x4") = e;
    register long x5 __asm__("x5") = f;
    __asm__ volatile("svc #0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3), "r"(x4), "r"(x5) : "memory", "cc");
    return x0;
}

// Starts fn(arg) on a new thread with its own stack; the thread exits when fn returns.
static inline long start_thread(long flags, void *stack_top, void (*fn)(void *), void *arg, int *ctid) {
    register long x0 __asm__("x0") = flags;
    register long x1 __asm__("x1") = (long)stack_top;
    register long x2 __asm__("x2") = 0;
    register long x3 __asm__("x3") = 0; // tls
    register long x4 __asm__("x4") = (long)ctid;
    register long x8 __asm__("x8") = 220; // clone
    register void *x19 __asm__("x19") = (void *)fn;
    register void *x20 __asm__("x20") = arg;
    __asm__ volatile(
        "svc #0\n"
        "cbnz x0, 1f\n"
        "mov x0, x20\n"
        "blr x19\n"
        "mov x0, #0\n"
        "mov x8, #93\n" // exit: just this thread
        "svc #0\n"
        "1:\n"
        : "+r"(x0)
        : "r"(x1), "r"(x2), "r"(x3), "r"(x4), "r"(x8), "r"(x19), "r"(x20)
        : "memory", "x30");
    return x0;
}

__asm__(".global _start\n_start:\n mov x0, sp\n bl " ENTRY "\n");

#elif defined(__x86_64__)

#include "x86_64_nr.h"

static inline long x86_64_syscall(long n, long a, long b, long c, long d, long e, long f) {
    register long r10 __asm__("r10") = d;
    register long r8 __asm__("r8") = e;
    register long r9 __asm__("r9") = f;
    __asm__ volatile("syscall" : "+a"(n) : "D"(a), "S"(b), "d"(c), "r"(r10), "r"(r8), "r"(r9) : "rcx", "r11", "memory", "cc");
    return n;
}

// O_DIRECTORY, O_NOFOLLOW, O_DIRECT and O_LARGEFILE: arm64's, then x86_64's.
static const int open_flags[4][2] = {{040000, 0200000}, {0100000, 0400000}, {0200000, 040000}, {0400000, 0100000}};

static inline long turn_flags(long flags, int from) {
    long out = flags & ~0740000L;
    for (int i = 0; i < 4; i++)
        if (flags & open_flags[i][from]) out |= open_flags[i][!from];
    return out;
}

// Where a pointer can't be the test's own memory: it wants the EFAULT.
static inline int wild(long p) { return (unsigned long)p < 4096 || (unsigned long)p >> 47; }

__asm__("x86_64_restorer:\n mov $15, %eax\n syscall\n");
extern char x86_64_restorer[];

static __attribute__((unused)) long sys6(long n, long a, long b, long c, long d, long e, long f) {
    if (n < 0 || n >= (long)(sizeof x86_64_nr / sizeof *x86_64_nr) || !x86_64_nr[n]) return x86_64_syscall(100000, a, b, c, d, e, f);
    long nr = x86_64_nr[n] - 1;
    switch (n) {
    case 220: // clone: the child's tid before its TLS
        return x86_64_syscall(nr, a, b, c, e, d, f);
    case 56: // openat
        return x86_64_syscall(nr, a, b, turn_flags(c, 0), d, e, f);
    case 25: { // fcntl: F_GETFL and F_SETFL
        long r = x86_64_syscall(nr, a, b, b == 4 ? turn_flags(c, 0) : c, d, e, f);
        return b == 3 && r >= 0 ? turn_flags(r, 1) : r;
    }
    case 79:   // newfstatat
    case 80: { // fstat
        long out = n == 79 ? c : b;
        if (wild(out)) return x86_64_syscall(nr, a, b, c, d, e, f);
        unsigned long st[18];
        long r = n == 79 ? x86_64_syscall(nr, a, b, (long)st, d, e, f) : x86_64_syscall(nr, a, (long)st, c, d, e, f);
        if (r) return r;
        unsigned long *q = (unsigned long *)out;
        q[0] = st[0], q[1] = st[1];                                      // dev, ino
        q[2] = (st[3] & 0xffffffff) | st[2] << 32;                       // mode, nlink
        q[3] = st[3] >> 32 | st[4] << 32;                                // uid, gid
        q[4] = st[5], q[5] = 0, q[6] = st[6], q[7] = st[7], q[8] = st[8]; // rdev, size, blksize, blocks
        for (int i = 9; i < 15; i++) q[i] = st[i];                       // the times
        q[15] = 0;
        return 0;
    }
    case 21: { // epoll_ctl
        if (wild(d)) return x86_64_syscall(nr, a, b, c, d, e, f);
        unsigned int *in = (unsigned int *)d, ev[3] = {in[0], in[2], in[3]};
        return x86_64_syscall(nr, a, b, c, (long)ev, e, f);
    }
    case 22:    // epoll_pwait
    case 441: { // epoll_pwait2
        long r = x86_64_syscall(nr, a, b, c, d, e, f);
        // Apart, from the last: the kernel put them 12 bytes apart where 16 are.
        for (long i = r - 1; i >= 0; i--) {
            unsigned int *from = (unsigned int *)b + i * 3, *to = (unsigned int *)b + i * 4, ev[3] = {from[0], from[1], from[2]};
            to[0] = ev[0], to[1] = 0, to[2] = ev[1], to[3] = ev[2];
        }
        return r;
    }
    case 134: { // rt_sigaction: handler, flags, restorer, mask. x86_64 has to be told how to return.
        if (wild(b)) return x86_64_syscall(nr, a, b, c, d, e, f);
        long *in = (long *)b, act[4] = {in[0], in[1] | 0x04000000 /* SA_RESTORER */, (long)x86_64_restorer, in[3]};
        return x86_64_syscall(nr, a, (long)act, c, d, e, f);
    }
    }
    return x86_64_syscall(nr, a, b, c, d, e, f);
}

// Starts fn(arg) on a new thread with its own stack; the thread exits when fn returns.
static inline long start_thread(long flags, void *stack_top, void (*fn)(void *), void *arg, int *ctid) {
    register long rax __asm__("rax") = 56; // clone
    register long rdi __asm__("rdi") = flags;
    register long rsi __asm__("rsi") = (long)stack_top & -16;
    register long rdx __asm__("rdx") = 0;
    register long r10 __asm__("r10") = (long)ctid;
    register long r8 __asm__("r8") = 0; // tls
    register void *rbx __asm__("rbx") = (void *)fn;
    register void *r12 __asm__("r12") = arg;
    __asm__ volatile(
        "syscall\n"
        "test %%rax, %%rax\n"
        "jnz 1f\n"
        "movq %%r12, %%rdi\n"
        "call *%%rbx\n"
        "xorl %%edi, %%edi\n"
        "movl $60, %%eax\n" // exit: just this thread
        "syscall\n"
        "1:\n"
        : "+r"(rax)
        : "r"(rdi), "r"(rsi), "r"(rdx), "r"(r10), "r"(r8), "r"(rbx), "r"(r12)
        : "memory", "rcx", "r11", "cc");
    return rax;
}

__asm__(".global _start\n_start:\n mov %rsp, %rdi\n and $-16, %rsp\n call " ENTRY "\n");

#endif
