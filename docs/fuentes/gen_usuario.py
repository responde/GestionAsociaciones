# -*- coding: utf-8 -*-
"""Genera «Manual de usuario completo.docx» para la versión 0.6.9."""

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


def tabla(filas, anchos=None):
    from docx_kit import tabla as _tabla

    B.append(("table", _tabla(filas, anchos)))
    B.append(("p", ""))  # Word exige un párrafo detrás de cada tabla


title("Manual de usuario completo — Gestor de Asociación")
sub("Versión 0.6.9")

p(
    "Bienvenido/a. Este manual está pensado para que cualquier persona de la junta "
    "directiva, secretaría o tesorería pueda usar el programa sin necesidad de saber "
    "informática ni contabilidad. Está escrito sobre la versión **0.6.9**: si tu programa "
    "es más antiguo, algunas pantallas pueden diferir un poco."
)
p(
    "Al final del manual encontrarás un capítulo de **novedades de la 0.6.9** y una tabla "
    "de referencia rápida."
)

# --------------------------------------------------------------------------- 1
h1("1. ¿Qué es este programa y cómo se guarda la información?")
p(
    "Gestor de Asociación es una aplicación de escritorio para llevar el día a día de la "
    "entidad en un solo lugar: socios, cuotas, dinero, bancos, proyectos, subvenciones, "
    "material, actividades, escritos a organismos, actas, comunicados, informes y copias "
    "de seguridad."
)
b("No necesitas internet para trabajar con tus datos.")
b("Todo se guarda en tu ordenador, en una base de datos local y en carpetas con los documentos.")
b("Está pensado para una sola asociación por instalación.")
b(
    "Regla de oro: antes de hacer cambios grandes (cerrar un año, restaurar una copia o "
    "borrar algo), haz siempre una copia de seguridad (capítulo 15)."
)

# --------------------------------------------------------------------------- 2
h1("2. ¿Dónde guarda el programa tus datos?")
p(
    "Desde la versión 0.6.9 el programa decide solo dónde se guarda la información, y "
    "además te lo dice en pantalla. Esto evita el problema anterior: según desde dónde se "
    "abriera el programa, los datos podían acabar en una carpeta u otra."
)
h2("Los dos modos posibles")
b(
    "**Modo portable (lo habitual):** si el programa está en una carpeta donde se puede "
    "escribir (por ejemplo, `D\\Asociacion` o un pendrive), la base de datos "
    "`asociacion.db` se crea **en la misma carpeta del programa**, junto al ejecutable. "
    "Así puedes llevarte toda la carpeta de un sitio a otro y te llevas los datos."
)
b(
    "**Modo instalado en una carpeta protegida:** si el programa está en una carpeta del "
    "sistema donde no se puede escribir (por ejemplo, `C:\\Program Files`), los datos se "
    "guardan en la carpeta de datos de la aplicación "
    "(`C:\\Users\\TU_USUARIO\\AppData\\Roaming\\es.asociacion.gestion` en Windows). Si "
    "hubiera una base de datos antigua junto al ejecutable, el programa **la copia automáticamente** "
    "a esa carpeta para que no pierdas nada."
)
b(
    "**Si ya tenías datos de versiones anteriores** y el programa los encuentra donde "
    "estaban, sigue usándolos ahí y te lo avisa en la pantalla."
)
h2("Dónde ver dónde están tus datos")
p(
    "En la sección **Backups y DB**, debajo del título, aparece la frase «La base de datos "
    "está en: …» con la ruta completa. Es el sitio donde están también las carpetas de "
    "documentos:"
)
tabla(
    [
        ["Carpeta", "Qué guarda"],
        ["`actas_asamblea`", "PDF de las actas"],
        ["`instancias_organismos`", "PDF de las instancias y comunicados"],
        ["`tramites_municipales`", "Borradores de papeleo municipal"],
        ["`memorias_subvenciones`", "Memorias de subvenciones en HTML"],
        ["`recibos`", "Recibos de cuotas"],
        ["`informes`", "Informes generados"],
        ["`backups`", "Copias de seguridad"],
    ],
    [2600, 6760],
)
p(
    "Esas carpetas se crean solas dentro de la carpeta de los datos, y las dos carpetas de "
    "PDF se pueden cambiar en **Configuración** si prefieres otra ubicación."
)
h2("Copiar los datos a un pendrive o a otro ordenador")
p(
    "Con el programa cerrado, copia la carpeta de los datos completa (o al menos el fichero "
    "`asociacion.db` y, si existen, `asociacion.db-wal` y `asociacion.db-shm`). "
    "`asociacion.db` es toda tu información: socios, cuotas, contabilidad, subvenciones… "
    "Los documentos sueltos (PDF, recibos, informes) están en las carpetas de al lado."
)
h2("Si el programa no consigue abrir sus datos")
p(
    "El programa **no se cierra de golpe**: se abre y muestra arriba un aviso en rojo con "
    "el motivo escrito en español (por ejemplo, que no se ha podido crear la carpeta de "
    "datos o que la base de datos no se puede abrir). Cada vez que se abre, todos los "
    "botones te repetirán ese mismo mensaje, así no hay duda."
)
b("Anota o fotografía el mensaje antes de apagar el programa.")
b(
    "En la carpeta del programa se escribe un fichero `error_arranque.log` con el detalle, "
    "por si necesitas enseñárselo a quien te ayude."
)
b(
    "Causas habituales: disco lleno, carpeta sin permisos, antivirus bloqueando el fichero "
    "o un `asociacion.db` dañado. La solución suele ser copiar los datos a otra carpeta o "
    "restaurar una copia de seguridad (capítulo 15)."
)

