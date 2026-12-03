"""產生 THIRD-PARTY-NOTICES.txt：列出所有相依套件的版本與授權，並附上 unRAR 授權全文。

用法（在專案根目錄）：python tools/gen_notices.py
"""
import glob
import json
import os
import subprocess

meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"]))
members = set(meta["workspace_members"])
pkgs = {p["id"]: p for p in meta["packages"]}

# 只列出實際被使用的套件（不含建置與開發用相依）
used = set()
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
stack = list(members)
while stack:
    nid = stack.pop()
    for d in nodes[nid]["deps"]:
        if any(k["kind"] in (None, "normal") for k in d["dep_kinds"]) and d["pkg"] not in used:
            used.add(d["pkg"])
            stack.append(d["pkg"])

rows = sorted({(pkgs[i]["name"], pkgs[i]["version"], pkgs[i]["license"] or "見原始碼",
                pkgs[i].get("repository") or "") for i in used if i not in members})

unrar = ""
for f in glob.glob(os.path.expanduser("~/.cargo/registry/src/*/unrar_sys-*/vendor/unrar/license.txt")):
    unrar = open(f, encoding="latin-1").read().strip()
    break

out = []
out.append("AwayZip — Third-Party Notices / 第三方元件聲明")
out.append("=" * 60)
out.append("")
out.append("AwayZip 使用下列開放原始碼元件。各元件的著作權屬於其原作者，並依各自的授權條款散布。")
out.append("AwayZip uses the following open-source components. Each component is copyright of its")
out.append("respective authors and is distributed under its own license.")
out.append("")
out.append("RAR and WinRAR are trademarks of Alexander Roshal. 7-Zip is a trademark of Igor Pavlov.")
out.append("AwayZip is not affiliated with or endorsed by them.")
out.append("")
out.append("-" * 60)
out.append("Rust crates (name, version, license, repository)")
out.append("-" * 60)
w = max(len(f"{n} {v}") for n, v, _, _ in rows) + 2
for n, v, lic, repo in rows:
    out.append(f"{(n + ' ' + v).ljust(w)}{lic}    {repo}")
out.append("")
out.append("-" * 60)
out.append("Bundled C/C++ libraries")
out.append("-" * 60)
out.append("unRAR source code      unRAR License (see below)        https://www.rarlab.com/")
out.append("Zstandard (zstd)       BSD-3-Clause                     https://github.com/facebook/zstd")
out.append("XZ Utils (liblzma)     0BSD                             https://tukaani.org/xz/")
out.append("LZMA SDK               Public Domain                    https://www.7-zip.org/sdk.html")
out.append("")
out.append("-" * 60)
out.append("unRAR License (full text)")
out.append("-" * 60)
out.append(unrar)
out.append("")
open("THIRD-PARTY-NOTICES.txt", "w", encoding="utf-8", newline="\r\n").write("\n".join(out))
print(f"{len(rows)} crates")
