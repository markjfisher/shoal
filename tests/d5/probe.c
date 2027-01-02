// Standalone, clock-indexed PCM generator / receiver. Only the explicit
// M0 server socket and a bounded file in its disposable runtime.
#define _GNU_SOURCE
#include <assert.h>
#ifdef MONITOR_LATENCY_TEST
#include <spa/param/latency-utils.h>
#endif
#include <fcntl.h>
#include <pipewire/filter.h>
#include <pipewire/pipewire.h>
#include <stdatomic.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

#ifdef SHOAL_D5_TRACE
#include "../../src/service/worker/trace.h"
#endif
static unsigned n, channels, capacity, voice;
static bool source, identity;
static void *ports[16];
static float speech[480000];
static unsigned length;
#ifdef SHOAL_OWNER_SIGNAL
#include <signal.h>
static volatile sig_atomic_t start_signal;
static unsigned begin;
static void start_source(int sig) { (void)sig; start_signal=1; }
#endif
struct header {
  atomic_uint done;
  unsigned failed;
  uint64_t first, next, max_ns;
};
static struct header *head;
static float *samples;
static uint64_t now(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec * 1000000000ull + t.tv_nsec;
}
static void process(void *data, struct spa_io_position *p) {
  uint64_t t = now();
  unsigned k = atomic_load(&head->done);
  if (k >= capacity)
    return;
#ifdef SHOAL_D5_TRACE
  struct event *event = trace_begin(p);
  uint64_t mask = 0;
#endif
  uint64_t at = p->clock.position;
  if (!k)
    head->first = at;
  if (p->clock.duration != n || p->clock.rate.denom != 48000 ||
      p->clock.rate.num != 1 || (!identity && k && at != head->next)) {
    if (!head->failed)
      head->failed = p->clock.duration != n ? 4
                     : p->clock.rate.denom != 48000 || p->clock.rate.num != 1
                         ? 5
                         : 1;
#ifdef SHOAL_D5_TRACE
    trace_finish(event, 0, 0, head->failed);
#endif
    return;
  }
  head->next = at + n;
#ifdef SHOAL_OWNER_SIGNAL
  if(source && start_signal && !begin) {
    begin=k+1;
    atomic_store((atomic_uint*)(samples+channels*n*capacity),begin);
  }
#endif
  for (unsigned ch = 0; ch < channels; ch++) {
    struct pw_buffer *b = pw_filter_dequeue_buffer(ports[ch]);
    if (!b) {
#ifndef SHOAL_D5_TIMINGS
      head->failed = 2;
#endif
      // The steady harness scores required planes from server link lifetimes.
      continue;
    }
#ifdef SHOAL_D5_TRACE
    mask |= 1ull << ch;
#endif
    struct spa_data *d = b->buffer->datas;
    struct spa_chunk *c = d->chunk;
    unsigned offset = source ? 0 : c->offset;
    assert(b->buffer->n_datas == 1 && d->data && offset <= d->maxsize &&
           n * 4 <= d->maxsize - offset);
    float *plane = samples + (k * channels + ch) * n;
    if (source) {
      for (unsigned i = 0; i < n; i++) {
#ifdef SHOAL_D5_TIMINGS
#ifdef SHOAL_OWNER_SIGNAL
        unsigned ordinal=k+1-begin;
        unsigned frame=ordinal*n+i;
        unsigned h=frame*2654435761u+ch*2246822519u;
        // Silence up to explicit start, then one lane per block and all together.
        plane[i]= !begin || (ordinal<15 && ordinal!=ch) ? 0 :
          ch==0 ? speech[frame%length] :
          ((int)((h^(h>>16))&65535)-32768)/1048576.f;
#else
        unsigned frame = k*n + i;
        unsigned h = frame * 2654435761u + ch * 2246822519u;
        plane[i] = voice ? speech[frame % length] :
          frame % 4096 == 0 ? 0.625f + (float)(frame / 4096) / 32768.f :
          ((int)((h ^ (h >> 16)) & 65535) - 32768) / 262144.f;
#endif
#else
        unsigned h = (unsigned)(at + i) * 2654435761u + ch * 2246822519u;
        plane[i] = voice ? speech[(k * n + i) % length]
                   : (at + i) % 4096 == 0
                       ? 1.f
                       : ((int)((h ^ (h >> 16)) & 1023) - 512) / 4096.f;
#endif
      }
      memcpy(d->data, plane, n * 4);
      *c = (struct spa_chunk){.size = n * 4, .stride = 4};
    } else {
      assert(c->size >= n * 4 && (!c->stride || c->stride == 4) &&
             !(c->flags & SPA_CHUNK_FLAG_CORRUPTED));
      if (c->flags & SPA_CHUNK_FLAG_EMPTY)
        memset(plane, 0, n * 4);
      else
        memcpy(plane, (char *)d->data + offset, n * 4);
    }
    if (pw_filter_queue_buffer(ports[ch], b) < 0) {
      head->failed = 3;
#ifdef SHOAL_D5_TRACE
      // Keep the failure latched, but record publication per attempted block.
      if (identity && source)
        mask &= ~(1ull << ch);
#endif
    }
  }
#ifdef SHOAL_D5_TRACE
  trace_finish(event, source ? 0 : mask, source ? mask : 0, head->failed);
#endif
  uint64_t dt = now() - t;
  if (dt > head->max_ns)
    head->max_ns = dt;
#ifdef SHOAL_PROBE_TIMESTAMPS
  memcpy((char *)(samples + n * channels * capacity) + k * sizeof t, &t, sizeof t);
#endif
  atomic_store(&head->done, k + 1);
}
static const struct pw_filter_events events = {PW_VERSION_FILTER_EVENTS,
                                               .process = process};
