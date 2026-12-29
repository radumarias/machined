/* Sits between the program and the C library (LD_PRELOAD).
 *
 * MK_CLOCK  file with two numbers: seconds to add to the wall clock, and to the clocks that count from boot
 * MK_DIR    the store's folder; only calls on files in it are recorded, counted or made to fail
 * MK_TRACE  file to record every change to the folder in, and every write to stdout
 * MK_FAIL   "n:eio"  the n-th change fails, once
 *           "n:full" from the n-th change on, no byte can be written (the first write stores half)
 *           "n:kill" the process dies instead of making the n-th change
 *           "n:stop" the process stops before the n-th change, until it gets SIGCONT
 * MK_NOREAD name of a file in the folder that can't be read (EIO)
 * MK_MARK   file to create when the shim is loaded
 */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <signal.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/time.h>
#include <sys/uio.h>
#include <time.h>
#include <unistd.h>

#define FDS 1024
static char dir[PATH_MAX], clock_path[PATH_MAX], noread[256];
static size_t dir_len;
static int trace = -1, setup_done;
static long fail_at, counter;
static char fail_how; /* e, f, k, s */
static char *paths[FDS]; /* of the open files in the folder; "" is the folder itself */

#define REAL(name) ({ static __typeof__(&name) f; if (!f) f = (__typeof__(&name))dlsym(RTLD_NEXT, #name); f; })

static long raw_open(const char *p, int flags, int mode) { return syscall(SYS_openat, AT_FDCWD, p, flags, mode); }

static void copy_env(char *to, size_t n, const char *name) {
    const char *v = getenv(name);
    if (v) snprintf(to, n, "%s", v);
}

__attribute__((constructor)) static void setup(void) {
    if (setup_done) return;
    setup_done = 1;
    copy_env(dir, sizeof dir, "MK_DIR");
    dir_len = strlen(dir);
    copy_env(clock_path, sizeof clock_path, "MK_CLOCK");
    copy_env(noread, sizeof noread, "MK_NOREAD");
    const char *t = getenv("MK_TRACE"), *f = getenv("MK_FAIL"), *m = getenv("MK_MARK");
    if (t) {
        int fd = raw_open(t, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0644);
        trace = fcntl(fd, F_DUPFD_CLOEXEC, 900);
        syscall(SYS_close, fd);
    }
    if (f) { fail_at = atol(f); const char *c = strchr(f, ':'); fail_how = c ? c[1] : 'e'; }
    if (m) syscall(SYS_close, (int)raw_open(m, O_WRONLY | O_CREAT, 0644));
}

/* The name inside the folder, "" for the folder itself, NULL for anything else. */
static const char *inside(int at, const char *p, char *buf) {
    if (!dir_len || !p) return NULL;
    if (p[0] != '/') {
        char base[PATH_MAX];
        if (at != AT_FDCWD) {
            char link[64]; snprintf(link, sizeof link, "/proc/self/fd/%d", at);
            ssize_t n = syscall(SYS_readlinkat, AT_FDCWD, link, base, sizeof base - 1);
            if (n < 0) return NULL;
            base[n] = 0;
        } else if (syscall(SYS_getcwd, base, sizeof base) < 0) return NULL;
        if (snprintf(buf, PATH_MAX, "%s/%s", base, p) >= PATH_MAX) return NULL;
    } else snprintf(buf, PATH_MAX, "%s", p);
    if (strncmp(buf, dir, dir_len) || (buf[dir_len] && buf[dir_len] != '/')) return NULL;
    char *name = buf + dir_len;
    for (;;) {
        while (*name == '/') name++;
        if (name[0] == '.' && (name[1] == '/' || !name[1])) name++; else break;
    }
    if (!strncmp(name, "..", 2) && (!name[2] || name[2] == '/')) return NULL;
    size_t n = strlen(name);
    while (n && name[n - 1] == '/') name[--n] = 0;
    return name;
}

static void put(const void *p, uint32_t n) { syscall(SYS_write, trace, &n, 4); if (n) syscall(SYS_write, trace, p, n); }
/* One record: kind, two numbers, two byte strings. */
static void note(char kind, int64_t a, int64_t b, const void *p, size_t pn, const void *q, size_t qn) {
    if (trace < 0) return;
    int e = errno;
    syscall(SYS_write, trace, &kind, 1); syscall(SYS_write, trace, &a, 8); syscall(SYS_write, trace, &b, 8);
    put(p, pn); put(q, qn);
    errno = e;
}

/* Counts a change. 0: go on, otherwise it must fail with this errno; -1: store only half. */
static int gate(int is_write) {
    counter++;
    if (!fail_at || counter < fail_at) return 0;
    if (fail_how == 's') { if (counter == fail_at) syscall(SYS_kill, syscall(SYS_getpid), SIGSTOP); return 0; }
    note('x', 0, 0, NULL, 0, NULL, 0);
    if (fail_how == 'k') { syscall(SYS_kill, syscall(SYS_getpid), SIGKILL); }
    if (fail_how == 'e') return counter == fail_at ? EIO : 0;
    if (!is_write) return 0;
    static int first = 1;
    if (first) { first = 0; return -1; }
    return ENOSPC;
}
#define FAIL_IF(is_write) do { int e_ = gate(is_write); if (e_ > 0) { errno = e_; return -1; } } while (0)

