# -*- coding: utf-8 -*-
"""Genera «Manual tecnico y usuario.docx» (parte técnica) para la versión 0.6.9."""

import sys
from pathlib import Path

AQUI = Path(__file__).resolve().parent
RAIZ = AQUI.parent.parent
sys.path.insert(0, str(AQUI))
from docx_kit import documento  # noqa: E402

B = []


def title(t):
    B.append(("title", t))


def sub(t):
    B.append(("sub", t))


def h1(t):
    B.append(("h1", t))


def h2(t):
    B.append(("h2", t))


def h3(t):
    B.append(("h3", t))


def p(t):
    B.append(("p", t))


def b(t):
    B.append(("b", t))


def co(t):
    B.append(("code", t))


def tabla(filas, anchos=None):
    from docx_kit import tabla as _tabla

    B.append(("table", _tabla(filas, anchos)))
    B.append(("p", ""))  # Word exige un párrafo detrás de cada tabla


title("Manual técnico — Gestor de Asociación")
sub("Versión 0.6.9 · arquitectura, base de datos, comandos y compilación")

p(
    "Este documento describe **cómo está hecho** el programa: los módulos Rust, el esquema "
    "SQLite, los comandos que expone a la interfaz, cómo se resuelve el directorio de datos, "
    "cómo se hacen las copias de seguridad y cómo se compila y publica. Está actualizado a la "
    "**versión 0.6.9**."
)
p(
    "Para el uso del programa (pantallas, pasos, dudas frecuentes) está el otro documento: "
    "**Manual de usuario completo**. Esta parte ya no repite las pantallas: en la 0.6.x la "
    "interfaz es una sola página (`src-tauri/ui/index.html`) y está descrita en el manual de "
    "usuario."
)
p("Convenciones del proyecto:")
b("Todo el código, los comentarios y los mensajes a la persona usuaria están **en español**.")
b("Una instalación = una asociación. No hay multi-tenant ni tablas de entidades.")
b(
    "Los mensajes de error viajan como `String` desde Rust hasta la cabecera de la interfaz; "
    "no hay códigos numéricos."
)

# ---------------------------------------------------------------------------
h1("1. Visión general")
p("Gestor de Asociación es una aplicación de escritorio hecha con **Tauri 2**:")
b(
    "**Núcleo en Rust**: acceso a SQLite, reglas de negocio y validaciones. Es la capa que "
    "garantiza la integridad de los datos."
)
b(
    "**Interfaz en HTML/CSS/JS plano**, servida desde `src-tauri/ui` (`frontendDist: ./ui`). "
    "No hay framework, ni paso de compilación de front, ni `node_modules`."
)
b(
    "**Comunicación** por `invoke` de Tauri (`window.__TAURI__` con `withGlobalTauri: true`). "
    "El front nunca toca la base de datos: solo llama a comandos."
)
p("Stack y dependencias principales del crate:")
tabla(
    [
        ["Pieza", "Uso"],
        ["tauri 2", "Ventana, comandos, plugins"],
        ["tauri-plugin-dialog", "Cuadros de selección de fichero (PDF, logo)"],
        [
            "tauri-plugin-opener",
            "Abrir documentos con la app del sistema (`opener:default`)",
        ],
        ["rusqlite (bundled)", "SQLite embebido, sin instalación externa"],
        ["serde / serde_json", "Modelos y paso de datos al front"],
        ["chrono", "Fechas, ejercicios y avisos de plazos"],
        ["zip", "Copias de seguridad `.zip` con documentos adjuntos"],
        ["base64", "Logo de la asociación e iconos como data URL"],
    ],
    [3000, 6360],
)
b(
    "No hay crate de CSV: la importación de extractos parsea el texto a mano "
    "(`parsear_linea_csv`, que respeta comillas y separador) y la Norma 43 se lee por posiciones "
    "fijas (`parsear_norma43`)."
)
b(
    "Los errores se devuelven como `String` escritos a mano en cada comando; no se usan `thiserror` "
    "ni `anyhow`, y los tipos propios de dominio viven en `models.rs`."
)
p("La interfaz se abre con una ventana única de 1240×820 y 13 vistas laterales.")