# --------------------------------------------------------------------------- 3
h1("3. Cómo moverse por la pantalla")
p("Cuando abres el programa verás tres zonas:")
b(
    "**Barra superior (cabecera):** logo, nombre de la asociación y un aviso a la derecha "
    "con lo que acaba de pasar. Si sale en rojo, algo no se pudo completar y el texto dice "
    "por qué."
)
b(
    "**Aviso grande debajo de la cabecera:** solo aparece si hay un problema al abrir los "
    "datos o si el programa ha movido o copiado tus datos a otra carpeta."
)
b(
    "**Menú lateral (izquierda):** el índice con las 13 secciones. Haz clic en cualquiera "
    "para cambiar de pantalla."
)
b("**Área de trabajo (centro):** formularios para rellenar y tablas con lo ya guardado.")
h2("Las 13 secciones")
tabla(
    [
        ["Sección", "Para qué sirve"],
        ["Configuración", "Nombre, NIF/CIF, logo y carpetas de PDF"],
        ["Socios", "Altas, cambios, cuotas por socio y RGPD"],
        ["Cuotas", "Emitir cuotas, cobrarlas y emitir recibos"],
        ["Contabilidad", "Ingresos y gastos, balance y cierres de ejercicio"],
        ["Bancos", "Movimientos del banco, conciliación con cuotas y préstamos"],
        ["Proyectos", "Presupuestos y ejecución de cada proyecto"],
        ["Subvenciones", "Convocatorias, memorias, documentos y gastos imputados"],
        ["Activos", "Inventario de material y préstamos de material"],
        ["Actividades y Papeleo", "Actividades, monitores y borradores de papeleo municipal"],
        ["Instancias", "Escritos enviados a organismos y sus plazos"],
        ["Actas y Comunicados", "Actas de reuniones con su PDF y avisos a socios"],
        ["Informes", "Listados para asamblea, organismos o auditoría"],
        ["Backups y DB", "Copias de seguridad, restaurar y compactar"],
    ],
    [2600, 6760],
)
h2("Consejos rápidos con formularios y tablas")
b("Los campos marcados como obligatorios deben rellenarse para poder guardar.")
b(
    "Las fechas se eligen con el calendario del programa. Si escribes una fecha a mano y no "
    "se entiende, el programa te lo dice en lugar de guardarla mal."
)
b(
    "Los importes admiten punto o coma (por ejemplo `25`, `25,50` o `1.250,75`). El programa "
    "los redondea a dos decimales."
)
b("Si una tabla es muy ancha, puedes deslizarla hacia los lados.")
b(
    "Cuando el programa abre un documento (un PDF, un recibo, un informe), lo abre la "
    "aplicación que tu ordenador usa para ese tipo de fichero."
)

# --------------------------------------------------------------------------- 4
h1("4. Configuración inicial (hacerlo la primera vez)")
p("Ve a **Configuración**:")
b("**Nombre:** el nombre oficial de la asociación.")
b("**NIF / CIF:** el identificador fiscal de la entidad (aparece en recibos e informes).")
b("**Subtítulo:** una frase corta, por ejemplo «Asociación Cultural del Barrio».")
b("**Siglas/Icono:** letras cortas (por ejemplo, AC) si no usas imagen.")
b("**Logo/Icono (opcional):** selecciona el escudo o logo; verás una vista previa.")
b(
    "**Directorio PDFs Actas / Directorio PDFs Instancias:** carpetas donde se guardan los "
    "documentos adjuntos (`actas_asamblea` e `instancias_organismos` por defecto). Déjalas "
    "como están si no sabes qué poner."
)
b("Pulsa **Guardar configuración**.")

