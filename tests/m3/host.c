// Private native-filter host. See README.md for ownership and shutdown.
#include <math.h>
#include <pipewire/filter.h>
#include <pipewire/pipewire.h>
#include <sched.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdio.h>
#include <sys/prctl.h>
#include <unistd.h>

#include "trace.h"

#define WIDTH 16
#define FRAMES 2048
#define LIMIT 65536
struct block {
  float in[WIDTH][FRAMES], out[WIDTH][FRAMES];
};
struct handles {
  void *owner, *audio;
};
extern struct handles prepare_rack(unsigned, unsigned, unsigned, unsigned);
extern void finish_rack(struct handles);
extern int edit_rack(void *, bool);
extern bool process_rack(void *, struct block *, unsigned, unsigned, unsigned,
                         bool);

struct stats {
  unsigned rate, n, driver, blocks, gaps, bad, missing, late, faults, changes;
  uint64_t first, next, samples, impulse[WIDTH][101];
  unsigned count[WIDTH], times[LIMIT];
  uint64_t frame[110], stamp[110];
  unsigned stamps, previous_block_matches;
  uint64_t first_bad, max_interval_ns, last_entry_ns;
  float error;
  int policy;
};
struct node {
  struct pw_filter *filter;
  void *in[WIDTH], *out[WIDTH];
  unsigned id, ni, no;
  struct handles rack;
  struct block b;
  struct trace *trace;
  atomic_uint beats, inject, epoch;
  atomic_bool stalled;
  atomic_bool measure;
  bool queue_failed;
  unsigned inputs, outputs, expect[WIDTH];
  struct stats s;
};
static struct node nodes[16];
static unsigned total;
static bool wall;
static struct pw_main_loop *mainloop;

static uint64_t now(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return ts.tv_sec * 1000000000ull + ts.tv_nsec;
}
// Signed clock-indexed, channel-specific exact binary fractions. Full-scale
// markers are separated from payload by amplitude and repeat every 4096 frames.
static float signal_at(uint64_t k, unsigned ch) {
  if (k % 4096 == 0)
    return 1.f;
  unsigned h = (unsigned)k * 2654435761u + ch * 2246822519u;
  return ((int)((h ^ (h >> 16)) & 1023) - 512) / 4096.f;
}

// Keep every borrowed span within a single dequeue/queue pair. The worker
// only reads a complete, contiguous F32 plane and writes initialized bytes.
static struct spa_data *plane_data(struct pw_buffer *buf, unsigned n,
                                   bool output) {
  struct spa_buffer *b = buf ? buf->buffer : NULL;
  struct spa_data *d = b && b->n_datas == 1 ? b->datas : NULL;
  if (!d || !d->data || !d->chunk)
    return NULL;
  uint32_t off = output ? 0 : d->chunk->offset;
  if (off > d->maxsize || n > (d->maxsize - off) / sizeof(float))
    return NULL;
  return d;
}

#ifdef AGE_PROBE
#include "age.h"
#elif defined(LIFECYCLE)
#include "lifecycle/probe.h"
#endif

static bool read_plane(void *port, float *plane, unsigned n) {
  struct pw_buffer *buf = pw_filter_dequeue_buffer(port);
  if (!buf)
    return false;
  struct spa_data *d = plane_data(buf, n, false);
  struct spa_chunk *c = d ? d->chunk : NULL;
  unsigned bytes = n * sizeof(float);
  bool valid = c && c->size >= bytes &&
               (c->stride == 0 || c->stride == sizeof(float)) &&
               !(c->flags & SPA_CHUNK_FLAG_CORRUPTED);
  if (valid) {
    if (c->flags & SPA_CHUNK_FLAG_EMPTY)
      memset(plane, 0, bytes);
    else
      memcpy(plane, (char *)d->data + c->offset, bytes);
  }
  return pw_filter_queue_buffer(port, buf) >= 0 && valid;
}

