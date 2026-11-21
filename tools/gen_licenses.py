#!/usr/bin/env python3
"""Genera la información de licencias de terceros a partir de lo que realmente lleva el programa.

    python3 tools/gen_licenses.py

Produce:
  - THIRD-PARTY-LICENSES.txt            textos completos de cada licencia (se incluye en la descarga)
  - docs/ayuda/08-creditos-y-licencias.md  créditos y resumen por licencia (se muestra en Ayuda)

Requiere haber ejecutado antes `cargo fetch` (las fuentes de las dependencias en ~/.cargo).
"""
import collections, glob, os, re, subprocess

TARGET = "x86_64-pc-windows-msvc"
OWN = {"pulso", "pulso-core"}
LIC_FILE = re.compile(r"^(licen[cs]e|copying|notice|unlicense)([-_.].*)?$", re.I)

tree = subprocess.run(
    ["cargo", "tree", "-p", "pulso", "-e", "normal", "--target", TARGET, "--prefix", "none", "--offline",
     "-f", "{p}|{l}|{r}"],
    capture_output=True, text=True, check=True).stdout

crates = {}
for line in tree.splitlines():
    line = re.sub(r"\s*\(\*\)\s*$", "", line.strip())
    if not line:
        continue
    p, lic, repo = (line.split("|") + ["", ""])[:3]
    toks = p.split()
    name, ver = toks[0], toks[1].lstrip("v")
    if name in OWN:
        continue
    crates[(name, ver)] = (lic.strip() or "(sin indicar)", repo.strip())

registry = glob.glob(os.path.expanduser("~/.cargo/registry/src/*"))

def texts_for(name, ver):
    found, seen = [], set()
    for reg in registry:
        d = os.path.join(reg, f"{name}-{ver}")
        if not os.path.isdir(d):
            continue
        for f in sorted(os.listdir(d)):
            if LIC_FILE.match(f) and os.path.isfile(os.path.join(d, f)):
                t = open(os.path.join(d, f), encoding="utf-8", errors="replace").read().strip()
                if t and t not in seen:
                    seen.add(t)
                    found.append((f, t))
    return found

# ---------- THIRD-PARTY-LICENSES.txt ----------
missing = []
with open("THIRD-PARTY-LICENSES.txt", "w", encoding="utf-8") as out:
    out.write("Licencias de los componentes de terceros que incluye Pulso\n")
    out.write("=" * 60 + "\n\n")
    out.write("Pulso se publica bajo GNU GPL v3 o posterior (ver el archivo LICENSE).\n")
    out.write(f"Este archivo reúne las licencias de {len(crates)} componentes de terceros.\n")
    out.write("Se genera automáticamente con tools/gen_licenses.py.\n\n")
    for (name, ver), (lic, repo) in sorted(crates.items()):
        out.write("\n" + "-" * 78 + "\n")
        out.write(f"{name} {ver}\nLicencia: {lic}\n")
        if repo:
            out.write(f"Origen: {repo}\n")
        out.write("-" * 78 + "\n")
        texts = texts_for(name, ver)
        if not texts:
            missing.append(name)
            out.write("(el paquete no incluye un archivo de licencia; rige la licencia indicada arriba)\n")
        for fname, t in texts:
            out.write(f"\n[{fname}]\n{t}\n")

# Textos estándar de MIT y Apache-2.0 (los componentes sin archivo propio remiten a ellos)
def first_file(candidates):
    for (name, ver) in sorted(crates):
        for reg in registry:
            for c in candidates:
                f = os.path.join(reg, f"{name}-{ver}", c)
                if os.path.isfile(f):
                    return open(f, encoding="utf-8", errors="replace").read().strip()
    return None

with open("THIRD-PARTY-LICENSES.txt", "a", encoding="utf-8") as out:
    out.write("\n\n" + "=" * 78 + "\nTextos de licencia estándar\n" + "=" * 78 + "\n")
    out.write("Los componentes que no traen un archivo de licencia propio se publican bajo la licencia\n")
    out.write("que se indica en su entrada (MIT, Apache-2.0, etc.); consulta su origen para ver quién\n")
    out.write("tiene los derechos de autor. Los textos estándar son estos:\n")
    for title, names in (("Apache License 2.0", ["LICENSE-APACHE", "LICENSE-APACHE.txt"]),
                         ("MIT License", ["LICENSE-MIT", "LICENSE-MIT.txt"])):
        t = first_file(names)
        if t:
            out.write(f"\n--- {title} ---\n{t}\n")

# ---------- ayuda: créditos ----------
by_license = collections.defaultdict(list)
for (name, ver), (lic, _) in crates.items():
    by_license[lic].append(f"{name} {ver}")

head = """# Créditos y licencias

Pulso es software libre, publicado bajo la **GNU General Public License v3 o posterior** (GPL-3.0-or-later). Puedes usarlo, estudiarlo, modificarlo y compartirlo según esa licencia. Se distribuye **sin garantía**. El texto completo está en el archivo LICENSE.

## Servicios y datos

- **LRCLIB** (lrclib.net): letras, incluidas las sincronizadas. Servicio abierto.
- **AcoustID** (acoustid.org): identificación de canciones por huella de sonido. Servicio gratuito para uso no comercial; su base de datos se alimenta de las aportaciones de la comunidad.
- **MusicBrainz** (musicbrainz.org): datos de música y búsqueda por nombre. Sus datos principales son de dominio público (CC0).
- **Chromaprint**: algoritmo de huella de sonido de Lukáš Lalinský. Pulso usa su adaptación a Rust, *rusty-chromaprint*.

Pulso se presenta ante estos servicios con su nombre, su versión y la dirección de su proyecto, como piden sus condiciones de uso.

## Componentes principales

- **Slint**: la interfaz gráfica (GPL-3.0).
- **Symphonia**: decodificación de MP3, FLAC, OGG, AAC, ALAC y WAV (MPL-2.0).
- **rodio y cpal**: salida de audio.
- **lofty**: lectura y escritura de etiquetas.
- **SQLite** (a través de rusqlite): la biblioteca; SQLite es de dominio público.
- **ureq y rustls**: conexiones seguras a internet.
- **winit, femtovg y rfd**: ventana, dibujo y selector de carpetas.

## Todos los componentes, por licencia

Los textos completos de las licencias están en el archivo THIRD-PARTY-LICENSES.txt, junto al programa y en el repositorio.

"""
with open("docs/ayuda/08-creditos-y-licencias.md", "w", encoding="utf-8") as md:
    md.write(head)
    for lic, names in sorted(by_license.items(), key=lambda kv: (-len(kv[1]), kv[0])):
        md.write(f"- {lic} ({len(names)}): " + ", ".join(sorted(names)) + "\n")

print(f"{len(crates)} componentes; sin archivo de licencia: {len(missing)} {missing[:8]}")
for lic, names in sorted(by_license.items(), key=lambda kv: -len(kv[1]))[:8]:
    print(f"  {len(names):4d}  {lic}")