# --------------------------------------------------------------------------- 5
h1("5. Socios (altas, cambios, bajas y RGPD)")
p("Ve a **Socios**.")
h2("Dar de alta a un socio nuevo")
b("En el bloque **Nuevo socio**, rellena **Nombre** y **Apellidos**.")
b("Añade, si los tienes, DNI, Email, Teléfono y Dirección.")
b("Revisa la **Fecha alta**: ya viene puesta con la fecha de hoy.")
b(
    "Indica la **Cuota mensual** (pon 0 si no paga cuota) y la **Periodicidad**: Mensual, "
    "Semestral o Anual."
)
b("Elige el **Estado**:")
b("**Activo:** socio al corriente de alta.")
b("**Inactivo:** dado de baja o sin actividad.")
b("**Suspension:** suspendido temporalmente.")
b(
    "Si corresponde, anota el **Motivo estado**, la **RGPD fecha** (cuando firmó el "
    "consentimiento) y la **RGPD versión**. Marca **Unidad familiar** si aplica."
)
b("Pulsa **Guardar socio**.")
h2("Modificar los datos de un socio")
b("Busca al socio en **Listado de socios**.")
b("Pulsa **Editar** a la derecha de su fila.")
b("El formulario de arriba se carga con sus datos y cambia a «Editando socio».")
b("Haz los cambios y pulsa **Guardar cambios** (o **Cancelar edición** si te arrepientes).")
h2("Cambiar de estado sin perder historial")
p(
    "Cuando un socio se va, basta con poner su estado en **Inactivo** (o **Suspension**) y, "
    "si quieres, su **Fecha baja**. Sus cuotas y sus pagos anteriores se conservan para las "
    "cuentas y los informes, pero **deja de generársele cuotas nuevas**. Si vuelve, se "
    "cambia el estado a Activo y punto. No hace falta borrarlo y volverlo a crear, y así no "
    "se duplica si alguien repite un nombre."
)
h2("Cambiar el nombre de un socio")
p(
    "Si detectas un error de escritura (por ejemplo, «Garcia» en lugar de «García»), "
    "cámbialo en el formulario: el programa actualiza también el nombre que aparece en sus "
    "cuotas y recibos, para que el listado de cuotas no se quede desparejado."
)

# --------------------------------------------------------------------------- 6
h1("6. Cuotas y recibos")
p("Ve a **Cuotas**.")
h2("Emitir las cuotas de un mes o de un periodo")
b("Elige el **Mes** (1 a 12) y el **Año**.")
b(
    "Mira el texto de aviso de debajo: dice qué socios activos aún no tienen cuota para ese "
    "periodo."
)
b(
    "Pulsa **Generar cuotas periodo**. Se crean las cuotas de los socios activos según su "
    "periodicidad."
)
b(
    "**Pulsarlo dos veces no duplica nada** (cambio de la 0.6.9): si la cuota de un socio ya "
    "existe para ese mes y año, el programa la respeta tal cual está, con su pago y su "
    "recibo, y solo añade las que faltan. Ten en cuenta la periodicidad de cada socio: la "
    "cuota **mensual** se crea en cualquier mes, la **semestral** solo en enero y en julio, y "
    "la **anual** solo en enero."
)
h2("Ver cuotas y cobrarlas")
b("Usa el desplegable **Ver cuotas** para filtrar entre Pendientes, Pagadas o Todas.")
b("Cuando un socio pague, pulsa **Marcar pagada** en su fila.")
b(
    "Se anota la **fecha de pago**: al pulsar **Marcar pagada** se pone la del día; al "
    "conciliar desde Bancos se usa la fecha del movimiento."
)
b("Se asigna un **número de recibo** (por ejemplo, `REC-2026-0001`) y es único.")
b("Si tienes activado el asiento automático, el dinero queda como ingreso en Contabilidad.")
b(
    "Si el programa no entiende una fecha, **no guarda la cuota a medias**: te avisa y te pide "
    "el formato AAAA-MM-DD (por ejemplo, 2027-01-05)."
)
h2("Ver o imprimir un recibo")
b("Pulsa **Recibo** en la fila de la cuota.")
b(
    "El programa prepara el recibo con los datos actuales de la asociación (incluido el "
    "NIF/CIF), lo guarda en la carpeta `recibos` y lo abre en tu visor de documentos."
)
b("Desde ahí puedes imprimirlo en papel o guardarlo como PDF.")