static void check(struct node *a, unsigned ch, unsigned n, uint64_t at) {
  struct stats *s = &a->s;
  unsigned code = a->expect[ch];
  // Code 301 is only for the disappearing victim. Silence is permitted,
  // stale non-zero samples and unprocessed input still fail the check.
  bool disappearing = code == 301;
  if (disappearing)
    code = 101;
  float gain = code >= 200 ? .25f : code >= 100 ? -.5f : 1.f;
  for (unsigned i = 0; i < n; i++) {
    float y = a->b.in[ch][i],
          x = code ? gain * signal_at(at + i, code % 100 - 1) : 0;
    if (disappearing && y == 0)
      continue;
    float error = fabsf(y - x);
    if (!(error <= 1e-5f)) {
      if (!s->bad)
        s->first_bad = at + i;
      s->bad++;
      if (code && y == gain * signal_at(at + i - n, code % 100 - 1))
        s->previous_block_matches++;
    }
    if (error > s->error)
      s->error = error;
    if (fabsf(y) > .2f && s->count[ch] < 101)
      s->impulse[ch][s->count[ch]++] = at + i;
  }
}
static void process(void *data, struct spa_io_position *pos) {
  struct node *a = data;
  uint64_t t = now(), at = pos->clock.position;
  unsigned n = pos->clock.duration, rate = pos->clock.rate.denom;
  bool measure = atomic_load(&a->measure);
  struct stats *s = &a->s;
  struct trace *record = (measure && n == TRACE_N)
                             ? begin_trace(a->trace, s->blocks, &pos->clock, t,
                                           atomic_load(&a->epoch))
                             : NULL;
  // Deliberate fault injection only. Park just this callback, leaving
  // the control thread responsive. The supervisor kills the victim.
  if (a->rack.audio && atomic_load(&a->inject) == 6) {
    atomic_store(&a->stalled, true);
    sleep(3);
    a->queue_failed = true;
  }
  bool fail =
      a->queue_failed || n == 0 || n > FRAMES || pos->clock.rate.num != 1;
  if (measure && s->blocks && at != s->next && a->rack.audio)
    fail = true;
#ifdef LIFECYCLE
  unsigned sent = 0;
#endif
  struct pw_buffer *buffers[WIDTH];
  struct spa_data *planes[WIDTH];
  for (unsigned j = 0; j < a->no; j++) {
    buffers[j] = pw_filter_dequeue_buffer(a->out[j]);
    planes[j] = plane_data(buffers[j], n, true);
    if (!planes[j] && measure && (a->outputs & (1u << j))) {
      s->missing++;
      fail = true;
    }
  }
  unsigned mask = 0;
  for (unsigned j = 0; j < a->ni; j++) {
    if (n <= FRAMES && read_plane(a->in[j], a->b.in[j], n)) {
      mask |= 1u << j;
      if (measure && !a->no)
        check(a, j, n, at);
    } else if (measure && (a->inputs & (1u << j))) {
      s->missing++;
      fail = true;
    }
  }
  if (record) {
    record->input_ns = now();
    record->mask = mask;
    for (unsigned j = 0; j < a->ni; j++)
      if (mask & (1u << j))
        memcpy(record->input[j], a->b.in[j], sizeof record->input[j]);
  }
  unsigned inject = atomic_load(&a->inject);
  if (!a->ni && inject == 4)
    atomic_store(&a->inject, 0); // exactly one erased block
  if (a->rack.audio) {
    if (!process_rack(a->rack.audio, &a->b, rate, inject == 2 ? FRAMES + 1 : n,
                      mask, fail || inject == 1))
      fail = true;
  } else if (!a->ni && !fail) {
    for (unsigned j = 0; j < a->no; j++)
      for (unsigned i = 0; i < n; i++)
        a->b.out[j][i] = inject == 4 ? 0
                                     : signal_at(at + i + (inject == 5),
                                                 inject == 3 ? j ^ 1 : j);
  }
  for (unsigned j = 0; j < a->no; j++) {
    struct pw_buffer *buf = buffers[j];
    if (!buf)
      continue;
    struct spa_data *d = planes[j];
    if (d) {
      unsigned bytes = n * sizeof(float);
      if (fail)
        memset(d->data, 0, bytes);
      else
        memcpy(d->data, a->b.out[j], bytes);
      // Do not read back through potentially write-only mappings.
      // The control side zeroes all trace lanes before the window.
      if (record && !fail)
        memcpy(record->output[j], a->b.out[j], sizeof record->output[j]);
      *d->chunk = (struct spa_chunk){.size = bytes, .stride = sizeof(float)};
      buf->size = n;
#ifdef LIFECYCLE
      sent |= 1u << j;
#endif
    } else {
      buf->size = 0;
      if (buf->buffer && buf->buffer->n_datas && buf->buffer->datas[0].chunk)
        buf->buffer->datas[0].chunk->size = 0;
    }
    if (pw_filter_queue_buffer(a->out[j], buf) < 0)
      a->queue_failed = true;
  }
#ifdef LIFECYCLE
  save_frame(a, &pos->clock, mask, sent, fail);
#endif
  if (record) {
    record->end_position = pos->clock.position;
    record->exit_ns = now();
  }
  atomic_fetch_add(&a->beats, 1);
  if (measure) {
    if (!s->blocks) {
      s->first = at;
      s->rate = rate;
      s->n = n;
      s->driver = pos->clock.id;
      s->policy = sched_getscheduler(0);
    } else {
      if (at != s->next)
        s->gaps++;
      if (rate != s->rate || n != s->n || pos->clock.id != s->driver)
        s->changes++;
    }
    // First callback timestamp for blocks containing an impulse.
    uint64_t marker = (at + 4095) & ~4095ull;
    if (wall && marker < at + n && s->stamps < 110) {
      s->frame[s->stamps] = marker;
      s->stamp[s->stamps++] = t;
    }
    if (s->last_entry_ns && t - s->last_entry_ns > s->max_interval_ns)
      s->max_interval_ns = t - s->last_entry_ns;
    s->last_entry_ns = t;
    s->next = at + n;
    s->samples += n;
    if (fail)
      s->faults++;
    uint64_t elapsed = now() - t;
    if (elapsed * rate > 1000000000ull * n)
      s->late++;
    if (s->blocks < LIMIT)
      s->times[s->blocks] = (unsigned)elapsed;
    s->blocks++;
  }
}
static void state_changed(void *data, enum pw_filter_state old,
                          enum pw_filter_state state, const char *error) {
  struct node *a = data;
  atomic_fetch_add(&a->epoch, 1);
}
#ifdef AGE_PROBE
static const struct pw_filter_events events = {
    .version = PW_VERSION_FILTER_EVENTS,
    .state_changed = age_state,
    .io_changed = age_io,
    .add_buffer = age_add,
    .process = age_process,
};
#elif defined(LIFECYCLE)
static const struct pw_filter_events events = {
    .version = PW_VERSION_FILTER_EVENTS,
    .state_changed = state_changed,
    .process = process,
    .add_buffer = buffers,
    .remove_buffer = removed,
    .io_changed = io_change,
};
#else
static const struct pw_filter_events events = {.state_changed = state_changed,
                                               .version =
                                                   PW_VERSION_FILTER_EVENTS,
                                               .process = process};
