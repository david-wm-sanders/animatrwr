"""Build disposable Cargo artefacts and locate the public script."""

import json
import os
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "cargo_target.py"


def variant(target, name, time, working=False):
    folder = target / "debug/incremental" / name
    session = folder / ("s-abc-def-working" if working else "s-abc-def-123")
    session.mkdir(parents=True)
    obj = session / "example.o"
    obj.write_bytes(b"data")
    (folder / "s-abc-def.lock").touch()
    for path in [*folder.rglob("*"), folder]:
        os.utime(path, (time, time))
    return obj


def retired_program(target, name="old", kind="example", hashed=False):
    area = "examples" if kind == "example" else "deps"
    suffix = "abcdef0123456789"
    stem = f"{name}-{suffix}" if hashed else name
    program = target / f"debug/{area}/{stem}.exe"
    program.parent.mkdir(parents=True, exist_ok=True)
    symbols = program.with_suffix(".pdb")
    for f in (program, symbols):
        f.write_bytes(b"fixture")
        os.utime(f, (100000, 100000))
    fp = target / f"debug/.fingerprint/fixture-{suffix}/{kind}-{name}.json"
    fp.parent.mkdir(parents=True, exist_ok=True)
    fp.write_text(
        json.dumps(
            {
                "rustc": 1,
                "target": 2,
                "profile": 3,
                "path": 4,
                "config": 5,
                "compile_kind": 0,
                "rustflags": [],
                "declared_features": "[]",
                "deps": [],
            }
        )
    )
    entry = {
        "example": f"examples/{name}.rs",
        "test-integration-test": f"tests/{name}.rs",
    }.get(kind, "src/main.rs")
    program.with_suffix(".d").write_text(
        f"{program}: {entry}\n# env-dep:CARGO_PKG_NAME=fixture\n", encoding="utf-8"
    )
    return program, symbols, fp
