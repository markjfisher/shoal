// CLAP's symbolic audio thread may migrate between callbacks. No concurrent
// flush on active instances. The process list carries edits in both directions.
static thread_local bool inAudio = false;
struct ClapHost : Host {
  const clap_plugin_t *p = nullptr;
  const clap_plugin_params_t *pa = nullptr;
  const clap_plugin_gui_t *gui = nullptr;
  const clap_plugin_state_t *state = nullptr;
  const clap_plugin_timer_support_t *timer = nullptr;
  bool opened = false, processing = false;
  atomic<bool> callback{false}, flush{false}, closed{false};
  atomic<uint64_t> size{0};
  thread::id mainThread = this_thread::get_id();
  map<clap_id, Timer> timers;
  clap_id next = 0;
  unique_ptr<atomic<double>[]> edits;
  vector<clap_audio_buffer_t> audio[2];
  vector<clap_event_param_value_t> events;
  bool rawMidi = false;
  uint32 count = 0, notesCount = 0;
  clap_event_midi_t raw[MIDI_LIMIT]{};
  clap_event_note_t notes[MIDI_LIMIT]{};
  void receive() {
    for (unsigned i = 0; i < messageCount; i++) {
      const auto m = midiPackets[i];
      if (rawMidi) {
        auto &e = raw[notesCount++];
        e = {{sizeof(e), m.frame, CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_MIDI,
              CLAP_EVENT_IS_LIVE},
             0,
             {m.status, m.key, m.value}};
      } else {
        int op = m.status >> 4;
        bool panic = op == 11 && (m.key == 123 || m.key == 120);
        if (op != 8 && op != 9 && !panic)
          continue;
        auto &e = notes[notesCount++];
        uint16_t type = panic                ? CLAP_EVENT_NOTE_CHOKE
                        : op == 9 && m.value ? CLAP_EVENT_NOTE_ON
                                             : CLAP_EVENT_NOTE_OFF;
        e = {{sizeof(e), m.frame, CLAP_CORE_EVENT_SPACE_ID, type,
              CLAP_EVENT_IS_LIVE},
             -1,
             0,
             int16_t(m.status & 15),
             int16_t(panic ? -1 : m.key),
             m.value / 127.};
      }
    }
  }
  static ClapHost &owner(const clap_host_t *h) {
    return *static_cast<ClapHost *>(h->host_data);
  }
  static const void *extension(const clap_host_t *, const char *k) {
    static const clap_host_latency_t latencyHost{[](auto h) {
      // During activation the host reads latency immediately afterwards.
      if (owner(h).active)
        owner(h).restart = true;
    }};
    if (!strcmp(k, CLAP_EXT_LATENCY))
      return &latencyHost;
    static const clap_host_thread_check_t tc{
        [](auto h) { return this_thread::get_id() == owner(h).mainThread; },
        [](auto) { return inAudio; }};
    static const clap_host_timer_support_t ts{
        [](auto h, uint32 ms, clap_id *i) {
          auto &s = owner(h);
          if (s.timers.size() >= 64)
            return false;
          *i = ++s.next;
          s.timers[*i] = {milliseconds(ms), {}};
          return true;
        },
        [](auto h, clap_id i) { return owner(h).timers.erase(i) > 0; }};
    static const clap_host_gui_t g{
        [](auto) {},
        [](auto h, uint32 w, uint32 ht) {
          owner(h).size = uint64_t(w) << 32 | ht;
          return true;
        },
        [](auto) { return false; }, [](auto) { return false; },
        [](auto h, bool) { owner(h).closed = true; }};
    static const clap_host_params_t pr{[](auto h, uint32 f) {
                                         if (f & CLAP_PARAM_RESCAN_ALL)
                                           owner(h).invalid = true;
                                         else if (f & CLAP_PARAM_RESCAN_VALUES)
                                           owner(h).dirty = true;
                                       },
                                       [](auto, clap_id, uint32) {},
                                       [](auto h) { owner(h).flush = true; }};
    static const clap_host_state_t st{[](auto h) { owner(h).dirty = true; }};
    if (!strcmp(k, CLAP_EXT_THREAD_CHECK))
      return &tc;
    if (!strcmp(k, CLAP_EXT_TIMER_SUPPORT))
      return &ts;
    if (!strcmp(k, CLAP_EXT_GUI))
      return &g;
    if (!strcmp(k, CLAP_EXT_PARAMS))
      return &pr;
    if (!strcmp(k, CLAP_EXT_STATE))
      return &st;
    return nullptr;
  }
  clap_host_t host{CLAP_VERSION,
                   this,
                   "Shoal",
                   "Shoal",
                   "https://localhost",
                   "1",
                   extension,
                   [](auto h) { owner(h).restart = true; },
                   [](auto) {},
                   [](auto h) { owner(h).callback = true; }};
  clap_input_events_t input{this,
                            [](auto l) {
                              auto s = static_cast<ClapHost *>(l->ctx);
                              return s->count + s->notesCount;
                            },
                            [](const clap_input_events_t *l,
                               uint32 i) -> const clap_event_header_t * {
                              auto s = static_cast<ClapHost *>(l->ctx);
                              if (i < s->count)
                                return &s->events[i].header;
                              i -= s->count;
                              if (i >= s->notesCount)
                                return nullptr;
                              return s->rawMidi ? &s->raw[i].header
                                                : &s->notes[i].header;
                            }};
  clap_output_events_t output{this, [](auto l, const clap_event_header_t *e) {
                                auto &s = *static_cast<ClapHost *>(l->ctx);
                                if (e->space_id ||
                                    e->type != CLAP_EVENT_PARAM_VALUE ||
                                    e->size < sizeof(clap_event_param_value_t))
                                  return false;
                                auto v = (const clap_event_param_value_t *)e;
                                if (!isfinite(v->value))
                                  return false;
                                for (size_t i = 0; i < s.params.size(); i++)
                                  if (s.params[i].id == v->param_id) {
                                    s.feedback[i] = v->value;
                                    if (!s.params[i].ro)
                                      s.edits[i] = v->value;
                                    return true;
                                  }
                                return false;
                              }};
  ~ClapHost() {
    detach();
    if (p) {
      if (processing) {
        inAudio = true;
        p->stop_processing(p);
        inAudio = false;
      }
      if (active)
        p->deactivate(p);
      p->destroy(p);
    }
  }
  void init(const clap_plugin_descriptor_t *d) {
    check(d && d->id && d->name && clap_version_is_compatible(d->clap_version),
          "Invalid CLAP descriptor");

    label = d->id;
    name = d->name;
    if (d->vendor)
      maker = d->vendor;
    p = module->factory->create_plugin(module->factory, &host, d->id);
    check(p && p->init(p), "CLAP initialization failed");
    auto ports = (const clap_plugin_audio_ports_t *)p->get_extension(
        p, CLAP_EXT_AUDIO_PORTS);
    check(ports, "No CLAP audio buses");
    auto notes = (const clap_plugin_note_ports_t *)p->get_extension(
        p, CLAP_EXT_NOTE_PORTS);
    if (notes && notes->count(p, true)) {
      clap_note_port_info_t info{};
      check(notes->get(p, 0, true, &info), "Cannot inspect CLAP note port");
      midi = info.supported_dialects &
             (CLAP_NOTE_DIALECT_MIDI | CLAP_NOTE_DIALECT_CLAP);
      rawMidi = info.supported_dialects & CLAP_NOTE_DIALECT_MIDI;
    }
    for (int i = 0; i < 2; i++) {
      auto n = ports->count(p, !i);
      check((n || (!i && midi)) && n <= 16, "Requires CLAP audio effect buses");
      for (uint32 j = 0; j < n; j++) {
        clap_audio_port_info_t b{};
        check(ports->get(p, j, !i, &b), "Invalid CLAP bus");
        buses[i].push_back({b.id, int(b.channel_count), b.name,
                            !(b.flags & CLAP_AUDIO_PORT_IS_MAIN)});
      }
    }
    pa = (const clap_plugin_params_t *)p->get_extension(p, CLAP_EXT_PARAMS);
    if (pa) {
      auto n = pa->count(p);
      check(n <= 1024, "Too many CLAP parameters");
      for (uint32 i = 0; i < n; i++) {
        clap_param_info_t pi{};
        check(pa->get_info(p, i, &pi), "Invalid CLAP parameter");
        params.push_back({pi.id, pi.name, "", pi.min_value, pi.max_value,
                          pi.default_value,
                          bool(pi.flags & CLAP_PARAM_IS_READONLY),
                          bool(pi.flags & CLAP_PARAM_IS_STEPPED), pi.cookie});
      }
    }
    state = (const clap_plugin_state_t *)p->get_extension(p, CLAP_EXT_STATE);
    stateful = state;
    gui = (const clap_plugin_gui_t *)p->get_extension(p, CLAP_EXT_GUI);
    editor = gui && gui->is_api_supported(p, CLAP_WINDOW_API_X11, false);
    timer = (const clap_plugin_timer_support_t *)p->get_extension(
        p, CLAP_EXT_TIMER_SUPPORT);
    events.resize(params.size());
    edits = make_unique<atomic<double>[]>(params.size());
    for (size_t i = 0; i < params.size(); i++)
      edits[i] = NAN;
  }
  void restore(Json o) override {
    Blob b;
    if (b.load(o, "clap")) {
      clap_istream_t s{&b, [](auto s, void *p, uint64_t n) -> int64_t {
                         return static_cast<Blob *>(s->ctx)->read(
                             p, min<uint64_t>(n, limit));
                       }};
      check(state && state->load(p, &s), "CLAP restore failed");
    }
  }
  void save(Json o, bool) override {
    if (state) {
      Blob b;
      clap_ostream_t s{&b, [](auto s, const void *p, uint64_t n) -> int64_t {
                         return n > limit
                                    ? -1
                                    : static_cast<Blob *>(s->ctx)->write(p, n);
                       }};
      check(state->save(p, &s), "CLAP state save failed");
      b.save(o, "clap");
    }
  }
  void activate(double rate, int frames) override {
    for (int i = 0; i < 2; i++) {
      int n = 0;
      for (auto &bus : buses[i]) {
        audio[i].push_back(
            {planes[i].data() + n, nullptr, uint32(bus.channels), 0, 0});
        n += bus.channels;
      }
    }
    check(p->activate(p, rate, 1, frames), "CLAP activation failed");
    active = true;
    if (auto l = (const clap_plugin_latency_t *)p->get_extension(
            p, CLAP_EXT_LATENCY))
      latency = l->get(p);
  }
  void pauseProcessing() override {
    if (processing) {
      inAudio = true;
      p->stop_processing(p);
      inAudio = processing = false;
    }
  }
  void reactivate() override {
    active = false;
    p->deactivate(p);
    // Retain planes and queues. Refuse a changed layout before resuming.
    auto ports = (const clap_plugin_audio_ports_t *)p->get_extension(
        p, CLAP_EXT_AUDIO_PORTS);
    check(ports, "CLAP ports missing");
    for (int side = 0; side < 2; side++) {
      check(ports->count(p, !side) == buses[side].size(),
            "CLAP bus count changed");
      for (uint32 i = 0; i < buses[side].size(); i++) {
        clap_audio_port_info_t info{};
        check(ports->get(p, i, !side, &info) && info.id == buses[side][i].id &&
                  int(info.channel_count) == buses[side][i].channels,
              "CLAP bus changed");
      }
    }
    check(p->activate(p, rateHz, 1, capacity), "CLAP reactivation failed");
    active = true;
    if (auto l = (const clap_plugin_latency_t *)p->get_extension(
            p, CLAP_EXT_LATENCY))
      latency = l->get(p);
  }
  void event(int i, double x) {
    auto &e = events[count++];
    e = {};
    e.header = {sizeof(e), 0, CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_PARAM_VALUE,
                0};
    e.param_id = params[i].id;
    e.cookie = params[i].cookie;
    e.note_id = e.port_index = e.channel = e.key = -1;
    e.value = x;
  }
  bool process(int n) override {
    struct Guard {
      Guard() { inAudio = true; }
      ~Guard() { inAudio = false; }
    } guard;
    if (!processing) {
      if (!p->start_processing(p))
        return false;
      processing = true;
    }
    count = 0;
    for (size_t i = 0; i < params.size(); i++)
      if (!params[i].ro && pending[i] != previous[i]) {
        event(i, pending[i]);
        appliedInputs[i] = previous[i] = pending[i];
      }
    notesCount = 0;
    if (midi)
      receive();
    clap_process_t block{-1,
                         uint32(n),
                         nullptr,
                         audio[0].data(),
                         audio[1].data(),
                         uint32(audio[0].size()),
                         uint32(audio[1].size()),
                         &input,
                         &output};
    for (auto &b : audio[1])
      b.constant_mask = 0;
    auto status = p->process(p, &block);
    notesCount = 0;
    for (auto &b : audio[1])
      for (uint32 i = 0; i < b.channel_count; i++)
        if (b.constant_mask & (uint64_t(1) << i))
          fill_n(b.data32[i], n, b.data32[i][0]);
    return status != CLAP_PROCESS_ERROR;
  }
  double parseValue(size_t i, const char *input) override {
    double x = NAN;
    return pa && pa->text_to_value &&
                   pa->text_to_value(p, params[i].id, input, &x)
               ? x
               : NAN;
  }
  string formatValue(size_t i, double x) override {
    char buf[128]{};
    if (!pa || !pa->value_to_text ||
        !pa->value_to_text(p, params[i].id, x, buf, sizeof(buf)))
      return {};
    return string(buf, strnlen(buf, sizeof(buf)));
  }
  double current(int i) override {
    double x;
    return pa && pa->get_value(p, params[i].id, &x) ? x : NAN;
  }
  void update(int i, double x) override {
    if (!active && pa && !params[i].ro) {
      count = 0;
      event(i, x);
      pa->flush(p, &input, &output);
    }
  }
  void idle() override {
    if (callback.exchange(false))
      p->on_main_thread(p);
    if (timer && !timers.empty())
      for (auto &[id, t] : map(timers))
        if (timers.count(id) && timers[id].due())
          timer->on_timer(p, id);
    if (auto v = size.exchange(0))
      resize(v >> 32, uint32(v));
    if (!active && pa && flush.exchange(false)) {
      count = 0;
      pa->flush(p, &input, &output);
    }
    for (size_t i = 0; i < params.size(); i++) {
      double x = edits[i].exchange(NAN);
      if (isfinite(x))
        emit(i, x);
    }
    if (closed.exchange(false))
      detach();
  }
  void open(double scale) override {
    check(gui->create(p, CLAP_WINDOW_API_X11, false),
          "Cannot create CLAP view");
    opened = true;
    if (gui->set_scale)
      gui->set_scale(p, scale);
    uint32 w, h;
    if (gui->get_size(p, &w, &h))
      resize(w, h);
    clap_window_t parent{};
    parent.api = CLAP_WINDOW_API_X11;
    parent.x11 = window;
    check(gui->set_parent(p, &parent) && gui->show(p),
          "Cannot show CLAP editor");
  }
  void shut() override {
    if (opened) {
      gui->hide(p);
      gui->destroy(p);
      opened = false;
    }
  }
};
