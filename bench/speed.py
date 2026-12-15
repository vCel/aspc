"""Times `aspc check` and the hooks on a generated repo of N TypeScript files,
using example 1's spec from docs/EXAMPLES.md. One features file in 30 has a
rule break. Each time is the median of several runs, process start included.

    sed -n '/^## 1\\./,/^## 2\\./p' docs/EXAMPLES.md | sed -n '/```aspc/,/```/p' | sed '1d;$d' > /tmp/spec.aspc
    python3 bench/speed.py target/release/aspc /tmp/spec.aspc 3000
"""
import shutil, os, subprocess, sys, time, statistics, json, tempfile, random
# A bare name like `aspc` is looked up on PATH; anything with a slash is a path.
B = sys.argv[1] if os.sep not in sys.argv[1] and "/" not in sys.argv[1] else None
B = os.path.abspath(shutil.which(B) or sys.exit(f"{B} not found on PATH")) if B else os.path.abspath(sys.argv[1]); spec = open(sys.argv[2]).read(); N = int(sys.argv[3])
d = tempfile.mkdtemp(); subprocess.run(["git","init","-q"],cwd=d)
open(os.path.join(d,"repo.aspc"),"w").write(spec)
random.seed(1)
layers = {"ui":"src/ui","features":"src/features","app":"src/app"}
lines_total = 0
for i in range(N):
    lay = ["ui","features","app"][i % 3]
    ext = "tsx" if i % 2 else "ts"
    imp = {"ui":'import { createSignal } from "solid-js";', "features":'import { Button } from "../ui/Button";', "app":'import { Cart } from "../features/Cart";'}[lay]
    body = "\n".join(f"export function f{i}_{k}(x: number) {{\n  const y = x * {k};\n  return y + 1;\n}}" for k in range(10))
    if lay == "features" and i % 30 == 1:
        imp += "\nexport const B = () => <button>x</button>;"
    text = imp + "\n" + body + "\n"
    lines_total += text.count("\n")
    p = os.path.join(d, layers[lay], f"m{i}.{ext}"); os.makedirs(os.path.dirname(p), exist_ok=True); open(p,"w").write(text)
subprocess.run([B,"init"],cwd=d,capture_output=True)
def t(cmd, inp=None, n=5):
    xs=[]
    for _ in range(n):
        s=time.perf_counter(); r=subprocess.run(cmd,cwd=d,input=inp,capture_output=True,text=True); xs.append(time.perf_counter()-s)
    return statistics.median(xs)*1000, r.returncode
print(f"files {N}, lines {lines_total}")
ms, rc = t([B,"check","--no-cache"], n=7); out = subprocess.run([B,"check","--no-cache"],cwd=d,capture_output=True,text=True); print(f"check --no-cache: {ms:.0f} ms (rc {rc}, {(out.stdout+out.stderr).count('raw-elements')} breaks reported)")
subprocess.run([B,"check"],cwd=d,capture_output=True)
ms, rc = t([B,"check"], n=7); print(f"check, nothing changed since the last run: {ms:.0f} ms")
edited = os.path.join(d,"src/features/m1.tsx"); xs = []
for k in range(7):
    open(edited,"a").write(f"// edit {k}\n")
    s=time.perf_counter(); subprocess.run([B,"check"],cwd=d,capture_output=True); xs.append(time.perf_counter()-s)
print(f"check, one file edited: {statistics.median(xs)*1000:.0f} ms")
pre = json.dumps({"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"npm test"}})
ms, rc = t([B,"hook","pre_tool"], pre, 31); print(f"hook pre_tool: {ms:.1f} ms")
w = json.dumps({"hook_event_name":"PostToolUse","tool_name":"Write","tool_input":{"file_path":os.path.join(d,"src/features/m1.tsx")}})
ms, rc = t([B,"hook","write"], w, 31); print(f"hook write (one file): {ms:.1f} ms")
ms, rc = t([B,"--version"], None, 31); print(f"process start (--version): {ms:.1f} ms")
shutil.rmtree(d, ignore_errors=True)
