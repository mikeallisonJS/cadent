# Licence texts supplied by hand

`../../notices.py` copies each crate's licence files out of the crate's own source. These
crates and native parts publish none there, so their texts were fetched once from the
project's repository and are kept here. A folder is named for the crate or part it is for.
When a crate here starts shipping its own text, its folder can go: the script prefers the
crate's own.

| For | Licence it states | Files | Fetched from |
|---|---|---|---|
| `accesskit`, `accesskit_consumer`, `accesskit_windows`, `accesskit_winit` | MIT OR Apache-2.0 (`accesskit_winit`: Apache-2.0) | `LICENSE-MIT`, `LICENSE-APACHE` | `github.com/AccessKit/accesskit`, branch `main` |
| `accesskit_unix`, `accesskit_atspi_common`, which only the Linux build links | MIT OR Apache-2.0 | `LICENSE-MIT`, `LICENSE-APACHE` | The same repository, by their `Cargo.toml`. Not fetched again: copied from the `accesskit` folder beside them |
| `clipboard-win` | BSL-1.0 | `LICENSE` | `github.com/DoumanAsh/clipboard-win`, branch `master` |
| `dasp_sample` | MIT OR Apache-2.0 | `LICENSE-MIT`, `LICENSE-APACHE` | `github.com/RustAudio/dasp`, branch `master` |
| `lyon_algorithms`, `lyon_extra`, `lyon_geom`, `lyon_path` | MIT OR Apache-2.0 | `LICENSE-MIT`, `LICENSE-APACHE` | `github.com/nical/lyon`, branch `main` |
| `taffy` | MIT | `LICENSE` | `github.com/DioxusLabs/taffy`, branch `main` |
| `accesskit_macos` | MIT OR Apache-2.0 | `LICENSE-MIT`, `LICENSE-APACHE` | the same files as `accesskit`, whose repository it is part of |
| `objc2`, `block2`, `objc-sys`, `objc2-encode` | MIT | `LICENSE-MIT.txt` | `github.com/madsmtm/objc2`, branch `main` |
| `dispatch2`, `objc2-app-kit`, `objc2-audio-toolbox`, `objc2-core-audio`, `objc2-core-audio-types`, `objc2-core-foundation`, `objc2-core-graphics`, `objc2-core-text`, `objc2-foundation`, `objc2-quartz-core`, `objc2-user-notifications` | Zlib OR Apache-2.0 OR MIT (the 0.2 versions of `objc2-app-kit` and `objc2-foundation`: MIT) | `LICENSE-MIT.txt`, `LICENSE-APACHE.txt`, `LICENSE-ZLIB.txt` | `github.com/madsmtm/objc2`, branch `main` |
| `dispatch` | MIT | `LICENSE-MIT.txt` | The project, `github.com/SSheldon/rust-dispatch`, publishes no licence file and no copyright line: its repository holds none, and its README names neither. The body is the MIT licence's standard text, from `github.com/spdx/license-list-data`, `text/MIT.txt`, unchanged. Its one placeholder line, "Copyright (c) <year> <copyright holders>", reads "Copyright (c) Steven Sheldon": the name is the `authors` field of the crate's `Cargo.toml` at 0.2.0, which also states `license = "MIT"`, and no year is given because none is stated anywhere |
| `llama.cpp` (the `llama-server` release) | MIT, and what it bundles | `LICENSE`, `LICENSE-jsonhpp`, `LICENSE-shaderc` | `github.com/ggml-org/llama.cpp`, tag `b13842`, `LICENSE` and `licenses/` |

Fetched on 2026-12-31 from the branch named, not from the tag of the version pinned in
`Cargo.lock`: none of these projects has changed its licence between the two, but nobody
has compared the files byte for byte.

The Microsoft Visual C++ runtime has no text here. Its files are redistributed under the
Visual Studio licence terms, which name them as distributable code; the script writes a
notice saying so.
