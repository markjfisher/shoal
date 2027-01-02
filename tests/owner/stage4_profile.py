"""Generate a throwaway diagnostic build tree. Never rewrite the checkout."""

from pathlib import Path
import shutil

dest = Path("target/s4/profile")
dest.mkdir(exist_ok=True, parents=True)
for folder in ["src", "vendor"]:
    shutil.copytree(folder, dest / folder, dirs_exist_ok=True)
(dest / "tests/m0").mkdir(parents=True, exist_ok=True)
for fixture in ["fixture.conf", "client.conf"]:
    shutil.copy(Path("tests/m0") / fixture, dest / "tests/m0")
for name in ["Cargo.toml", "Cargo.lock", "build.rs"]:
    shutil.copy(name, dest / name)


def change(path, pairs):
    target = dest / path
    data = target.read_text()
    for old, new in pairs:
        if old not in data:
            raise RuntimeError((path, old))
        data = data.replace(old, new)
    target.write_text(data)


change(
    "Cargo.toml",
    [
        ('[dev-dependencies]\nstats_alloc = "=0.1.10"', ""),
        ("[dependencies]", '[dependencies]\nstats_alloc = "=0.1.10"'),
    ],
)
with (dest / "src/main.rs").open("a") as fp:
    fp.write("""
#[global_allocator]
static COUNT: &stats_alloc::StatsAlloc<std::alloc::System> = &stats_alloc::INSTRUMENTED_SYSTEM;
struct Trace<'a>(&'a str, std::time::Instant, stats_alloc::Stats);
fn trace(name:&str)->Trace<'_> {Trace(name,std::time::Instant::now(), COUNT.stats())}
impl Drop for Trace<'_>{
 fn drop(&mut self){
  let us=self.1.elapsed().as_micros();
  let s=COUNT.stats()-self.2;
  if us>=30 || self.0!="finger" {
   eprintln!("S4 {} {} {} {} {}",std::process::id(), self.0, us, s.allocations, s.bytes_allocated);
  }
 }
}
""")


def timed(label, expr):
    return expr, '{let _s=crate::trace("' + label + '"); ' + expr + "}"


change(
    "src/service/manager.rs",
    [
        (
            "let response = m.command(msg, &reply);",
            "let op=msg.op.clone(); let response={let _s=crate::trace(&op);m.command(msg, &reply)};",
        ),
        ("|_| stats.0 -= 1", '|_| {eprintln!("queue {}",stats.0);stats.0 -= 1}'),
        (
            "fn preflight(&self, s: &Session) -> Result<()> {",
            'fn preflight(&self, s: &Session) -> Result<()> {let _scope=crate::trace("preflight");',
        ),
        timed("plan_validate", "s.validate()?"),
    ],
)
change(
    "src/service/manager/studio/mod.rs",
    [
        timed("draft", "self.editor.base.clone()"),
        timed("paths", "self.validate_paths(&draft, id, PathEdit::SavedProcessor)?"),
    ],
)
change(
    "src/service/manager/parameters.rs",
    [
        timed("diff", "session::racks::diff(&self.editor.base, draft)?"),
        timed("equal", "&self.editor.base == draft"),
    ],
)
change(
    "src/session/store.rs",
    [
        timed("identity", "matches_document(path, &self.validated)?"),
        timed("read", "document(path)?"),
        timed("stale", "load(&self.path)? != self.base"),
        timed("equal2", "draft == &self.base"),
        timed("next", "draft.clone()"),
        timed("write", "f.write_all(bytes)?"),
        timed("sync", "f.sync_all()?"),
        timed("directory", "parent.sync_all()"),
        ("check(Stage::Backup)?;", 'let _backup=crate::trace("backup"); check(Stage::Backup)?;'),
        (
            "let parent = File::open(dir)?;",
            'let _pub=crate::trace("publish");let parent = File::open(dir)?;',
        ),
        (
            "check(Stage::Sync)?;",
            'check(Stage::Sync)?; if std::path::Path::new("/tmp/slow").exists(){std::thread::sleep(std::time::Duration::from_millis(100));}',
        ),
    ],
)
change(
    "src/session/mod.rs",
    [
        timed("compile", "g.compile(plan, &chain.processors)?"),
        timed("charge", "serde_json::to_vec(i).map_err(|e| e.to_string())?.len()"),
        timed("parse", "serde_json::from_slice(bytes).map_err(|e| e.to_string())?"),
        timed("read_validate", "s.validate()?"),
        timed("save_validate", "self.validate()?"),
        timed("encode", "serde_json::to_vec(self).map_err(|e| e.to_string())?"),
    ],
)
change(
    "src/service/transfer.rs",
    [
        (
            "let bytes = serde_json::to_vec(v).unwrap();",
            'let _s=crate::trace("finger");let bytes = serde_json::to_vec(v).unwrap();',
        ),
        (
            "let Some(doc) = self.parts.resolve",
            'let _s=crate::trace("hydrate");let Some(doc) = self.parts.resolve',
        ),
    ],
)
ui = "fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {"
change(
    "src/gui/mod.rs",
    [(ui, ui + 'let _ui=crate::trace("ui");'), timed("receive", "self.receive(ui.ctx())")],
)