# ---------------------------------------------------------------------------
h1("2. Estructura del repositorio")
co(
    "GestionAsociaciones/\n"
    "├── src-tauri/\n"
    "│   ├── src/\n"
    "│   │   ├── main.rs          # arranque mínimo, llama a asociacion::run()\n"
    "│   │   ├── lib.rs           # 72 comandos Tauri, plugins, estado DbState\n"
    "│   │   ├── database.rs      # Database, SCHEMA, migraciones, reglas de negocio\n"
    "│   │   ├── models.rs        # structs serde (socios, cuotas, subvenciones…)\n"
    "│   │   └── rutas.rs         # directorio de datos y validación de rutas\n"
    "│   ├── ui/\n"
    "│   │   └── index.html       # TODA la interfaz (una sola página)\n"
    "│   ├── capabilities/default.json\n"
    "│   ├── Cargo.toml           # versión 0.6.9\n"
    "│   └── tauri.conf.json      # versión 0.6.9, identifier, CSP, bundle NSIS\n"
    "├── docs/                    # manuales (DOCX)\n"
    "├── legacy/                  # código abandonado, solo como referencia\n"
    "└── README.md"
)
b(
    "`legacy/` guarda una versión anterior (0.1.1): utilidad de línea de órdenes con `clap` y un "
    "servidor web con `axum`, más una copia de una interfaz antigua. **No forma parte de la "
    "aplicación, no se compila** y no debe usarse como referencia de comportamiento."
)
b(
    "El identificador de la aplicación es `es.asociacion.gestion`; de ahí sale la carpeta de "
    "datos de la aplicación (`%APPDATA%\\es.asociacion.gestion` en Windows)."
)

# ---------------------------------------------------------------------------
h1("3. Arranque y directorio de datos (0.6.9)")
p(
    "Este es el cambio estructural más importante de la 0.6.9. Antes la base de datos se creaba "
    "en el **directorio de trabajo del proceso**, que cambia según cómo se lance la app (doble "
    "clic sobre el `.exe` frente a un lanzador), y los datos aparecían en un sitio u otro. "
    "Además, si algo fallaba, la aplicación entraba en **pánico** y desaparecía sin decir nada."
)
h2("Orden de resolución en `rutas::resolver_directorio_datos`")
tabla(
    [
        ["Orden", "Condición", "Resultado"],
        [
            "1",
            "Variable `GESTION_ASOCIACIONES_DATOS` definida y no vacía",
            "Se usa esa ruta (se crea si falta). Si no se puede crear, se vuelve a la "
            "alternativa con un aviso.",
        ],
        [
            "2",
            "No hay `asociacion.db` junto al `.exe` pero sí en el directorio de trabajo",
            "Se siguen usando los datos heredados de versiones antiguas, con aviso visible.",
        ],
        [
            "3",
            "El directorio del `.exe` es escribible",
            "**Modo portable**: `asociacion.db` junto al ejecutable.",
        ],
        [
            "4",
            "El directorio del `.exe` no es escribible (p. ej. `Program Files`)",
            "Se usa el directorio de datos de la aplicación y **se copia** la base que hubiera "
            "junto al `.exe` (con `asociacion.db-wal` y `asociacion.db-shm`).",
        ],
    ],
    [900, 3700, 4760],
)
p("Detalles de implementación:")
b(
    "`directorio_es_escribible` no se fía de los permisos declarados: intenta escribir y borrar "
    "un fichero real (`.escritura_<pid>.tmp`) en la carpeta."
)
b(
    "Los directorios de documentos (`actas_asamblea`, `instancias_organismos`, `informes`, "
    "`recibos`, `memorias_subvenciones`, `tramites_municipales`, `backups`) se crean siempre "
    "debajo de esa base."
)
b(
    "`Database::base_dir()` es la raíz de datos y `backups_dir()` devuelve `<base>/backups`. La "
    "configuración de la asociación guarda rutas **relativas** a esa raíz, normalizadas con "
    "`normalizar_dir_config`."
)
h2("Modo degradado en lugar de pánico")
p(
    "`estado_inicial` monta `DbState { db, error_arranque, aviso_datos, directorio_datos }`. Si "
    "la base real no se puede abrir, se usa una base vacía en memoria y `error_arranque` guarda "
    "el motivo: la aplicación **sigue arrancando** y avisa."
)
b("`lock_db()` devuelve el error guardado, en español, en cada comando.")
b(
    "En stderr se escribe el detalle y, si se puede, un fichero `error_arranque.log` en el "
    "directorio de datos."
)
b(
    "El comando `diagnostico` devuelve `directorio_datos`, `ruta_base_datos`, `aviso_datos` y "
    "`error_arranque`; la interfaz los pinta en el banner `#avisoArranque` y en `#datosUbicacion` "
    "(«La base de datos está en: …»)."
)

