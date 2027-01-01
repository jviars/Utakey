#!/usr/bin/env python3
"""Collects the licences of the Rust libraries that are built into the app and
into the programs of its extensions, as their authors ask of whoever passes
them on.

    python3 tools/make_notices.py

Run it again when a library is added, updated or removed. It reads what Cargo
has already downloaded, for every system the app is made for, and writes
assets/licenses/Rust-libraries.txt.
"""
import html
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "assets/licenses/Rust-libraries.txt"
BUILT = [ROOT / "Cargo.toml", *sorted(ROOT.glob("programs/*/Cargo.toml"))]
SYSTEMS = ["aarch64-apple-darwin", "x86_64-pc-windows-gnu", "x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"]
NAMED = re.compile(r"^(licen[cs]e|copying|copyright|notice|unlicense)", re.I)
# where a library may be had under one of several licences, this is the order we
# choose in
CHOICE = ["MIT", "ISC", "Zlib", "BSD", "0BSD", "Unicode", "Apache", "MPL"]
# these are under the MIT License but come without its text: whose they are, as
# the places they are written in say
OWNERS = {
    "block2": "Copyright 2026 Mads Marquart",
    "dasp_sample": "Copyright (c) 2016 RustAudio Developers",
    "dispatch2": "Copyright 2026 Mads Marquart",
    "malloc_buf": "Copyright (c) 2020 Steven Sheldon",
    "objc2": "Copyright 2026 Mads Marquart",
    "quad-rand": "Copyright (c) not-fl3",
    "rten": "Copyright (c) 2026 RTen project contributors.",
    "rustysynth": "Copyright (C) 2021 Nobuaki Tanaka\nCopyright (C) 2022 Nobuaki Tanaka",
    "winapi": "Copyright (c) 2015-2018 The winapi-rs Developers",
}
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""
# Rust's own library is in everything written in Rust, and has these in it
RUST = "addr2line adler2 adler cfg-if compiler_builtins gimli hashbrown libc memchr miniz_oxide object rustc-demangle windows-targets".split()


def inside(manifest):
    """every library that ends up in what is built from this manifest"""
    found = {}
    for system in SYSTEMS:
        told = subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", system, "--manifest-path", manifest],
            cwd=manifest.parent, check=True, capture_output=True, text=True,
        ).stdout
        told = json.loads(told)
        packages = {p["id"]: p for p in told["packages"]}
        needs = {n["id"]: n["deps"] for n in told["resolve"]["nodes"]}
        ahead, seen = [told["resolve"]["root"]], set()
        while ahead:
            this = ahead.pop()
            package = packages[this]
            # what only runs while the app is being built isn't in it
            if this in seen or any("proc-macro" in t["kind"] for t in package["targets"]):
                continue
            seen.add(this)
            vendored = pathlib.Path(package["manifest_path"]).is_relative_to(ROOT / "vendor")
            if package["source"] or vendored:
                found[package["name"], package["version"]] = package
            ahead += [d["pkg"] for d in needs[this] if any(k["kind"] is None for k in d["dep_kinds"])]
    return found


def texts(package):
    """the licence it is used under here, in its authors' own words"""
    folder = pathlib.Path(package["manifest_path"]).parent
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and NAMED.match(f.name) and f.suffix != ".rs"]
    files += [f for sub in sorted(folder.glob("LICENSE*")) if sub.is_dir() for f in sorted(sub.iterdir())]
    notices = [f for f in files if re.match(r"notice|copyright", f.name, re.I)]
    licences = [f for f in files if f not in notices]
    if " OR " in (package["license"] or "").replace("/", " OR ") and len(licences) > 1:
        for name in CHOICE:
            chosen = [f for f in licences if name.lower() in f.name.lower()]
            if chosen:
                licences = chosen[:1]
                break
    return [clean(f.read_text("utf-8", "replace")) for f in licences + notices]


def rusts_own():
    """what the Rust on this computer says about its own library"""
    home = subprocess.run(["rustc", "--print", "sysroot"], cwd=ROOT, check=True, capture_output=True, text=True).stdout.strip()
    page = pathlib.Path(home, "share/doc/rust/COPYRIGHT-library.html").read_text("utf-8")
    for part in re.split(r"<h3>", page)[1:]:
        title = re.sub(r"<[^>]+>|[^\w.+-]", "", part[: part.index("</h3>")])
        name, version = re.fullmatch(r"(.+?)-(\d+\..*)", title).groups()
        if name in RUST:
            files = re.findall(r"<summary><code>([^<]*)</code></summary>\s*<pre>(.*?)</pre>", part, re.S)
            chosen = [text for file, text in files if "mit" in file.lower()] or [text for _, text in files]
            yield f"{name} {version}", [clean(html.unescape(text)) for text in chosen]


def clean(text):
    return "\n".join(line.rstrip() for line in text.replace("\r\n", "\n").strip("\n\ufeff ").split("\n"))


def main():
    libraries = {}
    for manifest in BUILT:
        libraries.update(inside(manifest))
    same = {f"Copyright (c) The Rust Project Developers\n\n{MIT}": ["the Rust standard library"]}
    for (name, version), package in sorted(libraries.items()):
        told = texts(package)
        if not told:
            owner = OWNERS.get(name) or OWNERS.get(name.split("-")[0])
            if not owner or "MIT" not in package["license"]:
                sys.exit(f"{name} {version} ({package['license']}) comes without its licence. Find out whose it is, and add it to OWNERS.")
            told = [f"{owner}\n\n{MIT}"]
        for text in told:
            same.setdefault(text, []).append(f"{name} {version}")
    for name, told in rusts_own():
        for text in told:
            whose = same.setdefault(text, [])
            whose += [name] if name not in whose else []
    out = [
        "The Rust libraries in Utakey, and their licences",
        "================================================",
        "",
        "Written by tools/make_notices.py. The app, and the program of MP3 to MIDI, are",
        "built with these. Not every one is in the app for every system.",
        "",
    ]
    for (name, version), package in sorted(libraries.items()):
        out.append(f"{name} {version}, {package['license']}")
        out.append(f"    {package['repository'] or 'https://crates.io/crates/' + name}")
    for text, whose in same.items():
        out += ["", "-" * 80, *wrap(whose), "-" * 80, "", text]
    OUT.write_text("\n".join(out) + "\n", "utf-8")
    print(f"{len(libraries)} libraries, {len(same)} texts, {OUT.stat().st_size // 1024} KB")


def wrap(names):
    lines = [""]
    for name in names:
        if len(lines[-1]) + len(name) > 77:
            lines.append("")
        lines[-1] += name + ", "
    return [line.rstrip(" ") for line in lines[:-1]] + [lines[-1].rstrip(", ")]


main()
