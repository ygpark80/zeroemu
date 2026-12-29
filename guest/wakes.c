// Freestanding arm64 test of signals and exits that come just as a thread goes to
// sleep in the kernel. Each must be noticed at once, whichever instant it comes at: a
// kernel that looks for signals and then sleeps, with a gap between the two, misses some.
//
// For each kind of sleep, a thread sleeps over and over, and the main thread signals it
// a little later each time, from before the sleep to well into it.

typedef unsigned long u64;
typedef long i64;
typedef unsigned int u32;

#define NR_ioctl 29
#define NR_flock 32
#define NR_openat 56
#define NR_pipe2 59
#define NR_read 63
#define NR_write 64
#define NR_exit_group 94
#define NR_nanosleep 101
#define NR_kill 129
#define NR_tgkill 131
#define NR_rt_sigsuspend 133
#define NR_rt_sigaction 134
#define NR_rt_sigprocmask 135
#define NR_rt_sigtimedwait 137
#define NR_getpid 172
#define NR_clone 220
#define NR_mmap 222
#define NR_wait4 260

#define EINTR 4
#define SIGKILL 9
#define SIGUSR1 10
#define SIGUSR2 12

static i64 sys6(i64 n, i64 a, i64 b, i64 c, i64 d, i64 e, i64 f) {
    register i64 x8 __asm__("x8") = n;
    register i64 x0 __asm__("x0") = a;
    register i64 x1 __asm__("x1") = b;
    register i64 x2 __asm__("x2") = c;
    register i64 x3 __asm__("x3") = d;
    register i64 x4 __asm__("x4") = e;
    register i64 x5 __asm__("x5") = f;
    __asm__ volatile("svc #0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3), "r"(x4), "r"(x5) : "memory");
    return x0;
}
#define sys(...) sys6_(__VA_ARGS__, 0, 0, 0, 0, 0, 0, 0)
#define sys6_(n, a, b, c, d, e, f, ...) sys6(n, (i64)(a), (i64)(b), (i64)(c), (i64)(d), (i64)(e), (i64)(f))

void *memset(void *d, int c, u64 n) { char *p = d; while (n--) *p++ = (char)c; return d; }
static u64 slen(const char *s) { u64 n = 0; while (s[n]) n++; return n; }
static void puts_(const char *s) { sys(NR_write, 1, s, slen(s)); }
static void putn(i64 v) {
    char b[24], *p = b + sizeof b;
    *--p = 0;
    do *--p = '0' + v % 10; while (v /= 10);
    puts_(p);
}

static int failures;
static void check(int cond, const char *name) {
    puts_(cond ? "ok   " : "FAIL ");
    puts_(name);
    puts_("\n");
    if (!cond) failures++;
}

static u64 ticks(void) {
    u64 v;
    __asm__ volatile("isb\n mrs %0, cntvct_el0" : "=r"(v) :: "memory");
    return v;
}
static u64 per_sec(void) {
    u64 v;
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(v));
    return v;
}

#define CLONE_THREAD_FLAGS (0x100 | 0x200 | 0x400 | 0x800 | 0x10000 | 0x40000 | 0x200000)
static i64 spawn(void *stack_top, void (*fn)(void *), void *arg, int *ctid) {
    register i64 x0 __asm__("x0") = CLONE_THREAD_FLAGS;
    register i64 x1 __asm__("x1") = (i64)stack_top;
    register i64 x2 __asm__("x2") = 0;
    register i64 x3 __asm__("x3") = 0;
    register i64 x4 __asm__("x4") = (i64)ctid;
    register i64 x8 __asm__("x8") = NR_clone;
    register void *x19 __asm__("x19") = (void *)fn;
    register void *x20 __asm__("x20") = arg;
    __asm__ volatile(
        "svc #0\n"
        "cbnz x0, 1f\n"
        "mov x0, x20\n"
        "blr x19\n"
        "mov x0, #0\n"
        "mov x8, #93\n"
        "svc #0\n"
        "1:\n"
        : "+r"(x0)
        : "r"(x1), "r"(x2), "r"(x3), "r"(x4), "r"(x8), "r"(x19), "r"(x20)
        : "memory", "x30");
    return x0;
}

