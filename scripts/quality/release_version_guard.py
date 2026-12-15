#!/usr/bin/env python3
"""Guard the intentional 0.6.2/0.7.0 workspace release boundary."""
from pathlib import Path
import re,sys
BREAKING={"taskforest-core","taskmanager-application","taskmanager-platform-linux","taskmanager-platform-runtime","taskmanager-ui-contract"}
def main():
 root=Path(__file__).resolve().parents[2]
 paths=[root/"Cargo.toml",*sorted((root/"crates").glob("*/Cargo.toml"))]
 errors=[]
 seen=set()
 for p in paths:
  t=p.read_text(encoding="utf-8")
  m=re.search(r'(?ms)^\[package\]\s*(.*?)(?=^\[|\Z)',t)
  if not m: continue
  n=re.search(r'^name\s*=\s*"([^"]+)"$',m.group(1),re.M)
  v=re.search(r'^version\s*=\s*"([^"]+)"$',m.group(1),re.M)
  if not n or not v: continue
  name,ver=n.group(1),v.group(1); seen.add(name)
  expected="0.7.0" if name in BREAKING else "0.6.2"
  if ver!=expected: errors.append(f"{p.relative_to(root)}: {name}={ver}, expected {expected}")
 errors += [f"missing intentional 0.7.0 crate: {n}" for n in sorted(BREAKING-seen)]
 if errors:
  print("\n".join(errors),file=sys.stderr); return 1
 print("release-version-boundary: PASS"); return 0
if __name__=="__main__": raise SystemExit(main())
