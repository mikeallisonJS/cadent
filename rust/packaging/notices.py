"""Write the licence folder a Cadent package ships: every text, for every part.

usage: notices.py <output dir> --target <triple> [--cargo-arg <arg>]...
                  [--llama-server <unpacked llama.cpp release>] [--msvc-runtime]
                  [--allow-missing]

One script for the Windows, macOS and Linux packages. The parts it covers:

  Cadent itself         the repository's LICENSE, and rust/LICENSES/.
  Rust crates           the set `cargo tree` says is linked for the target and
                        features given, build and test dependencies and
                        procedural macros left out. Each crate's licence files
                        are copied out of its own source, at any depth, which
                        is where the C and C++ a crate vendors keeps its texts
                        (transcribe.cpp's ggml, miniz and Silero VAD; Slint's
                        three licences). A crate that ships none takes the text
                        kept in licenses/supplied/<crate>/.
  llama-server          with --llama-server: the LICENSE files in the release,
                        and the texts in licenses/supplied/llama.cpp/ that the
                        release leaves out.
  the C++ runtime       with --msvc-runtime: a notice of the terms Microsoft's
                        files are redistributed under.

Pass feature flags through --cargo-arg, once each, as `cargo tree` takes them:
`--cargo-arg=--no-default-features --cargo-arg=--features=cadent/metal`.

A crate with no text anywhere fails the run, so a package cannot ship without
one; --allow-missing turns that into a warning.
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
from pathlib import Path

RUST = Path(__file__).resolve().parent.parent
SUPPLIED = Path(__file__).resolve().parent / "licenses" / "supplied"
ROOTS = ("cadent", "cadent-settings")
NAMES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT")
FOLDERS = ("licenses", "licences")
SKIPPED = ("target", ".git", "node_modules")

MSVC_NOTICE = """Microsoft Visual C++ runtime

vcruntime140.dll, vcruntime140_1.dll and msvcp140.dll, beside the executables
and beside llama-server, are Microsoft's. They are copied unchanged from the
Visual C++ Redistributable folder of the Visual Studio that built this
package, and are redistributed under the Microsoft Software License Terms for
Visual Studio, which list them as distributable code:

  https://visualstudio.microsoft.com/license-terms/
  https://learn.microsoft.com/visualstudio/releases/2022/redistribution