static u64 bit(int sig) { return 1ul << (sig - 1); }

// What the sleeps wait for, none of which ever comes.
static int empty_pipe[2], full_pipe[2], ptmx, pts, lock_fd, binder;
static i64 long_nap[2] = {30, 0};
static char junk[4096];

static i64 do_nanosleep(void) { return sys(NR_nanosleep, long_nap, 0); }
static i64 do_sigsuspend(void) { u64 none = 0; return sys(NR_rt_sigsuspend, &none, 8); }
static i64 do_sigtimedwait(void) { u64 set = bit(SIGUSR2); return sys(NR_rt_sigtimedwait, &set, 0, long_nap, 8); }
static i64 do_wait4(void) { return sys(NR_wait4, -1, 0, 0, 0); }
static i64 do_pipe_read(void) { return sys(NR_read, empty_pipe[0], junk, 1); }
static i64 do_pipe_write(void) { return sys(NR_write, full_pipe[1], junk, 1); }
static i64 do_pty_read(void) { return sys(NR_read, pts, junk, 1); }
static i64 do_flock(void) { return sys(NR_flock, lock_fd, 2 /* LOCK_EX */); }
static i64 do_binder(void) {
    static u32 in[64];
    u64 bwr[6] = {0, 0, 0, sizeof in, 0, (u64)in};
    return sys(NR_ioctl, binder, 0xc0306201 /* BINDER_WRITE_READ */, bwr);
}

struct kind {
    const char *name;
    i64 (*sleep)(void);
    int sig;     // what is sent; SIGUSR1 runs a handler, SIGUSR2 is taken by the sleep
    int process; // sent to the process, not the thread
    int blocked; // the handler's signal is blocked until the sleep lets it in
};

static const struct kind kinds[] = {
    {"nanosleep", do_nanosleep, SIGUSR1, 0, 0},
    {"rt_sigsuspend", do_sigsuspend, SIGUSR1, 0, 1},
    {"rt_sigsuspend, a signal to the process", do_sigsuspend, SIGUSR1, 1, 1},
    {"rt_sigtimedwait", do_sigtimedwait, SIGUSR2, 0, 0},
    {"rt_sigtimedwait, a signal to the process", do_sigtimedwait, SIGUSR2, 1, 0},
    {"wait4", do_wait4, SIGUSR1, 0, 0},
    {"a pipe's read", do_pipe_read, SIGUSR1, 0, 0},
    {"a pipe's write", do_pipe_write, SIGUSR1, 0, 0},
    {"a pty's read", do_pty_read, SIGUSR1, 0, 0},
    {"flock", do_flock, SIGUSR1, 0, 0},
    {"binder", do_binder, SIGUSR1, 0, 0},
};
#define KINDS (int)(sizeof kinds / sizeof *kinds)

// `back` is -turn as a turn's sleep starts and turn once it has ended. `noticed` is when
// the handler ran or the sleep ended, by the sleeper's own clock: this thread can be kept
// off a busy host's cores for longer than it allows.
static int kind_now, ready, back, wrong;
static u64 noticed;
static void on_usr1(int sig) {
    (void)sig;
    __atomic_store_n(&noticed, ticks(), __ATOMIC_RELEASE);
}

static void sleeper(void *arg) {
    (void)arg;
    // Linux returns from a thread's first binder call at once (looper_need_return in
    // drivers/android/binder.c): not from a sleep under test.
    int version;
    sys(NR_ioctl, binder, 0xc0046209 /* BINDER_VERSION */, &version);
    for (int turn = 1;; turn++) {
        // Told to start by `kind_now`: -1 ends the thread.
        while (__atomic_load_n(&ready, __ATOMIC_ACQUIRE) != turn) {}
        int k = kind_now;
        if (k < 0) return;
        u64 set = bit(SIGUSR2) | (kinds[k].blocked ? bit(SIGUSR1) : 0);
        sys(NR_rt_sigprocmask, 2 /* SIG_SETMASK */, &set, 0, 8);
        i64 want = kinds[k].sig == SIGUSR1 ? -EINTR : kinds[k].sig;
        __atomic_store_n(&back, -turn, __ATOMIC_RELEASE);
        i64 got = kinds[k].sleep();
        if (kinds[k].sig != SIGUSR1) __atomic_store_n(&noticed, ticks(), __ATOMIC_RELEASE);
        // Ended by something else, the sleep was no test of the signal.
        if (got != want) wrong++;
        __atomic_store_n(&back, turn, __ATOMIC_RELEASE);
    }
}

