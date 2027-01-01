# Fuentes de los manuales

Los dos `.docx` de `docs/` no se editan a mano: se generan con estos
ficheros Python, que usan solo la librería estándar (sin dependencias).

| Fichero | Para qué sirve |
| --- | --- |
| `docx_kit.py` | Escritor mínimo de `.docx` (WordprocessingML): títulos, párrafos, viñetas, código y tablas. Las fechas del ZIP van fijas, así que regenerar sin cambiar el texto no ensucia git. |
| `gen_usuario.py` | Genera `docs/Manual de usuario completo.docx` (18 capítulos, para quien usa el programa). |
| `gen_tecnico.py` | Genera `docs/Manual tecnico y usuario.docx` (11 capítulos, solo la parte técnica). |
| `qa_manuales.py` | Control de calidad: XML válido, sin caracteres raros y sin afirmaciones sobre la interfaz que no estén en el código. |

## Regenerar

```bash
cd docs/fuentes
python3 gen_usuario.py
python3 gen_tecnico.py
python3 qa_manuales.py   # sale con código 0 si todo está bien
```

`qa_manuales.py` comprueba que las etiquetas entre «comillas angulares» de los
generadores aparecen en `src-tauri/ui/index.html` o en el Rust, y que los
símbolos entre `comillas` del manual técnico existen en `src-tauri/src`.
Cuando cambie la interfaz, actualiza los generadores y vuelve a ejecutar lo de
arriba; si una etiqueta nueva es legítima pero no estaba, se añade al texto del
manual (o a `TOLERA`, si es solo un ejemplo).

## Al escribir un capítulo

- Describir solo lo que hace la versión actual del programa: nada de funciones
  que ya no existen ni de capítulos de importación CSV de socios o partidas.
- Usar los nombres reales de campos y botones tal cual salen en la pantalla.
- Todo el texto, en español.
