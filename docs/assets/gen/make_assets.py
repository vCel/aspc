#!/usr/bin/env python3
"""Draw the README images: logo, badges, how-it-works diagram, speed chart.

Run from the repo root: python3 docs/assets/gen/make_assets.py
Each image that sits on the page background comes in a light and a dark
version; the README picks one with <picture>. The chart figures are the
medians measured with bench/speed.py (see the Numbers section of the README).
"""
import pathlib
import re

OUT = pathlib.Path(__file__).resolve().parent.parent
SANS = "-apple-system, BlinkMacSystemFont, 'Segoe UI', Helvetica, Arial, sans-serif"
MONO = "ui-monospace, SFMono-Regular, Menlo, Consolas, 'Liberation Mono', monospace"

THEMES = {
    "light": dict(ink="#191919", ink2="#666666", grid="#e7e7e7", base="#c2c2c2",
                  box="#f6f8fa", edge="#d0d7de", s1="#257de0", s2="#f47230"),
    "dark": dict(ink="#efefef", ink2="#9c9c9c", grid="#30363d", base="#484f58",
                 box="#161b22", edge="#30363d", s1="#338ced", s2="#e76624"),
}
BLUE = "#257de0"


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def write(name, svg):
    svg = re.sub(r"\n\s*", "\n", svg.strip()) + "\n"
    (OUT / name).write_text(svg)
    print("wrote", OUT / name)


# ---------------------------------------------------------------- logo
def mark(x, y, s):
    """Three stacked layers in a rounded square, with a check on the top one."""
    k = s / 64
    return f"""
<g transform="translate({x},{y}) scale({k})">
  <rect width="64" height="64" rx="14" fill="{BLUE}"/>
  <rect x="12" y="15" width="26" height="8" rx="4" fill="#ffffff"/>
  <rect x="12" y="28" width="40" height="8" rx="4" fill="#ffffff" fill-opacity="0.85"/>
  <rect x="12" y="41" width="40" height="8" rx="4" fill="#ffffff" fill-opacity="0.6"/>
  <path d="M42 17.5 l4 4 l8 -9" fill="none" stroke="#ffffff" stroke-width="4"
        stroke-linecap="round" stroke-linejoin="round"/>
</g>"""


def logo(theme):
    t = THEMES[theme]
    return f"""
<svg xmlns="http://www.w3.org/2000/svg" width="700" height="120" viewBox="0 0 700 120"
     role="img" aria-label="aspc: architecture rules your coding agents follow">
  {mark(24, 20, 80)}
  <text x="124" y="70" font-family="{SANS}" font-size="52" font-weight="700"
        fill="{t['ink']}" letter-spacing="-1">aspc</text>
  <text x="128" y="98" font-family="{SANS}" font-size="17" fill="{t['ink2']}">Architecture rules your coding agents follow, checked on every edit.</text>
</svg>"""


# ---------------------------------------------------------------- badges
def text_w(s, px=11):
    # Close enough to Verdana 11px for badge sizing.
    wide = sum(1 for c in s if c in "mwMW")
    narrow = sum(1 for c in s if c in "ijl.,: |1")
    return (len(s) - wide - narrow) * 6.6 + wide * 9.5 + narrow * 3.6


def badge(label, value, color):
    lw = round(text_w(label) + 12)
    vw = round(text_w(value) + 12)
    w = lw + vw
    return f"""
<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="20" role="img" aria-label="{esc(label)}: {esc(value)}">
  <linearGradient id="g" x2="0" y2="100%"><stop offset="0" stop-color="#fff" stop-opacity=".1"/><stop offset="1" stop-opacity=".1"/></linearGradient>
  <clipPath id="r"><rect width="{w}" height="20" rx="3"/></clipPath>
  <g clip-path="url(#r)">
    <rect width="{lw}" height="20" fill="#555"/>
    <rect x="{lw}" width="{vw}" height="20" fill="{color}"/>
    <rect width="{w}" height="20" fill="url(#g)"/>
  </g>
  <g fill="#fff" text-anchor="middle" font-family="Verdana, Geneva, DejaVu Sans, sans-serif" font-size="11">
    <text x="{lw / 2}" y="15" fill="#010101" fill-opacity=".3">{esc(label)}</text>
    <text x="{lw / 2}" y="14">{esc(label)}</text>
    <text x="{lw + vw / 2}" y="15" fill="#010101" fill-opacity=".3">{esc(value)}</text>
    <text x="{lw + vw / 2}" y="14">{esc(value)}</text>
  </g>
</svg>"""


