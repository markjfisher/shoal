#pragma once
#include <stdint.h>
#define MIDI_LIMIT 256
struct midi_packet {
  uint32_t frame;
  uint8_t status, key, value;
};
#ifdef __cplusplus
extern "C"
#endif
    void fx_events(const struct midi_packet *data, unsigned count);
