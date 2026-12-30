// One control-thread producer, one DSP consumer. A program notification
// invalidates any unconsumed scalar before the next process call.
struct LivePatch {
  bool enabled = false, reflecting = false;
  enum Ownership { Ordinary, Live, Released };
  atomic<Ownership> owned{Ordinary};
  atomic<uint64_t> epoch{0};
  uint64_t program = 0, revision = 0;
  bool collecting = false;
  string capture, failure;
  map<int, float> gestures;
  struct Change {
    uint64_t program;
    int index;
    float value;
  } change{};
  enum { Free, Ready, Applied, Rejected };
  atomic<int> slot{Free};
  bool active() const { return enabled && program; }
  bool enqueue(int i, float value) {
    if (!active() || collecting || epoch != program || slot != Free ||
        !failure.empty())
      return false;
    change = {program, i, value};
    slot = Ready;
    return true;
  }
};