# --------------------------------------------------------------------------- 7
h1("7. Contabilidad y cierres de ejercicio")
p("Ve a **Contabilidad**.")
h2("Anotar un ingreso o gasto manual")
b(
    "Arriba verás el resumen: **Saldo en la cuenta** (lo que dice el banco) y **Resultado del "
    "libro** (ingresos menos gastos apuntados). Son dos cosas distintas y no se suman entre sí."
)
b(
    "En el formulario rellena **Fecha**, **Descripción**, **Importe**, **Tipo** (Ingreso o "
    "Gasto), **Proyecto** (opcional) y **Referencia** (opcional: número de factura, etc.)."
)
b("Pulsa **Añadir partida**.")
b("Los importes se guardan con dos decimales, para que las sumas cuadren al céntimo.")
h2("Cerrar un año contable (Cierres de ejercicio)")
p(
    "Cuando termina el año y la junta o la asamblea revisa las cuentas, conviene cerrar el "
    "ejercicio para evitar meter apuntes por error en un año ya terminado:"
)
b("En **Cierres de ejercicio**, el **Ejercicio** ya viene puesto con el año en curso.")
b("Escribe unas **Notas** si quieres (por ejemplo, «Aprobado en asamblea general»).")
b("Pulsa **Cerrar ejercicio**.")
b("Queda guardada una foto resumen con: Ingresos, Gastos, Cuotas cobradas y Resultado.")
h2("¿Qué pasa si un ejercicio está cerrado?")
b("El programa no deja añadir partidas con fecha de ese año.")
b(
    "Tampoco deja cobrar cuotas con fecha de ese año ni conciliar movimientos bancarios "
    "contra cuotas de ese ejercicio."
)
h2("¿Y si me equivoqué y necesito corregir algo de un año cerrado?")
b(
    "En la tabla de cierres pulsa **Reabrir** en ese año (hazlo solo si es estrictamente "
    "necesario y anótalo en el acta de la junta). Después, si procede, vuelve a cerrarlo."
)

# --------------------------------------------------------------------------- 8
h1("8. Bancos y conciliación")
p("Ve a **Bancos** para cruzar los movimientos del banco con tus socios y cuotas.")
h2("Meter los movimientos del banco")
b(
    "En la caja **Pegar CSV o Norma 43** copia el extracto que te da el banco (el formato "
    "**Norma 43** es el estándar de los bancos españoles; también vale un CSV con el orden "
    "fecha, concepto, importe) y pulsa **Importar**. El programa reconoce solo de qué formato "
    "se trata y te dice «Importados: …, omitidos: …»."
)
b(
    "El programa evita duplicados: si un movimiento ya estaba importado, no lo vuelve a "
    "meter, aunque lo repitas desde otro fichero."
)
b("Las fechas y los importes del banco se entienden tanto con coma como con punto.")
b(
    "Revisa después la fecha de cada movimiento: el banco a veces la escribe al revés "
    "(DD/MM/AAAA) y el programa la guarda en su propio formato."
)
h2("Conciliar un movimiento con una cuota")
b("Para revisar un movimiento, pulsa **Conciliar**.")
b(
    "**Asignar socio:** relaciona el movimiento con un socio. Si marcas **Guardar alias**, la "
    "próxima vez el programa lo reconocerá solo."
)
b(
    "**Conciliar con cuota:** marca la cuota pendiente del socio como pagada, le asigna un "
    "número de recibo único y deja el movimiento relacionado con ella. Como fecha de pago se "
    "usa la fecha del movimiento del banco. Primero puedes elegir la cuota en el desplegable; "
    "si no eliges ninguna, el programa busca la pendiente del socio que mejor encaje por "
    "importe. Si el socio no tiene cuotas pendientes, avisa y no hace nada."
)
b(
    "**Ignorar movimiento:** lo aparta del cálculo (comisiones, traspasos internos…) sin "
    "borrarlo. Tenlo en cuenta: una vez ignorado, la pantalla no da botón para volver a "
    "contarlo, así que márcalo solo cuando esté claro."
)
b("Pulsa **Cerrar** cuando termines el panel.")
h2("Cómo saber si un movimiento ya está resuelto")
p(
    "En la columna **Estado** de la tabla verás una etiqueta: `sin_asignar` (aún no lo has "
    "mirado), `coincidencia_sugerida` (ya le encontró un socio probable por el ordenante o un "
    "alias guardado), `asignado` (tiene socio), `conciliado` (cuadrado con una cuota) o "
    "`ignorado` (apartado del cálculo, no cuenta para el saldo)."
)
b(
    "Si te equivocaste, vuelve a abrir **Conciliar** en ese movimiento y cambia el socio, o "
    "devuélvelo a **Sin asignar**."
)
h2("El saldo del banco")
b(
    "El saldo del banco que aparece en **Contabilidad** se calcula con los movimientos "
    "importados (entradas menos salidas), excluyendo los movimientos marcados como ignorados. "
    "Por eso conviene importar el extracto al día: si falta un mes, el saldo no se cuadra."
)
b(
    "Lo que se prestan los socios no va aquí: el material prestado se anota en **Activos** "
    "(capítulo 11)."
)

