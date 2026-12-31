// C ABI used only by the disposable host. The main loop owns lifetimes, UI
// and state. Only process() and the input staging buffer run on the data loop.
#include <X11/Xlib.h>
#include <X11/Xatom.h>
#include <X11/Xutil.h>
#include <algorithm>
#include <atomic>
#include <chrono>
#include <clap/entry.h>
#include <clap/ext/audio-ports.h>
#include <clap/ext/gui.h>
#include <clap/ext/latency.h>
#include <clap/ext/note-ports.h>
#include <clap/ext/params.h>
#include <clap/ext/state.h>
#include <clap/ext/thread-check.h>
#include <clap/ext/timer-support.h>
#include <clap/factory/plugin-factory.h>
#include <cmath>
#include <cstring>
#include <dlfcn.h>
#include <json-c/json.h>
#include <map>
#include <memory>
#include <pluginterfaces/base/ibstream.h>
#include <pluginterfaces/gui/iplugview.h>
#include <pluginterfaces/vst/ivstaudioprocessor.h>
#include <pluginterfaces/vst/ivsteditcontroller.h>
#include <pluginterfaces/vst/ivstevents.h>
#include <pluginterfaces/vst/ivsthostapplication.h>
#include <pluginterfaces/vst/ivstmessage.h>
#include <pluginterfaces/vst/ivstparameterchanges.h>
#include <poll.h>
#include <stdexcept>
#include <sys/socket.h>
#include <sys/un.h>
#include <thread>
#include <unistd.h>
#include <vector>
#undef None
using namespace Steinberg;
using namespace Steinberg::Vst;
using namespace std;
using namespace std::chrono;
using Json = json_object *;
static Json field(Json o, const char *k) {
  return json_object_object_get(o, k);
}
static void put(Json o, const char *k, Json v) {
  json_object_object_add(o, k, v);
}
static void str(Json o, const char *k, const string &v) {
  put(o, k, json_object_new_string(v.c_str()));
}
static void flag(Json o, const char *k, bool v) {
  put(o, k, json_object_new_boolean(v));
}
static void check(bool v, const char *why) {
  if (!v)
    throw runtime_error(why);
}
static string hex(const void *data, size_t n) {
  string s;
  for (auto p = (const unsigned char *)data; n--; p++) {
    static constexpr char digits[] = "0123456789abcdef";
    s += digits[*p >> 4];
    s += digits[*p & 15];
  }
  return s;
}
// Match plugins.rs. Streams are hex encoded alongside the parameter bank.
static constexpr int limit = 512 * 1024;
static constexpr int editorBytes = 2 * 1024 * 1024 + 4096;
static void editorBuffer(int fd) {
  int size = editorBytes + 4096;
  setsockopt(fd, SOL_SOCKET, SO_SNDBUF, &size, sizeof(size));
}
struct Blob {
  vector<char> data;
  int pos = 0;
  bool overflow = false;
  int read(void *p, int n) {
    if (n < 0)
      return -1;
    n = min(n, max(0, int(data.size()) - pos));
    if (n)
      memcpy(p, data.data() + pos, n);
    pos += n;
    return n;
  }
  int write(const void *p, int n) {
    if (n < 0 || n > limit - pos) {
      overflow = true;
      return -1;
    }
    if (pos + n > int(data.size()))
      data.resize(pos + n);
    if (n)
      memcpy(data.data() + pos, p, n);
    pos += n;
    return n;
  }
  bool load(Json o, const char *key) {
    auto v = field(field(o, key), "value");
    if (!v)
      return false;
    string s = json_object_get_string(v);
    check(s.size() <= 2 * limit && s.size() % 2 == 0, "Invalid state size");
    for (size_t i = 0; i < s.size(); i += 2)
      data.push_back(char(stoul(s.substr(i, 2), nullptr, 16)));
    return true;
  }
  void save(Json o, const char *key) {
    check(!overflow, "Plugin state exceeds 512 KiB per stream");
    auto v = json_object_new_object();
    str(v, "kind", "bytes-v1");
    str(v, "value", hex(data.data(), data.size()));
    put(o, key, v);
  }
};
struct Bus {
  uint32 id;
  int channels;
  string name;
  bool side;
};
struct Param {
  uint32 id;
  string name, unit;
  double lo, hi, def;
  bool ro, integer;
  void *cookie = nullptr;
  int steps = 0;
};
struct Module {
  void *lib = nullptr;
  const clap_plugin_entry_t *entry = nullptr;
  const clap_plugin_factory_t *factory = nullptr;
  IPluginFactory *vst = nullptr;
  bool (*exitModule)() = nullptr;
  ~Module() {
    if (vst)
      vst->release();
    if (exitModule)
      exitModule();
    if (entry)
      entry->deinit();
    if (lib)
      dlclose(lib);
  }
  void open(const string &path, bool clap) {
    lib = dlopen(path.c_str(), RTLD_NOW | RTLD_LOCAL);
    if (!lib)
      throw runtime_error(dlerror());
    if (clap) {
      auto e = (const clap_plugin_entry_t *)dlsym(lib, "clap_entry");
      check(e && clap_version_is_compatible(e->clap_version) &&
                e->init(path.c_str()),
            "CLAP entry failed");
      entry = e;
      factory = (const clap_plugin_factory_t *)entry->get_factory(
          CLAP_PLUGIN_FACTORY_ID);
      check(factory, "Missing CLAP factory");
    } else {
      auto init = (bool (*)(void *))dlsym(lib, "ModuleEntry");
      check(!init || init(lib), "VST3 entry failed");
      exitModule = (bool (*)())dlsym(lib, "ModuleExit");
      auto f = (IPluginFactory * (*)()) dlsym(lib, "GetPluginFactory");
      check(f && (vst = f()), "Missing VST3 factory");
    }
  }
};
static map<string, weak_ptr<Module>> modules;
struct Host;
// Main-loop registry only. Never traverse this list on the audio thread.
static vector<Host *> hosts;
static_assert(atomic<double>::is_always_lock_free);
#include "live.hpp"
struct Host {
  LivePatch trial;
  shared_ptr<Module> module;
  string name, maker, label, identity;
  vector<Bus> buses[2];
  vector<Param> params;
  vector<float *> planes[2];
  vector<vector<float>> buffers[2];
  vector<double> pending, previous;
  unique_ptr<atomic<double>[]> feedback, appliedInputs;
  // Audio thread only. Adopt what is already sounding before comparing
  // ordinary graph controls. Replaying an entire bank can reset a preset.
  void resumeControls() {
    if (trial.owned != LivePatch::Released)
      return;
    for (size_t i = 0; i < params.size(); ++i)
      if (!params[i].ro)
        previous[i] = pending[i] = float(appliedInputs[i].load());
    auto expected = LivePatch::Released;
    trial.owned.compare_exchange_strong(expected, LivePatch::Ordinary);
  }
  struct DisplayValue {
    double raw = NAN;
    string text;
  };
  vector<DisplayValue> labels;
  vector<size_t> switches;
  virtual double parseValue(size_t index, const char *text) = 0;
  virtual string formatValue(size_t index, double value) = 0;
  atomic<bool> dirty{false}, invalid{false};
  bool midi = false, editor = false, stateful = false;
  atomic<bool> active{false};
  int latency = -1;
  // Only the audio thread parks a running processor. The main loop may
  // touch its lifecycle only after observing this acknowledgement.
  atomic<bool> restart{false}, parked{false};
  atomic<int> liveLatency{-1};
  int fade = 128;
  double rateHz = 0;
  int capacity = 0;
  virtual void pauseProcessing() = 0;
  virtual void reactivate() = 0;
  bool disconnected = false;
  int client = -1;
  Display *display = nullptr;
  Window window = 0;
  Atom wmDelete = 0;
  int offset() const { return planes[0].size() + planes[1].size(); }
  virtual ~Host() {
    erase(hosts, this);
    if (client >= 0)
      close(client);
    if (display)
      XCloseDisplay(display);
  }
  virtual void restore(Json) = 0;
  virtual void save(Json, bool program = false) = 0;
  virtual double current(int i) = 0;
  // A live editor can publish a second program while the first save is
  // pending. Keep bounded evidence of what this instance already loaded.
  using Streams = map<string, string>;
  vector<pair<steady_clock::time_point, Streams>> published;
  static Streams streams(Json state) {
    Streams values;
    json_object_object_foreach(state, key, prop) {
      if (auto value = field(prop, "value"))
        values.emplace(key, json_object_get_string(value));
    }
    return values;
  }
  void notifyState() {
    // A program change can alter controls without individual edit gestures.
    // Send the current bank alongside the opaque streams in one transaction.
    auto msg = json_object_new_object(), values = json_object_new_object(),
         state = json_object_new_object();
    put(msg, "controls", values);
    put(msg, "state", state);
    try {
      save(state, true);
      for (size_t i = 0; i < params.size(); i++)
        if (!params[i].ro) {
          double x = current(i);
          if (trial.active()) appliedInputs[i] = x;
          check(isfinite(x), "Cannot read plugin parameter");
          put(values, ("param-" + to_string(params[i].id)).c_str(),
              json_object_new_double(x));
        }
      auto text = string("@") +
                  json_object_to_json_string_ext(msg, JSON_C_TO_STRING_PLAIN);
      if (trial.active()) {
        check(!dirty && trial.program == trial.epoch,
              "Program changed during capture");
        check(text.size() <= editorBytes, "Patch exceeds transfer limit");
        trial.capture = text.substr(1);
        json_object_put(msg);
        return;
      }
      check(text.size() <= editorBytes &&
                send(client, text.data(), text.size(),
                     MSG_NOSIGNAL | MSG_DONTWAIT) == ssize_t(text.size()),
            "Cannot transfer plugin state");
      if (published.size() >= 4)
        published.erase(published.begin());
      published.emplace_back(steady_clock::now(), streams(state));
    } catch (...) {
      json_object_put(msg);
      throw;
    }
    json_object_put(msg);
  }
  virtual void activate(double, int) = 0;
  virtual bool process(int) = 0;
  virtual void open(double) = 0;
  virtual void shut() = 0;
  virtual void update(int, double) = 0;
  virtual void idle() = 0;
  void setup(int frames) {
    for (int i = 0; i < 2; i++) {
      int n = 0;
      for (auto &b : buses[i]) {
        check(b.channels > 0 && b.channels <= 64, "Unsupported bus width");
        n += b.channels;
      }
      check((n > 0 || (!i && midi)) && n <= 64,
            "Requires audio inputs and outputs within rack capacity");
      buffers[i].resize(n);
      for (auto &v : buffers[i]) {
        v.resize(frames);
        planes[i].push_back(v.data());
      }
    }
    const size_t maxParams = module->vst ? 4096 : 1024;
    if (params.size() > maxParams)
      throw runtime_error(to_string(params.size()) + " hosted parameters exceed limit " +
                          to_string(maxParams));
    labels.resize(params.size());
    appliedInputs = make_unique<atomic<double>[]>(params.size());
    feedback = make_unique<atomic<double>[]>(params.size());
    for (size_t i = 0; i < params.size(); i++) {
      if (module->vst && params[i].steps == 1 && !params[i].ro)
        switches.push_back(i);
      pending.push_back(params[i].def);
      previous.push_back(NAN);
      appliedInputs[i] = NAN;
      feedback[i] = params[i].def;
    }
    hosts.push_back(this);
  }
  void describe(Json d) {
    str(d, "name", name);
    str(d, "maker", maker);
    str(d, "label", label);
    str(d, "format", module->vst ? "VST3" : "CLAP");
    put(d, "uid", json_object_new_int(0));
    auto ports = json_object_new_array(), pins = json_object_new_array(),
         meta = json_object_new_object();
    put(d, "ports", ports);
    put(d, "lv2", meta);
    put(meta, "pins", pins);
    put(meta, "factory", json_object_new_object());
    flag(meta, "stateful", stateful);
    flag(meta, "editor", editor);
    if (midi)
      flag(meta, "midi", true);
    if (latency >= 0)
      put(meta, "latency", json_object_new_int64(latency));
    auto add = [&](string key, string title, bool audio, bool input,
                   string group, string unit) {
      auto p = json_object_new_object(), pin = json_object_new_object();
      json_object_array_add(ports, p);
      json_object_array_add(pins, pin);
      str(pin, "key", key);
      str(pin, "kind", audio ? "audio" : "control");
      str(pin, "group", group);
      str(pin, "unit", unit);
      str(p, "name", title);
      flag(p, "audio", audio);
      flag(p, "input", input);
      flag(p, "toggle", false);
      flag(p, "integer", false);
      put(p, "default", json_object_new_double(0));
      flag(p, "logarithmic", false);
      return p;
    };
    for (int i = 0; i < 2; i++)
      for (auto &b : buses[i])
        for (int c = 0; c < b.channels; c++) {
          string suffix = b.channels == 2   ? (c ? " R" : " L")
                          : b.channels == 1 ? ""
                                            : " " + to_string(c + 1);
          add((i ? "out-" : "in-") + to_string(b.id) + "-" + to_string(c),
              b.name + suffix, true, !i, b.side ? "sidechain" : "main", "");
        }
    for (auto &p : params) {
      auto j =
          add("param-" + to_string(p.id), p.name, false, !p.ro, "", p.unit);
      put(j, "min", json_object_new_double(p.lo));
      put(j, "max", json_object_new_double(p.hi));
      put(j, "default", json_object_new_double(p.def));
      flag(j, "integer", p.integer);
      flag(j, "toggle", p.integer && p.lo == 0 && p.hi == 1);
    }
  }
  void emit(int i, double v) {
    if (client < 0 || params[i].ro || !isfinite(v))
      return;
    if (trial.active()) {
      if (!trial.collecting && !trial.reflecting && !dirty &&
          trial.epoch == trial.program)
        trial.gestures[i] = v;
      return;
    }
    char msg[96];
    int n = snprintf(msg, sizeof msg, "[%d,%.17g]", offset() + i, v);
    if (send(client, msg, n, MSG_NOSIGNAL | MSG_DONTWAIT) != n)
      disconnected = true;
  }
  void resize(int w, int h) {
    if (display && window && w > 0 && h > 0 && w <= 8192 && h <= 8192) {
      // The plugin controls its own zoom. A tiled or independently resized
      // parent can clip the embedded view or expose a blank border.
      XSizeHints hints{};
      hints.flags = PSize | PMinSize | PMaxSize;
      hints.width = hints.min_width = hints.max_width = w;
      hints.height = hints.min_height = hints.max_height = h;
      XSetWMNormalHints(display, window, &hints);
      XResizeWindow(display, window, w, h);
    }
  }
  void attach(int fd, double scale) {
    check(editor && !display, "Editor unavailable or already open");
    display = XOpenDisplay(nullptr);
    check(display, "No X11 display. Check XWayland");
    window = XCreateSimpleWindow(display, DefaultRootWindow(display), 0, 0, 480,
                                 280, 0, 0, 0);
    XStoreName(display, window, ("Shoal - " + name).c_str());
    Atom dialog = XInternAtom(display, "_NET_WM_WINDOW_TYPE_DIALOG", False);
    XChangeProperty(display, window,
                    XInternAtom(display, "_NET_WM_WINDOW_TYPE", False), XA_ATOM,
                    32, PropModeReplace, (unsigned char *)&dialog, 1);
    wmDelete = XInternAtom(display, "WM_DELETE_WINDOW", False);
    XSetWMProtocols(display, window, &wmDelete, 1);
    XSelectInput(display, window, StructureNotifyMask);
    XSync(display, False);
    open(scale);
    // Initial controller synchronisation can announce an entire program.
    // Drain it before accepting GUI edits so opening a view never saves it.
    idle();
    if (!trial.active())
      dirty = false;
    XMapRaised(display, window);
    XFlush(display);
    disconnected = false;
    editorBuffer(fd);
    client = fd;
  }
  void detach() {
    if (display) {
      shut();
      XDestroyWindow(display, window);
      XCloseDisplay(display);
      display = nullptr;
      window = 0;
    }
    if (client >= 0) {
      close(client);
      client = -1;
    }
  }
  // Embedded views do not receive ConfigureNotify when only their parent
  // moves. Report the root position so toolkit popups follow the editor.
  void moved() {
    Window root, parent, *children = nullptr;
    unsigned count = 0;
    if (!XQueryTree(display, window, &root, &parent, &children, &count))
      return;
    for (unsigned i = 0; i < count; ++i) {
      XEvent e{};
      auto &c = e.xconfigure;
      c.type = ConfigureNotify;
      c.display = display;
      c.event = c.window = children[i];
      unsigned w, h, border, depth;
      Window unused;
      if (!XGetGeometry(display, c.window, &root, &c.x, &c.y, &w, &h, &border,
                        &depth) ||
          !XTranslateCoordinates(display, c.window, root, 0, 0, &c.x, &c.y,
                                 &unused))
        continue;
      c.width = w;
      c.height = h;
      c.border_width = border;
      XSendEvent(display, c.window, False, StructureNotifyMask, &e);
    }
    XFree(children);
  }
  void tick();
};
#include "events.h"
// Borrowed only during the synchronous render on this worker's data loop.
static thread_local const midi_packet *midiPackets;
static thread_local unsigned messageCount;
extern "C" void fx_events(const midi_packet *data, unsigned count) {
  midiPackets = data;
  messageCount = min(count, unsigned(MIDI_LIMIT));
}
#include "vst.hpp"