# ---------------------------------------------------------------- diagram
def box(t, x, y, w, h, title, lines, accent=None):
    out = [f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="8" fill="{t["box"]}" stroke="{accent or t["edge"]}" stroke-width="{2 if accent else 1}"/>']
    ty = y + 24
    out.append(f'<text x="{x + 14}" y="{ty}" font-family="{SANS}" font-size="14" font-weight="600" fill="{t["ink"]}">{esc(title)}</text>')
    for i, line in enumerate(lines):
        out.append(f'<text x="{x + 14}" y="{ty + 19 + i * 17}" font-family="{SANS}" font-size="12" fill="{t["ink2"]}">{esc(line)}</text>')
    return "\n".join(out)


def arrow(t, x1, y1, x2, y2, label=None, lx=None, ly=None):
    out = [f'<path d="M{x1} {y1} L{x2} {y2}" stroke="{t["ink2"]}" stroke-width="1.5" fill="none" marker-end="url(#ah)"/>']
    if label:
        out.append(f'<text x="{lx}" y="{ly}" font-family="{MONO}" font-size="12" fill="{t["ink"]}" text-anchor="middle">{esc(label)}</text>')
    return "\n".join(out)


def diagram(theme):
    t = THEMES[theme]
    c2, c3 = 300, 650   # x of the second and third columns
    parts = [
        box(t, 20, 112, 150, 66, "repo.aspc", ["your rules, one file"], accent=t["s1"]),
        f'<path d="M170 145 L{c2 - 18} 145" stroke="{t["ink2"]}" stroke-width="1.5" fill="none"/>',
        f'<text x="{(170 + c2 - 18) / 2}" y="136" font-family="{MONO}" font-size="12" fill="{t["ink"]}" text-anchor="middle">aspc init</text>',
        # repo.aspc down to CI
        f'<path d="M95 178 L95 300 L{c3 - 4} 300" stroke="{t["ink2"]}" stroke-width="1.5" fill="none" marker-end="url(#ah)"/>',
        f'<text x="{(95 + c3) / 2}" y="292" font-family="{MONO}" font-size="12" fill="{t["ink"]}" text-anchor="middle">aspc diff</text>',
        box(t, c2, 20, 300, 66, "AGENTS.md block", ["the rules the agent reads, written once"]),
        box(t, c2, 104, 300, 83, "Agent hooks", ["Claude Code, Codex, Z Code, Cline,", "Antigravity and OpenCode"]),
        box(t, c2, 205, 300, 66, "pre-commit hook", ["checks staged files before a commit"]),
        arrow(t, c2 + 300, 145, c3 - 4, 145),
        box(t, c3, 104, 290, 83, "While the agent works", ["each edit is checked, and breaks go", "straight back to the agent"]),
        box(t, c3, 267, 290, 66, "Pull request in CI", ["new rule breaks fail the check"]),
        # bracket joining the three files init writes
        f'<path d="M{c2 - 18} 53 L{c2 - 18} 238" stroke="{t["ink2"]}" stroke-width="1.5" fill="none"/>',
        *[arrow(t, c2 - 18, y, c2 - 4, y) for y in (53, 145, 238)],
    ]
    return f"""
<svg xmlns="http://www.w3.org/2000/svg" width="960" height="350" viewBox="0 0 960 350"
     role="img" aria-label="How aspc works: aspc init turns repo.aspc into an AGENTS.md block, agent hooks and a pre-commit hook; aspc diff checks pull requests in CI.">
  <defs><marker id="ah" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
    <path d="M0 0 L10 5 L0 10 z" fill="{t['ink2']}"/></marker></defs>
  {''.join(parts)}
</svg>"""


# ---------------------------------------------------------------- chart
REPOS = ["300 files", "3,000 files", "10,000 files"]
CHECK_MS = [31, 222, 683]                 # aspc check, whole repo
HOOK_PRE_MS = [3.5, 4.5, 7.5]             # hook before a tool call
HOOK_WRITE_MS = [4.6, 8.1, 15.6]          # hook after an edit


def fmt(v):
    return f"{v:g} ms"


def panel(t, x0, title, ticks, vmax, series, plot_w=250):
    """Horizontal bars; series = [(name, color, values)]. Returns svg parts."""
    out = []
    top = 86
    row_h = 52
    lab_w = 92
    px = x0 + lab_w
    out.append(f'<text x="{x0}" y="56" font-family="{SANS}" font-size="14" font-weight="600" fill="{t["ink"]}">{esc(title)}</text>')
    bottom = top + row_h * len(REPOS)
    for tk in ticks:
        gx = px + plot_w * tk / vmax
        out.append(f'<line x1="{gx}" y1="{top - 6}" x2="{gx}" y2="{bottom}" stroke="{t["grid"]}" stroke-width="1"/>')
        out.append(f'<text x="{gx}" y="{bottom + 16}" font-family="{SANS}" font-size="11" fill="{t["ink2"]}" text-anchor="middle">{tk:g}</text>')
    out.append(f'<text x="{px + plot_w}" y="{bottom + 32}" font-family="{SANS}" font-size="11" fill="{t["ink2"]}" text-anchor="end">milliseconds</text>')
    n = len(series)
    bar_h = 14 if n > 1 else 18
    gap = 2
    for i, repo in enumerate(REPOS):
        cy = top + i * row_h + row_h / 2 - 6
        out.append(f'<text x="{px - 10}" y="{cy + 4}" font-family="{SANS}" font-size="12" fill="{t["ink"]}" text-anchor="end">{repo}</text>')
        group_h = n * bar_h + (n - 1) * gap
        for j, (_, color, vals) in enumerate(series):
            v = vals[i]
            by = cy - group_h / 2 + j * (bar_h + gap)
            w = max(plot_w * v / vmax, 3)
            # square at the baseline, 4px rounded at the data end
            out.append(f'<path d="M{px} {by} h{w - 4} a4 4 0 0 1 4 4 v{bar_h - 8} a4 4 0 0 1 -4 4 h{-(w - 4)} z" fill="{color}"/>')
            out.append(f'<text x="{px + w + 6}" y="{by + bar_h - 3}" font-family="{SANS}" font-size="11" fill="{t["ink"]}">{fmt(v)}</text>')
    out.append(f'<line x1="{px}" y1="{top - 6}" x2="{px}" y2="{bottom}" stroke="{t["base"]}" stroke-width="1"/>')
    return out


def chart(theme):
    t = THEMES[theme]
    parts = [
        f'<text x="20" y="26" font-family="{SANS}" font-size="15" font-weight="600" fill="{t["ink"]}">How fast aspc is on generated TypeScript repos</text>',
        f'<text x="20" y="300" font-family="{SANS}" font-size="11" fill="{t["ink2"]}">Median of several runs, release build, 4-core 2.1 GHz Xeon, Linux. Includes process start. Scripts: bench/speed.py</text>',
    ]
    parts += panel(t, 20, "aspc check, whole repo", [0, 200, 400, 600, 800], 800,
                   [("check", t["s1"], CHECK_MS)])
    parts += panel(t, 470, "Hooks, one call", [0, 5, 10, 15, 20], 20,
                   [("before a tool call", t["s1"], HOOK_PRE_MS),
                    ("after an edit", t["s2"], HOOK_WRITE_MS)])
    # legend for the two hook series
    lx = 690
    for k, (name, color) in enumerate([("before a tool call", t["s1"]), ("after an edit", t["s2"])]):
        y = 46 + k * 16
        parts.append(f'<rect x="{lx}" y="{y}" width="10" height="10" rx="2" fill="{color}"/>')
        parts.append(f'<text x="{lx + 16}" y="{y + 9}" font-family="{SANS}" font-size="11" fill="{t["ink2"]}">{name}</text>')
    return f"""
<svg xmlns="http://www.w3.org/2000/svg" width="900" height="312" viewBox="0 0 900 312"
     role="img" aria-label="aspc check takes 31 ms on 300 files, 222 ms on 3,000 and 683 ms on 10,000. The hook before a tool call takes 3.5, 4.5 and 7.5 ms; the hook after an edit takes 4.6, 8.1 and 15.6 ms.">
  {''.join(parts)}
</svg>"""


if __name__ == "__main__":
    for th in THEMES:
        write(f"logo-{th}.svg", logo(th))
        write(f"how-it-works-{th}.svg", diagram(th))
        write(f"speed-{th}.svg", chart(th))
    write("badge-license.svg", badge("license", "MIT", "#007ec6"))
    write("badge-rust.svg", badge("rust", "2021 edition", "#b7410e"))
    cargo = (OUT.parent.parent / "Cargo.toml").read_text()
    version = re.search(r'^version = "([^"]+)"', cargo, re.M).group(1)
    write("badge-version.svg", badge("version", version, "#4c1"))
    write("badge-agents.svg", badge("agents", "6 coding tools", "#6a4ce2"))