static const char *tracked(int fd) { return fd >= 0 && fd < FDS ? paths[fd] : NULL; }
static void track(int fd, const char *name) {
    if (fd < 0 || fd >= FDS) return;
    free(paths[fd]);
    paths[fd] = name ? strdup(name) : NULL;
}

static int do_open(int at, const char *p, int flags, int mode) {
    setup();
    char buf[PATH_MAX];
    const char *name = inside(at, p, buf);
    if (name && *name) {
        struct stat st;
        int there = !syscall(SYS_newfstatat, at, p, &st, 0);
        if ((!there && (flags & O_CREAT)) || (there && (flags & O_TRUNC) && st.st_size > 0)) FAIL_IF(1);
    }
    int fd = syscall(SYS_openat, at, p, flags, mode);
    if (fd >= 0) {
        track(fd, name);
        if (name) note('o', fd, flags, name, strlen(name), NULL, 0);
    }
    return fd;
}
#define MODE int mode = 0; if (flags & (O_CREAT | O_TMPFILE)) { va_list l; va_start(l, flags); mode = va_arg(l, int); va_end(l); }
int open(const char *p, int flags, ...) { MODE return do_open(AT_FDCWD, p, flags, mode); }
int open64(const char *p, int flags, ...) { MODE return do_open(AT_FDCWD, p, flags, mode); }
int openat(int at, const char *p, int flags, ...) { MODE return do_open(at, p, flags, mode); }
int openat64(int at, const char *p, int flags, ...) { MODE return do_open(at, p, flags, mode); }
int creat(const char *p, mode_t mode) { return do_open(AT_FDCWD, p, O_CREAT | O_WRONLY | O_TRUNC, mode); }

int close(int fd) { if (tracked(fd)) { note('c', fd, 0, NULL, 0, NULL, 0); track(fd, NULL); } return syscall(SYS_close, fd); }

static int do_fcntl(int fd, int cmd, long arg) {
    int r = syscall(SYS_fcntl, fd, cmd, arg);
    if (r >= 0 && (cmd == F_DUPFD || cmd == F_DUPFD_CLOEXEC) && tracked(fd)) { track(r, tracked(fd)); note('d', fd, r, NULL, 0, NULL, 0); }
    return r;
}
int fcntl(int fd, int cmd, ...) { va_list l; va_start(l, cmd); long a = va_arg(l, long); va_end(l); return do_fcntl(fd, cmd, a); }
int fcntl64(int fd, int cmd, ...) { va_list l; va_start(l, cmd); long a = va_arg(l, long); va_end(l); return do_fcntl(fd, cmd, a); }

static ssize_t do_write(int fd, const void *data, size_t n, off_t at) {
    const char *name = tracked(fd);
    if (!name) {
        ssize_t r = at < 0 ? syscall(SYS_write, fd, data, n) : syscall(SYS_pwrite64, fd, data, n, at);
        if (fd == 1 && r > 0) note('a', 0, 0, data, r, NULL, 0);
        return r;
    }
    int e = gate(1);
    if (e > 0) { errno = e; return -1; }
    if (e < 0) n = (n + 1) / 2;
    off_t pos = at;
    if (syscall(SYS_fcntl, fd, F_GETFL) & O_APPEND) { struct stat st; syscall(SYS_fstat, fd, &st); pos = st.st_size; }
    else if (at < 0) pos = syscall(SYS_lseek, fd, 0, SEEK_CUR);
    ssize_t r = at < 0 ? syscall(SYS_write, fd, data, n) : syscall(SYS_pwrite64, fd, data, n, at);
    if (r > 0) note('w', fd, pos, data, r, NULL, 0);
    return r;
}
ssize_t write(int fd, const void *p, size_t n) { return do_write(fd, p, n, -1); }
ssize_t pwrite(int fd, const void *p, size_t n, off_t at) { return do_write(fd, p, n, at); }
ssize_t pwrite64(int fd, const void *p, size_t n, off_t at) { return do_write(fd, p, n, at); }
ssize_t writev(int fd, const struct iovec *v, int count) {
    ssize_t all = 0;
    for (int i = 0; i < count; i++) {
        if (!v[i].iov_len) continue;
        ssize_t r = do_write(fd, v[i].iov_base, v[i].iov_len, -1);
        if (r < 0) return all ? all : -1;
        all += r;
        if ((size_t)r < v[i].iov_len) break;
    }
    return all;
}