"""


def cargo(*arguments: str) -> str:
    return subprocess.run(
        ["cargo", *arguments], cwd=RUST, check=True, capture_output=True, encoding="utf-8"
    ).stdout


def linked(target: str, cargo_arguments: list[str]) -> dict[tuple[str, str], str]:
    listing = cargo(
        "tree", "--locked", "--edges", "normal,no-proc-macro", "--target", target,
        *(part for root in ROOTS for part in ("-p", root)),
        "--prefix", "none", "--format", "{p}|{l}", *cargo_arguments,
    )  # fmt: skip
    crates = {}
    for line in listing.splitlines():
        package, _, stated = line.partition("|")
        words = package.split()
        if len(words) < 2 or words[0] in ROOTS:
            continue
        crates[(words[0], words[1].removeprefix("v"))] = stated.removesuffix("(*)").strip()
    return crates


def sources() -> dict[tuple[str, str], Path]:
    metadata = json.loads(cargo("metadata", "--format-version", "1", "--locked"))
    return {
        (package["name"], package["version"]): Path(package["manifest_path"]).parent
        for package in metadata["packages"]
    }


def is_text(path: Path, root: Path) -> bool:
    if path.suffix.lower() in (".rs", ".py", ".toml", ".json", ".c", ".h", ".cpp", ".hpp"):
        return False
    inside = [part.lower() for part in path.relative_to(root).parts[:-1]]
    return path.name.upper().startswith(NAMES) or any(part in FOLDERS for part in inside)


def texts(root: Path) -> list[Path]:
    found, pending = [], [root]
    while pending:
        for path in sorted(pending.pop().iterdir()):
            if path.is_dir():
                if path.name not in SKIPPED:
                    pending.append(path)
            elif is_text(path, root):
                found.append(path)
    return sorted(found)


def copy(files: list[Path], root: Path, into: Path) -> None:
    for file in files:
        destination = into / file.relative_to(root)
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(file, destination)


def crates(out: Path, target: str, cargo_arguments: list[str]) -> tuple[list[str], list[str]]:
    where = sources()
    index, supplied, missing = [], [], []
    for (name, version), stated in sorted(linked(target, cargo_arguments).items()):
        label = f"{name}-{version}"
        source = where[(name, version)]
        own = texts(source)
        if own:
            copy(own, source, out / "crates" / label)
            origin = "its own"
        elif (SUPPLIED / name).is_dir():
            copy(texts(SUPPLIED / name), SUPPLIED / name, out / "crates" / label)
            supplied.append(label)
            origin = "supplied, see SOURCES.md"
        else:
            missing.append(label)
            origin = "NO TEXT"
        index.append(f"{label}\t{stated or 'unstated'}\t{origin}")
    (out / "CRATES.txt").write_text(
        f"Rust crates linked into Cadent for {target}, the licence each states,\n"
        "and where the text in crates/<name>-<version>/ came from.\n\n" + "\n".join(index) + "\n",
        encoding="utf-8",
    )
    print(f"{len(index)} crates: {len(supplied)} with a supplied text, {len(missing)} with none")
    return supplied, missing


def llama_server(out: Path, release: Path) -> None:
    into = out / "llama.cpp"
    into.mkdir(parents=True, exist_ok=True)
    shipped = [
        path for path in sorted(release.iterdir()) if path.is_file() and is_text(path, release)
    ]
    copy(texts(SUPPLIED / "llama.cpp"), SUPPLIED / "llama.cpp", into)
    copy(shipped, release, into)
    print(
        f"llama-server: {len(list(into.iterdir()))} texts, {len(shipped)} of them from the release"
    )


def readme(out: Path, with_llama: bool, with_msvc: bool) -> None:
    lines = [
        "Cadent",
        "",
        "This folder holds the licence of every part of this program.",
        "",
        "  Cadent-LICENSE.txt   Cadent itself (MIT).",
        "  jellyfish-MIT.txt    The metaphone code, taken from jellyfish.",
        "  crates/              Every Rust crate linked into it, one folder each.",
        "                       CRATES.txt lists them with the licence each states.",
        "                       Slint, which draws the windows, is among them. Cadent",
        "                       uses it under the Slint Royalty-free License 2.0, and",
        "                       shows its attribution on the About page. The crate",
        "                       ships its other two licence texts as well. The speech",
        "                       engine, transcribe.cpp, is in transcribe-cpp-sys,",
        "                       with ggml, miniz and Silero VAD beneath it.",
        "  SOURCES.md           Where the texts came from that a crate did not ship.",
    ]
    if with_llama:
        lines += [
            "  llama.cpp/           llama-server, which runs the cleanup model, and",
            "                       what it bundles: nlohmann/json, shaderc and, where",
            "                       the release ships it, the LLVM OpenMP runtime.",
        ]
    if with_msvc:
        lines += ["  msvc-runtime/        The Microsoft Visual C++ runtime files."]
    (out / "README.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("out", type=Path)
    parser.add_argument("--target", required=True)
    parser.add_argument("--cargo-arg", action="append", default=[])
    parser.add_argument("--llama-server", type=Path)
    parser.add_argument("--msvc-runtime", action="store_true")
    parser.add_argument("--allow-missing", action="store_true")
    options = parser.parse_args()

    out = options.out
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    shutil.copyfile(RUST.parent / "LICENSE", out / "Cadent-LICENSE.txt")
    for text in sorted((RUST / "LICENSES").iterdir()):
        shutil.copyfile(text, out / text.name)
    shutil.copyfile(SUPPLIED / "SOURCES.md", out / "SOURCES.md")
    supplied, missing = crates(out, options.target, options.cargo_arg)
    for label in supplied:
        print(f"  supplied: {label}")
    if options.llama_server:
        llama_server(out, options.llama_server)
    if options.msvc_runtime:
        (out / "msvc-runtime").mkdir()
        (out / "msvc-runtime" / "NOTICE.txt").write_text(MSVC_NOTICE, encoding="utf-8")
    readme(out, bool(options.llama_server), options.msvc_runtime)
    for label in missing:
        print(f"  NO TEXT: {label}", file=sys.stderr)
    return 1 if missing and not options.allow_missing else 0


if __name__ == "__main__":
    sys.exit(main())
