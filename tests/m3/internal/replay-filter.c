// Compile against pristine 1.6.12 sources, with dead sections removed.
// No daemon or realtime scheduling. Supply the two observed interleavings.
#include "pipewire/filter.c"
#include <assert.h>
PW_LOG_TOPIC(log_filter, "pw.filter");

static struct port output;
static struct spa_io_buffers *io;
static float planes[2][256];
static bool mid;
static void render(void *data, struct spa_io_position *pos) {
  // In the mid-callback case the first filter scan saw no I/O. The
  // output buffers and I/O were available before the DSP helper call.
  if (mid && pos->clock.position == 0)
    output.io = io;
  float *dst = pw_filter_get_dsp_buffer(output.user_data, 256);
  assert(dst);
  for (unsigned i = 0; i < 256; i++)
    dst[i] = (float)(pos->clock.position + i + 1);
}
static const struct pw_filter_events callbacks = {
    .version = PW_VERSION_FILTER_EVENTS, .process = render};
struct spa_io_buffers *init_port(struct pw_impl_node *, bool);
int forward(struct pw_impl_node *, unsigned, bool);

int main(int argc, char **argv) {
  assert(argc == 2);
  mid = !strcmp(argv[1], "mid");
  // Split holds I/O binding identical to early and changes only when
  // the output port joins the RT forwarding list.
  bool late = mid || !strcmp(argv[1], "split");
  assert(late || !strcmp(argv[1], "early"));
  struct spa_io_position position = {0};
  struct pw_impl_node node = {0};
  node.rt.position = &position;
  struct filter filter = {0};
  filter.this.node = &node;
  filter.rt_callbacks = SPA_CALLBACKS_INIT(&callbacks, NULL);
  spa_list_init(&filter.port_list);
  spa_list_append(&filter.port_list, &output.link);
  io = init_port(&node, late);
  if (!mid)
    output.io = io;
  output.direction = SPA_DIRECTION_OUTPUT;
  output.filter = &filter;
  output.n_buffers = 2;
  struct spa_chunk chunks[2] = {0};
  struct spa_data data[2] = {0};
  struct spa_buffer buffers[2] = {0};
  for (unsigned i = 0; i < 2; i++) {
    data[i].data = planes[i];
    data[i].chunk = &chunks[i];
    data[i].maxsize = sizeof planes[i];
    buffers[i].datas = &data[i];
    buffers[i].n_datas = 1;
    output.buffers[i].id = i;
    output.buffers[i].this.buffer = &buffers[i];
    assert(push_queue(&output, &output.dequeued, &output.buffers[i]) == 0);
  }
  unsigned bad = 0, previous = 0;
  for (unsigned k = 0; k <= 108; k++) {
    position.clock.position = k * 256;
    position.clock.cycle = k;
    position.clock.duration = 256;
    assert(impl_node_process(&filter) & SPA_STATUS_HAVE_DATA);
    int id = forward(&node, k, late);
    if (k == 0) {
      assert(id == -1);
      continue;
    }
    assert(id == 0 || id == 1);
    for (unsigned i = 0; i < 256; i++) {
      float x = planes[id][i];
      bad += x != k * 256 + i + 1;
      previous += x == (k - 1) * 256 + i + 1;
    }
  }
  printf("%s incorrect=%u previous=%u queued=%u\n", argv[1], bad, previous,
         output.queued.ring.writeindex - output.queued.ring.readindex);
  return bad != 0;
}

// Only logging is stubbed. No external libpipewire symbols in the replay.
enum spa_log_level pw_log_level = SPA_LOG_LEVEL_NONE;
void pw_log_topic_register(struct spa_log_topic *t) {}
void pw_log_topic_unregister(struct spa_log_topic *t) {}
void pw_log_logt(enum spa_log_level level, const struct spa_log_topic *topic,
                 const char *file, int line, const char *func, const char *fmt,
                 ...) {}
