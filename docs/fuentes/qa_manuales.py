#!/usr/bin/env python3
"""Control de calidad de los manuales de docs/.

Comprueba tres cosas sobre cada .docx generado:
  1. Que el paquete OOXML es válido (todas las partes .xml/.rels parsean).
  2. Que no hay caracteres raros ni restos de markdown («**»).
  3. Que lo que se afirma sobre la interfaz existe de verdad: las etiquetas
     entre «comillas angulares» se buscan en ui/index.html y en el código Rust,
     y los símbolos entre `comillas` del manual técnico en src/.

Se ejecuta desde cualquier sitio: las rutas se derivan de la ubicación del
propio fichero. Salida = 0 si todo va bien, 1 si algo falla.
"""

import re
import sys
import zipfile
from pathlib import Path
from xml.etree import ElementTree as ET

AQUI = Path(__file__).resolve().parent
RAIZ = AQUI.parent.parent
DOC_USUARIO = RAIZ / "docs" / "Manual de usuario completo.docx"
DOC_TECNICO = RAIZ / "docs" / "Manual tecnico y usuario.docx"

UI = (RAIZ / "src-tauri" / "ui" / "index.html").read_text(encoding="utf-8")
SRC = "".join(
    (RAIZ / "src-tauri" / "src" / f).read_text(encoding="utf-8")
    for f in ("main.rs", "lib.rs", "database.rs", "models.rs", "rutas.rs")
)
CONFIG = (
    (RAIZ / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8")
    + (RAIZ / "src-tauri" / "capabilities" / "default.json").read_text(encoding="utf-8")
    + (RAIZ / "src-tauri" / "Cargo.toml").read_text(encoding="utf-8")
)

# Textos de ejemplo o de formato que no están literalmente en el código.
TOLERA = {
    "AAAA-MM-DD",
    "AAAA",
    "DD/MM/AAAA",
    "AAMMDD",
    "REC-AAAA-0001",
    "Hasta AAAA",
    "1 a 12",
    "0.6.9",
    "asociacion-20270101-120000.db",
    "Gestor de Asociación",
    "Gestión de Asociación",
    # Ejemplos de cómo rellenar un campo, no textos de la pantalla.
    "Aprobado en asamblea general",
    "Asociación Cultural del Barrio",
    "Garcia",
    "García",
    # Nombres de los propios manuales.
    "Manual de usuario completo.docx",
    "Manual tecnico y usuario.docx",
}

# Símbolos del manual técnico que se citan a propósito sin existir ya en el código
# (dependencias heredadas, código eliminado o cosas que se mencionan por su ausencia).
SIMBOLOS_PERMITIDOS = {
    "LICENSE",
    "LICENSE.md",
    "README.md",
    "SUBVENCIONES_BRIDGE_JS",
    "node_modules",
    "anyhow",
    "thiserror",
    "axum",
    "clap",
    "user_version",
    "std::process::Command",
    "python-docx",
}

W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"


def partes_del_paquete(ruta):
    with zipfile.ZipFile(ruta) as z:
        for nombre in z.namelist():
            if nombre.endswith((".xml", ".rels")):
                ET.fromstring(z.read(nombre))
        return z.namelist()


def parrafos(ruta):
    with zipfile.ZipFile(ruta) as z:
        raiz = ET.fromstring(z.read("word/document.xml"))
    salida = []
    for p in raiz.iter(f"{{{W}}}p"):
        texto = "".join(t.text or "" for t in p.iter(f"{{{W}}}t"))
        if texto.strip():
            salida.append(texto)
    return salida


def citas_de(generador, patron):
    """Textos marcados en el generador: «...» o **...**, sin el marcador."""
    fuente = Path(generador).read_text(encoding="utf-8")
    encontrados = set()
    for cadena in re.findall(r'"((?:[^"\\]|\\.)*)"', fuente):
        for cita in re.findall(patron, cadena):
            valor = cita.strip()
            if len(valor) > 2:
                encontrados.add(valor)
    return encontrados


def sin_formato(valor):
    return valor.replace("**", "").strip(" .,:;·-")


def falta_en_corpus(valor, corpus):
    limpio = sin_formato(valor)
    if limpio in TOLERA or len(limpio) < 3:
        return False
    if limpio in corpus or valor in corpus:
        return False
    # Plantillas tipo «Importados: …, omitidos: …»: cada trozo entre puntos suspensivos
    # tiene que aparecer en el código.
    if "…" in limpio:
        trozos = [t.strip(" ,;") for t in limpio.split("…")]
        trozos = [t for t in trozos if len(t) >= 3]
        if trozos and all(t.lower() in corpus.lower() for t in trozos):
            return False
    return limpio.lower() not in corpus.lower()


def revisar(nombre, doc, generador, corpus):
    print(f"\n=== {nombre} ===")
    total = len(partes_del_paquete(doc))
    print(f"partes del paquete: {total} | XML válido")

    texto = "\n".join(parrafos(doc))
    raros = set(re.findall(r"[\ufffd\u00c2\u00ef\u00e2\u25a1]", texto))
    print(f"parrafos: {len(texto.splitlines())}")
    print(f"caracteres raros: {sorted(raros) or 'ninguno'}")
    print(f"'**' literales: {texto.count('**')}")

    angulares = citas_de(generador, r"«([^»]+)»")
    fallan = sorted(c for c in angulares if falta_en_corpus(c, corpus))
    print(f"etiquetas «…» sin reflejo en el código: {len(fallan)}")
    for c in fallan:
        print("  -", c)
    return raros, fallan


def revisar_simbolos_tecnico():
    fuente = (AQUI / "gen_tecnico.py").read_text(encoding="utf-8")
    corpus = SRC + CONFIG + UI
    fallan = []
    for simbolo in sorted(set(re.findall(r"`([A-Za-z_][A-Za-z0-9_:*.]{2,})`", fuente))):
        if simbolo in SIMBOLOS_PERMITIDOS:
            continue
        semilla = simbolo.split("::")[-1].split(".")[0].split("(")[0]
        if semilla in corpus:
            continue
        fallan.append(simbolo)
    print(f"\n=== manual tecnico: simbolos `…` sin reflejo: {len(fallan)} ===")
    for s in fallan:
        print("  -", s)
    return fallan


if __name__ == "__main__":
    problemas = []
    for nombre, doc, gen, corpus in (
        ("Manual de usuario", DOC_USUARIO, AQUI / "gen_usuario.py", UI + SRC + CONFIG),
        ("Manual tecnico", DOC_TECNICO, AQUI / "gen_tecnico.py", SRC + CONFIG + UI),
    ):
        raros, etiquetas = revisar(nombre, doc, gen, corpus)
        if raros or etiquetas:
            problemas.append(nombre)
    if revisar_simbolos_tecnico():
        problemas.append("símbolos del manual técnico")
    print("\nresultado:", "repasar lo listado" if problemas else "todo correcto")
    sys.exit(1 if problemas else 0)
