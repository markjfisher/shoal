// Only the disposable, single-node 48k/256 lifecycle host. The command
// loop reads counters while live and writes planes after a data-loop barrier.
struct frame {
  uint64_t pos, tick, driver, n, rate, inputs, outputs, fault;
  float in[256], out[2][256];
};
static struct frame capture[512];
static unsigned captured;
static atomic_bool done;
static atomic_uint deliveries;
static atomic_uint bound[3], allocated[3];

static unsigned index_of(struct node *a, void *port) {
  return port == a->in[0] ? 0 : (port == a->out[0] ? 1 : 2);
}
static void buffers(void *data, void *port, struct pw_buffer *b) {
  atomic_fetch_add(&allocated[index_of(data, port)], 1);
}
static void removed(void *data, void *port, struct pw_buffer *b) {
  atomic_fetch_sub(&allocated[index_of(data, port)], 1);
}
static void io_change(void *data, void *port, uint32_t id, void *area,
                      uint32_t size) {
  if (port && id == SPA_IO_Buffers)
    atomic_store(&bound[index_of(data, port)],
                 area && size >= sizeof(struct spa_io_buffers));
}
static void save_frame(struct node *a, struct spa_io_clock *c, unsigned mask,
                       unsigned sent, bool fail) {
  if (mask & 1)
    atomic_fetch_add(&deliveries, 1);
  if (atomic_load(&done) || captured >= 512)
    return;
  struct frame *r = &capture[captured++];
  r->pos = c->position;
  r->tick = c->nsec;
  r->driver = c->id;
  r->n = c->duration;
  r->rate = c->rate.denom;
  r->inputs = mask;
  r->outputs = sent;
  r->fault = fail || a->queue_failed;
  if (c->duration == 256) {
    if (mask & 1)
      memcpy(r->in, a->b.in[0], sizeof r->in);
    for (unsigned i = 0; i < a->no; i++)
      if ((sent & (1u << i)) && !fail)
        memcpy(r->out[i], a->b.out[i], sizeof r->out[i]);
  }
}
static void write_frames(struct node *a) {
  char path[512];
  int n = snprintf(path, sizeof path, "%s/life-%u", getenv("TMPDIR"), a->id);
  if (n < 0 || (size_t)n >= sizeof path || captured >= 512)
    exit(9);
  FILE *f = fopen(path, "wb");
  if (!f || fwrite(capture, sizeof *capture, captured, f) != captured ||
      fclose(f))
    exit(9);
}
