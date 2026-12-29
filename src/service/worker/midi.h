// One event bus per worker. All state below belongs to the filter data loop.
#include "../../ladspa/modern/events.h"
#include <spa/control/control.h>
#include <spa/pod/builder.h>
#include <spa/pod/iter.h>
static void *midi_in, *midi_out;
static int listen_channel, send_channel, transpose;
static struct midi_packet packets[MIDI_LIMIT];
static unsigned used;
static bool connected;
static bool held[16][128];
static unsigned last_stream;

static void silence_notes(void) {
  used = 0;
  // A synth may ignore CC123. Release tracked keys explicitly as well.
  for (unsigned ch = 0; ch < 16; ch++)
    for (unsigned key = 0; key < 128; key++)
      if (held[ch][key] && used < MIDI_LIMIT - 32)
        packets[used++] = (struct midi_packet){0, 0x80 | ch, key, 0};
  memset(held, 0, sizeof held);
  for (unsigned ch = 0; ch < 16; ch++) {
    packets[used++] = (struct midi_packet){0, 0xb0 | ch, 64, 0};
    packets[used++] = (struct midi_packet){0, 0xb0 | ch, 123, 0};
  }
}
static void translate(const struct spa_pod_sequence *seq, unsigned n) {
  struct spa_pod_control *c;
  unsigned inspected = 0;
  SPA_POD_SEQUENCE_FOREACH(seq, c) {
    if (++inspected > MIDI_LIMIT || used == MIDI_LIMIT) {
      silence_notes();
      return;
    }
    if (c->type != SPA_CONTROL_Midi || c->offset >= n ||
        c->value.type != SPA_TYPE_Bytes || c->value.size < 2 ||
        (used && c->offset < packets[used - 1].frame))
      continue;
    const uint8_t *data = SPA_POD_BODY(&c->value);
    int op = data[0] >> 4, channel = data[0] & 15;
    if (op < 8 || op > 14 ||
        (listen_channel && channel + 1 != listen_channel) ||
        c->value.size != (unsigned)((op == 12 || op == 13) ? 2 : 3))
      continue;
    int key = data[1], val = c->value.size == 3 ? data[2] : 0;
    if (key > 127 || val > 127)
      continue;
    if (op <= 10)
      key += transpose;
    if (key < 0 || key > 127)
      continue;
    if (send_channel)
      channel = send_channel - 1;
    packets[used++] =
        (struct midi_packet){c->offset, (op << 4) | channel, key, val};
  }
}
static void midi_cycle(unsigned n, bool ready) {
  used = 0;
  unsigned epoch = atomic_load(&stream);
  struct pw_buffer *buf = pw_filter_dequeue_buffer(midi_in);
  if (connected && (!buf || epoch != last_stream || !ready))
    silence_notes();
  last_stream = epoch;
  connected = buf && ready;
  if (buf) {
    struct spa_data *d = plane(buf, 0, true);
    if (ready && d && d->chunk->size &&
        !(d->chunk->flags & SPA_CHUNK_FLAG_EMPTY)) {
      struct spa_pod *pod = spa_pod_from_data(d->data, d->maxsize,
                                              d->chunk->offset, d->chunk->size);
      if (pod && spa_pod_is_sequence(pod) &&
          !(d->chunk->flags & SPA_CHUNK_FLAG_CORRUPTED))
        translate((const struct spa_pod_sequence *)pod, n);
      else
        silence_notes();
    }
    pw_filter_queue_buffer(midi_in, buf);
  }
  // Update only after accepting the complete block. Overflow discards it.
  for (unsigned i = 0; i < used; i++) {
    struct midi_packet m = packets[i];
    int ch = m.status & 15, op = m.status >> 4;
    if (op == 8 || op == 9)
      held[ch][m.key] = op == 9 && m.value;
    if (op == 11 && (m.key == 123 || m.key == 120))
      memset(held[ch], 0, sizeof held[ch]);
  }
  fx_events(packets, used);
  if (!midi_out || !(buf = pw_filter_dequeue_buffer(midi_out)))
    return;
  struct spa_data *d = plane(buf, sizeof(struct spa_pod_sequence), false);
  if (d) {
    struct spa_pod_builder b = SPA_POD_BUILDER_INIT(d->data, d->maxsize);
    struct spa_pod_frame frame;
    spa_pod_builder_push_sequence(&b, &frame, 0);
    if (used > (d->maxsize - b.state.offset) / 24)
      silence_notes();
    for (unsigned i = 0; i < used && d->maxsize - b.state.offset >= 24; i++) {
      struct midi_packet m = packets[i];
      uint8_t bytes[] = {m.status, m.key, m.value};
      spa_pod_builder_control(&b, m.frame, SPA_CONTROL_Midi);
      spa_pod_builder_bytes(&b, bytes, (m.status & 0xe0) == 0xc0 ? 2 : 3);
    }
    spa_pod_builder_pop(&b, &frame);
    *d->chunk = (struct spa_chunk){.size = b.state.offset, .stride = 1};
  }
  pw_filter_queue_buffer(midi_out, buf);
}