# ---------------------------------------------------------------------------
h1("4. Capa de datos: SQLite")
p(
    "Un único fichero `asociacion.db`. `Database::new_in_dir(base_dir)` crea la carpeta si falta, "
    "abre la base, aplica `PRAGMA journal_mode = WAL` y `PRAGMA foreign_keys = ON` "
    "(`configurar_conexion`) y llama a `init_schema`, que monta el esquema y lanza las "
    "migraciones."
)
h2("Tablas (30)")
tabla(
    [
        ["Ámbito", "Tablas"],
        [
            "Socios",
            "`socios`, `familiares`, `socio_historial_estados`, `contadores_recibos`",
        ],
        ["Cuotas", "`cuotas`"],
        [
            "Contabilidad",
            "`partidas`, `cierres_ejercicio`, `proyectos`, `participantes_proyecto`",
        ],
        [
            "Bancos",
            "`movimientos_bancarios`, `alias_bancarios`, `reglas_conciliacion`",
        ],
        [
            "Subvenciones",
            "`subvenciones`, `subvencion_documentos`, `subvencion_imputaciones`, "
            "`subvencion_secciones`",
        ],
        [
            "Material",
            "`activos`, `prestamos` (préstamo de material a un socio o socia)",
        ],
        [
            "Actividades",
            "`actividades`, `monitores`, `actividad_monitores`",
        ],
        [
            "Documentos",
            "`instancias`, `instancia_eventos`, `instancia_etiquetas`, `etiquetas_instancia`, "
            "`actas`, `comunicados`, `informes_emitidos`, `tramites_municipales`",
        ],
        ["Configuración", "`configuracion_asociacion`"],
    ],
    [2100, 7260],
)
h2("Reglas de integridad")
b(
    "Índices únicos: `idx_cuotas_numero_recibo` (recibo único), `idx_cuotas_socio_periodo` "
    "(`socio_id, mes, año`) y `idx_mov_fingerprint` (huella del movimiento bancario). El índice de "
    "cuotas es el refuerzo de la 0.6.9: **hace imposible duplicar una cuota** a un socio en un "
    "mismo mes y año."
)
b(
    "La única restricción `CHECK` del esquema es `configuracion_asociacion (id = 1)`, que deja "
    "una sola fila de configuración. Todo lo demás (meses entre 1 y 12, importes, estados) se "
    "valida en el código y se devuelve como error en castellano."
)
b(
    "`año` se escribe con eñe en SQL, por lo que va **entre comillas dobles** en todas las "
    "consultas."
)
b(
    "No hay `CHECK` sobre `periodicidad_cuota`: exigiría reconstruir la tabla `socios` y, con "
    "`foreign_keys = ON`, es un cambio de riesgo. La validación está en el código."
)
b(
    "No hay contador de versión de esquema (`user_version`): las migraciones son **idempotentes** "
    "(`IF NOT EXISTS`, `table_exists`, `ensure_column`) y se lanzan en cada arranque."
)
h2("Migraciones")
p(
    "`init_schema` aplica `PRAGMA foreign_keys = ON`, ejecuta la constante `SCHEMA`, añade con "
    "`ensure_column` las columnas que faltan (`periodicidad_cuota`, `partidas.proyecto_id`), "
    "inserta la fila de configuración si no existe y lanza las migraciones en orden."
)
tabla(
    [
        ["Función", "Qué aporta"],
        [
            "`run_migrations_v020`",
            "`contadores_recibos`, índice único de recibo, `alias_bancarios`, etiquetas y "
            "eventos de instancias, `informes_emitidos` y sus índices.",
        ],
        [
            "`run_migrations_v030`",
            "Índice único `idx_mov_fingerprint` (no duplicar movimientos) y "
            "`socio_historial_estados`.",
        ],
        [
            "`run_migrations_v050`",
            "`reglas_conciliacion` y `cierres_ejercicio`.",
        ],
        [
            "`run_migrations_v060`",
            "`subvenciones`, `subvencion_secciones`, `subvencion_documentos`, "
            "`subvencion_imputaciones` y sus índices por expediente.",
        ],
        [
            "`run_migrations_v069`",
            "La migración `eliminar_cuotas_duplicadas` (unifica cuotas duplicadas: conserva la pagada o "
            "con recibo, reapunta los `movimientos_bancarios` a esa cuota y borra el resto) y "
            "crea `idx_cuotas_socio_periodo` (único) más índices de consulta en cuotas, "
            "movimientos y partidas.",
        ],
    ],
    [2700, 6660],
)
b(
    "Si un índice único no se pudiera crear porque quedan duplicados, la aplicación **no se "
    "queda colgada**: registra el problema y sigue funcionando; el resto de reglas ya protege "
    "la escritura."
)
h2("Cuotas duplicadas: por qué no vuelven a aparecer")
co(
    "INSERT INTO cuotas (socio_id, mes, año, importe, estado)\n"
    "VALUES (?, ?, ?, ?, 'Pendiente')\n"
    "ON CONFLICT(socio_id, mes, año) DO NOTHING;"
)
p(
    "La generación de cuotas cabe dentro de una transacción: o se crean todas las cuotas que "
    "faltaban, o ninguna. Repetir el botón no duplica y no pisa cuotas ya pagadas."
)
h2("Transacciones")
p(
    "`Database::en_transaccion(|…| )` ejecuta la función entre `SAVEPOINT gestion_asociacion` y "
    "`RELEASE`; si devuelve error, hace `ROLLBACK TRANSACTION TO SAVEPOINT` y propaga el error. "
    "Al usar SAVEPOINT se puede llamar dentro de otra transacción sin romperla."
)
b(
    "Se usa en `asignar_numero_recibo`, `insert_socio` y `update_socio`: ya no pueden quedar un "
    "recibo sin cuota, un socio nuevo sin su fila en `socio_historial_estados` ni un renombrado a "
    "mitad."
)
b(
    "Si el SAVEPOINT no se pudiera abrir, la operación se ejecuta igualmente y se avisa en stderr: "
    "se pierde la garantía de deshacer, pero la aplicación sigue funcionando."
)
b(
    "`crear_cuotas_periodo`, `pagar_cuota`, `delete_subvencion` y `eliminar_cuotas_duplicadas` usan "
    "`unchecked_transaction` a pelo. Son el nivel más exterior (nunca se llaman dentro de otra "
    "transacción) y solo disponen de `&self`, no de `&mut self`. Antes de envolverlas con "
    "`en_transaccion` hay que revisar el orden de llamadas: anidar una `unchecked_transaction` "
    "dentro de otra transacción es justo lo que daba los fallos de arranque de transacción."
)