#endif
static void create(struct node *a, unsigned rate, unsigned id, unsigned ni,
                   unsigned no) {
  if (ni > WIDTH || no > WIDTH || (!ni && !no))
    exit(2);
  if (getenv("SHOAL_TRACE")) {
    if (ni > TRACE_WIDTH || no > TRACE_WIDTH || !getenv("TMPDIR"))
      exit(9);
    a->trace = calloc(TRACE_BLOCKS, sizeof(struct trace));
    if (!a->trace)
      exit(9);
  }
  a->id = id;
  a->ni = ni;
  a->no = no;
  if (ni && no)
    a->rack = prepare_rack(id, ni, no, rate);
  const char *passive = "false";
#ifdef LIFECYCLE
  if (getenv("SHOAL_PASSIVE"))
    passive = no ? "out" : "in";
#endif
  char name[80];
  snprintf(name, sizeof name, "shoal-b-%u", id);
  a->filter = pw_filter_new_simple(
      pw_main_loop_get_loop(mainloop), name,
      pw_properties_new("node.name", name, "media.class",
                        getenv("SHOAL_GENERIC_FILTER") ? "Filter"
                                                       : "Audio/Filter",
                        "media.type", "Audio", "media.category", "Filter",
                        "node.want-driver", "true", "node.autoconnect", "false",
                        "node.passive", passive, "node.virtual", "true", NULL),
      &events, a);
  if (!a->filter)
    exit(3);
  for (int d = 0; d < 2; d++)
    for (unsigned j = 0; j < (d ? no : ni); j++) {
      char key[64];
      snprintf(key, sizeof key, "port-%024x%08x", id, j + (d ? 101 : 1));
      void *p = pw_filter_add_port(
          a->filter, d ? PW_DIRECTION_OUTPUT : PW_DIRECTION_INPUT,
          PW_FILTER_PORT_FLAG_MAP_BUFFERS, 1,
          pw_properties_new("format.dsp", "32 bit float mono audio",
                            "port.name", key, NULL),
          NULL, 0);
      if (!p)
        exit(4);
      (d ? a->out : a->in)[j] = p;
    }
  enum pw_filter_flags flags = PW_FILTER_FLAG_RT_PROCESS;
#ifdef LIFECYCLE
  if (total != 1 || ni > 1 || no > 2 || !getenv("TMPDIR"))
    exit(2);
  memset(capture, 0, sizeof capture);
  if (getenv("SHOAL_INACTIVE"))
    flags |= PW_FILTER_FLAG_INACTIVE;
#endif
  if (pw_filter_connect(a->filter, flags, NULL, 0) < 0)
    exit(5);
}

