// Lifecycle regression with real processors and an injected host notification.
// Pass the ZamComp VST3 .so followed by MVerb.clap.
#include "../../src/ladspa/modern/host.cpp"
#include <cassert>
int main(int argc, char **argv) {
  assert(argc == 3);
  for (bool clap : {false, true}) {
    auto h = fx_open(argv[1 + clap], clap, 0, 2048, true);
    assert(h && fx_start(h, "latency-test", "{}", 48000, 2048, true));
    assert(fx_run(h, 256));
    const auto expected = fx_get(h, -1);
    h->liveLatency = 1234; // simulate a previously published delay
    if (clap) {
      auto c = static_cast<ClapHost *>(h);
      c->host.request_restart(&c->host);
    } else {
      static_cast<VstHost *>(h)->restartComponent(kLatencyChanged);
    }
    assert(h->restart && !h->invalid);
    assert(fx_run(h, 64) && !h->parked);
    assert(fx_run(h, 64) && h->parked && fx_get(h, -1) == 1234);
    h->tick();
    assert(!h->parked && fx_get(h, -1) == expected);
    assert(fx_run(h, 256) && h->fade == 128);
    fx_drop(h);
  }
}