# ---------------------------------------------------------------------------
h1("5. Comandos expuestos a la interfaz")
p(
    "Todos los comandos están registrados en `tauri::Builder::default().invoke_handler(...)`; "
    "esa lista es la fuente de verdad. Devuelven `Result<T, String>` y el `String` es un mensaje "
    "en español listo para enseñar."
)
h2("Generales")
tabla(
    [
        ["Comando", "Notas"],
        ["`diagnostico`", "Rutas de datos, modo portable, error de arranque y avisos"],
        ["`get_configuracion` / `save_configuracion`", "Nombre, NIF/CIF, logo y carpetas de PDF"],
        ["`leer_icono_config_data_url`", "Logo como data URL para la cabecera"],
        [
            "`abrir_archivo_sistema` / `abrir_ruta`",
            "Validan que la ruta esté dentro del área de datos y usan `opener`",
        ],
    ],
    [3900, 5460],
)
h2("Socios y cuotas")
tabla(
    [
        ["Comando", "Notas"],
        ["`list_socios` / `insert_socio` / `update_socio`", "`update_socio` renombra también en `cuotas`"],
        ["`generar_cuotas_mensuales(mes, ano)`", "Socios activos, según periodicidad, sin duplicar"],
        ["`list_cuotas` / `list_cuotas_pendientes`", "Filtro por estado; pendientes para conciliar"],
        ["`pagar_cuota`", "Cuota + recibo + partida en una transacción; fecha validada"],
        ["`generar_recibo_cuota`", "Recibo en HTML/PDF en `<base>/recibos`, con NIF/CIF"],
    ],
    [3900, 5460],
)
h2("Contabilidad y bancos")
tabla(
    [
        ["Comando", "Notas"],
        ["`insert_partida` / `list_partidas` / `get_balance`", "Importes normalizados a dos decimales"],
        ["`cerrar_ejercicio` / `reabrir_ejercicio` / `list_cierres_ejercicio`", "Bloquea apuntes y cobros del año"],
        ["`importar_extracto_bancario`", "CSV o Norma 43, `formato: auto`, dedupe por huella"],
        ["`list_movimientos_bancarios`", "Incluye estado de conciliación e ignorados"],
        [
            "`asignar_socio_movimiento_bancario` / `conciliar_movimiento_con_cuota` / "
            "`marcar_movimiento_ignorado`",
            "Conciliación; alias opcional; el ignorado no entra en el saldo",
        ],
        ["`sugerir_cuotas_para_movimiento`", "Cuotas pendientes candidatas para un movimiento"],
        ["`insert_proyecto` / `get_ejecucion_proyectos`", "Presupuesto, ingresos, gastos, saldo y % ejecutado"],
    ],
    [3900, 5460],
)
h2("Subvenciones")
tabla(
    [
        ["Comando", "Notas"],
        [
            "`list_subvenciones` / `insert_subvencion` / `update_subvencion` / "
            "`update_subvencion_estado` / `delete_subvencion`",
            "Expediente completo y sus estados",
        ],
        [
            "`list_subvencion_documentos` / `upsert_subvencion_documento` / "
            "`delete_subvencion_documento`",
            "Checklist de documentos con estado y caducidad",
        ],
        [
            "`list_subvencion_imputaciones` / `insert_subvencion_imputacion` / "
            "`delete_subvencion_imputacion`",
            "Gastos directos e indirectos",
        ],
        ["`list_subvencion_secciones` / `upsert_subvencion_seccion`", "Memoria por bloques de texto"],
        ["`get_resumen_subvencion`", "Concedido, imputado, justificado y pendiente"],
        ["`generar_memoria_subvencion_html`", "HTML en `<base>/memorias_subvenciones`"],
    ],
    [3900, 5460],
)
b(
    "`delete_subvencion`, `delete_subvencion_documento` y `delete_subvencion_imputacion` existen "
    "desde la 0.61: hasta entonces no había forma de quitar un apunte equivocado. Borran solo el "
    "registro de subvenciones, nunca partidas ni movimientos bancarios."
)
h2("Resto de módulos")
tabla(
    [
        ["Comando", "Notas"],
        ["`insert_activo` / `list_activos` / `insert_prestamo` / `devolver_activo`", "Inventario y préstamos de material"],
        ["`insert_actividad` / `list_actividades` / `insert_monitor` / `asignar_monitor_actividad`", "Actividades, monitores y asignación con avisos de cumplimiento"],
        ["`generar_tramite_municipal` / `list_tramites_municipales`", "Borradores de papeleo municipal"],
        ["`insert_instancia` / `list_instancias` / `insert_acta` / `insert_comunicado`", "Escritos, actas y comunicados (PDF adjunto)"],
        ["`generar_informe` / `list_informes_emitidos` / `leer_informe` / `eliminar_informe_emitido`", "8 tipos (socios, cuotas, balance, proyectos, activos, instancias, subvenciones y transparencia/RGPD) en html, csv o txt"],
        ["`crear_backup` / `crear_backup_zip_con_db` / `listar_backups` / `restaurar_backup` / `eliminar_backup` / `desfragmentar_db`", "Copias y mantenimiento"],
    ],
    [3900, 5460],
)

