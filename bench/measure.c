/* Measures a command, for bench.py. Linux only.
 *
 *   measure OUT RUNS WARMUP -- CMD [ARGS...]   one JSON line per run, into OUT
 *   measure --attach PID MILLIS                counters of a running process
 *
 * Kept this small, and linked statically, because a child's peak RSS starts at
 * what its parent had: measured from Python every command would "use" 15 MB.
 */
#define _GNU_SOURCE
#include <linux/perf_event.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/resource.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

/* A user-space hardware counter on `pid`, or -1 where the kernel refuses. */
static int counter(pid_t pid, unsigned long long config, int on_exec)
{
    struct perf_event_attr a;
    memset(&a, 0, sizeof a);
    a.size = sizeof a;
    a.type = PERF_TYPE_HARDWARE;
    a.config = config;
    a.exclude_kernel = 1;
    a.exclude_hv = 1;
    a.inherit = 1;
    a.disabled = on_exec;
    a.enable_on_exec = on_exec;
    return (int)syscall(SYS_perf_event_open, &a, pid, -1, -1, 0UL);
}

static long long take(int fd)
{
    long long v = -1;
    if (fd < 0)
        return -1;
    if (read(fd, &v, sizeof v) != sizeof v)
        v = -1;
    close(fd);
    return v;
}

static long long nanos(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000000LL + t.tv_nsec;
}

static long long micros(struct timeval t)
{
    return t.tv_sec * 1000000LL + t.tv_usec;
}

static int attach(pid_t pid, long millis)
{
    int ins = counter(pid, PERF_COUNT_HW_INSTRUCTIONS, 0);
    int cyc = counter(pid, PERF_COUNT_HW_CPU_CYCLES, 0);
    usleep((useconds_t)millis * 1000);
    long long i = take(ins);
    long long c = take(cyc);
    printf("{\"instructions\":%lld,\"cycles\":%lld}\n", i, c);
    return 0;
}

int main(int argc, char **argv)
{
    if (argc == 4 && !strcmp(argv[1], "--attach"))
        return attach((pid_t)atoi(argv[2]), atol(argv[3]));

    if (argc < 6 || strcmp(argv[4], "--")) {
        fprintf(stderr, "usage: measure OUT RUNS WARMUP -- CMD [ARGS...]\n");
        return 2;
    }
    FILE *out = fopen(argv[1], "we");
    if (!out) {
        perror(argv[1]);
        return 2;
    }
    int runs = atoi(argv[2]), warmup = atoi(argv[3]);

    for (int n = -warmup; n < runs; n++) {
        int go[2];
        if (pipe(go))
            return 2;

        pid_t pid = fork();
        if (pid < 0)
            return 2;
        if (pid == 0) {
            char b;
            close(go[1]);
            if (read(go[0], &b, 1) != 1)
                _exit(126);
            close(go[0]);
            execv(argv[5], argv + 5);
            perror(argv[5]);
            _exit(127);
        }
        close(go[0]);

        int ins = counter(pid, PERF_COUNT_HW_INSTRUCTIONS, 1);
        int cyc = counter(pid, PERF_COUNT_HW_CPU_CYCLES, 1);

        long long start = nanos();
        if (write(go[1], "g", 1) != 1)
            return 2;
        close(go[1]);

        int status;
        struct rusage u;
        if (wait4(pid, &status, 0, &u) != pid)
            return 2;
        long long wall = nanos() - start;
        long long i = take(ins), c = take(cyc);

        if (!WIFEXITED(status) || WEXITSTATUS(status) != 0) {
            fprintf(stderr, "measure: %s failed (status %d)\n", argv[5], status);
            return 1;
        }
        if (n < 0)
            continue;

        fprintf(out,
                "{\"wall_ns\":%lld,\"user_us\":%lld,\"sys_us\":%lld,"
                "\"max_rss_kb\":%ld,\"minor_faults\":%ld,\"major_faults\":%ld,"
                "\"instructions\":%lld,\"cycles\":%lld}\n",
                wall, micros(u.ru_utime), micros(u.ru_stime), u.ru_maxrss,
                u.ru_minflt, u.ru_majflt, i, c);
    }
    return fclose(out) ? 2 : 0;
}
