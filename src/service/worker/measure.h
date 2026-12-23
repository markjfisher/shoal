// One short-lived helper owns both non-lingering links. Separate endpoints
// prevent the measurement itself from adding a cycle to the selected route.
#include <math.h>
#include <spa/param/latency-utils.h>
#define MEASURE_LENGTH 96000
#define BURST 1023
struct measurement;
struct endpoint {
  struct measurement *m;
  struct pw_filter *filter;
  struct spa_hook listener;
  void *port;
  uint32_t external, parent, own;
  uint64_t serial, next;
  bool source, seen, linked, has_latency;
  struct spa_latency_info latency;
  atomic_uint frames, driver, quantum, rate;
  atomic_uint_fast64_t start;
};
struct measurement {
  struct endpoint send, receive;
  atomic_bool invalid, armed;
  float *samples;
  const float *pulse;
  unsigned length, link_count;
  uint32_t links[4096];
};
struct measurement_result {
  uint32_t rate, quantum, driver;
  double send_ms, return_ms;
};
static void measure_block(void *data, struct spa_io_position *p) {
  struct endpoint *e = data;
  struct measurement *m = e->m;
  if (!p || p->clock.duration == 0 || p->clock.duration > MEASURE_LENGTH) {
    atomic_store(&m->invalid, true);
    return;
  }
  unsigned n = p->clock.duration;
  float *buf = pw_filter_get_dsp_buffer(e->port, n);
  if (e->source && buf)
    memset(buf, 0, n * sizeof(float));
  if (!atomic_load(&m->armed) || atomic_load(&m->invalid))
    return;
  unsigned k = atomic_load(&e->frames);
  if (k >= m->length)
    return;
  if (!buf || p->clock.rate.num != 1 || p->clock.rate.denom != 48000 ||
      p->clock.flags &
          (SPA_IO_CLOCK_FLAG_DISCONT | SPA_IO_CLOCK_FLAG_XRUN_RECOVER) ||
      (k && (e->next != p->clock.position ||
             atomic_load(&e->driver) != p->clock.id ||
             atomic_load(&e->quantum) != n))) {
    atomic_store(&m->invalid, true);
    return;
  }
  if (!k) {
    atomic_store(&e->start, p->clock.position);
    atomic_store(&e->driver, p->clock.id);
    atomic_store(&e->rate, p->clock.rate.denom);
    atomic_store(&e->quantum, n);
  }
  e->next = p->clock.position + n;
  for (unsigned i = 0; i < n && k < m->length; i++, k++) {
    if (e->source) {
      if (k >= 12000 && (k - 12000) % 24000 < BURST && (k - 12000) / 24000 < 3)
        buf[i] = m->pulse[(k - 12000) % 24000];
    } else
      m->samples[k] = buf[i];
  }
  atomic_store(&e->frames, k);
}
static void measure_param(void *data, void *port, uint32_t id,
                          const struct spa_pod *param) {
  struct endpoint *e = data;
  if (port && id == SPA_PARAM_Latency && param) {
    struct spa_latency_info info;
    if (spa_latency_parse(param, &info) >= 0 &&
        info.direction ==
            (e->source ? SPA_DIRECTION_INPUT : SPA_DIRECTION_OUTPUT)) {
      e->latency = info;
      e->has_latency = true;
    }
  }
}
static const struct pw_filter_events measure_events = {
    PW_VERSION_FILTER_EVENTS, .process = measure_block,
    .param_changed = measure_param};