# ---------------------------------------------------------------------------
h1("6. Reglas de negocio que viven en Rust")
h2("Fechas e importes")
b(
    "`fecha_a_iso` acepta `AAAA-MM-DD`, `DD/MM/AAAA`, `DD-MM-AAAA` y `DD.MM.AAAA`; si nada encaja, "
    "devuelve `None` y el comando devuelve un error en español en lugar de guardar una fecha "
    "ilegible. `anio_de_fecha` saca el ejercicio de cualquiera de esos formatos."
)
b(
    "`importe_a_f64` quita separadores de miles y acepta coma o punto decimal; `redondear_dos` "
    "fija dos decimales al escribir."
)
b(
    "En la Norma 43 el campo de fecha de seis dígitos es `AAMMDD` y se convierte a `20AA-MM-DD`; "
    "el signo de la posición 47 decide si es entrada o salida, y el importe viene en céntimos."
)
h2("Ejercicio y cierres")
b(
    "El cierre se comprueba en `insert_partida`, `pagar_cuota`, `conciliar_movimiento_con_cuota`, "
    "`crear_cuotas_periodo` y `insert_subvencion_imputacion`."
)
b(
    "La importación del banco **no** comprueba el cierre (`importar_movimientos_csv` y "
    "`importar_movimientos_norma43`): entra cualquier movimiento. Lo que se bloquea es asignar "
    "el socio, conciliar con cuota o cobrar una cuota de ese año."
)
b(
    "El ejercicio se deduce de la fecha ISO (`extraer_ejercicio_iso`); `hoy_iso` marca las "
    "fechas por defecto."
)
h2("Balance")
b("`activo_total` = saldo del banco (movimientos de entrada menos salidas, sin los ignorados).")
b("`patrimonio_neto` = resultado del libro (ingresos menos gastos de `partidas`).")
b(
    "**No se suman entre sí**: en la interfaz aparecen como «Saldo en la cuenta» y «Resultado "
    "del libro». Sumarlos contaría dos veces el mismo dinero."
)
h2("Recibos")
b(
    "Numeración `REC-AAAA-NNNN` con `contadores_recibos`, asignada dentro de la misma "
    "transacción del pago; el índice único impide repetir un número."
)
b("El recibo se regenera al pulsar **Recibo**, con los datos de Configuración vigentes.")
h2("Movimientos bancarios")
b(
    "Cada movimiento se guarda con una huella (`calcular_fingerprint`): fecha, tipo, importe en "
    "céntimos, referencia externa y concepto normalizados, resumidos con un hash FNV-1a. Sobre esa "
    "columna está el índice único `idx_mov_fingerprint` y las inserciones usan `INSERT OR IGNORE`, "
    "así que importar dos veces el mismo extracto no duplica nada."
)
b(
    "La importación devuelve un resumen con `importados`, `omitidos`, `errores` y el `balance` "
    "actualizado; los movimientos nuevos quedan en `sin_asignar` o `coincidencia_sugerida` según "
    "el ordenante y los alias guardados."
)
b(
    "Las sugerencias salen de `alias_bancarios` (ordenante -> socio) y de la cuota pendiente más "
    "cercana en importe. La tabla `reglas_conciliacion` la crean las migraciones de la 0.50, pero "
    "en 0.6.9 ninguna consulta la lee: queda como hueco abierto."
)
b(
    "`marcar_movimiento_ignorado(movimiento_id, ignorar)` puede devolver un movimiento a "
    "`sin_asignar`, aunque la interfaz solo ofrece marcarlo como ignorado."
)

