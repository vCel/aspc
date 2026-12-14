"""Size of the rules the agent always reads: a plain AGENTS.md against the
block `aspc init` writes, for examples 1 and 7 of docs/EXAMPLES.md.

    python3 bench/sizes.py target/release/aspc docs/EXAMPLES.md
"""
import shutil, re, subprocess, sys, tempfile, os, pathlib
# A bare name like `aspc` is looked up on PATH; anything with a slash is a path.
B = sys.argv[1] if os.sep not in sys.argv[1] and "/" not in sys.argv[1] else None
B = os.path.abspath(shutil.which(B) or sys.exit(f"{B} not found on PATH")) if B else os.path.abspath(sys.argv[1]); doc = open(sys.argv[2]).read()
def blocks(section):
    s = re.split(r"\n## \d+\. ", doc.split(f"## {section}",1)[1], maxsplit=1)[0]
    md = re.search(r"```md\n(.*?)```", s, re.S).group(1)
    spec = re.search(r"```aspc\n(.*?)```", s, re.S).group(1)
    return md, spec
for sec in ["1. A layered app", "7. Putting it together: a desktop app"]:
    md, spec = blocks(sec)
    d = tempfile.mkdtemp()
    subprocess.run(["git","init","-q"],cwd=d)
    open(os.path.join(d,"repo.aspc"),"w").write(spec)
    for f in re.findall(r"^use (\S+) as ", spec, re.M):
        os.makedirs(os.path.dirname(os.path.join(d,f)), exist_ok=True); open(os.path.join(d,f),"w").write("notes\n")
    r = subprocess.run([B,"init"],cwd=d,capture_output=True,text=True)
    a = pathlib.Path(d,"AGENTS.md").read_text() if pathlib.Path(d,"AGENTS.md").exists() else ""
    m = re.search(r"<!-- BEGIN ASPC.*?-->\n(.*?)<!-- END ASPC", a, re.S)
    blk = m.group(1) if m else a
    shutil.rmtree(d, ignore_errors=True)
    print(f"{sec}: AGENTS.md {len(md)} chars {len(md.split())} words | aspc block {len(blk)} chars {len(blk.split())} words | ratio {len(blk)/len(md):.2f}")
