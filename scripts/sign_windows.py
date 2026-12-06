"""Authenticode-sign the Windows build: payload PE files, then the installer.

The Microsoft Store's MSI/EXE submission path requires that the installer
"and all of its Portable Executable (PE) files" chain to a CA in the Microsoft
Trusted Root Program. That is a stronger claim than "sign the installer": a
PyInstaller onedir ships hundreds of .dll and .pyd files out of third-party
wheels, and the unsigned ones are part of the submitted binary.

So this runs twice per release, on either side of Inno Setup:

    python scripts/sign_windows.py dist/Cadent           # before ISCC
    python scripts/sign_windows.py dist/installer/*.exe  # after ISCC

Signing the payload first is not an ordering preference. Inno compresses the
payload into the installer, so a file signed afterwards is signed in dist/ and
unsigned in the artefact anyone actually downloads.

Credentials come from the environment, and their absence is a supported state
(see `resolve_signer`) - the macOS leg builds ad-hoc signed when no Developer
ID secrets are set, and an unsigned Windows build stays just as buildable.
What changes is that an unsigned build is not Store-submittable and keeps the
SmartScreen warning the M3 charter accepted.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

PE_SUFFIXES = {".exe", ".dll", ".pyd", ".sys", ".ocx", ".cpl", ".scr"}

DIGEST = "SHA256"

COMMAND_LINE_LIMIT = 32_000


@dataclass(frozen=True)
class Signer:
    """How to prove identity to signtool, plus the timestamp authority.

    `args` is spliced in ahead of the file list. Timestamping is not optional:
    without it every signature expires when the certificate does, and a release
    already in the Store would start failing validation on a date nobody set.
    """

    args: list[str]
    timestamp_url: str
    description: str


def resolve_signer() -> Signer | None:
    """Pick a signing mechanism from the environment, newest option first.

    Three, because they serve three situations and only the first is the one a
    release goes out with:

    * Azure Artifact Signing (formerly Trusted Signing) - the release path.
      The private key never exists locally; signtool calls out through a dlib
      and Azure returns a short-lived certificate. Auth is DefaultAzureCredential
      inside that dlib, so AZURE_CLIENT_ID / AZURE_TENANT_ID / AZURE_CLIENT_SECRET
      are read by it and never by us.
    * A .pfx - any conventional OV/EV certificate exported to a file, which is
      what a CI secret can hold.
    * A thumbprint - a certificate already in the local user's store, which is
      the only one of the three that works on a developer's machine without
      handing that machine a key file.

    None means "no signing configured", which callers treat as a documented
    skip rather than a failure.
    """
    metadata = os.environ.get("CADENT_SIGN_METADATA")
    if metadata:
        dlib = os.environ.get("CADENT_SIGN_DLIB")
        if not dlib:
            raise SystemExit(
                "CADENT_SIGN_METADATA is set but CADENT_SIGN_DLIB is not - Azure "
                "Artifact Signing needs the path to Azure.CodeSigning.Dlib.dll."
            )
        return Signer(
            args=["/dlib", dlib, "/dmdf", metadata],
            timestamp_url=os.environ.get(
                "CADENT_SIGN_TIMESTAMP", "http://timestamp.acs.microsoft.com"),
            description="Azure Artifact Signing",
        )

    pfx = os.environ.get("CADENT_SIGN_PFX")
    if pfx:
        args = ["/f", pfx]
        password = os.environ.get("CADENT_SIGN_PFX_PASSWORD")
        if password:
            args += ["/p", password]
        return Signer(args=args,
                      timestamp_url=os.environ.get(
                          "CADENT_SIGN_TIMESTAMP",
                          "http://timestamp.digicert.com"),
                      description=f"certificate file {Path(pfx).name}")

    thumbprint = os.environ.get("CADENT_SIGN_THUMBPRINT")
    if thumbprint:
        return Signer(args=["/sha1", thumbprint],
                      timestamp_url=os.environ.get(
                          "CADENT_SIGN_TIMESTAMP",
                          "http://timestamp.digicert.com"),
                      description=f"store certificate {thumbprint[:8]}")

    return None


def find_signtool() -> str:
    """Locate signtool.exe, preferring the newest Windows SDK on the machine.

    Not on PATH by default, including on GitHub's windows runners. The SDK
    installs one per version, and older ones predate some of the flags used
    here (/tr in particular), so the sort is a compatibility floor and not a
    tidiness preference.

    CADENT_SIGNTOOL overrides the search outright, because "newest on the
    machine" and "new enough for the dlib" are not the same question: Artifact
    Signing loads through /dlib, and signtool builds older than the client
    library fail that handshake with a bare 0x80004005 rather than anything
    naming the version. Pointing at a NuGet-supplied signtool is the fix, and
    it needs a way in that doesn't depend on what the runner image ships.
    """
    from shutil import which

    override = os.environ.get("CADENT_SIGNTOOL")
    if override:
        if not Path(override).is_file():
            raise SystemExit(f"CADENT_SIGNTOOL points at nothing: {override}")
        return override

    found = which("signtool")
    if found:
        return found

    roots = [Path(os.environ.get("PROGRAMFILES(X86)", r"C:\Program Files (x86)")),
             Path(os.environ.get("PROGRAMFILES", r"C:\Program Files"))]
    candidates: list[Path] = []
    for root in roots:
        candidates += list((root / "Windows Kits" / "10" / "bin").glob("*/x64/signtool.exe"))

    if not candidates:
        raise SystemExit(
            "signtool.exe not found - install the Windows SDK signing tools "
            "(the 'Windows SDK Signing Tools for Desktop Apps' component)."
        )
    return str(max(candidates, key=lambda path: sdk_version(path.parent.parent.name)))


def sdk_version(name: str) -> tuple[int, ...]:
    """Parse a Windows SDK directory name such as `10.0.22621.0` into ints."""
    return tuple(int(part) for part in name.split(".") if part.isdigit())


def verifies(signtool: str, path: Path) -> bool:
    """True when the file carries a signature that already satisfies the Store.

    Worth asking per file rather than signing everything unconditionally, for
    two reasons that point the same way. Most of the payload - Qt, CPython,
    parts of the ONNX and CUDA stacks - arrives signed by its vendor, and those
    signatures chain to the same trusted roots the Store checks; replacing them
    buys nothing and quietly erases the vendor's provenance. And Artifact
    Signing bills per signature, so re-signing an already-valid PySide6 tree on
    every release is a recurring charge for no change in the artefact.

    /pa is the Authenticode policy (the Store's question), not the driver
    policy signtool defaults to - the default would reject perfectly good
    user-mode DLLs and send us re-signing the whole tree.
    """
    return subprocess.run([signtool, "verify", "/pa", "/q", str(path)],
                          capture_output=True).returncode == 0


def candidates(targets: list[Path]) -> list[Path]:
    """Expand the arguments into PE files, directories walked recursively."""
    files: list[Path] = []
    for target in targets:
        if target.is_dir():
            files += [path for path in sorted(target.rglob("*"))
                      if path.is_file() and path.suffix.lower() in PE_SUFFIXES]
        elif target.is_file():
            files.append(target)
        else:
            raise SystemExit(f"no such file or directory: {target}")
    return files


def batches(signtool: str, signer: Signer, files: list[Path]) -> list[list[Path]]:
    """Split files so each signtool command line stays under the length limit."""
    fixed = len(" ".join([signtool, "sign", *signer.args, "/fd", DIGEST,
                          "/tr", signer.timestamp_url, "/td", DIGEST]))
    grouped: list[list[Path]] = []
    length = COMMAND_LINE_LIMIT
    for path in files:
        cost = len(str(path)) + 3
        if length + cost > COMMAND_LINE_LIMIT - fixed:
            grouped.append([])
            length = 0
        grouped[-1].append(path)
        length += cost
    return grouped


def sign(signtool: str, signer: Signer, batch: list[Path]) -> None:
    command = [signtool, "sign", *signer.args,
               "/fd", DIGEST,
               "/tr", signer.timestamp_url, "/td", DIGEST,
               *[str(path) for path in batch]]
    result = subprocess.run(command, capture_output=True, text=True)
    if result.returncode != 0:
        sys.stderr.write(result.stdout)
        sys.stderr.write(result.stderr)
        raise SystemExit(f"signtool failed on a batch of {len(batch)} file(s)")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("targets", nargs="+", type=Path,
                        help="files to sign, or directories to walk for PE files")
    parser.add_argument("--require", action="store_true",
                        help="fail instead of skipping when no credentials are set")
    parser.add_argument("--force", action="store_true",
                        help="re-sign files that already carry a valid signature")
    args = parser.parse_args()

    signer = resolve_signer()
    if signer is None:
        if args.require:
            raise SystemExit(
                "no signing credentials - set CADENT_SIGN_METADATA (+ CADENT_SIGN_DLIB), "
                "CADENT_SIGN_PFX or CADENT_SIGN_THUMBPRINT."
            )
        print("No signing credentials - leaving the build unsigned. "
              "It will run, but SmartScreen will warn and the Store will reject it.")
        return 0

    signtool = find_signtool()
    files = candidates(args.targets)
    if not files:
        raise SystemExit(f"no PE files found under {', '.join(map(str, args.targets))}")

    pending = files if args.force else [
        path for path in files if not verifies(signtool, path)]
    skipped = len(files) - len(pending)

    print(f"Signing {len(pending)} file(s) with {signer.description}"
          f"{f' ({skipped} already signed)' if skipped else ''}.", flush=True)

    done = 0
    for batch in batches(signtool, signer, pending):
        sign(signtool, signer, batch)
        done += len(batch)
        print(f"  {done}/{len(pending)}", flush=True)

    unverified = [path for path in pending if not verifies(signtool, path)]
    if unverified:
        print("SIGNING INCOMPLETE - these files still fail verification:",
              file=sys.stderr)
        for path in unverified[:20]:
            print(f"  {path}", file=sys.stderr)
        return 1

    print(f"OK: {len(pending)} file(s) signed and verified.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
