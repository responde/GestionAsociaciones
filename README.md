# Gestión de Asociación (v0.6.9)

Aplicación de escritorio construida con **Rust**, **Tauri**, **SQLite** y una
interfaz web ligera en **HTML/JS** para la gestión integral de una asociación
(AMPAs y entidades similares).

## Características principales

* **Socios y cuotas:** alta y consulta de socios, cuotas mensuales,
  semestrales o anuales, control de cuotas pendientes y registro de cobros con
  número de recibo.
* **Actas y comunicados:** archivo de actas de asamblea, junta o comisión con
  adjunto PDF, vista previa y redacción de comunicados vinculados.
* **Instancias a organismos:** registro de escritos presentados ante
  administraciones y entidades, con control de plazos de transparencia y avisos
  de vencimiento.
* **Contabilidad y proyectos:** registro de partidas de ingreso y gasto
  vinculadas a proyectos, seguimiento de ejecución presupuestaria, cierre y
  resumen anual y balance.
* **Banco:** importación de movimientos (CSV y Norma 43), detección de
  duplicados, sugerencia del socio por concepto o alias y conciliación con
  cuotas.
* **Subvenciones:** expediente por convocatoria, gastos imputados, documentos
  obligatorios con fecha de caducidad y memoria por secciones.
* **Personalización:** configuración del nombre, subtítulo, icono y carpetas por
  defecto para documentos PDF.
* **Copias de seguridad y mantenimiento:** copia `.db`, copia `.zip` con base de
  datos, PDFs y resumen, restauración y compactación (`VACUUM`).

## Dónde están los datos

La base de datos se llama `asociacion.db` y se guarda **junto al programa**
(modos portátil), junto a las carpetas `actas_asamblea/`,
`instancias_organismos/`, `informes/`, `recibos/`, `memorias_subvenciones/` y
`backups/`. Así se puede llevar la asociación entera en un pendrive.

Si la carpeta del programa no permite escribir (por ejemplo, está en
`Archivos de programa`), la aplicación usa la carpeta de datos del usuario y,
si ya existían datos junto al programa, los copia allí. Al arrancar se puede
forzar la carpeta con la variable de entorno `GESTION_ASOCIACIONES_DATOS`.

Cuando la aplicación no puede abrir la base de datos **no se cierra de golpe**:
se abre y muestra el problema (y lo anota en `error_arranque.log`), de forma que
se puede corregir la causa sin perder lo que ya estaba guardado. Mientras dure el
problema no se pueden consultar ni guardar datos.

La base de datos trabaja en modo WAL, por lo que pueden aparecer junto a
`asociacion.db` los ficheros `asociacion.db-wal` y `asociacion.db-shm`. Son
parte de la base de datos: al copiar o mover los datos hay que copiarlos también
(salvo si la base está cerrada, en cuyo caso el programa los limpia).

## Estructura del proyecto

* `src-tauri/src/rutas.rs`: elige la carpeta donde se guardan los datos y
  comprueba que las rutas pedidas no salgan de ella.
* `src-tauri/src/models.rs`: estructuras, modelos y textos compartidos.
* `src-tauri/src/database.rs`: acceso a SQLite, creación y migración de tablas,
  consultas contables y copias de seguridad.
* `src-tauri/src/lib.rs`: comandos de Tauri, informes y paquetes `.zip`.
* `src-tauri/ui/index.html`: interfaz de usuario.
* `src-tauri/tauri.conf.json`: ventana, rutas del frontend y empaquetado.
* `docs/`: manual de usuario y manual técnico, escritos para la versión 0.6.9
  (incluyen dónde se guardan los datos, banco, subvenciones y copias). Los
  generadores están en `docs/fuentes/`: se regeneran con
  `python3 docs/fuentes/gen_usuario.py` y `python3 docs/fuentes/gen_tecnico.py`.
* `legacy/`: versión anterior de línea de órdenes y interfaz web. Ya no se
  compila; se conserva como referencia.

## Desarrollo y compilación

Desde la carpeta `src-tauri`:

```bash
cargo tauri dev      # ejecutar en modo desarrollo
cargo tauri build    # generar el instalador
cargo test           # pruebas de la base de datos y de las rutas
```

## Cambios de la versión 0.6.9

* Los datos se guardan junto al programa siempre que se pueda escribir; si no,
  se usan los datos del usuario con una copia automática de los existentes.
* Si la base de datos no se puede abrir, el programa sigue funcionando en modo
  de solo lectura y avisa, en lugar de cerrar.
* No se pueden crear dos cuotas del mismo socio para el mismo mes y año; si
  existían duplicados de versiones anteriores, se unifican al actualizar.
* Las escrituras se hacen en transacción: si algo falla a mitad, no quedan datos
  a medias.
* Las copias de seguridad se escriben completas antes de sustituir la anterior y
  la restauración recupera la copia previa si la base nueva no abre. El `.zip`
  incluye `resumen.json` con la versión del programa y los ficheros PDF
  adjuntos.
* Los CSV que genera el programa respetan comillas y acentos, y al importar del
  banco se entienden importes como `1.234,56` y fechas como `05/01/2027`.
* Los documentos se abren con el complemento oficial `opener` de Tauri en lugar
  de montar una orden de consola, y sólo se pueden abrir o leer ficheros que
  estén dentro de las carpetas de la asociación.
* Los totales de dinero se redondean a céntimos y el balance deja de contar dos
  veces el mismo dinero (banco y libro).
* Más índices y comprobaciones en la base de datos, y pruebas automáticas de
  cuotas, copias de seguridad, importación y rutas.
