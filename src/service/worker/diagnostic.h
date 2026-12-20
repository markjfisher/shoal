// Private D5 only. Control publishes once after the supervisor verifies
// the binding. No live borrow survives a dequeue/queue pair.
#ifdef SHOAL_D5_TRACE
#include "trace.h"
#endif
struct handles {
  void *control, *audio;
};
static struct handles *handles;
static atomic_uint reason;
static _Atomic(void *) audio;
extern bool d5_poll(struct handles *, unsigned, unsigned);
struct block {
  float in[64][2048], out[64][2048];
};
static struct block planes;
extern unsigned d5_render(void *, struct block *, uint64_t, unsigned, uint64_t,
                          uint64_t, unsigned);

static struct spa_data *plane(struct pw_buffer *buf, unsigned bytes,
                              bool input) {
  struct spa_buffer *b = buf ? buf->buffer : NULL;
  struct spa_data *d = b && b->n_datas == 1 ? b->datas : NULL;
  if (!d || !d->data || !d->chunk)
    return NULL;
  unsigned off = input ? d->chunk->offset : 0;
  if (off > d->maxsize || bytes > d->maxsize - off)
    return NULL;
  return d;
}

static void process(void *data, struct spa_io_position *pos) {
  (void)data;
  while (atomic_load(&stall))
    pause();
#ifdef SHOAL_D5_TRACE
  struct event *event = trace_begin(pos);
#endif
  void *rt = atomic_load(&audio);
  unsigned n = pos && pos->clock.duration <= 2048 ? pos->clock.duration : 0;
  unsigned bytes = n * sizeof(float);
  bool ok = n && pos->clock.rate.num == 1 && pos->clock.rate.denom == 48000 &&
            !atomic_load(&fault);
  unsigned error = !n ? 20 : !ok ? 21 : 0;
  uint64_t ins = 0, outs = 0;
  struct pw_buffer *out[64];
  for (unsigned i = 0; i < count[1]; ++i) {
    out[i] = pw_filter_dequeue_buffer(ports[1][i]);
    if (!out[i])
      continue;
    if (!plane(out[i], bytes, false))
      ok = false;
    else
      outs |= UINT64_C(1) << i;
  }
  for (unsigned i = 0; i < count[0]; ++i) {
    void *p = ports[0][i];
    struct pw_buffer *buf = pw_filter_dequeue_buffer(p);
    memset(planes.in[i], 0, bytes);
    if (!buf)
      continue;
    struct spa_data *d = plane(buf, bytes, true);
    struct spa_chunk *c = d ? d->chunk : NULL;
    if (!c || c->size < bytes || (c->stride && c->stride != sizeof(float)) ||
        (c->flags & SPA_CHUNK_FLAG_CORRUPTED))
      ok = false;
    else {
      ins |= UINT64_C(1) << i;
      if (!(c->flags & SPA_CHUNK_FLAG_EMPTY))
        memcpy(planes.in[i], (char *)d->data + c->offset, bytes);
    }
    if (pw_filter_queue_buffer(p, buf) < 0)
      ok = false;
  }
  if (!ok && !error)
    error = 22;
  if (rt && ok) {
    error = d5_render(rt, &planes, pos->clock.position, n, ins, outs, pos->clock.id);
    ok = !error;
  }
  for (unsigned i = 0; i < count[1]; ++i) {
    if (!out[i])
      continue;
    struct spa_data *d = plane(out[i], bytes, false);
    if (!d)
      continue; // no writable span, never queue stale storage
    if (ok && rt)
      memcpy(d->data, planes.out[i], bytes);
    else
      memset(d->data, 0, bytes);
    *d->chunk =
        (struct spa_chunk){.size = bytes,
                           .stride = sizeof(float),
                           .flags = ok && rt ? 0 : SPA_CHUNK_FLAG_EMPTY};
    if (pw_filter_queue_buffer(ports[1][i], out[i]) < 0)
      ok = false;
  }
#ifdef SHOAL_D5_TRACE
  trace_finish(event, ins, outs, ok ? 0 : error ? error : 23);
#endif
  if (!ok) {
    if (!atomic_load(&fault))
      atomic_store(&reason, error ? error : 23);
    atomic_store(&fault, true);
  }
  atomic_fetch_add(&beats, 1);
}
