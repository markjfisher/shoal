"""Changing control ports through both real plugin ABIs, using a private bundle."""
import hashlib
import json
from pathlib import Path
import subprocess as sp
import tempfile

HOST = "target/studio-kit/shoal-ladspa"
CODE = r"""
#include <ladspa.h>
#include <lv2/core/lv2.h>
#include <stdlib.h>
#include <string.h>
typedef struct {float *ports[3]; int runs;} Unit;
static void *open_l(const LADSPA_Descriptor *d,unsigned long sr){return calloc(1,sizeof(Unit));}
static void *open_v(const LV2_Descriptor *d,double sr,const char *dir,const LV2_Feature *const *f){return open_l(NULL,48000);}
static void connect_l(void *h,unsigned long i,float *p){((Unit*)h)->ports[i]=p;}
static void connect_v(void *h,uint32_t i,void *p){connect_l(h,i,p);}
static void run_l(void *h,unsigned long n){
  Unit *u=h;
  memcpy(u->ports[1],u->ports[0],sizeof(float)*n);
  *u->ports[2]=(float[]){0,64,96,-1}[u->runs++%4];
}
static void run_v(void *h,uint32_t n){run_l(h,n);}
const LV2_Descriptor *lv2_descriptor(uint32_t i){
  static const LV2_Descriptor d={"urn:shoal:timing",open_v,connect_v,NULL,run_v,NULL,free,NULL};
  return i?NULL:&d;
}
const LADSPA_Descriptor *ladspa_descriptor(unsigned long i){
  static const LADSPA_PortDescriptor ports[]={9,10,6};
  static const char *names[]={"Audio in","Audio out","Latency"};
  static LADSPA_PortRangeHint hints[3];
  static const LADSPA_Descriptor d={9876,"timing",0,"Timing","Shoal","MIT",3,ports,names,hints,
    NULL,open_l,connect_l,NULL,run_l,NULL,NULL,NULL,free};
  return i?NULL:&d;
}
"""
TTL = """
@prefix lv2: <http://lv2plug.in/ns/lv2core#> .
@prefix doap: <http://usefulinc.com/ns/doap#> .
<urn:shoal:timing> a lv2:Plugin ; doap:name "Timing" ; lv2:binary <timing.so> ;
  lv2:port [a lv2:AudioPort, lv2:InputPort ; lv2:index 0 ; lv2:symbol "in"; lv2:name "Audio in"],
           [a lv2:AudioPort, lv2:OutputPort ; lv2:index 1 ; lv2:symbol "out"; lv2:name "Audio out"],
           [a lv2:ControlPort, lv2:OutputPort ; lv2:index 2 ; lv2:symbol "lag"; lv2:name "Lag"; lv2:portProperty lv2:reportsLatency] .
"""
with tempfile.TemporaryDirectory() as folder:
    root = Path(folder) / "test.lv2"
    root.mkdir()
    so = root / "timing.so"
    sp.run(["cc", "-fPIC", "-shared", "-x", "c", "-", "-o", so], input=CODE.encode(), check=True)
    (root / "manifest.ttl").write_text(TTL)
    plan = json.loads(Path("tests/m3/sessions/studio.json").read_text())["racks"][0]["plan"]
    lane = plan["inputs"][0]["port"]["id"]
    key = "20000000-0000-4000-8000-000000000001"
    for path in (so, root):
        args = ["probe", so, hashlib.sha256(so.read_bytes()).hexdigest()] if path == so else ["inspect-lv2", root]
        plugin = json.loads(sp.check_output([HOST, *args]))[0]
        inst = dict(id=key, plugin=plugin, inputs=[lane], outputs=[lane], controls={})
        job = dict(processors=[inst], plan=plan, paths=[str(path)], rate=48000, generation=1, samples=[[0]])
        data = sp.check_output([HOST, "render"], input=(json.dumps(job)+"\n").encode()*4)
        reports = [json.loads(line)["timing"]["reports"][key] for line in data.splitlines()]
        assert [r["effective"] for r in reports] == [0, 64, 96, None], reports
        print("PASS", path.name, reports)
