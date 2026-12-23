#!/usr/bin/env bash
# Génère les interfaces, puis rejoue les tests Swift ou Kotlin contre la bibliothèque.
#
#   mobile/tests/foreign.sh swift    macOS, avec Xcode
#   mobile/tests/foreign.sh kotlin   JVM, avec kotlinc et java dans le PATH, ou KOTLINC et
#                                    JAVA. Télécharge JNA et les coroutines, sommes vérifiées.
#
# Tout est écrit dans target/, rien n'est installé.
set -euo pipefail
cd "$(dirname "$0")/../.."

language=${1:-}
case $language in
    swift | kotlin) ;;
    *) echo "usage : $0 swift|kotlin" >&2; exit 2 ;;
esac

target=${CARGO_TARGET_DIR:-target}
# Un dossier par langage : les deux peuvent tourner en même temps.
out=$target/liaison-$language
rm -rf "$out"
mkdir -p "$out"

cargo build -p memora-mobile --features bindgen,provoked-panic --locked
case $(uname) in
    Darwin) library=$target/debug/libmemora_mobile.dylib ;;
    *) library=$target/debug/libmemora_mobile.so ;;
esac
"$target/debug/memora-bindgen" "$library" "$out"

data=$(mktemp -d)
trap 'rm -rf "$data"' EXIT
vectors=tests/vecteurs/j3-j100.tsv

# Exécute les tests, et refuse que le texte d'une panique arrive sur une sortie.
check() {
    local status=0
    "$@" "$vectors" "$data" >"$data/output" 2>&1 || status=$?
    cat "$data/output"
    if grep --quiet ZZFICTIF "$data/output"; then
        echo "le message d'une panique a été écrit" >&2
        exit 1
    fi
    return "$status"
}

if [ "$language" = swift ]; then
    generated=$out/swift
    # Un module à part, lié à la bibliothèque statique : comme dans une application.
    swiftc -swift-version 6 -parse-as-library -emit-library -static -emit-module \
        -module-name MemoraCore -emit-module-path "$out/MemoraCore.swiftmodule" \
        -Xcc -fmodule-map-file="$generated/MemoraCoreFFI.modulemap" \
        -o "$out/libMemoraCore.a" "$generated"/*.swift
    swiftc -swift-version 6 -I "$out" \
        -Xcc -fmodule-map-file="$generated/MemoraCoreFFI.modulemap" \
        -o "$out/tests" mobile/tests/main.swift \
        "$out/libMemoraCore.a" "$target/debug/libmemora_mobile.a"
    swiftc -swift-version 6 -typecheck -parse-as-library -I "$out" \
        -Xcc -fmodule-map-file="$generated/MemoraCoreFFI.modulemap" mobile/tests/screen.swift
    check "$out/tests"
    exit
fi

jars=$target/jars
mkdir -p "$jars"
# download <chemin Maven> <SHA-256>
download() {
    local file=$jars/${1##*/}
    if [ ! -f "$file" ]; then
        curl --fail --silent --show-error --location \
            --retry 3 --retry-all-errors --connect-timeout 20 \
            --output "$file.part" "https://repo1.maven.org/maven2/$1"
        mv "$file.part" "$file"
    fi
    # Vérifié à chaque fois, un fichier déjà présent compris.
    echo "$2  $file" | shasum -a 256 -c - >/dev/null || {
        rm -f "$file"
        echo "somme inattendue : ${1##*/}" >&2
        exit 1
    }
}
download net/java/dev/jna/jna/5.19.1/jna-5.19.1.jar \
    4fb141dd8ef6b0585ffceea4bc49602fbc6312fa977e2c488794ea3e6aafecae
download org/jetbrains/kotlinx/kotlinx-coroutines-core-jvm/1.11.0/kotlinx-coroutines-core-jvm-1.11.0.jar \
    d1d75aa01dffbb4d1c520e67e4c4e7f5f6174718e7cb4632412503f2f0e604fa
classpath=$jars/jna-5.19.1.jar:$jars/kotlinx-coroutines-core-jvm-1.11.0.jar

"${KOTLINC:-kotlinc}" -nowarn -classpath "$classpath" -include-runtime -d "$out/tests.jar" \
    "$out"/kotlin/memora/core/*.kt mobile/tests/main.kt
check "${JAVA:-java}" -Djna.library.path="$target/debug" \
    -classpath "$out/tests.jar:$classpath" MainKt
