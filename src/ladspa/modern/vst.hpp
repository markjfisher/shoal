// Host-side COM interfaces have enclosing lifetimes. They cannot outlive
// the plugin or the call borrowing a stream or process block.
#define REFCOUNT                                                               \
  uint32 addRef() override { return 1; }                                       \
  uint32 release() override { return 1; }
#define PROVIDE(T)                                                             \
  if (!memcmp(iid, T##_iid, 16)) {                                             \
    *out = static_cast<T *>(this);                                             \
    addRef();                                                                  \
    return kResultOk;                                                          \
  }
#define BASIC(T)                                                               \
  REFCOUNT tresult queryInterface(const TUID iid, void **out) override {       \
    PROVIDE(T) PROVIDE(FUnknown) *out = nullptr;                               \
    return kNoInterface;                                                       \
  }
struct Notes : IEventList {
  BASIC(IEventList)
  Event events[MIDI_LIMIT]{};
  int count = 0;
  int32 getEventCount() override { return count; }
  tresult getEvent(int32 index, Event &out) override {
    if (index < 0 || index >= count)
      return kInvalidArgument;
    out = events[index];
    return kResultOk;
  }
  tresult addEvent(Event &) override { return kNotImplemented; }
};
struct Stream : IBStream, Blob {
  BASIC(IBStream)
  tresult read(void *p, int n, int *r) override {
    int k = Blob::read(p, n);
    if (r)
      *r = k;
    return k > 0 || k == n ? kResultOk : kResultFalse;
  }
  tresult write(void *p, int n, int *r) override {
    int k = Blob::write(p, n);
    if (r)
      *r = k;
    return k == n ? kResultOk : kResultFalse;
  }
  tresult tell(int64 *v) override {
    *v = pos;
    return kResultOk;
  }
  tresult seek(int64 x, int mode, int64 *r) override {
    if (x > limit || x < -limit)
      return kResultFalse;
    x += mode == 1 ? pos : mode == 2 ? int(data.size()) : 0;
    if (x < 0 || x > limit)
      return kResultFalse;
    pos = x;
    if (r)
      *r = x;
    return kResultOk;
  }
};
// Repeated MIDI changes for one parameter need distinct sample offsets.
// Share a bounded pool across all input queues, reset once per block.
struct ExtraPoints {
  struct Item {
    int offset, next;
    double value;
  } items[MIDI_LIMIT];
  unsigned used = 0;
};
struct Point : IParamValueQueue {
  ExtraPoints *pool = nullptr;
  int first = -1, last = -1;
  BASIC(IParamValueQueue)
  ParamID id = 0;
  double value = 0;
  int count = 0, offset = 0;
  ParamID getParameterId() override { return id; }
  int getPointCount() override { return count; }
  tresult getPoint(int i, int &o, double &v) override {
    if (i < 0 || i >= count)
      return kResultFalse;
    if (i == count - 1) {
      o = offset;
      v = value;
    } else {
      int at = first;
      while (i--)
        at = pool->items[at].next;
      o = pool->items[at].offset;
      v = pool->items[at].value;
    }
    return kResultOk;
  }
  tresult addPoint(int o, double v, int &i) override {
    if (pool && count && o > offset) {
      if (pool->used == MIDI_LIMIT)
        return kResultFalse;
      int at = pool->used++;
      pool->items[at] = {offset, -1, value};
      if (count == 1)
        first = at;
      else
        pool->items[last].next = at;
      last = at;
      count++;
    } else if (!count)
      count = 1;
    offset = o;
    value = v;
    i = count - 1;
    return kResultOk;
  }
};
struct Changes : IParameterChanges {
  BASIC(IParameterChanges)
  vector<Point> points;
  // Built at activation. Only slots below count with the matching ID are
  // current, so resetting a block needs no allocation or table clearing.
  map<ParamID, int> slots;
  void prepare(const vector<Param> &params, size_t extra) {
    points.resize(params.size() + extra);
    for (auto &p : params)
      slots.emplace(p.id, -1);
  }
  int count = 0;
  int getParameterCount() override { return count; }
  Point *getParameterData(int i) override {
    return i >= 0 && i < count ? &points[i] : nullptr;
  }
  Point *addParameterData(const ParamID &id, int &i) override {
    auto slot = slots.find(id);
    if (slot != slots.end()) {
      i = slot->second;
      if (i >= 0 && i < count && points[i].id == id)
        return &points[i];
    } else {
      // Some controllers map MIDI to IDs outside the public bank.
      for (i = 0; i < count; i++)
        if (points[i].id == id)
          return &points[i];
    }
    if (count == int(points.size()))
      return nullptr;
    i = count;
    if (slot != slots.end())
      slot->second = i;
    auto &p = points[count++];
    p.id = id;
    p.count = 0;
    return &p;
  }
};
static string text(const TChar *s) {
  string r;
  for (int i = 0; i < 128 && s[i]; i++) {
    unsigned x = s[i];
    if (x < 128)
      r += char(x);
    else if (x < 2048) {
      r += char(192 | (x >> 6));
      r += char(128 | (x & 63));
    } else if (x < 0xd800 || x >= 0xe000) {
      r += char(224 | (x >> 12));
      r += char(128 | ((x >> 6) & 63));
      r += char(128 | (x & 63));
    }
  }
  return r;
}
struct Timer {
  milliseconds period;
  steady_clock::time_point next;
  bool due() {
    auto now = steady_clock::now();
    if (now < next)
      return false;
    next = now + period;
    return true;
  }
};
#include "message.hpp"
struct VstHost : Host,
                 IHostApplication,
                 IComponentHandler,
                 IComponentHandler2,
                 IPlugFrame,
                 Linux::IRunLoop {
  IComponent *c = nullptr;
  IAudioProcessor *dsp = nullptr;
  IEditController *ctl = nullptr;
  vector<string> displayUnits;
  map<ParamID, size_t> indices;
  double parseValue(size_t i, const char *input) override {
    String128 buf{};
    if (strlen(input) >= 128)
      return NAN;
    for (size_t n = 0; input[n]; ++n) {
      if (static_cast<unsigned char>(input[n]) > 127)
        return NAN;
      buf[n] = input[n];
    }
    double x = NAN;
    if (ctl->getParamValueByString(params[i].id, buf, x) == kResultOk)
      return x;
    char *end;
    double v = strtod(input, &end);
    if (end == input || *end || !isfinite(v))
      return NAN;
    return ctl->plainParamToNormalized(params[i].id, v);
  }
  string formatValue(size_t i, double x) override {
    String128 buf{};
    if (ctl->getParamStringByValue(params[i].id, x, buf) != kResultOk)
      return {};
    auto value = text(buf);
    const auto &unit = displayUnits[i];
    if (!value.empty() && !unit.empty() && !value.ends_with(unit))
      value += " " + unit;
    return value;
  }
  IConnectionPoint *a = nullptr, *b = nullptr;
  IPlugView *view = nullptr;
  bool separate = false, processing = false;
  vector<AudioBusBuffers> audio[2];
  Changes in, outgoing;
  ExtraPoints extra;
  Notes notes;
  ParamID controllers[16][130]{};
  void receive() {
    notes.count = 0;
    for (unsigned i = 0; i < messageCount; ++i) {
      auto m = midiPackets[i];
      int16 ch = m.status & 15;
      int type = m.status >> 4;
      float v = m.value / 127.f;
      if (type >= 11) {
        int cc = type == 11 ? m.key : type == 13 ? 128 : type == 14 ? 129 : -1;
        if (cc < 0 || controllers[ch][cc] == kNoParamId)
          continue;
        double value = type == 14   ? ((m.value << 7) + m.key) / 16383.
                       : type == 13 ? m.key / 127.
                                    : v;
        int index;
        if (auto q = in.addParameterData(controllers[ch][cc], index))
          q->addPoint(m.frame, value, index);
        continue;
      }
      auto &e = notes.events[notes.count++];
      e.sampleOffset = m.frame;
      e.flags = Event::kIsLive;
      if (type == 9 && m.value) {
        e.type = Event::kNoteOnEvent;
        e.noteOn = {ch, m.key, 0, v, 0, -1};
      } else if (type == 10) {
        e.type = Event::kPolyPressureEvent;
        e.polyPressure = {ch, m.key, v, -1};
      } else {
        e.type = Event::kNoteOffEvent;
        e.noteOff = {ch, m.key, v, -1, 0};
      }
    }
  }
  unique_ptr<atomic<double>[]> applied;
  void sync() {
    if (!applied)
      return;
    for (size_t i = 0; i < params.size(); i++)
      if (!params[i].ro) {
        auto x = applied[i].exchange(NAN);
        if (isfinite(x) && !trial.owned)
          update(i, x);
      }
  }
  map<Linux::ITimerHandler *, Timer> timers;
  // JUCE registers multiple descriptors (including X11) on one handler.
  multimap<Linux::IEventHandler *, int> handlers;
  bool registered(Linux::IEventHandler *h, int fd) const {
    auto [first, last] = handlers.equal_range(h);
    return any_of(first, last, [fd](auto &entry) { return entry.second == fd; });
  }
  REFCOUNT
  tresult queryInterface(const TUID iid, void **out) override {
    PROVIDE(IHostApplication)
    PROVIDE(IComponentHandler)
    PROVIDE(IComponentHandler2)
    PROVIDE(IPlugFrame)
    PROVIDE(Linux::IRunLoop) if (!memcmp(iid, FUnknown_iid, 16)) {
      *out = static_cast<IHostApplication *>(this);
      return kResultOk;
    }
    *out = nullptr;
    return kNoInterface;
  }
  tresult createInstance(TUID, TUID iid, void **o) override {
    if (!memcmp(iid, IMessage_iid, 16) ||
        !memcmp(iid, IAttributeList_iid, 16)) {
      auto m = new Message;
      auto r = m->queryInterface(iid, o);
      m->release();
      return r;
    }
    *o = nullptr;
    return kNoInterface;
  }
  tresult getName(String128 s) override {
    memcpy(s, u"Shoal", 12);
    return kResultOk;
  }
  tresult setDirty(TBool changed) override {
    if (changed) {
      ++trial.epoch;
      dirty = true;
    }
    return kResultOk;
  }
  tresult requestOpenEditor(FIDString) override { return kResultFalse; }
  tresult startGroupEdit() override { return kResultOk; }
  tresult finishGroupEdit() override { return kResultOk; }
  tresult beginEdit(ParamID) override { return kResultOk; }
  tresult endEdit(ParamID) override { return kResultOk; }
  tresult performEdit(ParamID id, double v) override {
    if (auto it = indices.find(id); it != indices.end()) {
      emit(it->second, v);
      return kResultOk;
    }
    return kResultFalse;
  }
  // Ignore only the synchronous value notification from our own refresh.
  // A program change arriving on another thread must still supersede capture.
  inline static thread_local VstHost *refreshing = nullptr;
  tresult restartComponent(int32 f) override {
    if ((f & kParamValuesChanged) && refreshing != this) {
      ++trial.epoch;
      dirty = true;
    }
    if (active && (f & kLatencyChanged))
      restart = true;
    if (active && (f & (kReloadComponent | kIoChanged)))
      invalid = true;
    return kResultOk;
  }
  tresult registerEventHandler(Linux::IEventHandler *h, int fd) override {
    if (!registered(h, fd))
      handlers.emplace(h, fd);
    return kResultOk;
  }
  tresult unregisterEventHandler(Linux::IEventHandler *h) override {
    handlers.erase(h);
    return kResultOk;
  }
  tresult registerTimer(Linux::ITimerHandler *h,
                        Linux::TimerInterval t) override {
    timers[h] = {milliseconds(t), {}};
    return kResultOk;
  }
  tresult unregisterTimer(Linux::ITimerHandler *h) override {
    timers.erase(h);
    return kResultOk;
  }
  tresult resizeView(IPlugView *v, ViewRect *r) override {
    resize(r->getWidth(), r->getHeight());
    return v->onSize(r);
  }
  void idle() override {
    sync();
    if (!timers.empty())
      for (auto &[h, t] : map(timers))
        if (timers.count(h) && timers[h].due())
          h->onTimer();
    // A callback may pull events from another descriptor into a toolkit
    // queue. Snapshot all readiness before invoking any callback.
    if (!handlers.empty()) {
      auto snapshot = handlers;
      vector<pollfd> fds;
      for (auto &[h, fd] : snapshot)
        fds.push_back({fd, POLLIN, 0});
      if (poll(fds.data(), fds.size(), 0) > 0) {
        size_t i = 0;
        for (auto &[h, fd] : snapshot)
          if ((fds[i++].revents & POLLIN) && registered(h, fd))
            h->onFDIsSet(fd);
      }
    }
    if (view)
      publishOutputs();
  }
  void publishOutputs() {
    for (size_t i = 0; i < params.size(); i++)
      if (params[i].ro && isfinite(feedback[i].load()))
        update(i, feedback[i].load());
  }
  double current(int i) override {
    // idle() and save() synchronise once before reading the bank.
    return ctl->getParamNormalized(params[i].id);
  }
  void update(int i, double x) override {
    ctl->setParamNormalized(params[i].id, x);
  }
  void open(double) override {
    sync();
    publishOutputs();
    view = ctl->createView(ViewType::kEditor);
    check(view, "Missing VST3 editor");
    view->setFrame(this);
    ViewRect r;
    if (view->getSize(&r) == kResultOk)
      resize(r.getWidth(), r.getHeight());
    check(view->attached((void *)window, kPlatformTypeX11EmbedWindowID) ==
              kResultOk,
          "Cannot attach X11 view");
  }
  void shut() override {
    if (view) {
      view->removed();
      view->setFrame(nullptr);
      view->release();
      view = nullptr;
    }
  }
  ~VstHost() {
    detach();
    stop();
    if (a && b) {
      a->disconnect(b);
      b->disconnect(a);
    }
    if (a)
      a->release();
    if (b)
      b->release();
    if (ctl) {
      ctl->setComponentHandler(nullptr);
      if (separate)
        ctl->terminate();
      ctl->release();
    }
    if (dsp)
      dsp->release();
    if (c) {
      c->terminate();
      c->release();
    }
  }
  void init(PClassInfo &info, bool probeView) {
    PFactoryInfo f{};
    module->vst->getFactoryInfo(&f);
    maker = f.vendor;
    name = info.name;
    label = hex(info.cid, 16);
    check(module->vst->createInstance(info.cid, IComponent_iid, (void **)&c) ==
                  kResultOk &&
              c,
          "Missing VST3 component");
    auto host = static_cast<IHostApplication *>(this);
    check(c->initialize(host) == kResultOk, "VST3 initialization failed");
    c->queryInterface(IAudioProcessor_iid, (void **)&dsp);
    check(dsp && dsp->canProcessSampleSize(kSample32) == kResultOk,
          "Requires float32 processing");
    c->queryInterface(IEditController_iid, (void **)&ctl);
    if (!ctl) {
      TUID id{};
      check(c->getControllerClassId(id) == kResultOk &&
                module->vst->createInstance(id, IEditController_iid,
                                            (void **)&ctl) == kResultOk &&
                ctl && ctl->initialize(host) == kResultOk,
            "VST3 controller unavailable");
      separate = true;
      c->queryInterface(IConnectionPoint_iid, (void **)&a);
      ctl->queryInterface(IConnectionPoint_iid, (void **)&b);
      if (a && b) {
        a->connect(b);
        b->connect(a);
      }
    }
    ctl->setComponentHandler(this);
    Stream s;
    stateful = c->getState(&s) == kResultOk;
    check(!s.overflow, "Oversized VST3 state");
    if (stateful) {
      s.pos = 0;
      ctl->setComponentState(&s);
    }
    const auto timing = getenv("SHOAL_PATCH_TIMINGS");
    const bool trace = timing && !strcmp(timing, "1");
    const auto start = trace ? steady_clock::now() : steady_clock::time_point{};
    if (probeView) {
      if (auto v = ctl->createView(ViewType::kEditor)) {
        editor = v->isPlatformTypeSupported(kPlatformTypeX11EmbedWindowID) ==
                 kResultOk;
        v->release();
      }
    }
    if (trace)
      fprintf(stderr, "shoal patch vst3 split=%d probe_view=%d elapsed_us=%lld\n",
              int(separate), int(probeView),
              (long long)duration_cast<microseconds>(steady_clock::now() - start).count());
    vector<SpeakerArrangement> arr[2];
    midi = c->getBusCount(kEvent, kInput) > 0;
    if (midi)
      check(c->activateBus(kEvent, kInput, 0, true) == kResultOk,
            "Cannot enable MIDI bus");
    for (int i = 0; i < 2; i++) {
      int n = c->getBusCount(kAudio, i);
      check((n > 0 || (!i && midi)) && n <= 16, "Requires audio effect buses");
      for (int j = 0; j < n; j++) {
        BusInfo bi{};
        SpeakerArrangement layout{};
        check(c->getBusInfo(kAudio, i, j, bi) == kResultOk &&
                  dsp->getBusArrangement(i, j, layout) == kResultOk,
              "Unknown VST3 bus");
        buses[i].push_back(
            {uint32(j), bi.channelCount, text(bi.name), bi.busType == kAux});
        arr[i].push_back(layout);
      }
    }
    check(dsp->setBusArrangements(arr[0].data(), arr[0].size(), arr[1].data(),
                                  arr[1].size()) == kResultOk,
          "Bus negotiation refused");
    for (int i = 0; i < 2; i++)
      for (size_t j = 0; j < arr[i].size(); j++)
        check(c->activateBus(kAudio, i, j, true) == kResultOk,
              "Bus activation refused");
    int n = ctl->getParameterCount();
    if (n < 0 || n > 8192)
      throw runtime_error("VST3 reports " + to_string(n) +
                          " parameters (scan limit 8192)");
    vector<ParamID> mapped;
    IMidiMapping *mapping = nullptr;
    if (midi)
      ctl->queryInterface(IMidiMapping_iid, (void **)&mapping);
    for (int ch = 0; ch < 16; ++ch)
      for (int cc = 0; cc < 130; ++cc) {
        auto &id = controllers[ch][cc];
        if (mapping &&
            mapping->getMidiControllerAssignment(0, ch, cc, id) == kResultOk)
          mapped.push_back(id);
        else
          id = kNoParamId;
      }
    if (mapping)
      mapping->release();
    for (int i = 0; i < n; i++) {
      ParameterInfo p{};
      check(ctl->getParameterInfo(i, p) == kResultOk, "Invalid VST3 parameter");
      // Some hosts expose a virtual parameter for every channel/controller.
      if (!(p.flags & ParameterInfo::kCanAutomate) &&
          find(mapped.begin(), mapped.end(), p.id) != mapped.end())
        continue;
      indices.emplace(p.id, params.size());
      displayUnits.push_back(text(p.units));
      params.push_back(
          {p.id, text(p.title), p.stepCount == 1 ? "" : "normalised", 0, 1,
           midi ? ctl->getParamNormalized(p.id) : p.defaultNormalizedValue,
           bool(p.flags & ParameterInfo::kIsReadOnly), p.stepCount == 1,
           nullptr, p.stepCount});
    }
    latency = dsp->getLatencySamples();
  }
  void restore(Json o) override {
    Stream s, t;
    if (s.load(o, "component")) {
      check(c->setState(&s) == kResultOk, "VST3 component restore failed");
      s.pos = 0;
      auto r = ctl->setComponentState(&s);
      check(r == kResultOk || !separate || r == kNotImplemented,
            "VST3 controller sync failed");
    }
    if (t.load(o, "controller"))
      check(ctl->setState(&t) == kResultOk, "VST3 controller restore failed");
  }
  void save(Json o, bool program) override {
    sync();
    Stream s, t;
    if (stateful) {
      auto result = c->getState(&s);
      check(!s.overflow, "VST3 component state exceeds 512 KiB");
      check(result == kResultOk, "VST3 state failed");
      s.save(o, "component");
    }
    auto r = ctl->getState(&t);
    check(!t.overflow, "VST3 controller state exceeds 512 KiB");
    if (r == kResultOk && t.data.size())
      t.save(o, "controller");
    else if (program && midi && separate && !s.data.empty() &&
             (r == kNotImplemented || r == kResultOk)) {
      // A split instrument with no controller stream can still expose the
      // previous program's cached scalars. Refresh from the captured component
      // before enumerating them, as on restore. JUCE can refresh and then
      // return kNotImplemented. Never reload the running component.
      struct Scope {
        VstHost *previous;
        ~Scope() { refreshing = previous; }
      } scope{exchange(refreshing, this)};
      s.pos = 0;
      auto result = ctl->setComponentState(&s);
      check(result == kResultOk || result == kNotImplemented,
            "VST3 program controller sync failed");
    }
  }
  void activate(double rate, int frames) override {
    ProcessSetup setup{kRealtime, kSample32, frames, rate};
    check(dsp->setupProcessing(setup) == kResultOk, "VST3 setup failed");
    for (int i = 0; i < 2; i++) {
      int n = 0;
      for (auto &bus : buses[i]) {
        AudioBusBuffers buf;
        buf.numChannels = bus.channels;
        buf.channelBuffers32 = planes[i].data() + n;
        n += bus.channels;
        audio[i].push_back(buf);
      }
    }
    applied = make_unique<atomic<double>[]>(params.size());
    for (size_t i = 0; i < params.size(); i++)
      applied[i] = NAN;
    in.prepare(params, midi ? MIDI_LIMIT : 0);
    if (midi)
      for (auto &point : in.points)
        point.pool = &extra;
    outgoing.prepare(params, 0);
    check(c->setActive(true) == kResultOk, "Cannot activate VST3");
    active = true;
    latency = dsp->getLatencySamples();
  }
  void reactivate() override {
    stop();
    check(c->setActive(true) == kResultOk, "VST3 reactivation failed");
    active = true;
    latency = dsp->getLatencySamples();
  }
  void pauseProcessing() override {
    if (processing)
      dsp->setProcessing(false);
    processing = false;
  }
  void stop() {
    pauseProcessing();
    if (active.exchange(false))
      c->setActive(false);
  }
  bool process(int n) override {
    if (!processing) {
      dsp->setProcessing(true);
      processing = true;
    }
    ProcessData p;
    p.numSamples = n;
    p.numInputs = audio[0].size();
    p.numOutputs = audio[1].size();
    p.inputs = audio[0].data();
    p.outputs = audio[1].data();
    for (auto &b : audio[1])
      b.silenceFlags = 0;
    p.inputParameterChanges = &in;
    p.outputParameterChanges = &outgoing;
    extra.used = 0;
    in.count = outgoing.count = 0;
    // Once the native instrument owns the bank, a queued pre-patch
    // schedule must never replay an old scalar into the new program.
    resumeControls();
    if (!trial.owned) {
      for (size_t i = 0; i < params.size(); i++)
        if (!params[i].ro && previous[i] != pending[i]) {
          int index;
          auto *q = in.addParameterData(params[i].id, index);
          if (!q)
            return false;
          q->addPoint(0, pending[i], index);
          appliedInputs[i] = applied[i] = previous[i] = pending[i];
        }
    }
    bool changing = trial.slot == LivePatch::Ready;
    if (changing) {
      const auto &edit = trial.change;
      if (edit.program != trial.epoch || dirty) {
        changing = false;
        trial.slot = LivePatch::Rejected;
      } else {
        int index;
        auto *q = in.addParameterData(params[edit.index].id, index);
        if (!q)
          return false;
        q->addPoint(0, edit.value, index);
      }
    }
    if (midi) {
      receive();
      p.inputEvents = &notes;
    }
    if (dsp->process(p) != kResultOk)
      return false;
    if (changing) {
      appliedInputs[trial.change.index] = trial.change.value;
      trial.slot = LivePatch::Applied;
    }
    for (int j = 0; j < outgoing.count; j++) {
      auto &q = outgoing.points[j];
      if (q.count && isfinite(q.value))
        if (auto it = indices.find(q.id); it != indices.end())
          feedback[it->second] = q.value;
    }
    return true;
  }
};