static uint64_t propnum(const struct spa_dict *props, const char *name) {
  const char *v = spa_dict_lookup(props, name);
  return v ? strtoull(v, NULL, 10) : UINT64_MAX;
}
static void measure_global(void *data, uint32_t id, uint32_t permissions,
                           const char *type, uint32_t version,
                           const struct spa_dict *props) {
  (void)permissions;
  (void)version;
  struct measurement *m = data;
  if (!props)
    return;
  if (!strcmp(type, PW_TYPE_INTERFACE_Link)) {
    if (m->link_count < 4096)
      m->links[m->link_count++] = id;
    else
      atomic_store(&m->invalid, true);
    if (atomic_load(&m->armed))
      atomic_store(&m->invalid, true);
    uint64_t a = propnum(props, "link.output.port"),
             b = propnum(props, "link.input.port");
    if (a == m->send.own && b == m->send.external)
      m->send.linked = true;
    if (a == m->receive.external && b == m->receive.own)
      m->receive.linked = true;
  }
  if (strcmp(type, PW_TYPE_INTERFACE_Port))
    return;
  const char *dir = spa_dict_lookup(props, "port.direction");
  uint64_t parent = propnum(props, "node.id");
  for (unsigned i = 0; i < 2; i++) {
    struct endpoint *e = i ? &m->receive : &m->send;
    if (id == e->external && propnum(props, "object.serial") == e->serial &&
        dir && !strcmp(dir, e->source ? "in" : "out")) {
      e->parent = parent;
      e->seen = true;
    }
    if (parent != PW_ID_ANY && parent == pw_filter_get_node_id(e->filter))
      e->own = id;
  }
}
static void measure_remove(void *data, uint32_t id) {
  struct measurement *m = data;
  for (unsigned i = 0; i < m->link_count; i++)
    if (id == m->links[i]) {
      m->links[i] = m->links[--m->link_count];
      if (atomic_load(&m->armed) || m->send.linked || m->receive.linked)
        atomic_store(&m->invalid, true);
      break;
    }
  if (id == m->send.external || id == m->receive.external)
    atomic_store(&m->invalid, true);
}
static const struct pw_registry_events measure_registry = {
    PW_VERSION_REGISTRY_EVENTS, .global = measure_global,
    .global_remove = measure_remove};