#include "clap.hpp"
using Object = unique_ptr<json_object, decltype(&json_object_put)>;
static Object object(Json j) { return Object(j, json_object_put); }
static string encode(Json j) {
  return json_object_to_json_string_ext(j, JSON_C_TO_STRING_PLAIN);
}
static thread_local string result, error;
extern "C" const char *fx_error() { return error.c_str(); }
extern "C" const char *fx_result() { return result.c_str(); }
extern "C" Host *fx_open(const char *path, bool clap, int index, int frames, bool probeView) {
  try {
    auto &m = modules[path];
    auto mod = m.lock();
    if (!mod) {
      mod = make_shared<Module>();
      mod->open(path, clap);
      m = mod;
    }
    unique_ptr<Host> h;
    result.clear();
    error.clear();
    if (clap) {
      auto f = mod->factory;
      if (uint32(index) >= f->get_plugin_count(f))
        return nullptr;
      auto x = make_unique<ClapHost>();
      x->module = mod;
      x->init(f->get_plugin_descriptor(f, index));
      h = move(x);
    } else {
      if (index >= mod->vst->countClasses())
        return nullptr;
      PClassInfo info{};
      check(mod->vst->getClassInfo(index, &info) == kResultOk,
            "Failed to read class");
      check(!strcmp(info.category, kVstAudioEffectClass),
            "Not a VST3 audio effect");
      auto x = make_unique<VstHost>();
      x->module = mod;
      x->init(info, probeView);
      h = move(x);
    }
    h->setup(frames);
    auto d = object(json_object_new_object());
    h->describe(d.get());
    result = encode(d.get());
    return h.release();
  } catch (exception &e) {
    error = e.what();
    return nullptr;
  }
}
// Main-loop only. Never infer that an unrelated preset or restore is live.
extern "C" bool fx_ack_state(const char *id, const char *state) {
  try {
    auto obj = object(json_tokener_parse(state));
    if (!obj)
      return false;
    auto values = Host::streams(obj.get());
    for (auto h : hosts) {
      if (h->identity != id)
        continue;
      auto &pending = h->published;
      for (auto it = pending.begin(); it != pending.end(); ++it) {
        if (it->second == values && steady_clock::now() - it->first < seconds(10)) {
          pending.erase(pending.begin(), next(it));
          return true;
        }
      }
    }
  } catch (...) {
  }
  return false;
}
extern "C" void fx_drop(Host *h) { delete h; }
extern "C" bool fx_start(Host *h, const char *identity, const char *state,
                         double rate, int frames, bool active) {
  try {
    h->identity = identity;
    h->rateHz = rate;
    h->capacity = frames;
    auto s = object(json_tokener_parse(state));
    check(bool(s), "Bad state");
    h->restore(s.get());
    if (h->midi)
      for (size_t i = 0; i < h->params.size(); ++i)
        if (!h->params[i].ro && float(h->current(i)) == float(h->pending[i]))
          h->appliedInputs[i] = h->previous[i] = h->pending[i];
    for (size_t i = 0; i < h->params.size(); i++)
      if (!h->params[i].ro && h->previous[i] != h->pending[i])
        h->update(i, h->pending[i]);
    if (active || h->module->vst)
      h->activate(rate, frames);
    h->liveLatency = h->latency;
    if (!active && h->module->vst) {
      // Split controllers may receive sample rate and buffer size only as
      // output parameters. Prime the private stopped-editor copy with silence.
      check(h->process(frames), "Cannot initialise stopped VST3 controller");
    }
    h->dirty = false;
    return true;
  } catch (exception &e) {
    error = e.what();
    return false;
  }
}
extern "C" const char *fx_capture(Host *h) {
  try {
    auto s = object(json_object_new_object());
    h->save(s.get());
    result = encode(s.get());
    return result.c_str();
  } catch (exception &e) {
    error = e.what();
    return nullptr;
  }
}
extern "C" void fx_set(Host *h, int i, float x) {
  h->resumeControls();
  h->pending[i] = x;
}
extern "C" float *fx_plane(Host *h, int side, int i) {
  return h->buffers[side][i].data();
}
extern "C" bool fx_run(Host *h, int frames) {
  try {
    if (h->invalid)
      return false;
    // Output planes have already been silenced by the caller.
    if (h->parked.load(memory_order_acquire))
      return true;
    if (!h->process(frames))
      return false;
    const bool down = h->restart.load(memory_order_acquire);
    if (down || h->fade < 128) {
      for (int i = 0; i < frames; ++i) {
        h->fade = clamp(h->fade + (down ? -1 : 1), 0, 128);
        for (auto out : h->planes[1])
          out[i] *= float(h->fade) / 128.f;
      }
      if (down && !h->fade) {
        h->pauseProcessing();
        h->parked.store(true, memory_order_release);
      }
    }
    return true;
  } catch (...) {
    return false;
  }
}
extern "C" double fx_get(Host *h, int i) {
  return i < 0             ? h->liveLatency.load()
         : h->params[i].ro ? h->feedback[i].load()
                           : h->current(i);
}
static void message(int fd, const string &s) {
  send(fd, s.data(), s.size(), MSG_NOSIGNAL | MSG_DONTWAIT);
}
void Host::tick() {
  if (parked.load(memory_order_acquire) && !invalid) {
    restart = false;
    try {
      reactivate();
      liveLatency = latency;
      parked.store(false, memory_order_release);
    } catch (...) {
      invalid = true;
      throw;
    }
  }
  idle();
  if (client < 0 && !trial.active())
    return;
  bool done = disconnected;
  for (int j = 0; client >= 0 && j < 64; j++) {
    char buf[256];
    int n = recv(client, buf, sizeof(buf) - 1, MSG_DONTWAIT);
    if (n < 0 && errno == EAGAIN)
      break;
    if (n <= 0) {
      done = true;
      break;
    }
    buf[n] = 0;
    if (!strcmp(buf, "raise")) {
      XMapRaised(display, window);
      XFlush(display);
      continue;
    }
    if (!strcmp(buf, "close")) {
      done = true;
      break;
    }
    auto msg = object(json_tokener_parse(buf));
    check(msg && json_object_is_type(msg.get(), json_type_array) &&
              json_object_array_length(msg.get()) == 2,
          "Invalid editor message");
    int i =
        json_object_get_int(json_object_array_get_idx(msg.get(), 0)) - offset();
    double x = json_object_get_double(json_object_array_get_idx(msg.get(), 1));
    check(i >= 0 && i < int(params.size()) && !params[i].ro && isfinite(x) &&
              x >= float(params[i].lo) && x <= float(params[i].hi),
          "Invalid editor control");
    if (!trial.active() && !dirty.load())
      update(i, x);
  }
  for (int j = 0; display && j < 128 && XPending(display); j++) {
    XEvent e;
    XNextEvent(display, &e);
    if (e.type == ConfigureNotify && e.xconfigure.window == window)
      moved();
    if (e.type == ClientMessage && Atom(e.xclient.data.l[0]) == wmDelete)
      done = true;
  }
  bool changed = dirty.exchange(false);
  // Give the PipeWire loop a heartbeat between dispatching editor events
  // and enumerating a bridged controller. Further changes supersede this
  // capture before we ask the controller for any opaque state.
  if (changed && trial.enabled) {
    trial.owned = LivePatch::Live;
    trial.program = ++trial.epoch;
    trial.revision = 0;
    trial.capture.clear();
    trial.failure.clear();
    trial.gestures.clear();
    trial.collecting = true;
    message(client, "syncing");
  } else if (changed || trial.collecting) {
    trial.collecting = false;
    try {
      if (!trial.active())
        message(client, "syncing");
      notifyState();
      if (trial.active())
        message(client, "live:" + to_string(trial.program));
    } catch (const exception &e) {
      // A failed program capture does not invalidate the editor or DSP.
      if (trial.active())
        trial.failure = e.what();
      message(client, string("#Patch not saved · ") + e.what());
    }
  }
  if (client < 0)
    return;
  if (done) {
    message(client, "closed");
    detach();
  } else
    message(client, "ready");
}
static int endpoint(pid_t pid, bool server) {
  int fd = socket(
      AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC | (server ? SOCK_NONBLOCK : 0), 0);
  if (fd < 0)
    return -1;
  sockaddr_un addr{};
  addr.sun_family = AF_UNIX;
  snprintf(addr.sun_path + 1, sizeof(addr.sun_path) - 1, "shoal.fx.%d", pid);
  if (server ? (bind(fd, (sockaddr *)&addr, sizeof(addr)) || listen(fd, 2))
             : connect(fd, (sockaddr *)&addr, sizeof(addr))) {
    close(fd);
    return -1;
  }
  return fd;
}
static bool peer(int fd, pid_t pid) {
  ucred u{};
  socklen_t n = sizeof u;
  return !getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &u, &n) &&
         u.uid == geteuid() && (!pid || pid == u.pid);
}
static void acceptEditor(int fd) {
  char buf[4096];
  int n = recv(fd, buf, sizeof(buf) - 1, MSG_DONTWAIT);
  check(n > 0 && peer(fd, 0), "Invalid editor request");
  buf[n] = 0;
  auto o = object(json_tokener_parse(buf));
  auto get = [&](const char *k) {
    auto p = json_object_get_string(field(o.get(), k));
    check(p, "Missing editor context");
    return string(p);
  };
  auto id = get("id"), disp = get("display"), auth = get("authority");
  check(disp.size() > 1 && disp[0] == ':' &&
            disp.find_first_not_of("0123456789.", 1) == string::npos,
        "Requires local XWayland");
  Host *target = nullptr;
  for (auto h : hosts)
    if (h->identity == id) {
      check(!target, "Rack changing. Reopen editor");
      target = h;
    }
  check(target && !target->display, "Processor unavailable or already open");
  setenv("DISPLAY", disp.c_str(), 1);
  if (!auth.empty())
    setenv("XAUTHORITY", auth.c_str(), 1);
  try {
    target->attach(fd, json_object_get_double(field(o.get(), "scale")));
  } catch (...) {
    target->detach();
    throw;
  }
}
// Offline jobs share the lifecycle but never open a live editor listener.
extern "C" bool fx_offline_tick(Host *h) {
  try {
    h->tick();
    return !h->invalid;
  } catch (...) {
    return false;
  }
}
#include "live_control.hpp"
extern "C" void fx_tick() {
  if (hosts.empty())
    return;
  static int listener = endpoint(getpid(), true);
  static int handshake = -1;
  static steady_clock::time_point deadline;
  if (listener >= 0) {
    if (handshake < 0) {
      handshake =
          accept4(listener, nullptr, nullptr, SOCK_CLOEXEC | SOCK_NONBLOCK);
      deadline = steady_clock::now() + seconds(1);
    }
    pollfd waiting{handshake, POLLIN, 0};
    int fd = -1;
    if (handshake >= 0 &&
        (poll(&waiting, 1, 0) > 0 || steady_clock::now() > deadline)) {
      fd = handshake;
      handshake = -1;
    }
    if (fd >= 0) {
      try {
        acceptEditor(fd);
      } catch (exception &e) {
        message(fd, string("!") + e.what());
        close(fd);
      }
    }
  }
  for (auto h : hosts)
    try {
      h->tick();
    } catch (exception &e) {
      message(h->client, string("!") + e.what());
      h->detach();
    }
}
// GUI helper forwards bounded datagrams. It never loads the live plugin.
extern "C" bool fx_editor(Host *h, int pid, const char *handshake,
                          double scale) {
  try {
    if (h) {
      h->attach(0, scale);
      while (h->client >= 0) {
        h->tick();
        this_thread::sleep_for(milliseconds(15));
      }
      return true;
    }
    int fd = endpoint(pid, false);
    check(fd >= 0 && peer(fd, pid), "Rack worker changed. Reopen editor");
    message(fd, handshake);
    editorBuffer(0);
    vector<char> b(editorBytes);
    for (;;) {
      pollfd f[] = {{0, POLLIN, 0}, {fd, POLLIN, 0}};
      check(poll(f, 2, 5000) > 0, "Editor timed out");
      for (int i = 0; i < 2; i++)
        if (f[i].revents) {
          int n = recv(f[i].fd, b.data(), b.size(), 0);
          check(n > 0, "Rack editor closed unexpectedly");
          string s(b.data(), n);
          if (i && s == "closed")
            return true;
          if (i && s.starts_with("@")) {
            if (send(0, s.data(), n, MSG_NOSIGNAL) != n)
              message(0, "#Patch not saved · editor transfer failed");
            continue;
          }
          check(send(f[1 - i].fd, s.data(), n, MSG_NOSIGNAL) == n,
                "Editor disconnected");
          if (i && (s == "handoff" || s.starts_with("!")))
            return true;
        }
    }
  } catch (exception &e) {
    error = e.what();
    return false;
  }
}

