// Private experiment only. One writer per filter, fixed, prefaulted storage.
// Inspect after process exit. No I/O, allocation or reuse on the data thread.
#include <fcntl.h>
#include <sys/mman.h>
#include <time.h>
struct event {
  uint64_t ns, clock_ns, position, duration, inputs, outputs;
  uint32_t driver, num, denom, flags, status, finished;
};
static struct event *events_log;
static unsigned cursor;
enum { LIMIT = 1024 };
#ifdef SHOAL_PRIVATE_D5
static float (*pcm)[2][2048];
#endif
static void trace_init(const char *root) {
  int dir = open(root, O_DIRECTORY | O_RDONLY);
  char name[64];
  snprintf(name, sizeof name, "clock-%d", getpid());
  int fd = openat(dir, name, O_CREAT | O_RDWR | O_EXCL, 0600);
  size_t bytes = LIMIT * sizeof(struct event);
  if (fd < 0 || ftruncate(fd, bytes))
    _exit(91);
  events_log = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
  if (events_log == MAP_FAILED)
    _exit(92);
  memset(events_log, 0, bytes);
  close(fd);
#ifdef SHOAL_PRIVATE_D5
  snprintf(name, sizeof name, "planes-%d", getpid());
  fd = openat(dir, name, O_CREAT | O_RDWR | O_EXCL, 0600);
  bytes = LIMIT * sizeof(*pcm);
  if (fd < 0 || ftruncate(fd, bytes))
    _exit(93);
  pcm = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
  if (pcm == MAP_FAILED)
    _exit(94);
  memset(pcm, 0, bytes);
  close(fd);
#endif
  close(dir);
}
static struct event *trace_begin(const struct spa_io_position *p) {
  if (cursor == LIMIT || !p)
    return NULL;
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  struct event *e = &events_log[cursor++];
  *e = (struct event){.ns = t.tv_sec * 1000000000ull + t.tv_nsec,
                      .clock_ns = p->clock.nsec,
                      .position = p->clock.position,
                      .duration = p->clock.duration,
                      .driver = p->clock.id,
                      .num = p->clock.rate.num,
                      .denom = p->clock.rate.denom,
                      .flags = p->clock.flags};
  return e;
}
static void trace_finish(struct event *e, uint64_t i, uint64_t o, unsigned s) {
  if (e) {
    e->inputs = i;
    e->outputs = o;
    e->status = s;
    e->finished = 1;
  }
}
