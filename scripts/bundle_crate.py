import json
import pathlib
import subprocess
import sys

target = sys.argv[1]
version = sys.argv[2] if len(sys.argv) > 2 else None

meta = json.loads(
    subprocess.check_output(["cargo", "metadata", "--format-version", "1"], text=True)
)
matches = [p for p in meta["packages"] if p["name"] == target]
if not matches:
    sys.exit(f"Crate '{target}' not found in cargo metadata.")
if len(matches) > 1 and not version:
    versions = ", ".join(p["version"] for p in matches)
    sys.exit(f"Multiple versions found ({versions}). Pass one as the 2nd argument.")

pkg = next((p for p in matches if not version or p["version"] == version), None)
if not pkg:
    sys.exit(f"Version '{version}' not found for '{target}'.")

root = pathlib.Path(pkg["manifest_path"]).parent
out = pathlib.Path(f"{pkg['name']}-{pkg['version']}.md")

files = []
readme = root / "README.md"
if readme.exists():
    files.append(readme)
src = root / "src"
if src.exists():
    files.extend(sorted(src.rglob("*.rs")))

with out.open("w", encoding="utf-8") as f:
    f.write(f"# {pkg['name']} {pkg['version']}\n\n")
    for path in files:
        rel = path.relative_to(root)
        text = path.read_text(encoding="utf-8", errors="replace")
        if path.suffix == ".md":
            f.write(f"## {rel}\n\n{text}\n\n")
        else:
            f.write(f"## {rel}\n\n```rust\n{text}\n```\n\n")

print(f"Wrote {out} ({len(files)} files, {out.stat().st_size // 1024} KB)")
