#!/usr/bin/env python3
"""Record real aspc runs and write docs/assets/demo.svg, an animated terminal.

Run from the repo root after building aspc:
    cargo build --release
    python3 docs/assets/gen/make_demo.py target/release/aspc

Every line of output in the SVG is what the commands printed on that run;
the script only adds colour and timing.
"""
import html
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

OUT = pathlib.Path(__file__).resolve().parent.parent / "demo.svg"
SPEC = """\
layer ui src/ui/**:
  uses none
layer features src/features/**:
  uses ui
  !ast <button -> ui/Button as raw-button
  !ast fetch( -> "call the api client in src/app/api.ts"
on write:
  if check_fail:
    deny
on turn_end:
  check
"""
BAD = ('import { Button } from "../ui/Button";\n'
       'export const Pay = () => <button onClick={() => fetch("/pay")}>Pay</button>;\n')
GOOD = ('import { Button } from "../ui/Button";\n'
        'export const Pay = (p: { onPay: () => void }) => <Button onClick={p.onPay}>Pay</Button>;\n')

# Each scene is a list of commands, run in order in the same repo. A command
# may be preceded by a file change (path, text) that happens off screen.
SCENES = [
    [("cat repo.aspc", None)],
    [("aspc init", None), ("aspc check", None)],
    [("git diff -U0 src/features/Pay.tsx", ("src/features/Pay.tsx", GOOD)),
     ('aspc check && echo "all rules pass"', None)],
]


def record(aspc):
    d = pathlib.Path(tempfile.mkdtemp(prefix="aspc-demo-"))
    try:
        (d / "src/ui").mkdir(parents=True)
        (d / "src/features").mkdir(parents=True)
        (d / "repo.aspc").write_text(SPEC)
        (d / "src/ui/Button.tsx").write_text("export const Button = (p: any) => <button {...p} />;\n")
        (d / "src/features/Pay.tsx").write_text(BAD)
        git = ["git", "-c", "user.name=demo", "-c", "user.email=demo@example.com"]
        subprocess.run(["git", "init", "-q"], cwd=d, check=True)
        subprocess.run(git + ["add", "."], cwd=d, check=True)
        subprocess.run(git + ["commit", "-qm", "start"], cwd=d, check=True)
        bindir = d / ".bin"
        bindir.mkdir()
        shutil.copy(aspc, bindir / "aspc")
        env = {"PATH": f"{bindir}:/usr/bin:/bin", "HOME": str(d), "GIT_PAGER": "cat",
               "TERM": "dumb", "NO_COLOR": "1"}
        scenes = []
        for scene in SCENES:
            lines = []
            for cmd, change in scene:
                if change:
                    (d / change[0]).write_text(change[1])
                r = subprocess.run(["sh", "-c", cmd + " 2>&1"], cwd=d, env=env,
                                   capture_output=True, text=True)
                out = [l for l in r.stdout.splitlines()]
                lines.append(("cmd", cmd))
                lines += [("out", l) for l in out]
            scenes.append(lines)
        return scenes
    finally:
        shutil.rmtree(d)


# ---------------------------------------------------------------- drawing
FG, DIM, GREEN, RED, CYAN, YELLOW, PURPLE = ("#e6edf3", "#8b949e", "#3fb950", "#ff7b72",
                                            "#79c0ff", "#d29922", "#d2a8ff")
MONO = "ui-monospace, SFMono-Regular, Menlo, Consolas, 'Liberation Mono', monospace"
LH, FS, CW = 20, 13, 7.9          # line height, font size, rough char width
PAD_X, TOP = 20, 52


def spans(kind, text):
    """Split a line into (colour, text) parts. Colour only; text unchanged."""
    if kind == "cmd":
        return [(GREEN, "$ "), (FG, text)]
    if text.startswith("+") and not text.startswith("+++"):
        return [(GREEN, text)]
    if text.startswith("-") and not text.startswith("---"):
        return [(RED, text)]
    if text.startswith(("diff ", "index ", "--- ", "+++ ", "@@")):
        return [(DIM, text)]
    m = re.match(r"^(\S+:\d+) (\[[^\]]+\]) (.*?)( -> )(.*)$", text)
    if m:
        return [(CYAN, m.group(1) + " "), (YELLOW, m.group(2) + " "), (RED, m.group(3)),
                (DIM, m.group(4)), (FG, m.group(5))]
    if text.startswith(("updated ", "wrote ", "created ")):
        w, rest = text.split(" ", 1)
        return [(DIM, w + " "), (FG, rest)]
    if text == "all rules pass":
        return [(GREEN, text)]
    m = re.match(r"^(\s*)(layer|on|if|uses|deny|check)(\b.*)$", text)
    if m:
        return [(FG, m.group(1)), (PURPLE, m.group(2)), (FG, m.group(3))]
    return [(FG, text)]


def build(scenes):
    # timing in seconds
    events = []   # (scene, line index, appear time)
    t = 0.6
    ends = []
    for s, lines in enumerate(scenes):
        for i, (kind, _) in enumerate(lines):
            if kind == "cmd":
                t += 0.9 if i else 0.3
                events.append((s, i, t))
                t += 0.7
            else:
                events.append((s, i, t))
                t += 0.12
        t += 3.2
        ends.append(t)
    total = t + 0.4
    rows = max(len(l) for l in scenes)
    width = 880
    height = TOP + rows * LH + 24
    css, body = [], []
    for n, (s, i, at) in enumerate(events):
        kind, text = scenes[s][i]
        start, end = 100 * at / total, 100 * ends[s] / total
        css.append(f"@keyframes k{n}{{0%,{start:.2f}%{{opacity:0}}{start + 0.01:.2f}%,{end:.2f}%{{opacity:1}}"
                   f"{end + 0.01:.2f}%,100%{{opacity:0}}}}.l{n}{{animation:k{n} {total:.1f}s linear infinite}}")
        y = TOP + i * LH
        tsp = "".join(f'<tspan fill="{c}">{html.escape(p)}</tspan>' for c, p in spans(kind, text) if p)
        body.append(f'<text class="l{n}" x="{PAD_X}" y="{y}" xml:space="preserve">{tsp}</text>')
    longest = max(len(t) + 2 for l in scenes for _, t in l)
    if longest * CW + 2 * PAD_X > width:
        print(f"warning: longest line is {longest} characters and may not fit", file=sys.stderr)
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img" aria-label="Terminal demo: aspc init, then aspc check reports a raw button and a fetch call in a feature; after the fix aspc check passes.">
<style>text{{font-family:{MONO};font-size:{FS}px;opacity:0}}{''.join(css)}
@media (prefers-reduced-motion: reduce){{text{{animation:none!important;opacity:1}}}}</style>
<rect width="{width}" height="{height}" rx="10" fill="#0d1117"/>
<rect x="0.5" y="0.5" width="{width - 1}" height="{height - 1}" rx="10" fill="none" stroke="#30363d"/>
<circle cx="22" cy="18" r="6" fill="#ff5f57"/><circle cx="42" cy="18" r="6" fill="#febc2e"/><circle cx="62" cy="18" r="6" fill="#28c840"/>
<text x="{width / 2}" y="22" text-anchor="middle" style="opacity:1;fill:{DIM};font-size:12px">aspc demo</text>
{chr(10).join(body)}
</svg>
"""


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: make_demo.py path/to/aspc")
    scenes = record(pathlib.Path(sys.argv[1]).resolve())
    for s in scenes:
        for kind, text in s:
            print(("$ " if kind == "cmd" else "  ") + text)
        print("--")
    OUT.write_text(build(scenes))
    print("wrote", OUT)