static char stack[65536] __attribute__((aligned(16)));
static int sleeper_word;

// The old gap was hit about once in 1,000 to 20,000.
#define ROUNDS 20000
// Later than this and the signal was missed: a sleep that looks again by itself does so
// after two seconds, and a busy host seldom keeps a thread waiting for one.
#define LATE_MS 1000

static int turn, sleeper_tid;

static void send(const struct kind *k, int pid) {
    if (k->process) sys(NR_kill, pid, k->sig);
    else sys(NR_tgkill, pid, sleeper_tid, k->sig);
}

// How many signals were noticed late: it stops at the first.
static int late(int which, int pid) {
    const struct kind *k = &kinds[which];
    u64 hz = per_sec(), limit = hz / 1000 * LATE_MS;
    // From the call to about 40 us into it, in steps of a tick or so.
    u64 span = hz / 25000;
    for (int i = 0; i < ROUNDS; i++) {
        __atomic_store_n(&noticed, 0, __ATOMIC_RELAXED);
        kind_now = which;
        __atomic_store_n(&ready, ++turn, __ATOMIC_RELEASE);
        for (int b; b = __atomic_load_n(&back, __ATOMIC_ACQUIRE), b != -turn && b != turn;) {}
        for (u64 until = ticks() + (u64)i * 7 % (span + 1); ticks() < until;) {}
        u64 sent = ticks(), at;
        send(k, pid);
        while (!(at = __atomic_load_n(&noticed, __ATOMIC_ACQUIRE))) {}
        u64 took = at > sent ? at - sent : 0;
        // A signal whose handler ran before the call was made left the thread to sleep:
        // that is as on Linux, and another gets it out. Not one that is blocked until the
        // sleep lets it in: that one has ended the sleep.
        for (u64 again = ticks() + hz / 200; __atomic_load_n(&back, __ATOMIC_ACQUIRE) != turn;) {
            if (k->blocked || ticks() < again) continue;
            send(k, pid);
            again = ticks() + hz / 200;
        }
        if (wrong) {
            puts_("     the sleep ended for another reason\n");
            wrong = 0;
            return 1;
        }
        if (took > limit) {
            puts_("     round ");
            putn(i);
            puts_(": noticed after ");
            putn((i64)(took / (hz / 1000)));
            puts_(" ms\n");
            return 1;
        }
    }
    return 0;
}

// A process whose second thread is going to sleep as the first ends the process, or as
// this one kills it: it must be gone at once.
// A round takes far longer than one with a signal, so there are fewer, and they seldom
// hit a gap: the signals below are the better test of the same wakeup.
static struct { int state; u64 at; } *shared; // state: 1 the second thread is up, 2 to be killed, 3 failed
static char child_stack[16384] __attribute__((aligned(16)));
static void dozer(void *arg) {
    (void)arg;
    __atomic_store_n(&shared->state, 1, __ATOMIC_RELEASE);
    for (;;) sys(NR_nanosleep, long_nap, 0);
}