// Called after retirement on the control thread. Only the render thread writes
// the output slots, and no plugin method is invoked here.
extern "C" const char *fx_levels() {
  if (hosts.empty())
    return nullptr;
  auto root = object(json_object_new_object());
  int remaining = 256;
  for (auto h : hosts) {
    auto key = h->identity.substr(0, h->identity.find(':'));
    auto row = json_object_new_object();
    if (h->latency >= 0)
      put(row, "latency_frames", json_object_new_int(h->latency));
    for (size_t i = 0; i < h->params.size() && remaining > 0; i++)
      if (h->params[i].ro) {
        double x = h->feedback[i].load();
        if (isfinite(x)) {
          put(row, ("param-" + to_string(h->params[i].id)).c_str(),
              json_object_new_double(x));
          remaining--;
        }
      }
    put(root.get(), key.c_str(), row);
  }
  result = encode(root.get());
  return result.c_str();
}

// Control thread only. Display strings are advisory and never enter plugin
// signatures, saved controls, or the real-time processing path.
extern "C" const char *fx_display() {
  if (hosts.empty())
    return nullptr;
  auto root = object(json_object_new_object());
  int budget = 128;
  for (auto h : hosts) {
    auto row = json_object_new_object();
    put(root.get(), h->identity.substr(0, h->identity.find(':')).c_str(), row);
    auto show = [&](size_t i, double x) {
      const auto &p = h->params[i];
      budget--;
      auto &label = h->labels[i];
      if (x != label.raw) {
        label.raw = x;
        label.text.clear();
        try {
          auto value = h->formatValue(i, x);
          if (value.size() <= 64 &&
              value.find_first_of("\r\n\t") == string::npos)
            label.text = value;
        } catch (...) {
          // A plugin may decline to format a value.
        }
      }
      auto pair = json_object_new_array();
      json_object_array_add(pair, json_object_new_double(x));
      json_object_array_add(pair, json_object_new_string(label.text.c_str()));
      put(row, ("param-" + to_string(p.id)).c_str(), pair);
    };
    // Reserve native labels for ambiguous switches even deep in a large
    // instrument bank, within the existing control-thread display budget.
    for (size_t i : h->switches) {
      if (!budget)
        break;
      double x = h->appliedInputs[i].load();
      if (x > 0 && x < 1)
        show(i, x);
    }
    for (size_t i = 0; i < h->params.size() && budget > 0; i++) {
      const auto &p = h->params[i];
      double x = p.ro ? h->feedback[i].load() : h->appliedInputs[i].load();
      if (isfinite(x) && !(h->module->vst && !p.ro && p.steps == 1 && x > 0 && x < 1))
        show(i, x);
    }
  }
  result = encode(root.get());
  return result.size() <= 12288 ? result.c_str() : nullptr;
}

// Used only by the short-lived precision-entry helper. Verify the round trip
// because some controllers silently clamp or treat arbitrary text as zero.
extern "C" double fx_parse(Host *h, size_t i, const char *input) {
  if (i >= h->params.size() || h->params[i].ro)
    return NAN;
  try {
    double x = h->parseValue(i, input);
    if (!isfinite(x) || x < h->params[i].lo || x > h->params[i].hi)
      return NAN;
    auto label = h->formatValue(i, x);
    char *end;
    double want = strtod(input, &end);
    if (end == input)
      return label == input ? x : NAN;
    if (*end || !isfinite(want))
      return NAN;
    double got = strtod(label.c_str(), &end);
    if (end == label.c_str() || !isfinite(got) ||
        abs(want - got) > 1e-5 * max(1., abs(want)))
      return NAN;
    return x;
  } catch (...) {
    return NAN;
  }
}