static int unreadable(int fd) { const char *n = tracked(fd); return n && noread[0] && !strcmp(n, noread); }
ssize_t read(int fd, void *p, size_t n) { if (unreadable(fd)) { errno = EIO; return -1; } return syscall(SYS_read, fd, p, n); }
ssize_t pread64(int fd, void *p, size_t n, off_t at) { if (unreadable(fd)) { errno = EIO; return -1; } return syscall(SYS_pread64, fd, p, n, at); }
ssize_t pread(int fd, void *p, size_t n, off_t at) { return pread64(fd, p, n, at); }

static int do_sync(int fd, long call) {
    if (tracked(fd)) { FAIL_IF(0); note('s', fd, 0, NULL, 0, NULL, 0); }
    return syscall(call, fd);
}
int fsync(int fd) { return do_sync(fd, SYS_fsync); }
int fdatasync(int fd) { return do_sync(fd, SYS_fdatasync); }

int ftruncate64(int fd, off_t n) {
    if (tracked(fd)) FAIL_IF(0);
    int r = syscall(SYS_ftruncate, fd, n);
    if (!r && tracked(fd)) note('t', fd, n, NULL, 0, NULL, 0);
    return r;
}
int ftruncate(int fd, off_t n) { return ftruncate64(fd, n); }

static int two(char kind, long call, int a, const char *p, int b, const char *q, int flags) {
    char x[PATH_MAX], y[PATH_MAX];
    const char *from = inside(a, p, x), *to = inside(b, q, y);
    if (from || to) FAIL_IF(0);
    int r = syscall(call, a, p, b, q, flags);
    if (!r && (from || to)) note(kind, !!from, !!to, from ? from : "", from ? strlen(from) : 0, to ? to : "", to ? strlen(to) : 0);
    return r;
}
int rename(const char *p, const char *q) { return two('r', SYS_renameat2, AT_FDCWD, p, AT_FDCWD, q, 0); }
int renameat(int a, const char *p, int b, const char *q) { return two('r', SYS_renameat2, a, p, b, q, 0); }
int renameat2(int a, const char *p, int b, const char *q, unsigned f) { return two('r', SYS_renameat2, a, p, b, q, f); }
int link(const char *p, const char *q) { return two('l', SYS_linkat, AT_FDCWD, p, AT_FDCWD, q, 0); }
int linkat(int a, const char *p, int b, const char *q, int f) { return two('l', SYS_linkat, a, p, b, q, f); }

static int do_unlink(int at, const char *p, int flags) {
    char x[PATH_MAX];
    const char *name = inside(at, p, x);
    struct stat st;
    if (name && !syscall(SYS_newfstatat, at, p, &st, AT_SYMLINK_NOFOLLOW)) FAIL_IF(0);
    int r = syscall(SYS_unlinkat, at, p, flags);
    if (!r && name) note('u', 0, 0, name, strlen(name), NULL, 0);
    return r;
}
int unlink(const char *p) { return do_unlink(AT_FDCWD, p, 0); }
int unlinkat(int at, const char *p, int f) { return do_unlink(at, p, f); }

/* Copies inside the kernel would be invisible; callers fall back to read and write. */
ssize_t copy_file_range(int a, off64_t *b, int c, off64_t *d, size_t e, unsigned f) { errno = ENOSYS; return -1; }
ssize_t sendfile(int a, int b, off_t *c, size_t d) { errno = EINVAL; return -1; }
ssize_t sendfile64(int a, int b, off64_t *c, size_t d) { errno = EINVAL; return -1; }
ssize_t splice(int a, off64_t *b, int c, off64_t *d, size_t e, unsigned f) { errno = EINVAL; return -1; }

static void shift(double *wall, double *boot) {
    *wall = *boot = 0;
    setup();
    if (!clock_path[0]) return;
    int fd = raw_open(clock_path, O_RDONLY | O_CLOEXEC, 0);
    if (fd < 0) return;
    char b[128];
    ssize_t n = syscall(SYS_read, fd, b, sizeof b - 1);
    syscall(SYS_close, fd);
    if (n > 0) { b[n] = 0; sscanf(b, "%lf %lf", wall, boot); }
}
int clock_gettime(clockid_t id, struct timespec *t) {
    int r = syscall(SYS_clock_gettime, id, t);
    if (r) return r;
    double wall, boot;
    shift(&wall, &boot);
    switch (id) {
    case CLOCK_REALTIME: case CLOCK_REALTIME_COARSE: case CLOCK_TAI: t->tv_sec += (time_t)wall; break;
    case CLOCK_MONOTONIC: case CLOCK_MONOTONIC_RAW: case CLOCK_MONOTONIC_COARSE: case CLOCK_BOOTTIME: t->tv_sec += (time_t)boot; if (t->tv_sec < 5) t->tv_sec = 5; break;
    }
    return 0;
}
time_t time(time_t *out) { struct timespec t; clock_gettime(CLOCK_REALTIME, &t); if (out) *out = t.tv_sec; return t.tv_sec; }
int gettimeofday(struct timeval *t, void *z) { struct timespec s; clock_gettime(CLOCK_REALTIME, &s); if (t) { t->tv_sec = s.tv_sec; t->tv_usec = s.tv_nsec / 1000; } return 0; }