# --------------------------------------------------------------------------- 9
h1("9. Proyectos")
p("Ve a **Proyectos** para controlar campañas, eventos o actividades con presupuesto:")
b("Escribe **Nombre**, **Inicio** y **Presupuesto** y pulsa **Crear proyecto**.")
b(
    "Cada partida de Contabilidad puede llevar el proyecto marcado; así la tabla muestra lo "
    "presupuestado, los ingresos, los gastos, el saldo y el porcentaje ejecutado."
)
b("Los proyectos también se usan para detallar gastos en **Subvenciones** (capítulo 10).")

# --------------------------------------------------------------------------- 10
h1("10. Subvenciones y memorias")
p(
    "La sección **Subvenciones** (añadida en la 0.6.0) sirve para seguir una convocatoria de "
    "principio a fin: datos de la convocatoria, plazos, documentos que hay que presentar, "
    "gastos imputados y la memoria que se envía."
)
h2("Dar de alta una subvención")
b("Pulsa **+ Nueva subvención** en la sección Subvenciones.")
b(
    "Rellena **Título** y **Ejercicio** (los dos obligatorios), **Convocatoria**, **Órgano "
    "concedente**, **Tipo**, **Expediente ref.**, **Proyecto**, los importes (**Importe "
    "solicitado (€)**, **Importe concedido (€)** y **Aportación propia (€)**), **Límite "
    "indirectos (%)**, **Fecha límite justificación**, **Días aviso** (15 por defecto), "
    "**Cuenta ref.** y **Notas**."
)
b("Estados disponibles: Borrador, Solicitada, Concedida, En justificación, Justificada y Denegada.")
b("Guarda con **Guardar subvención**.")
h2("Alertas de plazos")
b(
    "Al abrir o refrescar la sección, el programa revisa los expedientes que tienen fecha "
    "límite y no están Justificada ni Denegada."
)
b(
    "Si alguno está próximo a vencer (según sus **Días aviso**) o ya vencido, aparece un "
    "aviso arriba, en rojo si hay alguno vencido."
)
b(
    "Pulsa el nombre del expediente en el aviso para seleccionarlo y revisar su "
    "justificación."
)
h2("Documentos e imputaciones")
b(
    "En la pestaña **Documentos** de cada expediente llevas el checklist de lo que hay que "
    "presentar, con su estado (Pendiente, En trámite, Presentado, Caducado) y su caducidad. "
    "El botón **Borrar** quita un registro equivocado, previa confirmación."
)
b(
    "En la pestaña **Imputaciones** registras los gastos que van a la subvención (directos o "
    "indirectos, importe y si ya están justificados). Cada fila tiene **Borrar** para retirar "
    "una imputación equivocada y recalcular el resumen."
)
b("El resumen de la ficha muestra lo concedido, lo imputado y lo que falta por justificar.")
h2("Editar o borrar un expediente")
b("Selecciona la subvención en la tabla **Expedientes**.")
b("Pulsa **Editar** en la cabecera del panel de detalle y ajusta lo que haga falta.")
b(
    "**Eliminar expediente** borra la subvención con confirmación previa. Solo es necesario "
    "si se creó mal: borrar un expediente no toca las partidas de Contabilidad ni los "
    "movimientos del banco."
)
h2("Generar la memoria")
b("Pulsa **Generar memoria HTML** en la ficha de la subvención.")
b(
    "Se guarda un fichero HTML en la carpeta `memorias_subvenciones` y se muestra una vista "
    "previa dentro de la propia ficha."
)
b("**Copiar HTML** copia el texto al portapapeles para pegarlo en un correo o en otro editor.")
b("**Imprimir / PDF** lanza la impresión para guardarlo en PDF.")

# --------------------------------------------------------------------------- 11
h1("11. Activos y préstamos de material")
p("Ve a **Activos**:")
b(
    "En **Activos**, registra el material o equipo de la asociación (mesas, proyectores, "
    "carpas…) con su **Tipo**, **Valor** y **Fecha**, y pulsa **Añadir activo**."
)
b(
    "En **Préstamos de activos**, elige el activo, si es un **Socio** o un **Externo**, "
    "indica el nombre, la fecha y notas, y pulsa **Registrar préstamo**."
)
b("Cuando devuelvan el material, pulsa **Devolver** en su fila, con la fecha de devolución.")
b("El inventario de activos se puede sacar como informe (capítulo 14).")