int main(int argc, char **argv) {
  assert(argc == 8);
  char *root = getenv("XDG_RUNTIME_DIR");
  assert(root && !strncmp(root, "/tmp/shoal-", 11) &&
         !strcmp(root, getenv("PIPEWIRE_CONFIG_DIR")));
  struct sockaddr_un addr = {.sun_family = AF_UNIX};
  assert(snprintf(addr.sun_path, sizeof addr.sun_path, "%s/shoal-m0", root) <
         sizeof addr.sun_path);
  int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
  assert(!connect(fd, (struct sockaddr *)&addr, sizeof addr));
  struct ucred cred;
  socklen_t size = sizeof cred;
  assert(!getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &cred, &size) &&
         cred.uid == geteuid() && cred.pid == atoi(argv[1]));
#ifdef SHOAL_D5_TRACE
  trace_init(root);
#endif
  source = atoi(argv[2]);
#ifdef SHOAL_D5_TRACE
  identity = getenv("SHOAL_D5_IDENTITY") != NULL;
#endif
  n = atoi(argv[3]);
  channels = atoi(argv[4]);
  capacity = atoi(argv[5]);
  voice = atoi(argv[6]);
#ifdef SHOAL_D5_TIMINGS
  assert((n == 256 || n == 1024) && channels && channels <= 15 &&
         capacity && capacity < LIMIT && (uint64_t)n * channels * capacity <= 450000000);
#else
  assert(n && n <= 2048 && channels && channels <= 16 && capacity &&
         (uint64_t)n * channels * capacity <= 16000000);
#endif
  if (source && voice) {
    FILE *f = fopen(identity ? getenv("SHOAL_D5_IDENTITY") : "target/d5/input.f32", "rb");
    assert(f);
    length = fread(speech, 4, 480000, f);
    assert(length);
    assert(!identity || length >= n * capacity);
    fclose(f);
  }
  assert(!strchr(argv[7], '/'));
  int dir = open(root, O_DIRECTORY | O_RDONLY);
  int file = openat(dir, argv[7], O_CREAT | O_RDWR | O_EXCL, 0600);
  size_t bytes = sizeof *head + n * channels * capacity * 4;
#ifdef SHOAL_PROBE_TIMESTAMPS
  bytes += capacity * sizeof(uint64_t);
#endif
#ifdef SHOAL_OWNER_SIGNAL
  bytes+=sizeof(atomic_uint);
  if(source)signal(SIGUSR2,start_source);
#endif
  assert(file >= 0 && !ftruncate(file, bytes));
  head = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, file, 0);
  assert(head != MAP_FAILED);
  memset(head, 0, bytes);
  samples = (float *)(head + 1);
  pw_init(NULL, NULL);
  struct pw_main_loop *loop = pw_main_loop_new(NULL);
  struct pw_context *ctx = pw_context_new(pw_main_loop_get_loop(loop), NULL, 0);
  struct pw_core *core = pw_context_connect_fd(ctx, fd, NULL, 0);
  assert(core);
  struct pw_filter *f =
      pw_filter_new(core, argv[7],
                    pw_properties_new("node.name", argv[7], "node.autoconnect",
                                      "false", "media.class", "Filter",
                                      "node.want-driver", "true", NULL));
  struct spa_hook hook;
  pw_filter_add_listener(f, &hook, &events, NULL);
  for (unsigned i = 0; i < channels; i++) {
    char key[24];
    snprintf(key, sizeof key, "lane-%u", i);
    ports[i] = pw_filter_add_port(
        f, source ? PW_DIRECTION_OUTPUT : PW_DIRECTION_INPUT,
        PW_FILTER_PORT_FLAG_MAP_BUFFERS, 1,
        pw_properties_new("format.dsp", "32 bit float mono audio", "port.name",
                          key, NULL),
        NULL, 0);
    assert(ports[i]);
#ifdef MONITOR_LATENCY_TEST
    // Sentinel declarations only. Neither side delays or shifts the audio.
    if (identity && getenv("SHOAL_LATENCY_MARKERS")) {
      uint8_t mem[512];
      struct spa_pod_builder b = SPA_POD_BUILDER_INIT(mem, sizeof mem);
      struct spa_latency_info latency = SPA_LATENCY_INFO(
          source ? SPA_DIRECTION_OUTPUT : SPA_DIRECTION_INPUT);
      latency.min_rate = latency.max_rate = source ? 37 : 19;
      const struct spa_pod *param = spa_latency_build(&b, SPA_PARAM_Latency, &latency);
      assert(param && pw_filter_update_params(f, ports[i], &param, 1) >= 0);
    }
#endif
  }
  assert(!pw_filter_connect(f, PW_FILTER_FLAG_RT_PROCESS, NULL, 0));
  pw_main_loop_run(loop);
}