# ---------------------------------------------------------------------------
h1("7. Copias de seguridad y restauración")
h2("Creación")
co(
    "crear_backup(ruta_destino)                     copia .db\n"
    "crear_backup_zip_con_db(ruta_zip, ...)         .zip con asociacion.db + PDF de actas + resumen.json\n"
    "listar_backups(carpeta?)                       tamano, fecha e integridad\n"
    "restaurar_backup(ruta_origen)                  restaura\n"
    "eliminar_backup(ruta_archivo)                  borra una copia\n"
    "desfragmentar_db()                             VACUUM"
)
b(
    "Antes de leer la base se fuerza `PRAGMA wal_checkpoint(TRUNCATE)`: sin eso, una copia `.db` "
    "a pelo puede ir **sin los últimos cambios** que están en `asociacion.db-wal`. Después "
    "`crear_backup` usa `VACUUM INTO` sobre un fichero provisional y lo coloca con `rename`, así "
    "que un disco lleno o una ruta sin permisos no deja una copia a medias. Exige extensión `.db` "
    "y avisa si la ruta es una carpeta."
)
b(
    "`crear_backup_zip_con_db` escribe primero `asociacion.db` (la copia consistente), luego los "
    "PDF de las actas dentro de una carpeta con el nombre del directorio de actas (por defecto "
    "`actas`) y al final `resumen.json` con versión, fecha y recuentos. Devuelve `ruta_zip`, "
    "`pdfs_incluidos` y `total_actas`. Los comunicados se cuentan en el resumen, pero sus PDF no "
    "se meten en el ZIP."
)
b(
    "`destino` puede ser un nombre suelto: se resuelve dentro de `<base>/backups` tras validar que "
    "no salga de esa carpeta. La interfaz rellena ese campo con `asociacion-AAAAMMDD-HHMMSS.db|zip`."
)
b(
    "`listar_backups` solo devuelve `.db` y `.zip`, ordenados por fecha de modificación, y en los "
    "`.db` ejecuta `PRAGMA integrity_check` para informar con `integridad_ok` si la copia está sana."
)
h2("Restauración")
b("Se valida que el origen exista y sea `.db` o `.zip`; con `.zip` se extrae `asociacion.db` a un temporal.")
b(
    "Antes de tocar nada se ejecuta `PRAGMA integrity_check` sobre la copia: si no da `ok`, se "
    "aborta y **la base en uso no se toca**."
)
b(
    "Se guarda la base actual como `<nombre>.pre_restore_AAAAAMMDD_HHMMSS.bak` por si la "
    "restauración se tuerce a mitad de camino."
)
b(
    "La copia se escribe en un fichero provisional de la misma carpeta, se cierra la conexión "
    "(se abre una en memoria), se borran los auxiliares `asociacion.db-wal` y `asociacion.db-shm` "
    "y se sustituye de golpe con `rename`. Si el rename o la reapertura fallan, se recupera el `.bak`."
)
b("La interfaz recarga la página tras restaurar, porque cambian todas las vistas.")
h2("Mantenimiento")
b("`desfragmentar_db` ejecuta `VACUUM` (en la interfaz se llama «Compactar base de datos»).")
b(
    "Si la base no se puede abrir al arrancar, la app entra en modo degradado (apartado 3) y "
    "queda el detalle en `error_arranque.log`."
)

# ---------------------------------------------------------------------------
h1("8. Interfaz: un solo fichero")
p(
    "`src-tauri/ui/index.html` (unas 3.000 líneas) contiene la estructura, los estilos y la lógica. "
    "No hay build de front: Tauri lo sirve tal cual."
)
b("13 secciones como `<section id=\"view-…\">` conmutadas desde el menú lateral.")
b(
    "`tauriInvoke(nombre, args)` centraliza las llamadas; `runAction(fn, { okMsg, errMsg, "
    "targetId })` pinta el resultado en la cabecera o en el estado de la tarjeta."
)
b(
    "El plugin `opener` sustituyó a `std::process::Command` con `cmd /C start`, que abría consolas "
    "y fallaba silenciosamente. En la 0.6.9 se eliminó además el `SUBVENCIONES_BRIDGE_JS` "
    "inyectado con `win.eval`: la memoria la genera el puente propio `subvBridge`, que llama a "
    "`tauriInvoke` directamente."
)
b("Los ficheros se abren solo si están dentro del área de datos (`ruta_dentro_del_area_de_datos`).")
b(
    "Etiquetas y textos de la tarjeta de copias están en español: «Carpeta de copias de "
    "seguridad», «Listar copias», «Copia de la base de datos», «Copia completa (.zip)», "
    "«Restaurar copia», «Compactar base de datos»."
)
b("El campo de ejercicio de «Cerrar ejercicio» se rellena con el año en curso desde JS.")
b(
    "CSP declarada en `tauri.conf.json`: `default-src 'self'`, `script-src 'self' "
    "'unsafe-inline'`, `img-src` incluye `data:` y `blob:` (logo y vistas previas)."
)
b(
    "Permisos en `capabilities/default.json`: `core:default`, `dialog:default`, "
    "`dialog:allow-open`, `dialog:allow-save`, `opener:default`."
)