# --------------------------------------------------------------------------- 12
h1("12. Actividades, monitores y papeleo municipal")
p("Ve a **Actividades y Papeleo** si organizas campamentos, talleres o actos:")
b(
    "**Actividades:** crea la actividad con fechas, horario, ubicación, aforo, número de "
    "inscritos, expediente y casillas de **Vía pública** o **Plan emergencia**. La tabla "
    "calcula una referencia orientativa de monitores (1 por cada 10 inscritos)."
)
b(
    "**Monitores y habilitaciones:** guarda los datos del equipo, su titulación, fecha de "
    "caducidad, certificado de delitos sexuales y seguro."
)
b(
    "**Asignación a actividad:** selecciona actividad y monitor, indica rol y horas, y pulsa "
    "**Asignar monitor**. Si falta el seguro, el título está caducado o no consta el "
    "certificado, el programa lo advierte y no deja asignar."
)
b(
    "**Generador de papeleo municipal:** elige el **Tipo de trámite**, revisa las casillas de "
    "cumplimiento (Seguro RC, Primeros auxilios, RGPD inscripciones, Plan autoprotección) y "
    "pulsa **Generar borrador municipal**. Verás el texto en pantalla y podrás abrirlo para "
    "imprimirlo; se guarda en la carpeta `tramites_municipales`."
)

# --------------------------------------------------------------------------- 13
h1("13. Instancias, actas y comunicados")
b(
    "**Instancias:** anota las solicitudes o escritos enviados a ayuntamientos u otros "
    "organismos, con su fecha y su PDF. Si es una solicitud de transparencia, márcalo y "
    "define el plazo legal y los días de aviso: verás la fecha límite y el estado (En plazo, "
    "Aviso o Vencido)."
)
b(
    "**Actas:** guarda el resumen de reuniones (título, tipo, fecha, asistentes, acuerdos) y "
    "adjunta el PDF firmado si lo tienes; se guarda en la carpeta de actas. Usa **Abrir PDF** "
    "para consultarlo."
)
b("**Comunicados:** registra los avisos o circulares enviados a los socios.")

# --------------------------------------------------------------------------- 14
h1("14. Informes")
p("Ve a **Informes**:")
b(
    "Elige el **Tipo de informe**: listado de socios, estado de cuotas, balance contable, "
    "ejecución de proyectos, inventario de activos, registro de instancias, transparencia y "
    "RGPD, o resumen de subvenciones."
)
b("Elige el **Formato**: HTML (para ver e imprimir), CSV (Excel o Calc) o TXT (texto simple).")
b(
    "**Ruta de salida** puedes dejarla vacía: el programa lo guarda en la carpeta `informes` "
    "con el nombre y la fecha."
)
b("Pulsa **Generar informe**.")
b(
    "En **Informes emitidos** puedes **Ver** (vista previa), abrir el fichero con tu "
    "aplicación habitual o **Borrar registro** del historial."
)

