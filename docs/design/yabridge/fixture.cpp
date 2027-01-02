#include <pluginterfaces/vst/ivstaudioprocessor.h>
#include <pluginterfaces/vst/ivsteditcontroller.h>
#include <windows.h>
using namespace Steinberg;
using namespace Steinberg::Vst;
// Single-instance protocol fixture only. Static lifetimes for the one test
// process.
#define REF                                                                    \
  uint32 addRef() override { return 10; }                                      \
  uint32 release() override { return 9; }
#define OK(method)                                                             \
  tresult method override { return kResultOk; }
struct Test final : IComponent, IEditController, IAudioProcessor {
  DWORD owner{}, callback{};
  CRITICAL_SECTION lock{};
  IComponentHandler *handler{};
  double value{};
  REF tresult queryInterface(const TUID id, void **p) override {
    *p = nullptr;
    if (!memcmp(id, IPluginBase_iid, 16) || !memcmp(id, IComponent_iid, 16) ||
        !memcmp(id, FUnknown_iid, 16))
      *p = static_cast<IComponent *>(this);
    if (!memcmp(id, IEditController_iid, 16))
      *p = static_cast<IEditController *>(this);
    if (!memcmp(id, IAudioProcessor_iid, 16))
      *p = static_cast<IAudioProcessor *>(this);
    return *p ? kResultOk : kNoInterface;
  }
  tresult initialize(FUnknown *) override {
    InitializeCriticalSection(&lock);
    return 0;
  }
  tresult terminate() override {
    DeleteCriticalSection(&lock);
    return 0;
  }
  tresult getControllerClassId(TUID) override { return kResultFalse; }
  OK(setIoMode(IoMode))
  int32 getBusCount(MediaType, BusDirection) override { return 0; }
  tresult getBusInfo(MediaType, BusDirection, int32, BusInfo &) override {
    return kInvalidArgument;
  }
  tresult getRoutingInfo(RoutingInfo &, RoutingInfo &) override {
    return kNotImplemented;
  }
  OK(activateBus(MediaType, BusDirection, int32, TBool))
  OK(setState(IBStream *))
  OK(getState(IBStream *))
  OK(setComponentState(IBStream *))
  int32 getParameterCount() override { return 2; }
  tresult getParameterInfo(int32 index, ParameterInfo &p) override {
    p = {};
    p.id = index;
    p.title[0] = 'X';
    p.flags = ParameterInfo::kCanAutomate;
    return 0;
  }
  tresult getParamStringByValue(ParamID, double, String128) override {
    return kNotImplemented;
  }
  tresult getParamValueByString(ParamID, TChar *, double &) override {
    return kNotImplemented;
  }
  double normalizedParamToPlain(ParamID, double v) override { return v; }
  double plainParamToNormalized(ParamID, double v) override { return v; }
  double getParamNormalized(ParamID id) override {
    return id == 1 ? double(GetCurrentThreadId() == owner) : value;
  }
  tresult setParamNormalized(ParamID, double v) override {
    if (v == .375)
      return GetCurrentThreadId() == owner ? kResultOk : kResultFalse;
    // Hold the owner thread without holding the plugin lock.
    if (v == .125 && GetCurrentThreadId() == owner) {
      Sleep(250);
      return kResultOk;
    }
    EnterCriticalSection(&lock);
    if (GetCurrentThreadId() == (callback ? callback : owner))
      value = v;
    LeaveCriticalSection(&lock);
    return kResultOk;
  }
  tresult setComponentHandler(IComponentHandler *h) override {
    handler = h;
    return 0;
  }
  IPlugView *createView(FIDString) override { return nullptr; }
  OK(setBusArrangements(SpeakerArrangement *, int32, SpeakerArrangement *,
                        int32))
  tresult getBusArrangement(BusDirection, int32,
                            SpeakerArrangement &) override {
    return kInvalidArgument;
  }
  OK(canProcessSampleSize(int32))
  uint32 getLatencySamples() override { return 0; }
  OK(setupProcessing(ProcessSetup &))
  OK(setProcessing(TBool))
  uint32 getTailSamples() override { return 0; }
  tresult notify(double v) {
    EnterCriticalSection(&lock);
    callback = GetCurrentThreadId();
    auto begin = handler->beginEdit(0);
    auto edit = handler->performEdit(0, v);
    callback = 0;
    LeaveCriticalSection(&lock);
    auto end = handler->endEdit(0);
    return !begin && !edit && !end && value == v ? kResultOk : kResultFalse;
  }
  tresult setActive(TBool on) override { return on ? notify(.5) : 0; }
  tresult process(ProcessData &) override {
    return notify(value == .75 ? .625 : .75);
  }
} plugin;
struct Factory final : IPluginFactory {
  REF tresult queryInterface(const TUID id, void **p) override {
    *p = nullptr;
    if (!memcmp(id, IPluginFactory_iid, 16) || !memcmp(id, FUnknown_iid, 16))
      *p = this;
    return *p ? kResultOk : kNoInterface;
  }
  tresult getFactoryInfo(PFactoryInfo *p) override {
    *p = PFactoryInfo("Test", "", "", 0);
    return 0;
  }
  int32 countClasses() override { return 1; }
  tresult getClassInfo(int32, PClassInfo *p) override {
    const TUID cid = INLINE_UID(0x14885902, 0x492249FC, 0xB328003C, 0xAF073451);
    *p = PClassInfo(cid, 1, kVstAudioEffectClass, "Affinity");
    return 0;
  }
  tresult createInstance(FIDString, FIDString id, void **p) override {
    plugin.owner = GetCurrentThreadId();
    return plugin.queryInterface(id, p);
  }
} factory;
extern "C" __declspec(dllexport) IPluginFactory *GetPluginFactory() {
  return &factory;
}