# ---------------------------------------------------------------------------
h1("9. Compilar, probar y publicar")
h2("Requisitos")
b(
    "Rust estable (edición 2021) y las dependencias de sistema de Tauri 2: WebView2 en Windows y "
    "WebKitGTK 4.1 con GTK 3 en Linux (libwebkit2gtk-4.1-dev y libgtk-3-dev)."
)
b(
    "No hace falta Node para la aplicación: el frente es estático. Sí hace falta la CLI de Tauri "
    "para `tauri dev` y `tauri build`; no está entre las dependencias del crate, se instala aparte "
    "(`cargo install tauri-cli`)."
)
h2("Comandos habituales")
co(
    "cd src-tauri\n"
    "cargo build                 # compila el núcleo y la app\n"
    "cargo test                  # pruebas de reglas de negocio\n"
    "cargo clippy --all-targets  # sin avisos en 0.6.9\n"
    "cargo tauri dev             # desarrollo, con la interfaz servida en caliente\n"
    "cargo tauri build                   # Windows: instalador NSIS\n"
    "cargo tauri build --bundles deb     # Linux: paquete .deb\n"
    "cargo tauri build --no-bundle       # solo el ejecutable, sin empaquetar"
)
b(
    "La CLI de Tauri funciona igual desde la raíz del proyecto que desde src-tauri: la "
    "configuración se encuentra en los dos sitios."
)
b(
    "bundle.targets está fijado en nsis, que es el instalador de Windows, así que en Linux hay "
    "que decir qué paquete se quiere (--bundles deb) o renunciar al empaquetado (--no-bundle). "
    "El .deb arrastra Depends: libwebkit2gtk-4.1-0 y libgtk-3-0."
)
b(
    "El instalador de Windows se puede generar también desde Linux con cargo-xwin, que baja el SDK "
    "y el CRT de Microsoft y prepara clang, llvm-ar y lld-link:"
)
co(
    "cargo xwin cache xwin --xwin-arch x86_64\n"
    "eval \"$(cargo xwin env --target x86_64-pc-windows-msvc)\"\n"
    "cargo tauri build --target x86_64-pc-windows-msvc --bundles nsis"
)
b(
    "Sin ese entorno la compilación cruzada falla dos veces: cc no encuentra lib.exe para armar "
    "estáticos y la compilación de SQLite avisa de que el compilador GNU no vale para un destino "
    "msvc. Los avisos LNK4099 del enlazado son inocuos: a las librerías del CRT les faltan los "
    "símbolos de depuración. El instalador sale sin firmar; firmar pide certificado y sign_command."
)
b(
    "Los datos del paquete salen de la descripción y los autores de src-tauri/Cargo.toml y del "
    "bloque bundle de tauri.conf.json (publisher, copyright, category y las descripciones corta y "
    "larga). En el .deb se traducen en Maintainer y Description, y en el escritorio en la categoría "
    "del lanzador."
)
h2("Pruebas")
p(
    "26 pruebas (`#[test]`, 17 de ellas en `database.rs`). Se apoyan en `nueva_para_pruebas`, que "
    "monta el esquema completo en una base en memoria. `nuevo_en_memoria` es otra cosa: es la base "
    "vacía **sin esquema** que se usa de reserva cuando la real no se pudo abrir, y ninguna "
    "consulta debería llegar a ella. Las pruebas cubren:"
)
b(
    "Cuotas: solo socios activos, repetir la generación no duplica, la periodicidad semestral "
    "solo toca en enero y julio, y un mes inválido se reporta como error."
)
b(
    "Saneado histórico: `las_cuotas_repetidas_de_antes_se_unifican_sin_perder_el_movimiento` "
    "verifica que la migración conserva la cuota pagada y le deja apuntado el movimiento."
)
b(
    "Bancos: importes escritos como los dan los bancos, fechas convertidas a `AAAA-MM-DD`, "
    "totales sin decimales sueltos y saldo del banco no sumado al resultado del libro."
)
b(
    "Copias: se guardan y restauran, un nombre inválido se rechaza y una copia corrupta **no "
    "destruye los datos**."
)
b(
    "Además: CSV con comillas, ejercicio leído a partir de fechas al revés, fechas de pago, "
    "cambio de nombre de socio y las rutas de datos (`rutas.rs`, 7 pruebas)."
)
h2("Publicar una versión")
b("Subir la versión en **dos sitios**: `src-tauri/Cargo.toml` y `src-tauri/tauri.conf.json`.")
b("Actualizar `README.md` (registro de cambios) y los dos manuales de `docs/`.")
b("`cargo clippy --all-targets` limpio, `cargo test` en verde y `cargo build` correcto.")
b(
    "Commit con el estilo del repositorio (`fix(v0.6.9): paso N - descripción`) y etiqueta "
    "añadiendo `v` + versión (`v0.6.9`)."
)
h2("Empaquetado Windows")
b("`bundle.targets: \"nsis\"`, instalador en español (`Spanish`, `SpanishInternational`).")
b(
    "Con el instalador, el `.exe` queda en una carpeta protegida y la app usa el directorio de "
    "datos de la aplicación. Si se desinstala, **los datos no se borran**: están fuera de la "
    "carpeta del programa."
)
b(
    "Como alternativa, distribuir la carpeta con el `.exe` y su `asociacion.db` (modo portable): "
    "al copiarse a otra máquina, ahí encuentra los datos."
)

