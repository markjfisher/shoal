#include "pipewire/impl-port.c"
#include <assert.h>
PW_LOG_TOPIC(log_port, "pw.port");
static struct impl out;
static struct pw_impl_port_mix link_mix;
static struct spa_io_buffers wire = SPA_IO_BUFFERS_INIT;
struct spa_io_buffers *init_port(struct pw_impl_node *node, bool late) {
  spa_list_init(&node->rt.output_mix);
  spa_list_init(&out.rt.mix_list);
  out.this.node = node;
  out.this.direction = PW_DIRECTION_OUTPUT;
  out.this.rt.io = SPA_IO_BUFFERS_INIT;
  link_mix.p = &out.this;
  link_mix.io[0] = link_mix.io[1] = &wire;
  if (!late)
    do_add_port(NULL, false, 0, NULL, 0, &out.this);
  return &out.this.rt.io;
}
int forward(struct pw_impl_node *node, unsigned k, bool late) {
  struct pw_impl_port *p;
  spa_list_for_each(p, &node->rt.output_mix, rt.node_link)
      tee_process(SPA_CONTAINER_OF(p, struct impl, this));
  if (!k) {
    if (late)
      do_add_port(NULL, false, 0, NULL, 0, &out.this);
    do_add_mix(NULL, false, 0, NULL, 0, &link_mix);
    return -1;
  }
  // Single consumer as observed at the input of mixer-dsp.
  assert(wire.status == SPA_STATUS_HAVE_DATA);
  wire.status = SPA_STATUS_NEED_DATA;
  return wire.buffer_id;
}