# --------------------------------------------------------------------------- 15
h1("15. Copias de seguridad y mantenimiento")
p("Ve a **Backups y DB**. Es la sección más importante para no perder nada.")
h2("Crear copias")
b(
    "**Copia de la base de datos:** guarda una copia exacta de `asociacion.db` en la carpeta "
    "`backups`. Si dejas vacía la caja de la ruta, el programa le pone el nombre de hoy (por "
    "ejemplo, `asociacion-20270101-120000.db`)."
)
b(
    "**Copia completa (.zip):** mete dentro la base de datos (`asociacion.db`), los PDF de las "
    "actas que ya estén guardados en el ordenador y un fichero `resumen.json` con la versión del "
    "programa, la fecha y cuántas actas y comunicados había. Es la opción más recomendable para "
    "guardar en un pendrive o en la nube. Los PDF de los comunicados **no** se copian dentro del "
    "ZIP: solo se cuentan en el resumen."
)
b("**Listar copias** muestra las copias que hay en la carpeta, con su fecha y su tamaño.")
b(
    "Las copias se hacen siempre sobre una foto coherente de la base de datos (la 0.6.9 "
    "asegura que no se guarden a medio escribir)."
)
h2("La tabla de copias")
b(
    "Cada fila muestra el nombre y la ruta, el formato (**DB** o **ZIP**), el tamaño, la fecha y "
    "el estado: **SQLite OK** si la copia se comprueba bien, **No válido** si está dañada o **ZIP** "
    "cuando es una copia completa."
)
b(
    "Tres botones por fila: **Seleccionar** lleva la ruta a la caja de arriba (para restaurar o "
    "para usarla como destino), **Restaurar** repone esa copia directamente y **Borrar** quita la "
    "copia de la carpeta."
)
b(
    "Si la carpeta está vacía verás «No hay copias de seguridad (.db o .zip) en la carpeta.». "
    "Ojo: la tabla lista la carpeta que pone «Carpeta de copias de seguridad»; si la cambias, "
    "vuelve a pulsar **Listar copias**."
)
h2("Restaurar una copia")
b("Escribe la ruta de la copia (o selecciónla en la tabla de copias) y pulsa **Restaurar copia**.")
b(
    "Antes de sobrescribir, el programa **guarda una copia de seguridad de lo que hubiera en "
    "ese momento**, para poder volver atrás si la copia elegida no era la buena."
)
b(
    "Si la copia está dañada, el programa **no toca tus datos**: avisa del problema y lo deja "
    "todo como estaba."
)
b("Al terminar, la pantalla se recarga entera con los datos recuperados.")
h2("Compactar la base de datos")
b(
    "**Compactar base de datos** ordena y reduce el tamaño del fichero (antes «Desfragmentar "
    "DB»). Úsalo de vez en cuando o después de borrar mucho."
)
h2("Rutina recomendada")
b("**Semanal:** revisar bancos y cuotas, y guardar actas o instancias nuevas.")
b("**Mensual:** emitir cuotas, cobrar pendientes y hacer una **copia completa (.zip)**.")
b(
    "**Anual:** revisar el balance, comprobar que no hay cuotas sueltas y **Cerrar ejercicio** "
    "tras la aprobación."
)
b("**Siempre:** guarda la carpeta de los datos en un pendrive o disco distinto al del ordenador.")

# --------------------------------------------------------------------------- 16
h1("16. Dudas frecuentes")
tabla(
    [
        ["Lo que pasa", "Qué hacer"],
        [
            "Al abrir sale un aviso en rojo con un problema de la base de datos",
            "Lee el mensaje, mira «La base de datos está en: …» en Backups y DB, y revisa "
            "permisos y espacio en disco. Revisa `error_arranque.log`. Si no se arregla, "
            "restaura una copia.",
        ],
        [
            "He pulsado guardar y sale un error en rojo",
            "Lee la frase: falta un campo obligatorio, la fecha pertenece a un ejercicio "
            "cerrado o el fichero seleccionado no es válido.",
        ],
        [
            "He generado las cuotas dos veces",
            "Nada que arreglar: desde la 0.6.9 no se duplican. Si había duplicados antiguos, "
            "el programa los unificó al actualizar, conservando el pago y el recibo.",
        ],
        [
            "El recibo no muestra el NIF/CIF nuevo",
            "Vuelve a pulsar **Recibo** en la cuota: se regenera con los datos guardados en "
            "Configuración.",
        ],
        [
            "Una fecha del banco aparece mal o no se importa",
            "El banco la escribe en un formato raro. Corrígela en el CSV o añade el apunte a "
            "mano; el programa avisa en lugar de guardar fechas que no entiende.",
        ],
        [
            "¿Puedo deshacer un cierre de año?",
            "Sí, con **Reabrir** en Cierres de ejercicio, con precaución y anotándolo en el acta.",
        ],
        [
            "Quiero llevarme el programa a otro ordenador",
            "Con el programa cerrado, copia la carpeta completa donde está `asociacion.db` "
            "(con las carpetas de documentos) y pega el programa dentro de esa misma carpeta.",
        ],
        [
            "Un socio se ha equivocado de nombre",
            "Edítalo: desde la 0.6.9 el cambio de nombre se aplica también a sus cuotas.",
        ],
    ],
    [3100, 6260],
)

