# Native effect interfaces

Only the headers needed by the Linux helper and their upstream MIT notices are vendored. No plugin binaries are distributed. The standard kit includes both notices in `plugin-licenses.txt`.

- [Steinberg VST 3.8.1](https://github.com/steinbergmedia/vst3_pluginterfaces/tree/4f547e8e102b47de4a8b8aaf343c73b700786372) at `4f547e8e102b47de4a8b8aaf343c73b700786372`, root headers under `pluginterfaces/`. See [license](VST3-LICENSE).
- [CLAP 1.2.11](https://github.com/free-audio/clap/tree/e0657772aac32bb40ab383d9bc2e342ee77aab6a) at `e0657772aac32bb40ab383d9bc2e342ee77aab6a`, upstream `include/clap/` under `clap/`. See [license](CLAP-LICENSE).

When updating, review both licenses and the callback contracts. Use the compiler's dependency output for `src/ladspa/modern/host.cpp` to select the header subset and compare each file against the pinned checkout.