static struct pw_proxy *measure_link(struct pw_core *core, struct endpoint *e) {
  unsigned own = pw_filter_get_node_id(e->filter);
  struct pw_properties *p = pw_properties_new("object.linger", "false", NULL);
  if (!p)
    return NULL;
  pw_properties_setf(p, "link.output.node", "%u", e->source ? own : e->parent);
  pw_properties_setf(p, "link.input.node", "%u", e->source ? e->parent : own);
  pw_properties_setf(p, "link.output.port", "%u",
                     e->source ? e->own : e->external);
  pw_properties_setf(p, "link.input.port", "%u",
                     e->source ? e->external : e->own);
  struct pw_proxy *link =
      pw_core_create_object(core, "link-factory", PW_TYPE_INTERFACE_Link,
                            PW_VERSION_LINK, &p->dict, 0);
  pw_properties_free(p);
  return link;
}
static double measure_hint(struct endpoint *e) {
  if (!e->has_latency)
    return -1;
  struct spa_latency_info *l = &e->latency;
  double ms = (l->min_quantum * atomic_load(&e->quantum) + l->min_rate) / 48.0 +
              l->min_ns / 1e6;
  return isfinite(ms) && ms >= 0 ? ms : -1;
}
static uint64_t measure_now(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return ts.tv_sec * 1000ULL + ts.tv_nsec / 1000000;
}
int measure_path(int fd, uint32_t in, uint64_t in_serial, uint32_t out,
                 uint64_t out_serial, const float *pulse, float *samples,
                 struct measurement_result *res) {
  // Process exits immediately after this call. All callbacks stop before
  // returning.
  struct measurement m = {
      .send = {.source = true,
               .external = in,
               .serial = in_serial,
               .own = PW_ID_ANY},
      .receive = {.external = out, .serial = out_serial, .own = PW_ID_ANY},
      .pulse = pulse,
      .samples = samples,
      .length = MEASURE_LENGTH};
  pw_init(NULL, NULL);
  struct pw_main_loop *ml = pw_main_loop_new(NULL);
  if (!ml)
    return -1;
  struct pw_loop *l = pw_main_loop_get_loop(ml);
  struct pw_context *ctx = pw_context_new(l, NULL, 0);
  if (!ctx)
    return -1;
  struct pw_core *core = pw_context_connect_fd(ctx, fd, NULL, 0);
  if (!core)
    return -1;
  int result = -1;
  struct pw_proxy *a = NULL, *b = NULL;
  struct spa_hook reg_hook;
  struct pw_registry *reg = pw_core_get_registry(core, PW_VERSION_REGISTRY, 0);
  if (!reg)
    goto done;
  for (unsigned i = 0; i < 2; i++) {
    struct endpoint *e = i ? &m.receive : &m.send;
    e->m = &m;
    const char *name = i ? "shoal.measure.receive" : "shoal.measure.send";
    e->filter = pw_filter_new(
        core, name,
        pw_properties_new("node.name", name, "media.class", "Filter",
                          "node.autoconnect", "false", "node.virtual", "true",
                          "node.want-driver", "true", NULL));
    if (!e->filter)
      goto done;
    pw_filter_add_listener(e->filter, &e->listener, &measure_events, e);
    e->port = pw_filter_add_port(
        e->filter, i ? PW_DIRECTION_INPUT : PW_DIRECTION_OUTPUT,
        PW_FILTER_PORT_FLAG_MAP_BUFFERS, 1,
        pw_properties_new("format.dsp", "32 bit float mono audio", "port.name",
                          "test", NULL),
        NULL, 0);
    if (!e->port || pw_filter_connect(e->filter,
                                      PW_FILTER_FLAG_RT_PROCESS |
                                          PW_FILTER_FLAG_CUSTOM_LATENCY,
                                      NULL, 0) < 0)
      goto done;
  }
  pw_registry_add_listener(reg, &reg_hook, &measure_registry, &m);
  bool requested = false;
  uint64_t end = measure_now() + 5500, ready = 0;
  pw_loop_enter(l);
  while (measure_now() < end) {
    if (pw_loop_iterate(l, 20) < 0)
      break;
    if (atomic_load(&m.invalid)) {
      result = -2;
      break;
    }
    if (!requested && m.send.seen && m.receive.seen &&
        m.send.own != PW_ID_ANY && m.receive.own != PW_ID_ANY) {
      if (!(a = measure_link(core, &m.receive)) ||
          !(b = measure_link(core, &m.send)))
        break;
      requested = true;
    }
    if (m.send.linked && m.receive.linked) {
      if (!ready)
        ready = measure_now() + 350;
      if (measure_now() >= ready)
        atomic_store(&m.armed, true);
    }
    if (atomic_load(&m.send.frames) >= m.length &&
        atomic_load(&m.receive.frames) >= m.length) {
      result = -2;
      if (m.send.driver != m.receive.driver ||
          m.send.quantum != m.receive.quantum)
        break;
      *res = (struct measurement_result){m.send.rate, m.send.quantum,
                                         m.send.driver, measure_hint(&m.send),
                                         measure_hint(&m.receive)};
      int64_t diff = (int64_t)m.send.start - (int64_t)m.receive.start;
      if (diff >= -8192 && diff <= 8192)
        result = (int)diff + 8192;
      break;
    }
  }
  pw_loop_leave(l);
done:
  atomic_store(&m.armed, false);
  if (a)
    pw_proxy_destroy(a);
  if (b)
    pw_proxy_destroy(b);
  if (reg)
    pw_proxy_destroy((struct pw_proxy *)reg);
  if (m.send.filter)
    pw_filter_destroy(m.send.filter);
  if (m.receive.filter)
    pw_filter_destroy(m.receive.filter);
  pw_core_disconnect(core);
  pw_context_destroy(ctx);
  pw_main_loop_destroy(ml);
  return result;
}
