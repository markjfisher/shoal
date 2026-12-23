// Messages may be retained by either half of a split VST3 plugin.
struct Message final : IMessage, IAttributeList {
  atomic<uint32> refs{1};
  string name;
  map<string, int64> ints;
  map<string, double> floats;
  map<string, u16string> strings;
  map<string, vector<char>> bytes;
  uint32 addRef() override { return ++refs; }
  uint32 release() override {
    auto n = --refs;
    if (!n)
      delete this;
    return n;
  }
  tresult queryInterface(const TUID iid, void **out) override {
    PROVIDE(IMessage)
    PROVIDE(IAttributeList) if (!memcmp(iid, FUnknown_iid, 16)) {
      *out = static_cast<IMessage *>(this);
      addRef();
      return kResultOk;
    }
    *out = nullptr;
    return kNoInterface;
  }
  FIDString getMessageID() override { return name.c_str(); }
  void setMessageID(FIDString id) override { name = id; }
  IAttributeList *getAttributes() override { return this; }
  tresult setInt(AttrID k, int64 v) override {
    ints[k] = v;
    return kResultOk;
  }
  tresult getInt(AttrID k, int64 &v) override {
    if (!ints.contains(k))
      return kResultFalse;
    v = ints[k];
    return kResultOk;
  }
  tresult setFloat(AttrID k, double v) override {
    floats[k] = v;
    return kResultOk;
  }
  tresult getFloat(AttrID k, double &v) override {
    if (!floats.contains(k))
      return kResultFalse;
    v = floats[k];
    return kResultOk;
  }
  tresult setString(AttrID k, const TChar *v) override {
    strings[k] = v;
    return kResultOk;
  }
  tresult getString(AttrID k, TChar *v, uint32 n) override {
    if (!strings.contains(k) || n < 2)
      return kResultFalse;
    auto &s = strings[k];
    size_t len = min(s.size(), size_t(n / 2 - 1));
    memcpy(v, s.data(), 2 * len);
    v[len] = 0;
    return kResultOk;
  }
  tresult setBinary(AttrID k, const void *v, uint32 n) override {
    auto p = static_cast<const char *>(v);
    bytes[k].assign(p, p + n);
    return kResultOk;
  }
  tresult getBinary(AttrID k, const void *&v, uint32 &n) override {
    if (!bytes.contains(k))
      return kResultFalse;
    v = bytes[k].data();
    n = bytes[k].size();
    return kResultOk;
  }
};
