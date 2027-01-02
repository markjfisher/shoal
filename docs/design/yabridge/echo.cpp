#include <algorithm>
#include <atomic>
#include <cassert>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <dlfcn.h>
#include <pluginterfaces/vst/ivstaudioprocessor.h>
#include <pluginterfaces/vst/ivsteditcontroller.h>
#include <thread>
#ifdef NDEBUG
#error Build the fixture with assertions enabled
#endif
using namespace Steinberg;
using namespace Steinberg::Vst;
struct Echo final : IComponentHandler {
  IEditController *ctl{};
  uint32 addRef() override { return 2; }
  uint32 release() override { return 1; }
  tresult queryInterface(const TUID id, void **p) override {
    *p = nullptr;
    if (!memcmp(id, FUnknown_iid, 16) || !memcmp(id, IComponentHandler_iid, 16))
      *p = this;
    return *p ? kResultOk : kNoInterface;
  }
  tresult beginEdit(ParamID) override { return 0; }
  bool end_echo{};
  std::atomic<bool> overlap{}, entered{}, resume{};
  tresult endEdit(ParamID) override {
    return end_echo ? ctl->setParamNormalized(0, .5) : 0;
  }
  tresult restartComponent(int32) override { return 0; }
  tresult performEdit(ParamID id, double v) override {
    if (overlap.exchange(false)) {
      entered = true;
      while (!resume)
        std::this_thread::yield();
    }
    return ctl->setParamNormalized(id, v);
  }
};
static void requireEcho(bool ok, const char *stage) {
  if (!ok) {
    fprintf(stderr, "FAIL recursive callback (%s)\n", stage);
    std::_Exit(11);
  }
}
int main(int argc, char **argv) {
  if (argc < 2)
    return 2;
  void *mod = dlopen(argv[1], RTLD_NOW);
  if (!mod) {
    puts(dlerror());
    return 2;
  }
  assert(((bool (*)(void *))dlsym(mod, "ModuleEntry"))(mod));
  auto f = ((IPluginFactory * (*)()) dlsym(mod, "GetPluginFactory"))();
  PClassInfo info{};
  assert(f && !f->getClassInfo(0, &info));
  IComponent *c = nullptr;
  assert(!f->createInstance(info.cid, IComponent_iid, (void **)&c));
  Echo echo;
  echo.end_echo = argc > 2 && !strcmp(argv[2], "end");
  assert(!c->initialize(&echo));
  IAudioProcessor *a = nullptr;
  assert(!c->queryInterface(IEditController_iid, (void **)&echo.ctl));
  assert(!c->queryInterface(IAudioProcessor_iid, (void **)&a));
  auto e = echo.ctl;
  assert(!e->setComponentHandler(&echo));
  auto set = e->setParamNormalized(0, .25);
  auto read = e->getParamNormalized(0);
  bool ordinary = set == kResultOk && read == .25;
  fprintf(stderr, "getter on owner %d\n", e->getParamNormalized(1) == 1);
  fprintf(stderr, "%s ordinary setter (result %d, requested .25, read %.6f)\n",
          ordinary ? "PASS" : "FAIL", int(set), read);
  ProcessSetup setup{kRealtime, kSample32, 64, 48000};
  assert(!a->setupProcessing(setup));
  fprintf(stderr, "Starting owner callback%s\n",
          echo.end_echo ? " with endEdit echo" : "");
  requireEcho(!c->setActive(true) && e->getParamNormalized(0) == .5, "owner");
  echo.end_echo = false;
  fprintf(stderr, "owner echo OK\n");
  assert(!a->setProcessing(true));
  using namespace std::chrono;
  long us[100];
  auto start = steady_clock::now();
  bool stall = argc > 2 && !strcmp(argv[2], "stall");
  echo.overlap = argc > 2 && !strcmp(argv[2], "overlap");
  bool overlap = echo.overlap;
  fprintf(stderr, "Starting process callbacks\n");
  std::thread audio([&] {
    if (stall)
      std::this_thread::sleep_for(milliseconds(50));
    ProcessData data{};
    for (int i = 0; i < 100; i++) {
      auto t = steady_clock::now();
      requireEcho(!a->process(data), "process");
      us[i] = duration_cast<microseconds>(steady_clock::now() - t).count();
    }
  });
  if (overlap) {
    while (!echo.entered)
      std::this_thread::yield();
    auto rc = e->setParamNormalized(0, .375);
    fprintf(stderr, "%s\n",
            rc == kResultOk
                ? "Diagnostic: overlapping setter ran on owner"
                : "KNOWN LIMITATION: overlapping setter missed owner");
    echo.resume = true;
  }
  if (stall)
    assert(!e->setParamNormalized(0, .125));
  auto setter =
      duration_cast<milliseconds>(steady_clock::now() - start).count();
  audio.join();
  std::sort(us, us + 100);
  fprintf(stderr, "setter_ms=%ld callback_us p50=%ld p95=%ld max=%ld\n",
          long(setter), us[49], us[94], us[99]);
  requireEcho(e->getParamNormalized(0) == .625, "final readback");
  fprintf(stderr, "audio echo OK\n");
  a->setProcessing(false);
  c->setActive(false);
  e->setComponentHandler(nullptr);
  e->release();
  a->release();
  c->terminate();
  c->release();
  f->release();
  ((bool (*)())dlsym(mod, "ModuleExit"))();
  dlclose(mod);
  return ordinary ? 0 : 10;
}