static int barrier(struct spa_loop *l, bool async, uint32_t seq,
                   const void *data, size_t size, void *user) {
  return 0;
}
static void stop_measure(struct node *a) {
  atomic_store(&a->measure, false);
  if (pw_loop_invoke(pw_filter_get_data_loop(a->filter), barrier, 0, NULL, 0,
                     true, NULL) < 0)
    exit(6);
}
static int cmp(const void *x, const void *y) {
  unsigned a = *(const unsigned *)x, b = *(const unsigned *)y;
  return (a > b) - (a < b);
}
static void report(struct node *a) {
  struct stats *s = &a->s;
  if (s->blocks > LIMIT)
    exit(7);
  qsort(s->times, s->blocks, sizeof(unsigned), cmp);
  unsigned last = s->blocks ? s->blocks - 1 : 0;
  printf("{\"id\":%u,\"driver\":%u,\"policy\":%d,\"rate\":%u,\"n\":%u,"
         "\"blocks\":%u,\"first\":%lu,\"samples\":%lu,\"gaps\":%u,\"changes\":%"
         "u,\"bad\":%u,\"error\":%.9g,\"missing\":%u,\"faults\":%u,\"late\":%u,"
         "\"ns\":[%u,%u,%u,%u],\"markers\":[",
         a->id, s->driver, s->policy, s->rate, s->n, s->blocks, s->first,
         s->samples, s->gaps, s->changes, s->bad, s->error, s->missing,
         s->faults, s->late, s->times[last / 2], s->times[last * 95 / 100],
         s->times[last * 99 / 100], s->times[last]);
  for (unsigned j = 0; j < a->ni && !a->no; j++) {
    printf("%s[", j ? "," : "");
    for (unsigned k = 0; k < s->count[j]; k++)
      printf("%s%lu", k ? "," : "", s->impulse[j][k]);
    printf("]");
  }
  printf("],\"stamps\":[");
  for (unsigned k = 0; k < s->stamps; k++)
    printf("%s[%lu,%lu]", k ? "," : "", s->frame[k], s->stamp[k]);
  printf("],\"max_interval_ns\":%lu,\"first_bad\":%lu,\"previous_block_"
         "matches\":%u}",
         s->max_interval_ns, s->first_bad, s->previous_block_matches);
}
static void command(void *data, int fd, uint32_t mask) {
  char line[512];
  if (!fgets(line, sizeof line, stdin) || line[0] == 'q') {
    pw_main_loop_quit(mainloop);
    return;
  }
  printf("[");
  for (unsigned i = 0; i < total; i++) {
    struct node *a = &nodes[i];
    if (i)
      printf(",");
    switch (line[0]) {
#ifdef AGE_PROBE
    case 'z':
      atomic_store(&frozen, true);
      stop_measure(a);
      age_write(a);
      printf("0");
      break;
#endif
#ifdef LIFECYCLE
    case 'v':
      printf("%u", atomic_load(&deliveries));
      break;
    case 'a':
      printf("%d", pw_filter_set_active(a->filter, true));
      break;
    case 'r':
      printf("[%d,%u,%u,%u,%u,%u,%u,%u]", pw_filter_get_state(a->filter, NULL),
             atomic_load(&a->beats), atomic_load(&allocated[0]),
             atomic_load(&allocated[1]), atomic_load(&allocated[2]),
             atomic_load(&bound[0]), atomic_load(&bound[1]),
             atomic_load(&bound[2]));
      break;
    case 'z':
      atomic_store(&done, true);
      stop_measure(a);
      write_frames(a);
      printf("0");
      break;
#endif
    case 'h':
      printf("[%u,%u]", atomic_load(&a->stalled), atomic_load(&a->beats));
      break;
    case 't':
      if (atomic_load(&a->measure))
        exit(9);
      write_trace(a->id, a->trace, a->s.blocks, a->ni, a->no);
      printf("0");
      break;
    case 'b':
      printf("[%u,%u]", pw_filter_get_node_id(a->filter),
             atomic_load(&a->beats));
      break;
    case 's': {
      stop_measure(a);
      memset(&a->s, 0, sizeof a->s);
      if (a->trace)
        memset(a->trace, 0, TRACE_BLOCKS * sizeof(struct trace));
      char *p = line + 1;
      // Grouped hosts may specify one input/output mask per filter.
      if (line[1] == '*') {
        p++;
        for (unsigned j = 0; j < i; j++) {
          strtoul(p, &p, 10);
          strtoul(p, &p, 10);
        }
      }
      a->inputs = strtoul(p, &p, 10);
      a->outputs = strtoul(p, &p, 10);
      for (unsigned j = 0; j < a->ni; j++)
        a->expect[j] = strtoul(p, &p, 10);
      atomic_store(&a->measure, true);
      printf("0");
      break;
    }
    case 'e':
      stop_measure(a);
      report(a);
      break;
    case 'i':
      atomic_store(&a->inject, atoi(line + 1));
      printf("0");
      break;
    case 'p':
    case 'c':
      printf("%d",
             a->rack.owner ? edit_rack(a->rack.owner, line[0] == 'p') : 0);
      break;
    default:
      exit(8);
    }
  }
  puts("]");
  fflush(stdout);
}
int main(int argc, char **argv) {
  if (argc < 3 || argc > 18 || !getenv("SHOAL_AUDIO_TEST") ||
      !getenv("PIPEWIRE_REMOTE") ||
      strcmp(getenv("PIPEWIRE_REMOTE"), "shoal-m0"))
    return 2;
  if (prctl(PR_SET_PDEATHSIG, SIGKILL) || getppid() == 1)
    return 2;
#ifdef AGE_PROBE
  if (argc != 3 || !getenv("TMPDIR"))
    return 2;
  memset(history, 0, sizeof history);
#endif
  wall = getenv("SHOAL_PROBE_STAMPS") != NULL;
  pw_init(&argc, &argv);
  mainloop = pw_main_loop_new(NULL);
  for (int i = 2; i < argc; i++) {
    unsigned id, x, y;
    if (sscanf(argv[i], "%u:%u:%u", &id, &x, &y) != 3)
      return 2;
#ifdef AGE_PROBE
    if (x > 1 || y > 1 || id > 8 || atoi(argv[1]) != 48000)
      return 2;
#endif
    create(&nodes[total++], atoi(argv[1]), id, x, y);
  }
  pw_loop_add_io(pw_main_loop_get_loop(mainloop), STDIN_FILENO, SPA_IO_IN,
                 false, command, NULL);
  pw_main_loop_run(mainloop);
  for (unsigned i = 0; i < total; i++) {
    struct node *a = &nodes[i];
    pw_filter_set_active(a->filter, false);
    stop_measure(a);
    pw_filter_destroy(a->filter);
    free(a->trace);
    if (a->rack.owner)
      finish_rack(a->rack);
  }
  pw_main_loop_destroy(mainloop);
  pw_deinit();
}
