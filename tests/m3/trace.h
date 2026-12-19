// Optional short captures for 256-frame churn windows only. Preallocated
// before connection. No retained mapping, allocation or logging on RT.
#define TRACE_BLOCKS 40
#define TRACE_WIDTH 8
#define TRACE_N 256
struct trace {
  uint64_t position, driver_ns, entry_ns, input_ns, exit_ns, end_position;
  uint32_t flags, driver, state_epoch, mask;
  float input[TRACE_WIDTH][TRACE_N], output[TRACE_WIDTH][TRACE_N];
};

static struct trace *begin_trace(struct trace *ring, unsigned index,
                                 const struct spa_io_clock *clock, uint64_t t,
                                 unsigned epoch) {
  if (!ring || index >= TRACE_BLOCKS || clock->duration != TRACE_N)
    return NULL;
  struct trace *b = &ring[index];
  b->position = clock->position;
  b->driver_ns = clock->nsec;
  b->entry_ns = t;
  b->flags = clock->flags;
  b->driver = clock->id;
  b->state_epoch = epoch;
  return b;
}

// Main thread only, after the stop_measure data-loop barrier. Only write
// initialized lanes. Binary records use the native host's byte order.
static void write_trace(unsigned id, struct trace *ring, unsigned count,
                        unsigned ni, unsigned no) {
  if (!ring || count > TRACE_BLOCKS)
    exit(9);
  char path[512];
  int n = snprintf(path, sizeof path, "%s/trace-%u", getenv("TMPDIR"), id);
  if (n <= 0 || n >= sizeof path)
    exit(9);
  FILE *f = fopen(path, "wb");
  if (!f)
    exit(9);
  for (unsigned i = 0; i < count; i++) {
    struct trace *b = &ring[i];
    if (fwrite(b, offsetof(struct trace, input), 1, f) != 1 ||
        fwrite(b->input, sizeof b->input[0], ni, f) != ni ||
        fwrite(b->output, sizeof b->output[0], no, f) != no)
      exit(9);
  }
  if (fclose(f) != 0)
    exit(9);
}
