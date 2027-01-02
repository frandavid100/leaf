/* record_functions ADDRESSES OUTPUT SECONDS PROGRAM ARGUMENTS...
 *
 * Write the functions of a program in the order they first run. A breakpoint is put at the start of
 * each one (ADDRESSES: one a line, in hexadecimal) and taken out the first time it is reached, so
 * the program runs at nearly its usual speed. x86-64 Linux only. Used by record-startup.sh. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ptrace.h>
#include <sys/user.h>
#include <sys/wait.h>
#include <unistd.h>

enum { MOST = 1 << 20, BREAKPOINT = 0xCC };

static unsigned long at[MOST];
static unsigned char first[MOST], seen[MOST];
static long count;
static volatile sig_atomic_t over;

static void end(int signal) { (void)signal; over = 1; }

static int by_address(const void *a, const void *b) {
    unsigned long x = *(const unsigned long *)a, y = *(const unsigned long *)b;
    return (x > y) - (x < y);
}

static void fail(const char *what) { perror(what); exit(1); }

static int memory_of(pid_t process) {
    char path[64];
    snprintf(path, sizeof path, "/proc/%d/mem", process);
    int memory = open(path, O_RDWR);
    if (memory < 0) fail(path);
    return memory;
}

/* Where the program was loaded. */
static unsigned long base_of(pid_t process, const char *program) {
    char path[64], line[8192], real[4096];
    unsigned long base = 0;
    if (!realpath(program, real)) fail(program);
    snprintf(path, sizeof path, "/proc/%d/maps", process);
    FILE *maps = fopen(path, "r");
    if (!maps) fail(path);
    while (!base && fgets(line, sizeof line, maps))
        if (strstr(line, real)) sscanf(line, "%lx", &base);
    fclose(maps);
    return base;
}

static void copy(int memory, unsigned char *text, size_t size, unsigned long from, int write) {
    for (size_t done = 0; done < size;) {
        ssize_t n = write ? pwrite(memory, text + done, size - done, from + done)
                          : pread(memory, text + done, size - done, from + done);
        if (n <= 0) fail("memory");
        done += n;
    }
}

int main(int argc, char **argv) {
    if (argc < 5) return 2;
    FILE *list = fopen(argv[1], "r"), *out = fopen(argv[2], "w");
    if (!list || !out) fail("files");
    while (count < MOST && fscanf(list, "%lx", &at[count]) == 1) count++;
    if (!count) return 1;
    qsort(at, count, sizeof *at, by_address);

    pid_t child = fork();
    if (!child) {
        ptrace(PTRACE_TRACEME, 0, 0, 0);
        execv(argv[4], argv + 4);
        _exit(127);
    }
    int status;
    waitpid(child, &status, 0);
    unsigned long base = base_of(child, argv[4]);
    int memory = memory_of(child);
    size_t size = at[count - 1] + 1 - at[0];
    unsigned char *text = malloc(size);
    if (!text) fail("malloc");
    copy(memory, text, size, base + at[0], 0);
    for (long i = 0; i < count; i++) first[i] = text[at[i] - at[0]];
    for (long i = 0; i < count; i++) text[at[i] - at[0]] = BREAKPOINT;
    copy(memory, text, size, base + at[0], 1);

    ptrace(PTRACE_SETOPTIONS, child, 0,
           PTRACE_O_TRACECLONE | PTRACE_O_TRACEFORK | PTRACE_O_TRACEVFORK | PTRACE_O_TRACEEXEC | PTRACE_O_EXITKILL);
    struct sigaction action = {.sa_handler = end};
    sigaction(SIGALRM, &action, 0);
    alarm(atoi(argv[3]));
    ptrace(PTRACE_CONT, child, 0, 0);
    while (!over) {
        pid_t thread = waitpid(-1, &status, __WALL);
        if (thread < 0) {
            if (errno == EINTR) continue;
            break;
        }
        if (!WIFSTOPPED(status)) {
            if (thread == child) break;
            continue;
        }
        int signal = WSTOPSIG(status), event = status >> 16;
        if (event == PTRACE_EVENT_EXEC) { /* another program */
            ptrace(PTRACE_DETACH, thread, 0, 0);
            continue;
        }
        if (event || signal == SIGSTOP) signal = 0;
        if (signal == SIGTRAP) {
            struct user_regs_struct registers;
            ptrace(PTRACE_GETREGS, thread, 0, &registers);
            unsigned long here = registers.rip - 1 - base;
            unsigned long *found = bsearch(&here, at, count, sizeof *at, by_address);
            if (found) {
                long i = found - at;
                if (!seen[i]) fprintf(out, "%lx\n", here);
                seen[i] = 1;
                /* A process that it starts has its own copy of the code. */
                int own = memory_of(thread);
                if (pwrite(own, &first[i], 1, base + here) != 1) fail("memory");
                close(own);
                registers.rip--;
                ptrace(PTRACE_SETREGS, thread, 0, &registers);
                signal = 0;
            }
        }
        ptrace(PTRACE_CONT, thread, 0, signal);
    }
    fclose(out);
    kill(child, SIGKILL);
    return 0;
}
