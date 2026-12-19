// Single mono endpoint per process. Diagnostic builds only.
#define KEEP 512
struct access {
  uint64_t bound, start, end, token, offset, size, stride, flags, capacity,
      result;
};
struct sample {
  uint64_t seq, at, tick, driver, flags, state, epoch, entry, end, finish, n,
      policy;
  struct access in, out;
  float input[256], output[256];
};
static struct sample history[KEEP];
#ifndef DSP_HELPER
static struct sample *current;
#endif
static unsigned count, trigger;
static atomic_bool frozen;
static atomic_int state;
static atomic_uint generation, binding[2];

static void process(void *, struct spa_io_position *);
static void state_changed(void *, enum pw_filter_state, enum pw_filter_state,
                          const char *);
static void age_state(void *data, enum pw_filter_state old,
                      enum pw_filter_state next, const char *error) {
  atomic_store(&state, next);
  state_changed(data, old, next, error);
}
static void age_io(void *data, void *port, uint32_t id, void *area,
                   uint32_t size) {
  struct node *a = data;
  if (port && id == SPA_IO_Buffers)
    atomic_store(&binding[port == a->out[0]],
                 area && size >= sizeof(struct spa_io_buffers));
}
static void age_add(void *data, void *port, struct pw_buffer *b) {
  // Test-local allocation generation. No mapping is retained.
  b->user_data = (void *)(uintptr_t)(atomic_fetch_add(&generation, 1) + 1);
}
#ifndef DSP_HELPER
static struct access *access_for(void *port) {
  return port == nodes[0].out[0] ? &current->out : &current->in;
}
static struct pw_buffer *age_dequeue(void *port) {
  if (current)
    access_for(port)->start = now();
  return pw_filter_dequeue_buffer(port);
}
static int age_queue(void *port, struct pw_buffer *b) {
  if (!current)
    return pw_filter_queue_buffer(port, b);
  struct access *m = access_for(port);
  m->token = (uintptr_t)b->user_data;
  struct spa_data *d = plane_data(b, 256, port == nodes[0].out[0]);
  if (d) {
    m->offset = d->chunk->offset;
    m->size = d->chunk->size;
    m->stride = d->chunk->stride;
    m->flags = d->chunk->flags;
    m->capacity = d->maxsize;
    if (port == nodes[0].out[0] && m->size == 1024)
      memcpy(current->output, nodes[0].b.out[0], 1024);
  }
  int result = pw_filter_queue_buffer(port, b);
  m->result = result;
  m->end = now();
  return result;
}
#else
// The upstream helper hides the chunk and queue result. Record call
// boundaries and compare opaque plane identity only within this process.
static float *get_plane(void *port, struct access *m) {
  m->start = now();
  float *p = pw_filter_get_dsp_buffer(port, 256);
  m->end = now();
  // Keep the same small, process-local identifier for repeated addresses.
  static uintptr_t keys[64];
  if (p)
    for (unsigned i = 0; i < 64; i++)
      if (!keys[i] || keys[i] == (uintptr_t)p) {
        keys[i] = (uintptr_t)p;
        m->token = i + 1;
        break;
      }
  return p;
}
static void minimal(struct node *a, struct sample *r) {
  float *in = a->ni ? get_plane(a->in[0], &r->in) : NULL;
  float *out = a->no ? get_plane(a->out[0], &r->out) : NULL;
  if (in)
    memcpy(r->input, in, sizeof r->input);
  if (out)
    for (unsigned k = 0; k < 256; k++)
      out[k] = r->output[k] =
          a->ni ? -.5f * r->input[k] : signal_at(r->at + k, 0);
}
#endif

static void age_process(void *data, struct spa_io_position *pos) {
  struct node *a = data;
  struct spa_io_clock *c = &pos->clock;
  struct sample discard;
  bool stopped = atomic_load(&frozen);
  bool pinned = stopped || (trigger && count >= trigger + 256);
  struct sample *r = pinned ? &discard : &history[count % KEEP];
  *r = (struct sample){.entry = now(),
                       .seq = count,
                       .at = c->position,
                       .n = c->duration,
                       .tick = c->nsec,
                       .driver = c->id,
                       .flags = c->flags,
                       .state = atomic_load(&state),
                       .epoch = atomic_load(&a->epoch),
                       .policy = sched_getscheduler(0),
                       .in.bound = atomic_load(&binding[0]),
                       .out.bound = atomic_load(&binding[1])};
  if (c->duration == 256) {
#ifdef DSP_HELPER
    minimal(a, r);
    atomic_fetch_add(&a->beats, 1);
#else
    current = r;
    process(data, pos);
    current = NULL;
    if (r->in.token && r->in.size >= 1024)
      memcpy(r->input, a->b.in[0], sizeof r->input);
#endif
    if (!pinned && !trigger && r->in.token) {
      float gain = a->id == 7                                 ? .25f
                   : (a->id == 4 || a->id == 6 || a->id == 8) ? -.5f
                                                              : 1.f;
      for (unsigned k = 0; k < 256; k++)
        if (r->input[k] != gain * signal_at(r->at + k, 0)) {
          trigger = count + 1;
          break;
        }
    }
  }
  r->finish = c->position;
  r->end = now();
  if (!pinned)
    count++;
  // Pin the initial history on a trigger, continue normal processing in
  // the remainder. Our short runs must fit entirely, checked offline.
}
static void age_write(struct node *a) {
  char path[512];
  int n = snprintf(path, sizeof path, "%s/age-%u", getenv("TMPDIR"), a->id);
  if (n <= 0 || n >= sizeof path)
    exit(9);
  FILE *f = fopen(path, "wb");
  if (!f || fwrite(&count, sizeof count, 1, f) != 1 ||
      fwrite(&trigger, sizeof trigger, 1, f) != 1)
    exit(9);
  unsigned first = count > KEEP ? count - KEEP : 0;
  for (unsigned j = first; j < count; j++)
    if (fwrite(&history[j % KEEP], sizeof *history, 1, f) != 1)
      exit(9);
  if (fclose(f))
    exit(9);
}
#ifndef DSP_HELPER
#define pw_filter_dequeue_buffer age_dequeue
#define pw_filter_queue_buffer age_queue
#endif

#ifdef C_ONLY
// The same explicit-buffer callback without FFI or Rust linkage.
struct handles prepare_rack(unsigned id, unsigned ni, unsigned no,
                            unsigned rate) {
  return (struct handles){.audio = &nodes[0]};
}
void finish_rack(struct handles h) {}
int edit_rack(void *owner, bool replace) { return -1; }
bool process_rack(void *audio, struct block *b, unsigned rate, unsigned n,
                  unsigned mask, bool fail) {
  for (unsigned k = 0; k < n && k < FRAMES; k++)
    b->out[0][k] = mask & 1
                       ? -.5 * b->in[0][k] *
                             (count == 0 && k < 240 ? (k + 1) / 240.0 : 1.0)
                       : 0;
  return !fail;
}
#endif
