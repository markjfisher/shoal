// Test-only native DSP ports. Exercise the daemon's real scheduler and buffers.
#include <math.h>
#include <pipewire/filter.h>
#include <pipewire/pipewire.h>
#include <stdatomic.h>
#include <stdio.h>
#include <unistd.h>
static struct endpoint {
  void *port[2];
  bool output;
} source = {.output = true}, sink;
static const int period[] = {97, 61};
static float tone[2][97];
static atomic_bool start, measuring;
static uint64_t samples, gaps, bad[2], blocks, next;
static unsigned quantum, rate;
static void process(void *data, struct spa_io_position *position) {
  struct endpoint *end = data;
  const uint32_t n = position->clock.duration;
  uint64_t at = position->clock.position;
  bool measure = !end->output && atomic_load(&start);
  if (!end->output)
    atomic_store(&measuring, measure);
  for (int c = 0; c < 2; c++) {
    float *p = pw_filter_get_dsp_buffer(end->port[c], n);
    for (uint32_t i = 0; i < n; i++) {
      float expected = tone[c][(at + i) % period[c]];
      if (end->output) {
        if (p)
          p[i] = expected;
      } else if (measure && (!p || !(fabsf(p[i] - expected) < 1e-6f)))
        bad[c]++;
    }
  }
  if (measure) {
    if (samples &&
        (at != next || quantum != n || rate != position->clock.rate.denom))
      gaps++;
    quantum = n;
    rate = position->clock.rate.denom;
    next = at + n;
    samples += n;
    blocks++;
  }
}
static const struct pw_filter_events events = {
    .version = PW_VERSION_FILTER_EVENTS, .process = process};
static void create(struct pw_loop *loop, struct endpoint *ep,
                   const char *name) {
  struct pw_filter *f = pw_filter_new_simple(
      loop, name,
      pw_properties_new("node.name", name, "media.class",
                        ep->output ? "Audio/Source" : "Audio/Sink",
                        "node.want-driver", "true", NULL),
      &events, ep);
  if (!f)
    exit(1);
  for (int i = 0; i < 2; i++) {
    ep->port[i] = pw_filter_add_port(
        f, ep->output ? PW_DIRECTION_OUTPUT : PW_DIRECTION_INPUT,
        PW_FILTER_PORT_FLAG_MAP_BUFFERS, 1,
        pw_properties_new("format.dsp", "32 bit float mono audio", "port.name",
                          i ? "FR" : "FL", "audio.channel", i ? "FR" : "FL",
                          NULL),
        NULL, 0);
    if (!ep->port[i])
      exit(1);
  }
  if (pw_filter_connect(f, PW_FILTER_FLAG_RT_PROCESS, NULL, 0) < 0)
    exit(1);
}
// Wait for the sink to acknowledge each boundary before reading counters.
static void command(void *data, int fd, uint32_t mask) {
  char ch;
  if (read(fd, &ch, 1) != 1)
    exit(0);
  if (ch == 's') {
    samples = gaps = blocks = bad[0] = bad[1] = 0;
    atomic_store(&start, true);
    while (!atomic_load(&measuring))
      usleep(1000);
    puts("0");
    fflush(stdout);
    return;
  }
  if (ch == 'e')
    atomic_store(&start, false);
  while (atomic_load(&measuring))
    usleep(1000);
  printf("%u %u %lu %lu %lu %lu %lu\n", rate, quantum, blocks, samples, gaps,
         bad[0], bad[1]);
  fflush(stdout);
}
int main(int argc, char **argv) {
  if (!getenv("PIPEWIRE_REMOTE") ||
      strcmp(getenv("PIPEWIRE_REMOTE"), "shoal-m0"))
    return 2;
  for (int c = 0; c < 2; c++)
    for (int i = 0; i < period[c]; i++)
      tone[c][i] = 0.5 * sin(2 * M_PI * i / period[c]);
  pw_init(&argc, &argv);
  struct pw_main_loop *main = pw_main_loop_new(NULL);
  struct pw_loop *loop = pw_main_loop_get_loop(main);
  create(loop, &source, "test-tones");
  create(loop, &sink, "test-probe");
  pw_loop_add_io(loop, STDIN_FILENO, SPA_IO_IN, false, command, NULL);
  pw_main_loop_run(main);
}