# --------------------------------------------------------------------------- 17
h1("17. Novedades de la versión 0.6.9")
p(
    "Esta versión no añade pantallas nuevas: arregla cosas que podían dar problemas "
    "silenciosos. Lo que vas a notar es esto:"
)
b(
    "**Tus datos siempre en el mismo sitio.** El programa decide si guardarlos junto al "
    "ejecutable (portable) o en la carpeta de datos, y si encuentra datos antiguos junto al "
    "programa los copia para que no se pierdan. Puedes forzar la carpeta con la variable "
    "`GESTION_ASOCIACIONES_DATOS` (solo para quien te dé soporte técnico)."
)
b(
    "**Ya no se cierra de golpe si algo falla al arrancar.** Se abre con un aviso en rojo que "
    "explica el problema en español, y deja escrita la explicación en `error_arranque.log`."
)
b(
    "**Las cuotas no se duplican.** Aunque pulses dos veces «Generar cuotas periodo», no "
    "aparecen cuotas repetidas ni se pisan las ya pagadas. Si venías de una versión anterior "
    "con duplicados, se unificaron al abrir el programa por primera vez, guardando el pago y "
    "el recibo que existieran."
)
b(
    "**Cobrar y conciliar es más seguro.** El cobro de una cuota, su recibo y su asiento en "
    "Contabilidad se escriben juntos: si algo falla, no queda a medias. Una fecha de pago que "
    "no se entiende se avisa en lugar de guardarse mal."
)
b(
    "**Copias de seguridad fiables.** Las copias se hacen sobre una foto coherente de la base "
    "de datos, se restauran solo si están bien, y antes de restaurar se guarda una copia de "
    "lo que hubiera."
)
b(
    "**Cuentas cuadradas.** Los importes se redondean a dos decimales y en el balance «Saldo "
    "en la cuenta» y «Resultado del libro» se muestran por separado, sin sumarse."
)
b(
    "**Mejor lectura de los ficheros del banco.** Fechas e importes se entienden en los "
    "formatos habituales (con coma o con punto, día-mes-año o año-mes-día)."
)
b(
    "**Nombres en español en la sección de copias.** Ahora los botones dicen «Copia de la base "
    "de datos», «Copia completa (.zip)», «Restaurar copia», «Listar copias» y «Compactar base "
    "de datos», y la caja de la ruta se rellena sola con el nombre de la copia de hoy."
)
b(
    "**El ejercicio que se propone para cerrar es el año en curso**, no uno fijo."
)
b(
    "**Los documentos se abren con la aplicación de tu ordenador** (visor de PDF, navegador, "
    "hoja de cálculo) sin abrir ventanas raras del sistema."
)

# --------------------------------------------------------------------------- 18
h1("18. Referencia rápida")
tabla(
    [
        ["Sección", "Acción principal", "Qué ocurre"],
        ["Configuración", "Guardar configuración", "Nombre, NIF/CIF, logo y carpetas de PDF en vigor"],
        ["Socios", "Guardar socio", "Alta o cambios; el nombre se actualiza también en sus cuotas"],
        ["Socios", "Estado = Inactivo o Suspension", "No se le generan cuotas nuevas, se conserva su historial"],
        ["Cuotas", "Generar cuotas periodo", "Crean solo las cuotas que faltan, sin duplicar"],
        ["Cuotas", "Marcar pagada", "Fecha de pago, número de recibo único y asiento en Contabilidad"],
        ["Cuotas", "Recibo", "Recibo en la carpeta `recibos`, se abre para imprimir"],
        ["Contabilidad", "Añadir partida", "Apunte con importe a dos decimales, con proyecto opcional"],
        ["Contabilidad", "Cerrar ejercicio", "Foto del año y bloqueo de apuntes en ese año"],
        ["Contabilidad", "Reabrir", "Vuelve a permitir corregir un año cerrado"],
        ["Bancos", "Importar", "Entrada de extracto CSV o Norma 43, sin duplicados"],
        ["Bancos", "Conciliar con cuota", "Cuota marcada como pagada y movimiento relacionado"],
        ["Bancos", "Ignorar movimiento", "Se aparta del cálculo sin borrarlo (se puede deshacer)"],
        ["Subvenciones", "+ Nueva subvención", "Expediente con plazos, importes y estado"],
        ["Subvenciones", "Alerta del banner", "Selecciona el expediente y carga su resumen y pestañas"],
        ["Subvenciones", "Generar memoria HTML", "Guarda la memoria, muestra vista previa y permite copiar o imprimir"],
        ["Actividades", "Asignar monitor", "Revisa titulación, certificado y seguro antes de asignar"],
        ["Actividades", "Generar borrador municipal", "Texto listo para presentar, en `tramites_municipales`"],
        ["Informes", "Generar informe", "Fichero en `informes` y entrada en el historial"],
        ["Backups y DB", "Copia de la base de datos", "Copia .db con el nombre de la fecha de hoy"],
        ["Backups y DB", "Copia completa (.zip)", "Base de datos + PDF de actas y comunicados"],
        ["Backups y DB", "Restaurar copia", "Primero guarda una copia de seguridad y luego restaura"],
        ["Backups y DB", "Compactar base de datos", "Fichero de datos ordenado y más pequeño"],
    ],
    [1900, 2500, 4960],
)

p("Manual actualizado para la versión 0.6.9 del programa.")

documento(
    B,
    titulo="Manual de usuario completo — Gestor de Asociación 0.6.9",
    ruta_destino=str(RAIZ / "docs" / "Manual de usuario completo.docx"),
)
print("hecho:", len(B), "bloques")