#define EXITS 3000
static int late_exit(int killed) {
    u64 hz = per_sec(), limit = hz / 1000 * LATE_MS, span = hz / 25000;
    for (int i = 0; i < EXITS; i++) {
        shared->state = 0;
        u64 delay = (u64)i * 7 % (span + 1);
        i64 pid = sys(NR_clone, 17 /* SIGCHLD */, 0, 0, 0, 0);
        if (pid == 0) {
            static int word;
            if (spawn(child_stack + sizeof child_stack, dozer, 0, &word) < 0) {
                __atomic_store_n(&shared->state, 3, __ATOMIC_RELEASE);
                sys(NR_exit_group, 1);
            }
            while (!__atomic_load_n(&shared->state, __ATOMIC_ACQUIRE)) {}
            for (u64 until = ticks() + delay; ticks() < until;) {}
            shared->at = ticks();
            if (!killed) sys(NR_exit_group, 0);
            __atomic_store_n(&shared->state, 2, __ATOMIC_RELEASE);
            for (;;) sys(NR_nanosleep, long_nap, 0);
        }
        if (pid < 0) return 1;
        if (killed) {
            while (__atomic_load_n(&shared->state, __ATOMIC_ACQUIRE) < 2) {}
            shared->at = ticks();
            sys(NR_kill, pid, SIGKILL);
        }
        if (sys(NR_wait4, pid, 0, 0, 0) != pid || shared->state == 3) return 1;
        u64 took = ticks() - shared->at;
        if (took > limit) {
            puts_("     round ");
            putn(i);
            puts_(": gone after ");
            putn((i64)(took / (hz / 1000)));
            puts_(" ms\n");
            return 1;
        }
    }
    return 0;
}

int cmain(void) {
    struct { void (*handler)(int); u64 flags; void *restorer; u64 mask; } act = {on_usr1, 0, 0, 0};
    sys(NR_rt_sigaction, SIGUSR1, &act, 0, 8);
    // Signals to the process are for the sleeping thread: this one lets neither in.
    u64 set = bit(SIGUSR1) | bit(SIGUSR2);
    sys(NR_rt_sigprocmask, 0 /* SIG_BLOCK */, &set, 0, 8);
    int pid = (int)sys(NR_getpid);

    shared = (void *)sys(NR_mmap, 0, 4096, 3, 0x21 /* MAP_SHARED|MAP_ANONYMOUS */, -1, 0);
    check(late_exit(0) == 0, "an exit_group ends a thread going to sleep at once");
    check(late_exit(1) == 0, "... and so does SIGKILL");

    sys(NR_pipe2, empty_pipe, 0);
    sys(NR_pipe2, full_pipe, 04000 /* O_NONBLOCK */);
    while (sys(NR_write, full_pipe[1], junk, sizeof junk) > 0) {}
    sys(25 /* fcntl */, full_pipe[1], 4 /* F_SETFL */, 1 /* O_WRONLY */);
    ptmx = (int)sys(NR_openat, -100, "/dev/ptmx", 2, 0);
    int unlock = 0;
    sys(NR_ioctl, ptmx, 0x40045431 /* TIOCSPTLCK */, &unlock);
    pts = (int)sys(NR_ioctl, ptmx, 0x5441 /* TIOCGPTPEER */, 2);
    int held = (int)sys(NR_openat, -100, "/dev/wakes", 0102 /* O_CREAT|O_RDWR */, 0600);
    lock_fd = (int)sys(NR_openat, -100, "/dev/wakes", 2, 0);
    sys(NR_flock, held, 2 /* LOCK_EX */);
    binder = (int)sys(NR_openat, -100, "/dev/binder", 02000002, 0);
    sys(NR_mmap, 0, 128 * 1024, 1, 2, binder, 0);
    // For wait4: a child that stays.
    i64 child = sys(NR_clone, 17, 0, 0, 0, 0);
    if (child == 0)
        for (;;) sys(NR_nanosleep, long_nap, 0);
    if (child > 0) sleeper_tid = (int)spawn(stack + sizeof stack, sleeper, 0, &sleeper_word);
    int all = ptmx >= 0 && pts >= 0 && lock_fd >= 0 && held >= 0 && binder >= 0 && sleeper_tid > 0;
    check(all, "what to sleep on, and a thread to");
    for (int k = 0; all && k < KINDS; k++) {
        int n = late(k, pid);
        check(n == 0, kinds[k].name);
    }
    kind_now = -1;
    __atomic_store_n(&ready, ++turn, __ATOMIC_RELEASE);
    if (child > 0) {
        sys(NR_kill, child, SIGKILL);
        sys(NR_wait4, child, 0, 0, 0);
    }

    if (!failures) puts_("all checks passed\n");
    sys(NR_exit_group, failures);
    return 0;
}

__asm__(".globl _start\n_start:\n bl cmain\n");