# ---------------------------------------------------------------------------
h1("10. Novedades técnicas de la 0.6.9")
tabla(
    [
        ["Área", "Antes", "Ahora"],
        [
            "Datos",
            "Base en el directorio de trabajo, distinto según el arranque",
            "`rutas.rs` decide portable / datos de la aplicación y copia la base antigua",
        ],
        [
            "Arranque",
            "`expect` y pánico sin mensaje visible",
            "Modo degradado con `error_arranque`, `error_arranque.log` y banner en la UI",
        ],
        [
            "Cuotas",
            "`generar_cuotas_mensuales` podía duplicar y pisar pagadas",
            "Índice único + `ON CONFLICT DO NOTHING` en transacción + migración correctora",
        ],
        [
            "Transacciones",
            "`transaction()` imposible de anidar",
            "`en_transaccion` con `SAVEPOINT gestion_asociacion`",
        ],
        [
            "Pagos",
            "Fecha de pago guardada a ciegas, recibo sin numeración única",
            "Fecha validada, recibo único en la misma transacción",
        ],
        [
            "Copias",
            "Leía el `.db` sin volcar WAL; restauración podía corromper",
            "`wal_checkpoint(TRUNCATE)`, validación previa y copia de seguridad automática",
        ],
        [
            "Bancos",
            "`1.234,56` se leía como 0 y `05/01/2027` se guardaba tal cual",
            "`fecha_a_iso` e `importe_a_f64`; ejercicio por rango de fechas con índice",
        ],
        [
            "CSV / IDs",
            "`last_insert_rowid` usado fuera de contexto",
            "Id correcto tras cada inserción",
        ],
        [
            "Abrir ficheros",
            "`cmd /C start` desde Rust",
            "`tauri-plugin-opener` y rutas validadas dentro del área de datos",
        ],
        [
            "UI",
            "`win.eval` con un puente inyectado desde Rust; ejercicio fijo 2026; textos en inglés",
            "La interfaz llama sola a `tauriInvoke`; año en curso y textos en español",
        ],
        [
            "Contabilidad",
            "Decimales sueltos y sumas raras",
            "Redondeo a dos decimales y balance por separado",
        ],
        [
            "Modelos",
            "Estructuras muertas que generaban avisos",
            "8 structs eliminados: `cargo clippy --all-targets` sin avisos",
        ],
    ],
    [1700, 3830, 3830],
)

# ---------------------------------------------------------------------------
h1("11. Pendientes y advertencias")
b(
    "No hay `CHECK (periodicidad_cuota IN (1,2,3))`: hace falta reconstruir `socios` con claves "
    "extranjeras activas. Pendiente a propósito."
)
b(
    "La interfaz no tiene tests automáticos; los flujos de pantalla se comprueban a mano. El "
    "fichero inline se puede validar sacando el `<script>` y pasando `node --check`."
)
b(
    "En la importación de CSV la huella de dedupe se calcula con la fecha tal como viene en el "
    "fichero, no ya convertida a `AAAA-MM-DD`: si el mismo extracto se importa dos veces con "
    "formatos de fecha distintos, se colarán los movimientos. Se ha dejado así a propósito, "
    "porque cambiarla dejaría inservibles las huellas ya guardadas."
)
b(
    "La licencia es MIT y está en un único fichero, `LICENSE.md`. Antes había dos (`LICENSE` y "
    "`LICENSE.md`), idénticas salvo en el titular del copyright: en la 0.6.9 se borró la que no "
    "lleva extensión. Cargo.toml declara la misma licencia con `license = \"MIT\"`."
)
b(
    "El informe de **transparencia y RGPD** es el brazo por defecto del `match` de `generar_informe`: "
    "cualquier tipo que no se reconozca genera ese texto, siempre en texto plano e ignorando el "
    "formato pedido. Un `tipo` mal escrito no da error: genera transparencia."
)
b("`legacy/` no se compila: es solo referencia histórica.")
b(
    "El instalador NSIS se puede generar desde Windows o desde Linux con cargo-xwin (en la 0.6.9 se "
    "ha comprobado: ejecutable PE32+ de 12,7 MB e instalador de 3,16 MB). Lo que solo se puede "
    "verificar en Windows es ejecutarlo: ahí hace falta el motor de WebView2."
)

p("Manual técnico actualizado para la versión 0.6.9 del programa.")

documento(
    B,
    titulo="Manual técnico — Gestor de Asociación 0.6.9",
    ruta_destino=str(RAIZ / "docs" / "Manual tecnico y usuario.docx"),
)
print("hecho:", len(B), "bloques")
