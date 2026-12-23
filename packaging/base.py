#!/usr/bin/env python3
"""Essai d'une mise à niveau sur le dossier de données réel, dans une machine jetable.

creer            pose une base du schéma 9 avec un cours et une révision faite
intacte          vérifie qu'un installateur ne l'a ni touchée ni effacée
demarrer EXE     lance l'application, attend la migration, vérifie les données
migree           vérifie, après désinstallation, que les données sont toujours là
"""

import os
import pathlib
import re
import sqlite3
import subprocess
import sys
import time

STORAGE = pathlib.Path(__file__).resolve().parent.parent / "src/storage"
# L'ordre est celui du code, pas celui des noms : la 0021 est jouée après la 0023.
MIGRATIONS = [
    STORAGE / name
    for name in re.findall(
        r'include_str!\("(migrations/[^"]+\.sql)"\)',
        (STORAGE / "migrations.rs").read_text(encoding="utf-8"),
    )
]
OLD = 9

DATA = """
INSERT INTO profiles(id, name) VALUES ('p', 'Profil d''essai');
INSERT INTO active_profile(singleton, profile_id) VALUES (1, 'p');
INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
    VALUES ('s', 'p', 'Matière d''essai', '#4338CA', 'generic', 100);
INSERT INTO chapters(id, profile_id, subject_id, title)
    VALUES ('ch', 'p', 's', 'Chapitre d''essai');
INSERT INTO courses(id, profile_id, chapter_id, title, day)
    VALUES ('co', 'p', 'ch', 'Cours d''essai', '2026-09-01');
INSERT INTO cycles(id, profile_id, course_id, start_day, version, step, due_day)
    VALUES ('cy', 'p', 'co', '2026-09-01', 2, 3, '2026-09-04');
INSERT INTO cycle_results(id, profile_id, cycle_id, cycle_version, day, rule_version,
        step, threshold, score)
    VALUES ('r', 'p', 'cy', 1, '2026-09-01', 1, 0, 70, 85);
"""

# Ce que l'élève doit retrouver, quel que soit le schéma.
KEPT = {
    "SELECT id, name FROM profiles": [("p", "Profil d'essai")],
    "SELECT title, day FROM courses": [("Cours d'essai", "2026-09-01")],
    "SELECT step, due_day FROM cycles WHERE id = 'cy'": [(3, "2026-09-04")],
    "SELECT day, score FROM cycle_results": [("2026-09-01", 85)],
}


def folder():
    """Le dossier habituel, comme desktop/src/paths.rs, sans MEMORA_DATA_DIR."""
    if sys.platform == "darwin":
        return pathlib.Path.home() / "Library/Application Support/Memora"
    if sys.platform == "win32":
        return pathlib.Path(os.environ["LOCALAPPDATA"]) / "Memora"
    return pathlib.Path.home() / ".local/share/memora"


def base():
    return folder() / "memora.sqlite3"


def schema():
    with sqlite3.connect(base()) as db:
        return db.execute("PRAGMA user_version").fetchone()[0]


def check(expected):
    if not base().is_file():
        sys.exit("La base a disparu.")
    db = sqlite3.connect(base())
    for query, rows in KEPT.items():
        found = db.execute(query).fetchall()
        if found != rows:
            sys.exit(f"Données changées : {query} rend {found}")
    version = db.execute("PRAGMA user_version").fetchone()[0]
    broken = db.execute("PRAGMA integrity_check").fetchone()[0]
    db.close()
    if version != expected or broken != "ok":
        sys.exit(f"Schéma {version} (attendu {expected}), intégrité : {broken}")
    print(f"Données intactes, schéma {version}.")


def create():
    if base().exists():
        sys.exit("Une base existe déjà : cet essai ne vise qu'une machine jetable.")
    folder().mkdir(parents=True, mode=0o700, exist_ok=True)
    db = sqlite3.connect(base())
    for migration in MIGRATIONS[:OLD]:
        db.executescript(migration.read_text(encoding="utf-8"))
    db.executescript(DATA)
    db.execute(f"PRAGMA user_version = {OLD}")
    db.commit()
    db.close()
    check(OLD)


def start(executable):
    environment = {k: v for k, v in os.environ.items() if k != "MEMORA_DATA_DIR"}
    process = subprocess.Popen([executable], env=environment)
    try:
        deadline = time.monotonic() + 90
        while schema() != len(MIGRATIONS):
            if process.poll() is not None:
                sys.exit(f"L'application s'est arrêtée (code {process.returncode}).")
            if time.monotonic() > deadline:
                sys.exit("La base n'a pas été migrée en 90 secondes.")
            time.sleep(1)
        # Une fenêtre qui échoue ferme l'application juste après.
        time.sleep(10)
        if process.poll() is not None:
            sys.exit(f"L'application s'est arrêtée (code {process.returncode}).")
    finally:
        process.kill()
        process.wait()
    check(len(MIGRATIONS))


if __name__ == "__main__":
    command = sys.argv[1]
    if command == "creer":
        create()
    elif command == "intacte":
        check(OLD)
    elif command == "migree":
        check(len(MIGRATIONS))
    elif command == "demarrer":
        start(sys.argv[2])
    else:
        sys.exit(__doc__)
