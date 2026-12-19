// Synthetic mono source, -1/2 gain or receiver. Private test daemon only.
#include <pipewire/filter.h>
#include <pipewire/pipewire.h>
#include <stdatomic.h>
#include <stdio.h>
#include <unistd.h>

static void *input, *output;
static unsigned count;
static bool direct;
static float gain;
static struct row {
  uint64_t position, ns;
  float in, out;
  unsigned bad, previous, has_input, has_output;
} history[128];
static atomic_bool ready;

static float value(uint64_t k) { return ((int)(k % 65536) - 32768) / 65536.f; }
static void process(void *data, struct spa_io_position *pos) {
  uint64_t at = pos->clock.position;
  if (pos->clock.duration != 256)
    return;
  float *x = input ? pw_filter_get_dsp_buffer(input, 256) : NULL;
  float *y = output ? pw_filter_get_dsp_buffer(output, 256) : NULL;
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  struct row row = {.position = at,
                    .ns = (uint64_t)ts.tv_sec * 1000000000 + ts.tv_nsec,
                    .has_input = x != NULL,
                    .has_output = y != NULL};
  if (x)
    row.in = x[0];
  for (unsigned i = 0; i < 256; i++) {
    if (y)
      y[i] = input ? (x ? -.5f * x[i] : 0) : value(at + i);
    if (input) {

      if (!x || x[i] != gain * value(at + i))
        row.bad++;
      if (x && x[i] == gain * value(at + i - 256))
        row.previous++;
    }
  }
  if (y)
    row.out = y[0];
  if (count < 128) {
    history[count++] = row;
    if (count == 128)
      atomic_store(&ready, true);
  }
}
static const struct pw_filter_events events = {
    .version = PW_VERSION_FILTER_EVENTS, .process = process};
static void *port(struct pw_filter *f, enum pw_direction d) {
  return pw_filter_add_port(
      f, d, PW_FILTER_PORT_FLAG_MAP_BUFFERS, 1,
      pw_properties_new("format.dsp", "32 bit float mono audio", "port.name",
                        d == PW_DIRECTION_INPUT ? "in" : "out", NULL),
      NULL, 0);
}
int main(int argc, char **argv) {
  if (argc != 2 || !getenv("PIPEWIRE_REMOTE") ||
      strcmp(getenv("PIPEWIRE_REMOTE"), "edge-private"))
    return 2;
  pw_init(&argc, &argv);
  struct pw_main_loop *loop = pw_main_loop_new(NULL);
  struct pw_filter *f = pw_filter_new_simple(
      pw_main_loop_get_loop(loop), argv[1],
      pw_properties_new("node.name", argv[1], "media.class", "Audio/Filter",
                        "node.want-driver", "true", "node.autoconnect", "false",
                        NULL),
      &events, NULL);
  if (!f)
    return 3;
  if (strcmp(argv[1], "source") && !(input = port(f, PW_DIRECTION_INPUT)))
    return 4;
  direct = !strcmp(argv[1], "direct");
  if (!direct && strncmp(argv[1], "sink", 4) &&
      !(output = port(f, PW_DIRECTION_OUTPUT)))
    return 4;
  gain = getenv("EDGE_SERIAL") ? (!strncmp(argv[1], "gain", 4) ? -.5f
                                  : !direct && !output         ? .25f
                                                               : 1.f)
                               : (output || direct ? 1.f : -.5f);
  if (pw_filter_connect(f, PW_FILTER_FLAG_RT_PROCESS, NULL, 0) < 0)
    return 5;
  while (!atomic_load(&ready))
    pw_loop_iterate(pw_main_loop_get_loop(loop), 10);
  for (unsigned i = 0; i < count; i++) {
    struct row *r = &history[i];
    printf("%lu %a %a %u %u %lu %u %u\n", r->position, r->in, r->out, r->bad,
           r->previous, r->ns, r->has_input, r->has_output);
  }
  fflush(stdout);
  pw_main_loop_run(loop);
}
