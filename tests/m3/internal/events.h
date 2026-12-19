// One file per process and instrumented translation unit. No file calls,
// allocation or locks from process(). Ignore unmarked processes entirely.
#include <fcntl.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

struct event {
  uint64_t ns, tag, a, b, c, d, e, f;
};
static struct event *journal;
static atomic_uint cursor;
#define LIMIT_EVENTS 8192
static void __attribute__((constructor)) open_journal(void) {
  if (!getenv("EDGE_LOG") || !getenv("TMPDIR"))
    return;
  char path[512];
  int n =
      snprintf(path, sizeof path, "%s/%d." UNIT, getenv("TMPDIR"), getpid());
  if (n < 0 || (size_t)n >= sizeof path)
    abort();
  int fd = open(path, O_CREAT | O_EXCL | O_RDWR, 0600);
  size_t size = LIMIT_EVENTS * sizeof(*journal);
  if (fd < 0 || ftruncate(fd, size))
    abort();
  journal = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
  if (journal == MAP_FAILED)
    abort();
  memset(journal, 0, size);
  close(fd);
}
static inline void log_edge(uint64_t tag, uint64_t a, uint64_t b, uint64_t c,
                            uint64_t d, uint64_t e, uint64_t f) {
  if (!journal)
    return;
  unsigned i = atomic_fetch_add_explicit(&cursor, 1, memory_order_relaxed);
  if (i >= LIMIT_EVENTS)
    return;
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  journal[i] = (struct event){
      ts.tv_sec * 1000000000ull + ts.tv_nsec, tag, a, b, c, d, e, f};
}
