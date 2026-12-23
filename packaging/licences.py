#!/usr/bin/env python3
"""Écrit le fichier des licences d'un paquet et vérifie qu'il est complet.

Usage : licences.py SORTIE CIBLE [CIBLE...]
Demande cargo-about : cargo install cargo-about --version 0.9.3 --locked --features cli
"""

import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
HERE = ROOT / "packaging" / "licences"
MANIFEST = str(ROOT / "desktop" / "Cargo.toml")
OURS = {"memora", "memora-desktop"}


def run(*command):
    return subprocess.run(
        command, cwd=ROOT, check=True, capture_output=True, encoding="utf-8"
    ).stdout


def linked(target):
    """Crates compilées dans l'exécutable de cette cible."""
    tree = run(
        "cargo", "tree", "--locked", "--manifest-path", MANIFEST, "--target", target,
        "--edges", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}",
    )
    found = set()
    for line in tree.splitlines():
        words = line.split()
        # « no-proc-macro » : les macros et leurs dépendances ne servent qu'à compiler.
        if not words or words[0] in OURS:
            continue
        found.add((words[0], words[1].removeprefix("v")))
    return found


def freetype(folder):
    """FreeType, que freetype-sys compile dans l'exécutable quand celui du système est
    trop ancien (Ubuntu 22.04). Retenu sous la licence FTL, et non sous la GPL."""
    parts = [
        "FreeType\n--------\n"
        "Portions of this software are copyright © The FreeType Project "
        "(www.freetype.org). All rights reserved.\n"
        "Utilisé sous la licence FreeType (FTL)."
    ]
    for name in ("LICENSE.TXT", "docs/FTL.TXT", "src/bdf/README", "src/pcf/README"):
        text = (folder / "freetype2" / name).read_text(encoding="utf-8", errors="replace")
        parts.append(f"--- {name}\n{text}")
    # Le module gzip porte la licence zlib, en tête de son en-tête.
    header = (folder / "freetype2/src/gzip/zlib.h").read_text(encoding="utf-8")
    parts.append("--- src/gzip/zlib.h\n" + header[: header.index("*/") + 2])
    return "\n".join(parts)


def main():
    output, targets = pathlib.Path(sys.argv[1]), sys.argv[2:]
    about = ["cargo", "about", "generate", "--locked", "--fail",
             "--config", str(HERE / "about.toml"), "--manifest-path", MANIFEST]
    for target in targets:
        about += ["--target", target]
    listing = run(*about, str(HERE / "about.hbs"))

    described = json.loads(run(*about, "--format", "json"))
    listed = {
        (entry["package"]["name"], entry["package"]["version"])
        for entry in described["crates"]
    }
    needed = set().union(*(linked(target) for target in targets))
    missing = sorted(needed - listed)
    if not needed or missing:
        sys.exit(f"Licences incomplètes, {len(missing)} composant(s) sans notice : {missing}")

    metadata = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))
    sources, notices, bundled = [], [], []
    for package in sorted(metadata["packages"], key=lambda p: (p["name"], p["version"])):
        if (package["name"], package["version"]) not in needed:
            continue
        name, version = package["name"], package["version"]
        if "MPL" in (package["license"] or ""):
            sources.append(
                f"{name} {version} — Download : "
                f"https://crates.io/api/v1/crates/{name}/{version}/download"
            )
        # La licence Apache demande de reproduire les fichiers NOTICE.
        folder = pathlib.Path(package["manifest_path"]).parent
        if name == "freetype-sys":
            bundled.append(freetype(folder))
        for notice in sorted(folder.glob("NOTICE*")):
            text = notice.read_text(encoding="utf-8", errors="replace")
            notices.append(f"--- {name} {version} : {notice.name}\n{text}")

    field = (ROOT / "desktop" / "licenses" / "GPUI-APACHE-2.0").read_text(encoding="utf-8")
    parts = [(HERE / "avis.txt").read_text(encoding="utf-8")]
    if sources:
        parts.append("Sources des composants MPL-2.0\n" + "\n".join(sources) + "\n")
    parts.append(listing)
    parts.extend(bundled)
    if notices:
        parts.append("\nAvis (NOTICE)\n-------------\n" + "\n".join(notices))
    parts.append("\nChamp de texte, adapté d'un exemple de GPUI\n"
                 "-------------------------------------------\n" + field)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text("\n".join(parts), encoding="utf-8", newline="\n")
    print(f"{output} : {len(needed)} composants, dont {len(sources)} sous MPL-2.0")


if __name__ == "__main__":
    main()
