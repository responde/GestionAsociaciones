use crate::*;
use chrono::{DateTime, Datelike, Local, NaiveDate, Utc};
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use zip::ZipArchive;

pub struct Database {
    conn: Connection,
    base_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupInfo {
    pub nombre: String,
    pub ruta: String,
    pub formato: String,
    pub tamano_bytes: u64,
    pub modificado_en: String,
    pub integridad_ok: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct MovimientoNorma43Draft {
    pub fecha: String,
    pub concepto: String,
    pub ordenante: Option<String>,
    pub referencia_externa: Option<String>,
    pub importe: f64,
    pub tipo: String,
}

fn hoy_iso() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn clean_opt_string(s: &str) -> Option<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn clean_opt_option_string(opt: &Option<String>) -> Option<String> {
    opt.as_ref().and_then(|s| clean_opt_string(s))
}

fn fnv1a_64_update(mut hash: u64, bytes: &[u8]) -> u64 {
    const PRIME: u64 = 0x0000_0100_0000_01B3;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

fn calcular_fingerprint(
    fecha: &str,
    tipo: &str,
    importe: f64,
    referencia_externa: Option<&str>,
    concepto: &str,
) -> String {
    let centimos = (importe.abs() * 100.0).round() as i64;
    let concepto_norm = concepto
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let ref_norm = referencia_externa.unwrap_or("").trim().to_lowercase();
    let payload = format!(
        "{}|{}|{}|{}|{}",
        fecha.trim(),
        tipo.trim().to_lowercase(),
        centimos,
        ref_norm,
        concepto_norm
    );
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    hash = fnv1a_64_update(hash, payload.as_bytes());
    format!("fp_{:016x}", hash)
}

fn parsear_linea_csv(linea: &str, sep: char) -> Vec<String> {
    let mut campos = Vec::new();
    let mut actual = String::new();
    let mut en_comillas = false;
    let mut chars = linea.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '"' {
            if en_comillas && chars.peek() == Some(&'"') {
                actual.push('"');
                chars.next();
            } else {
                en_comillas = !en_comillas;
            }
        } else if c == sep && !en_comillas {
            campos.push(actual.trim().to_string());
            actual.clear();
        } else {
            actual.push(c);
        }
    }
    campos.push(actual.trim().to_string());
    campos
}

/// Redondea a céntimos para que los totales no arrastren decimales sueltos.
fn redondear_dos(valor: f64) -> f64 {
    if !valor.is_finite() {
        return 0.0;
    }
    (valor * 100.0).round() / 100.0
}

/// Pasa una fecha escrita por una persona al formato que se guarda en la base de
/// datos (AAAA-MM-DD). Acepta DD/MM/AAAA y DD-MM-AAAA, que es lo que se suele
/// teclear; si no se entiende, devuelve None y el filtro no se aplica.
fn fecha_a_iso(texto: &str) -> Option<String> {
    let limpio = texto.trim();
    if limpio.is_empty() {
        return None;
    }
    for formato in ["%Y-%m-%d", "%d/%m/%Y", "%d-%m-%Y", "%d.%m.%Y"] {
        if let Ok(f) = chrono::NaiveDate::parse_from_str(limpio, formato) {
            return Some(f.format("%Y-%m-%d").to_string());
        }
    }
    None
}

/// Año al que pertenece una fecha escrita en cualquiera de los formatos que
/// entiende el programa. Antes se tomaba lo primero de la cadena, así que una
/// fecha al estilo `05/01/2027` daba como ejercicio el día (5).
fn anio_de_fecha(texto: &str) -> Option<i32> {
    if let Some(iso) = fecha_a_iso(texto) {
        return iso.get(..4).and_then(|a| a.parse::<i32>().ok());
    }
    texto
        .split('-')
        .next()
        .and_then(|a| a.trim().parse::<i32>().ok())
}

/// Año en curso, para el caso de una fecha de fecha que no se pueda leer.
fn anio_actual() -> i32 {
    Local::now().date_naive().year()
}

/// Lee un importe escrito como lo dan los bancos españoles: `1.234,56`, `12,5`,
/// `1234` o `12.34` (con punto decimal). Devuelve None si no es un número, en
/// lugar de quedarse en 0 como hacía antes, que vaciaba el importe del movimiento.
fn importe_a_f64(texto: &str) -> Option<f64> {
    let limpio = texto
        .trim()
        .replace('\u{a0}', "")
        .replace(" ", "")
        .replace('€', "")
        .replace("EUR", "");
    if limpio.is_empty() {
        return None;
    }
    let tiene_coma = limpio.contains(',');
    let tiene_punto = limpio.contains('.');
    let normalizado = if tiene_coma && tiene_punto {
        // El separador decimal es el último de los dos que aparece.
        if limpio.rfind(',') > limpio.rfind('.') {
            limpio.replace('.', "").replace(',', ".")
        } else {
            limpio.replace(',', "")
        }
    } else if tiene_coma {
        limpio.replace(',', ".")
    } else {
        limpio
    };
    match normalizado.parse::<f64>() {
        Ok(v) if v.is_finite() => Some(v),
        _ => None,
    }
}

/// Divide un CSV en registros teniendo en cuenta que un campo entre comillas
/// puede llevar saltos de línea dentro (así se exportan los textos largos).
fn dividir_registros_csv(texto: &str) -> Vec<String> {
    let mut registros = Vec::new();
    let mut actual = String::new();
    let mut en_comillas = false;
    for c in texto.chars() {
        match c {
            '"' => {
                en_comillas = !en_comillas;
                actual.push(c);
            }
            '\n' if !en_comillas => {
                registros.push(actual.trim_end_matches('\r').to_string());
                actual.clear();
            }
            _ => actual.push(c),
        }
    }
    if !actual.trim().is_empty() {
        registros.push(actual);
    }
    registros
}

fn table_exists(conn: &Connection, table: &str) -> Result<bool, rusqlite::Error> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        params![table],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

fn table_columns(conn: &Connection, table: &str) -> Result<HashSet<String>, rusqlite::Error> {
    let sql = format!("PRAGMA table_info({})", table);
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![], |row| row.get::<_, String>(1))?;
    let mut cols = HashSet::new();
    for col in rows {
        cols.insert(col?);
    }
    Ok(cols)
}

fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<(), rusqlite::Error> {
    let cols = table_columns(conn, table)?;
    if !cols.contains(column) {
        let sql = format!("ALTER TABLE {} ADD COLUMN {} {}", table, column, definition);
        conn.execute(&sql, params![])?;
    }
    Ok(())
}

pub fn parsear_norma43(contenido: &str) -> Vec<MovimientoNorma43Draft> {
    let mut movs: Vec<MovimientoNorma43Draft> = Vec::new();

    for raw in contenido.lines() {
        let linea = raw.trim_end_matches('\r');
        if linea.len() < 48 {
            continue;
        }
        let codigo = &linea[0..2];
        match codigo {
            "22" => {
                let f_raw = linea.get(27..33).unwrap_or("").trim();
                let fecha = if f_raw.len() == 6 {
                    format!("20{}-{}-{}", &f_raw[0..2], &f_raw[2..4], &f_raw[4..6])
                } else {
                    f_raw.to_string()
                };
                let signo = linea.get(47..48).unwrap_or("2");
                let tipo = if signo == "1" { "Salida" } else { "Entrada" }.to_string();
                let centimos = linea
                    .get(48..62)
                    .unwrap_or("0")
                    .trim()
                    .parse::<f64>()
                    .unwrap_or(0.0);
                let importe = centimos / 100.0;
                let ref_doc = linea.get(62..72).unwrap_or("").trim().to_string();
                let concepto = linea.get(76..).unwrap_or("").trim().to_string();

                movs.push(MovimientoNorma43Draft {
                    fecha,
                    concepto,
                    ordenante: None,
                    referencia_externa: if ref_doc.is_empty() {
                        None
                    } else {
                        Some(ref_doc)
                    },
                    importe,
                    tipo,
                });
            }
            "23" => {
                if let Some(actual) = movs.last_mut() {
                    let extra = linea.get(4..).unwrap_or("").trim();
                    if !extra.is_empty() {
                        if !actual.concepto.is_empty() {
                            actual.concepto.push(' ');
                        }
                        actual.concepto.push_str(extra);
                        if actual.ordenante.is_none() && extra.len() >= 4 {
                            actual.ordenante = Some(extra.to_string());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    movs
}

/// Ajustes que se aplican al abrir la base de datos:
///
/// * modo WAL: si el equipo se apaga de golpe se pierden menos cambios y la base
///   de datos se bloquea menos tiempo. A cambio aparecen los ficheros
///   `asociacion.db-wal` y `asociacion.db-shm` junto a la base de datos: no hay
///   que borrarlos con la aplicación abierta y hay que tenerlos en cuenta al
///   copiar o restaurar la base de datos.
/// * claves foráneas: sin esto SQLite admite apuntes que apuntan a un socio o a
///   una cuota inexistente, y luego los totales salen mal.
fn configurar_conexion(conn: &Connection, db_path: &Path) {
    if let Err(e) = conn.pragma_update(None, "journal_mode", "WAL") {
        eprintln!(
            "[gestión de asociación] No se ha podido activar el modo WAL en {} ({}).",
            db_path.display(),
            e
        );
    }
    if let Err(e) = conn.pragma_update(None, "foreign_keys", "ON") {
        eprintln!(
            "[gestión de asociación] No se han podido activar las claves foráneas en {} ({}).",
            db_path.display(),
            e
        );
    }
}

/// Ficheros que SQLite crea junto a la base de datos en modo WAL.
fn ficheros_auxiliares_de_la_base(db_path: &Path) -> Vec<PathBuf> {
    ["-wal", "-shm"]
        .iter()
        .map(|sufijo| {
            let mut ruta = db_path.as_os_str().to_os_string();
            ruta.push(sufijo);
            PathBuf::from(ruta)
        })
        .collect()
}

/// Nombre de un fichero provisional en la misma carpeta que `destino` (en la
/// misma carpeta es donde `fs::rename` sustituye un fichero de golpe).
fn ruta_provisional(destino: &Path, prefijo: &str) -> PathBuf {
    let nombre = destino
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("asociacion.db");
    let provisional = format!("{}.{}_{}", nombre, prefijo, Utc::now().timestamp_millis());
    match destino.parent() {
        Some(padre) if !padre.as_os_str().is_empty() => padre.join(provisional),
        _ => PathBuf::from(provisional),
    }
}

impl Database {
    /// Abre (o crea, si no existe) la base de datos dentro de `base_dir`.
    pub fn new_in_dir(base_dir: PathBuf) -> Result<Self, rusqlite::Error> {
        let _ = fs::create_dir_all(&base_dir);
        let db_path = base_dir.join(crate::rutas::ARCHIVO_BD);
        let conn = Connection::open(&db_path)?;
        configurar_conexion(&conn, &db_path);
        let mut db = Database { conn, base_dir };
        db.init_schema()?;
        Ok(db)
    }

    /// Base de datos en memoria con el esquema completo, solo para pruebas.
    #[cfg(test)]
    pub(crate) fn nueva_para_pruebas() -> Result<Self, rusqlite::Error> {
        let conn = Connection::open_in_memory()?;
        configurar_conexion(&conn, Path::new(":memoria:"));
        let mut db = Database {
            conn,
            base_dir: PathBuf::from("."),
        };
        db.init_schema()?;
        Ok(db)
    }

    /// Base de datos en memoria, sin esquema, que solo se usa como reserva cuando
    /// no ha sido posible abrir la base de datos real. Ninguna consulta debe
    /// llegar a ejecutarse contra ella (ver `DbState::error_arranque`).
    pub(crate) fn nuevo_en_memoria() -> Result<Self, rusqlite::Error> {
        Ok(Database {
            conn: Connection::open_in_memory()?,
            base_dir: PathBuf::from("."),
        })
    }

    /// Directorio donde viven la base de datos y los documentos.
    pub fn base_dir(&self) -> &Path {
        self.base_dir.as_path()
    }

    /// Ejecuta `f` con las escrituras agrupadas en una transacción (usa
    /// `SAVEPOINT`, así se puede anidar). Si `f` devuelve un error se deshace todo
    /// lo que haya escrito: así no quedan, por ejemplo, cuotas pagadas sin su
    /// apunte contable o socios sin su fila en el historial.
    pub(crate) fn en_transaccion<T, E, F>(&self, f: F) -> Result<T, E>
    where
        F: FnOnce() -> Result<T, E>,
    {
        if let Err(e) = self.conn.execute_batch("SAVEPOINT gestion_asociacion") {
            // Sin transacción seguimos trabajando igual; solo perdemos la garantía
            // de deshacer los cambios a medias.
            eprintln!(
                "[gestión de asociación] No se ha podido iniciar la transacción: {}",
                e
            );
            return f();
        }
        match f() {
            Ok(valor) => {
                if let Err(e) = self.conn.execute_batch("RELEASE gestion_asociacion") {
                    eprintln!("[gestión de asociación] No se ha podido confirmar: {}", e);
                }
                Ok(valor)
            }
            Err(error) => {
                if let Err(e) = self
                    .conn
                    .execute_batch("ROLLBACK TRANSACTION TO SAVEPOINT gestion_asociacion;")
                {
                    eprintln!("[gestión de asociación] No se ha podido deshacer: {}", e);
                }
                let _ = self.conn.execute_batch("RELEASE gestion_asociacion;");
                Err(error)
            }
        }
    }

    pub fn db_path(&self) -> PathBuf {
        self.base_dir.join(crate::rutas::ARCHIVO_BD)
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.base_dir.join("backups")
    }

    fn extraer_ejercicio_iso(fecha: &str) -> Option<i32> {
        anio_de_fecha(fecha)
    }

    pub fn is_ejercicio_cerrado(&self, ejercicio: i32) -> Result<bool, String> {
        let count: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM cierres_ejercicio WHERE ejercicio = ?1",
                params![ejercicio],
                |row| row.get(0),
            )
            .map_err(|e| format!("Error comprobando cierre de ejercicio {}: {}", ejercicio, e))?;
        Ok(count > 0)
    }

    pub fn list_cierres_ejercicio(&self) -> Result<Vec<CierreEjercicio>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT ejercicio, fecha_cierre, total_ingresos, total_gastos,
                    total_cuotas_cobradas, resultado_neto, notas
             FROM cierres_ejercicio
             ORDER BY ejercicio DESC",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(CierreEjercicio {
                ejercicio: row.get(0)?,
                fecha_cierre: row.get(1)?,
                total_ingresos: row.get(2)?,
                total_gastos: row.get(3)?,
                total_cuotas_cobradas: row.get(4)?,
                resultado_neto: row.get(5)?,
                notas: row.get(6)?,
            })
        })?;
        rows.collect()
    }

    pub fn cerrar_ejercicio(
        &self,
        ejercicio: i32,
        notas: Option<String>,
    ) -> Result<CierreEjercicio, String> {
        if !(1900..=2999).contains(&ejercicio) {
            return Err("Ejercicio contable no válido".to_string());
        }
        if self.is_ejercicio_cerrado(ejercicio)? {
            return Err(format!("El ejercicio {} ya está cerrado.", ejercicio));
        }

        // El ejercicio se acota por fechas (del 1 de enero de este año al 1 de
        // enero del siguiente) en lugar de comparar el principio del texto.
        let inicio = format!("{:04}-01-01", ejercicio);
        let fin = format!("{:04}-01-01", ejercicio + 1);
        // Las cantidades se redondean a céntimos: al sumar muchos importes la
        // coma flotante deja decimales sueltos (0,1 + 0,2 = 0,30000000000000004).
        let total_ingresos: f64 = self
            .conn
            .query_row(
                "SELECT ROUND(COALESCE(SUM(importe), 0), 2)
                 FROM partidas
                 WHERE tipo = 'Ingreso' AND fecha >= ?1 AND fecha < ?2",
                params![inicio, fin],
                |row| row.get(0),
            )
            .map_err(|e| format!("Error calculando ingresos del ejercicio: {}", e))?;

        let total_gastos: f64 = self
            .conn
            .query_row(
                "SELECT ROUND(COALESCE(SUM(importe), 0), 2)
                 FROM partidas
                 WHERE tipo = 'Gasto' AND fecha >= ?1 AND fecha < ?2",
                params![inicio, fin],
                |row| row.get(0),
            )
            .map_err(|e| format!("Error calculando gastos del ejercicio: {}", e))?;

        let total_cuotas_cobradas: f64 = self
            .conn
            .query_row(
                "SELECT ROUND(COALESCE(SUM(importe), 0), 2)
                 FROM cuotas
                 WHERE estado = 'Pagada'
                   AND COALESCE(substr(fecha_pago, 1, 4), CAST(año AS TEXT)) = ?1",
                params![ejercicio.to_string()],
                |row| row.get(0),
            )
            .map_err(|e| format!("Error calculando cuotas cobradas del ejercicio: {}", e))?;

        let resultado_neto = redondear_dos(total_ingresos - total_gastos);
        let fecha_cierre = hoy_iso();
        let notas_limpias = clean_opt_option_string(&notas);

        self.conn
            .execute(
                "INSERT INTO cierres_ejercicio (
                    ejercicio, fecha_cierre, total_ingresos, total_gastos,
                    total_cuotas_cobradas, resultado_neto, notas
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    ejercicio,
                    fecha_cierre,
                    total_ingresos,
                    total_gastos,
                    total_cuotas_cobradas,
                    resultado_neto,
                    notas_limpias,
                ],
            )
            .map_err(|e| format!("Error guardando cierre del ejercicio {}: {}", ejercicio, e))?;

        Ok(CierreEjercicio {
            ejercicio,
            fecha_cierre,
            total_ingresos,
            total_gastos,
            total_cuotas_cobradas,
            resultado_neto,
            notas: notas_limpias,
        })
    }

    pub fn reabrir_ejercicio(&self, ejercicio: i32) -> Result<(), String> {
        let afectadas = self
            .conn
            .execute(
                "DELETE FROM cierres_ejercicio WHERE ejercicio = ?1",
                params![ejercicio],
            )
            .map_err(|e| format!("Error reabriendo ejercicio {}: {}", ejercicio, e))?;
        if afectadas == 0 {
            return Err(format!(
                "No existe un cierre registrado para {}.",
                ejercicio
            ));
        }
        Ok(())
    }

    fn init_schema(&mut self) -> Result<(), rusqlite::Error> {
        self.conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        self.conn.execute_batch(SCHEMA)?;
        let _ = self.conn.execute(
            "ALTER TABLE socios ADD COLUMN periodicidad_cuota INTEGER NOT NULL DEFAULT 1",
            params![],
        );
        let _ = self.conn.execute(
            "ALTER TABLE partidas ADD COLUMN proyecto_id INTEGER REFERENCES proyectos(id)",
            params![],
        );
        self.conn.execute(
            "INSERT OR IGNORE INTO configuracion_asociacion (
                id, nombre_asociacion, subtitulo_asociacion, icono_tipo,
                icono_valor, icono_data_url, directorio_actas_pdf, directorio_instancias_pdf
            ) VALUES (1, ?1, ?2, ?3, ?4, NULL, ?5, ?6)",
            params![
                "Gestor Asociación",
                "Socios, Actas e Instancias",
                "texto",
                "GA",
                "actas_asamblea",
                "instancias_organismos"
            ],
        )?;
        self.run_migrations_v020()?;
        self.run_migrations_v030()?;
        self.run_migrations_v050()?;
        self.run_migrations_v060()?;
        self.run_migrations_v069()?;
        Ok(())
    }

    fn run_migrations_v020(&self) -> Result<(), rusqlite::Error> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS contadores_recibos (
                ejercicio INTEGER PRIMARY KEY,
                ultimo_numero INTEGER NOT NULL DEFAULT 0
            );
            ",
        )?;

        if table_exists(&self.conn, "cuotas")? {
            ensure_column(&self.conn, "cuotas", "numero_recibo", "TEXT")?;
            ensure_column(&self.conn, "cuotas", "fecha_emision_recibo", "TEXT")?;
            ensure_column(&self.conn, "cuotas", "ruta_recibo_pdf", "TEXT")?;
            self.conn.execute_batch(
                "
                CREATE UNIQUE INDEX IF NOT EXISTS idx_cuotas_numero_recibo
                    ON cuotas(numero_recibo)
                    WHERE numero_recibo IS NOT NULL;
                ",
            )?;
        }

        if table_exists(&self.conn, "movimientos_bancarios")? {
            ensure_column(
                &self.conn,
                "movimientos_bancarios",
                "socio_id",
                "INTEGER REFERENCES socios(id)",
            )?;
            ensure_column(&self.conn, "movimientos_bancarios", "ordenante", "TEXT")?;
            ensure_column(
                &self.conn,
                "movimientos_bancarios",
                "referencia_externa",
                "TEXT",
            )?;
            ensure_column(
                &self.conn,
                "movimientos_bancarios",
                "estado_conciliacion",
                "TEXT NOT NULL DEFAULT 'sin_asignar'",
            )?;
        }

        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS alias_bancarios (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                patron TEXT NOT NULL UNIQUE COLLATE NOCASE,
                socio_id INTEGER NOT NULL REFERENCES socios(id) ON DELETE CASCADE,
                creado_en TEXT NOT NULL DEFAULT (datetime('now'))
            );
            ",
        )?;

        if table_exists(&self.conn, "instancias")? {
            ensure_column(
                &self.conn,
                "instancias",
                "estado",
                "TEXT NOT NULL DEFAULT 'Presentada'",
            )?;
            ensure_column(&self.conn, "instancias", "ejercicio", "INTEGER")?;
            ensure_column(&self.conn, "instancias", "expediente_ref", "TEXT")?;

            self.conn.execute_batch(
                "
                UPDATE instancias
                SET ejercicio = CAST(substr(fecha_envio, 1, 4) AS INTEGER)
                WHERE ejercicio IS NULL
                  AND fecha_envio IS NOT NULL
                  AND length(fecha_envio) >= 4;

                CREATE INDEX IF NOT EXISTS idx_instancias_estado_ejercicio
                    ON instancias(estado, ejercicio);
                ",
            )?;
        }

        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS etiquetas_instancia (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL UNIQUE COLLATE NOCASE,
                color TEXT
            );

            CREATE TABLE IF NOT EXISTS instancia_etiquetas (
                instancia_id INTEGER NOT NULL,
                etiqueta_id INTEGER NOT NULL,
                PRIMARY KEY (instancia_id, etiqueta_id),
                FOREIGN KEY (instancia_id) REFERENCES instancias(id) ON DELETE CASCADE,
                FOREIGN KEY (etiqueta_id) REFERENCES etiquetas_instancia(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS instancia_eventos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                instancia_id INTEGER NOT NULL,
                fecha TEXT NOT NULL,
                tipo TEXT NOT NULL,
                resumen TEXT NOT NULL,
                ruta_adjunto_pdf TEXT,
                creado_en TEXT NOT NULL DEFAULT (datetime('now')),
                FOREIGN KEY (instancia_id) REFERENCES instancias(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_instancia_eventos_instancia
                ON instancia_eventos(instancia_id, fecha DESC);

            CREATE TABLE IF NOT EXISTS informes_emitidos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tipo TEXT NOT NULL,
                ejercicio INTEGER,
                proyecto_id INTEGER,
                formato TEXT NOT NULL,
                ruta_archivo TEXT,
                generado_en TEXT NOT NULL DEFAULT (datetime('now'))
            );

            CREATE INDEX IF NOT EXISTS idx_informes_emitidos_fecha
                ON informes_emitidos(generado_en DESC);
            ",
        )?;

        Ok(())
    }

    fn run_migrations_v030(&self) -> Result<(), rusqlite::Error> {
        if table_exists(&self.conn, "movimientos_bancarios")? {
            ensure_column(&self.conn, "movimientos_bancarios", "fingerprint", "TEXT")?;
            ensure_column(
                &self.conn,
                "movimientos_bancarios",
                "cuota_id",
                "INTEGER REFERENCES cuotas(id)",
            )?;
            self.conn.execute_batch(
                "
                CREATE UNIQUE INDEX IF NOT EXISTS idx_mov_fingerprint
                    ON movimientos_bancarios(fingerprint)
                    WHERE fingerprint IS NOT NULL;
                ",
            )?;
        }

        if table_exists(&self.conn, "socios")? {
            ensure_column(&self.conn, "socios", "motivo_estado", "TEXT")?;
            ensure_column(&self.conn, "socios", "rgpd_consentimiento_fecha", "TEXT")?;
            ensure_column(&self.conn, "socios", "rgpd_version", "TEXT")?;
        }

        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS socio_historial_estados (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                socio_id INTEGER NOT NULL REFERENCES socios(id) ON DELETE CASCADE,
                estado_anterior TEXT,
                estado_nuevo TEXT NOT NULL,
                motivo TEXT,
                fecha TEXT NOT NULL DEFAULT (date('now'))
            );

            CREATE INDEX IF NOT EXISTS idx_socio_historial_socio
                ON socio_historial_estados(socio_id, id DESC);
            ",
        )?;

        Ok(())
    }

    fn run_migrations_v050(&self) -> Result<(), rusqlite::Error> {
        if table_exists(&self.conn, "configuracion_asociacion")? {
            ensure_column(&self.conn, "configuracion_asociacion", "nif_cif", "TEXT")?;
            ensure_column(&self.conn, "configuracion_asociacion", "direccion", "TEXT")?;
            ensure_column(
                &self.conn,
                "configuracion_asociacion",
                "asiento_automatico_cuotas",
                "INTEGER NOT NULL DEFAULT 1",
            )?;
        }

        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS reglas_conciliacion (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL,
                prioridad INTEGER NOT NULL DEFAULT 100,
                activa INTEGER NOT NULL DEFAULT 1,
                tipo_movimiento TEXT,
                patron_texto TEXT,
                importe_min REAL,
                importe_max REAL,
                accion TEXT NOT NULL,
                socio_id INTEGER REFERENCES socios(id),
                guardar_como_alias INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS cierres_ejercicio (
                ejercicio INTEGER PRIMARY KEY,
                fecha_cierre TEXT NOT NULL,
                total_ingresos REAL NOT NULL,
                total_gastos REAL NOT NULL,
                total_cuotas_cobradas REAL NOT NULL,
                resultado_neto REAL NOT NULL,
                notas TEXT
            );
            ",
        )?;

        Ok(())
    }

    pub fn update_subvencion(&self, sub: &Subvencion) -> Result<(), String> {
        if sub.id <= 0 {
            return Err("ID de subvención no válido para editar.".to_string());
        }
        let titulo = clean_opt_string(&sub.titulo)
            .ok_or_else(|| "El título de la subvención es obligatorio.".to_string())?;
        let proyecto_id = sub.proyecto_id.filter(|&id| id > 0);
        let estado = clean_opt_string(&sub.estado).unwrap_or_else(|| "Borrador".to_string());
        let tipo_conv =
            clean_opt_string(&sub.tipo_convocatoria).unwrap_or_else(|| "Municipal".to_string());
        let dias_aviso = if sub.dias_aviso >= 0 {
            sub.dias_aviso
        } else {
            15
        };

        let afectadas = self
            .conn
            .execute(
                "UPDATE subvenciones SET
                    titulo = ?1,
                    convocatoria = ?2,
                    organo_concedente = ?3,
                    expediente_ref = ?4,
                    tipo_convocatoria = ?5,
                    estado = ?6,
                    ejercicio = ?7,
                    proyecto_id = ?8,
                    importe_solicitado = ?9,
                    importe_concedido = ?10,
                    aportacion_propia = ?11,
                    limite_gastos_indirectos_pct = ?12,
                    fecha_solicitud = ?13,
                    fecha_resolucion = ?14,
                    fecha_fin_ejecucion = ?15,
                    fecha_limite_justificacion = ?16,
                    dias_aviso = ?17,
                    cuenta_bancaria_ref = ?18,
                    notas = ?19,
                    actualizado_en = datetime('now')
                 WHERE id = ?20",
                params![
                    titulo,
                    sub.convocatoria.trim(),
                    sub.organo_concedente.trim(),
                    clean_opt_option_string(&sub.expediente_ref),
                    tipo_conv,
                    estado,
                    sub.ejercicio,
                    proyecto_id,
                    sub.importe_solicitado.max(0.0),
                    sub.importe_concedido.max(0.0),
                    sub.aportacion_propia.max(0.0),
                    sub.limite_gastos_indirectos_pct,
                    clean_opt_option_string(&sub.fecha_solicitud),
                    clean_opt_option_string(&sub.fecha_resolucion),
                    clean_opt_option_string(&sub.fecha_fin_ejecucion),
                    clean_opt_option_string(&sub.fecha_limite_justificacion),
                    dias_aviso,
                    clean_opt_option_string(&sub.cuenta_bancaria_ref),
                    clean_opt_option_string(&sub.notas),
                    sub.id,
                ],
            )
            .map_err(|e| format!("Error actualizando subvención #{}: {}", sub.id, e))?;

        if afectadas == 0 {
            return Err(format!("No se encontró la subvención #{}", sub.id));
        }
        Ok(())
    }

    pub fn delete_subvencion(&self, subvencion_id: i64) -> Result<(), String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("Error iniciando transacción de borrado: {}", e))?;

        tx.execute(
            "DELETE FROM subvencion_secciones WHERE subvencion_id = ?1",
            params![subvencion_id],
        )
        .map_err(|e| format!("Error borrando secciones de subvención: {}", e))?;

        tx.execute(
            "DELETE FROM subvencion_documentos WHERE subvencion_id = ?1",
            params![subvencion_id],
        )
        .map_err(|e| format!("Error borrando documentos de subvención: {}", e))?;

        tx.execute(
            "DELETE FROM subvencion_imputaciones WHERE subvencion_id = ?1",
            params![subvencion_id],
        )
        .map_err(|e| format!("Error borrando imputaciones de subvención: {}", e))?;

        let afectadas = tx
            .execute(
                "DELETE FROM subvenciones WHERE id = ?1",
                params![subvencion_id],
            )
            .map_err(|e| format!("Error eliminando subvención #{}: {}", subvencion_id, e))?;

        if afectadas == 0 {
            return Err(format!("No se encontró la subvención #{}", subvencion_id));
        }

        tx.commit()
            .map_err(|e| format!("Error confirmando borrado de subvención: {}", e))?;
        Ok(())
    }

    pub fn delete_subvencion_documento(&self, documento_id: i64) -> Result<(), String> {
        let afectadas = self
            .conn
            .execute(
                "DELETE FROM subvencion_documentos WHERE id = ?1",
                params![documento_id],
            )
            .map_err(|e| format!("Error eliminando documento #{}: {}", documento_id, e))?;
        if afectadas == 0 {
            return Err(format!("No se encontró el documento #{}", documento_id));
        }
        Ok(())
    }

    pub fn delete_subvencion_imputacion(&self, imputacion_id: i64) -> Result<(), String> {
        let afectadas = self
            .conn
            .execute(
                "DELETE FROM subvencion_imputaciones WHERE id = ?1",
                params![imputacion_id],
            )
            .map_err(|e| format!("Error eliminando imputación #{}: {}", imputacion_id, e))?;
        if afectadas == 0 {
            return Err(format!("No se encontró la imputación #{}", imputacion_id));
        }
        Ok(())
    }

    fn run_migrations_v060(&self) -> Result<(), rusqlite::Error> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS subvenciones (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                titulo TEXT NOT NULL,
                convocatoria TEXT NOT NULL DEFAULT '',
                organo_concedente TEXT NOT NULL DEFAULT '',
                expediente_ref TEXT,
                tipo_convocatoria TEXT NOT NULL DEFAULT 'Municipal',
                estado TEXT NOT NULL DEFAULT 'Borrador',
                ejercicio INTEGER NOT NULL,
                proyecto_id INTEGER REFERENCES proyectos(id) ON DELETE SET NULL,
                importe_solicitado REAL NOT NULL DEFAULT 0.0,
                importe_concedido REAL NOT NULL DEFAULT 0.0,
                aportacion_propia REAL NOT NULL DEFAULT 0.0,
                limite_gastos_indirectos_pct REAL,
                fecha_solicitud TEXT,
                fecha_resolucion TEXT,
                fecha_fin_ejecucion TEXT,
                fecha_limite_justificacion TEXT,
                dias_aviso INTEGER NOT NULL DEFAULT 15,
                cuenta_bancaria_ref TEXT,
                notas TEXT,
                creado_en TEXT NOT NULL DEFAULT (datetime('now')),
                actualizado_en TEXT NOT NULL DEFAULT (datetime('now'))
            );

            CREATE INDEX IF NOT EXISTS idx_subvenciones_estado_ejercicio
                ON subvenciones(estado, ejercicio);

            CREATE TABLE IF NOT EXISTS subvencion_secciones (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                subvencion_id INTEGER NOT NULL REFERENCES subvenciones(id) ON DELETE CASCADE,
                clave_seccion TEXT NOT NULL,
                titulo TEXT NOT NULL,
                orden INTEGER NOT NULL DEFAULT 0,
                contenido TEXT NOT NULL DEFAULT '',
                max_caracteres INTEGER,
                actualizado_en TEXT NOT NULL DEFAULT (datetime('now')),
                UNIQUE(subvencion_id, clave_seccion)
            );

            CREATE TABLE IF NOT EXISTS subvencion_documentos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                subvencion_id INTEGER NOT NULL REFERENCES subvenciones(id) ON DELETE CASCADE,
                tipo_documento TEXT NOT NULL,
                nombre TEXT NOT NULL,
                obligatorio INTEGER NOT NULL DEFAULT 1,
                estado TEXT NOT NULL DEFAULT 'Pendiente',
                fecha_caducidad TEXT,
                ruta_archivo TEXT,
                notas TEXT,
                creado_en TEXT NOT NULL DEFAULT (datetime('now'))
            );

            CREATE INDEX IF NOT EXISTS idx_subvencion_docs_subv
                ON subvencion_documentos(subvencion_id, estado);

            CREATE TABLE IF NOT EXISTS subvencion_imputaciones (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                subvencion_id INTEGER NOT NULL REFERENCES subvenciones(id) ON DELETE CASCADE,
                partida_id INTEGER REFERENCES partidas(id) ON DELETE SET NULL,
                concepto TEXT NOT NULL,
                categoria_gasto TEXT NOT NULL DEFAULT 'Directo',
                fecha TEXT NOT NULL,
                importe_total REAL NOT NULL DEFAULT 0.0,
                importe_imputado REAL NOT NULL DEFAULT 0.0,
                justificado INTEGER NOT NULL DEFAULT 0,
                notas TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_subvencion_imp_subv
                ON subvencion_imputaciones(subvencion_id, justificado);
            ",
        )?;
        Ok(())
    }

    /// v0.6.9: una cuota por socio, mes y año + índices de las consultas más
    /// habituales.
    ///
    /// Sin esa restricción el generador de cuotas podía crear varias cuotas del
    /// mismo socio para el mismo mes (por ejemplo lanzándolo dos veces), y cada
    /// duplicado inflaba los totales de cuotas y de contabilidad.
    fn run_migrations_v069(&self) -> Result<(), rusqlite::Error> {
        if table_exists(&self.conn, "cuotas")? {
            self.eliminar_cuotas_duplicadas()?;
            self.conn.execute_batch(
                "
                CREATE UNIQUE INDEX IF NOT EXISTS idx_cuotas_socio_periodo
                    ON cuotas(socio_id, mes, año);
                CREATE INDEX IF NOT EXISTS idx_cuotas_estado_periodo
                    ON cuotas(estado, año, mes);
                CREATE INDEX IF NOT EXISTS idx_cuotas_socio
                    ON cuotas(socio_id);
                ",
            )?;
        }

        if table_exists(&self.conn, "movimientos_bancarios")? {
            self.conn.execute_batch(
                "
                CREATE INDEX IF NOT EXISTS idx_movimientos_cuota
                    ON movimientos_bancarios(cuota_id);
                CREATE INDEX IF NOT EXISTS idx_movimientos_estado
                    ON movimientos_bancarios(estado_conciliacion);
                CREATE INDEX IF NOT EXISTS idx_movimientos_fecha
                    ON movimientos_bancarios(fecha);
                ",
            )?;
        }

        if table_exists(&self.conn, "partidas")? {
            self.conn.execute_batch(
                "
                CREATE INDEX IF NOT EXISTS idx_partidas_fecha
                    ON partidas(fecha);
                CREATE INDEX IF NOT EXISTS idx_partidas_referencia
                    ON partidas(referencia);
                ",
            )?;
        }

        Ok(())
    }

    /// Deja una sola cuota por socio, mes y año. Se conserva la pagada o la que
    /// ya tiene recibo y, si todas están pendientes, la más antigua. Los
    /// movimientos del banco que apuntaban a las duplicadas se reubican en la
    /// cuota que se conserva, para no dejar referencias colgando.
    fn eliminar_cuotas_duplicadas(&self) -> Result<(), rusqlite::Error> {
        let grupos_duplicados: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM (
                SELECT socio_id, mes, año
                FROM cuotas
                GROUP BY socio_id, mes, año
                HAVING COUNT(*) > 1
             )",
            params![],
            |row| row.get(0),
        )?;
        if grupos_duplicados == 0 {
            return Ok(());
        }

        let tx = self.conn.unchecked_transaction()?;
        tx.execute_batch(
            "
            CREATE TEMP TABLE IF NOT EXISTS cuotas_repetidas (
                id INTEGER PRIMARY KEY,
                conservar INTEGER NOT NULL
            );
            DELETE FROM cuotas_repetidas;
            INSERT INTO cuotas_repetidas (id, conservar)
            SELECT id, conservar FROM (
                SELECT id,
                       FIRST_VALUE(id) OVER (
                           PARTITION BY socio_id, mes, año
                           ORDER BY (estado = 'Pagada') DESC,
                                    (numero_recibo IS NOT NULL) DESC,
                                    (fecha_pago IS NOT NULL) DESC,
                                    id ASC
                       ) AS conservar
                FROM cuotas
             )
             WHERE id <> conservar;
             ",
        )?;
        tx.execute(
            "UPDATE movimientos_bancarios
                SET cuota_id = (
                    SELECT conservar
                    FROM cuotas_repetidas
                    WHERE id = movimientos_bancarios.cuota_id
                )
              WHERE cuota_id IN (SELECT id FROM cuotas_repetidas)",
            params![],
        )?;
        let eliminadas = tx.execute(
            "DELETE FROM cuotas WHERE id IN (SELECT id FROM cuotas_repetidas)",
            [],
        )?;
        tx.execute("DROP TABLE cuotas_repetidas", params![])?;
        tx.commit()?;

        eprintln!(
            "[gestión de asociación] Se han eliminado {} cuotas duplicadas del mismo socio, mes y año.",
            eliminadas
        );
        Ok(())
    }

    // ========================================================================
    // v0.6.0: Gestión de Subvenciones y Redacción de Memorias
    // ========================================================================

    pub fn list_subvenciones(&self) -> Result<Vec<Subvencion>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT s.id, s.titulo, s.convocatoria, s.organo_concedente, s.expediente_ref,
                    s.tipo_convocatoria, s.estado, s.ejercicio, s.proyecto_id, p.nombre,
                    s.importe_solicitado, s.importe_concedido, s.aportacion_propia,
                    s.limite_gastos_indirectos_pct, s.fecha_solicitud, s.fecha_resolucion,
                    s.fecha_fin_ejecucion, s.fecha_limite_justificacion, s.dias_aviso,
                    s.cuenta_bancaria_ref, s.notas, s.creado_en, s.actualizado_en
             FROM subvenciones s
             LEFT JOIN proyectos p ON p.id = s.proyecto_id
             ORDER BY s.ejercicio DESC, s.id DESC",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(Subvencion {
                id: row.get(0)?,
                titulo: row.get(1)?,
                convocatoria: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                organo_concedente: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                expediente_ref: row.get(4)?,
                tipo_convocatoria: row
                    .get::<_, Option<String>>(5)?
                    .unwrap_or_else(|| "Municipal".to_string()),
                estado: row
                    .get::<_, Option<String>>(6)?
                    .unwrap_or_else(|| "Borrador".to_string()),
                ejercicio: row.get(7)?,
                proyecto_id: row.get(8)?,
                proyecto_nombre: row.get(9)?,
                importe_solicitado: row.get::<_, f64>(10).unwrap_or(0.0),
                importe_concedido: row.get::<_, f64>(11).unwrap_or(0.0),
                aportacion_propia: row.get::<_, f64>(12).unwrap_or(0.0),
                limite_gastos_indirectos_pct: row.get(13)?,
                fecha_solicitud: row.get(14)?,
                fecha_resolucion: row.get(15)?,
                fecha_fin_ejecucion: row.get(16)?,
                fecha_limite_justificacion: row.get(17)?,
                dias_aviso: row.get::<_, i32>(18).unwrap_or(15),
                cuenta_bancaria_ref: row.get(19)?,
                notas: row.get(20)?,
                creado_en: row.get::<_, Option<String>>(21)?.unwrap_or_default(),
                actualizado_en: row.get::<_, Option<String>>(22)?.unwrap_or_default(),
            })
        })?;
        rows.collect()
    }

    pub fn insert_subvencion(&self, sub: &Subvencion) -> Result<Subvencion, String> {
        let titulo = clean_opt_string(&sub.titulo)
            .ok_or_else(|| "El título de la subvención es obligatorio.".to_string())?;
        let proyecto_id = sub.proyecto_id.filter(|&id| id > 0);
        let estado = clean_opt_string(&sub.estado).unwrap_or_else(|| "Borrador".to_string());
        let tipo_conv =
            clean_opt_string(&sub.tipo_convocatoria).unwrap_or_else(|| "Municipal".to_string());
        let dias_aviso = if sub.dias_aviso >= 0 {
            sub.dias_aviso
        } else {
            15
        };

        self.conn
            .execute(
                "INSERT INTO subvenciones (
                    titulo, convocatoria, organo_concedente, expediente_ref,
                    tipo_convocatoria, estado, ejercicio, proyecto_id,
                    importe_solicitado, importe_concedido, aportacion_propia,
                    limite_gastos_indirectos_pct, fecha_solicitud, fecha_resolucion,
                    fecha_fin_ejecucion, fecha_limite_justificacion, dias_aviso,
                    cuenta_bancaria_ref, notas
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
                params![
                    titulo,
                    sub.convocatoria.trim(),
                    sub.organo_concedente.trim(),
                    clean_opt_option_string(&sub.expediente_ref),
                    tipo_conv,
                    estado,
                    sub.ejercicio,
                    proyecto_id,
                    sub.importe_solicitado.max(0.0),
                    sub.importe_concedido.max(0.0),
                    sub.aportacion_propia.max(0.0),
                    sub.limite_gastos_indirectos_pct,
                    clean_opt_option_string(&sub.fecha_solicitud),
                    clean_opt_option_string(&sub.fecha_resolucion),
                    clean_opt_option_string(&sub.fecha_fin_ejecucion),
                    clean_opt_option_string(&sub.fecha_limite_justificacion),
                    dias_aviso,
                    clean_opt_option_string(&sub.cuenta_bancaria_ref),
                    clean_opt_option_string(&sub.notas),
                ],
            )
            .map_err(|e| format!("Error guardando subvención: {}", e))?;

        let id = self.conn.last_insert_rowid();

        let secciones_base = [
            ("justificacion", "Justificación y necesidad", 1),
            ("objetivos", "Objetivos generales y específicos", 2),
            ("poblacion", "Población destinataria y alcance", 3),
            ("cronograma", "Cronograma y plan de trabajo", 4),
            ("indicadores", "Indicadores de evaluación e impacto", 5),
            ("difusion", "Difusión y visibilidad", 6),
        ];
        for (clave, sec_titulo, orden) in secciones_base {
            let _ = self.conn.execute(
                "INSERT OR IGNORE INTO subvencion_secciones (subvencion_id, clave_seccion, titulo, orden, contenido)
                 VALUES (?1, ?2, ?3, ?4, '')",
                params![id, clave, sec_titulo, orden],
            );
        }

        let docs_base = [
            ("Certificado", "Certificado de estar al corriente", 1),
            ("Terceros", "Ficha de alta de terceros / cuenta bancaria", 1),
            ("Memoria", "Memoria técnica y económica firmada", 1),
            ("Facturas", "Facturas, recibos y justificantes de pago", 1),
            (
                "Difusion",
                "Pruebas de difusión y fotografías de actividad",
                0,
            ),
        ];
        for (tipo_doc, nombre_doc, oblig) in docs_base {
            let _ = self.conn.execute(
                "INSERT INTO subvencion_documentos (subvencion_id, tipo_documento, nombre, obligatorio, estado)
                 VALUES (?1, ?2, ?3, ?4, 'Pendiente')",
                params![id, tipo_doc, nombre_doc, oblig],
            );
        }

        self.list_subvenciones()
            .map_err(|e| format!("Error recuperando subvención creada: {}", e))?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| "Subvención creada pero no localizada".to_string())
    }

    pub fn update_subvencion_estado(
        &self,
        id: i64,
        estado: &str,
        importe_concedido: Option<f64>,
        expediente_ref: Option<String>,
    ) -> Result<(), String> {
        let estado_limpio =
            clean_opt_string(estado).ok_or_else(|| "Estado de subvención no válido".to_string())?;
        let exp_limpio = clean_opt_option_string(&expediente_ref);
        let afectadas = self
            .conn
            .execute(
                "UPDATE subvenciones
                 SET estado = ?1,
                     importe_concedido = COALESCE(?2, importe_concedido),
                     expediente_ref = COALESCE(?3, expediente_ref),
                     actualizado_en = datetime('now')
                 WHERE id = ?4",
                params![estado_limpio, importe_concedido, exp_limpio, id],
            )
            .map_err(|e| format!("Error actualizando subvención #{}: {}", id, e))?;
        if afectadas == 0 {
            return Err(format!("No se encontró la subvención #{}", id));
        }
        Ok(())
    }

    pub fn list_subvencion_secciones(
        &self,
        subvencion_id: i64,
    ) -> Result<Vec<SubvencionSeccion>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, subvencion_id, clave_seccion, titulo, orden, contenido, max_caracteres, actualizado_en
             FROM subvencion_secciones
             WHERE subvencion_id = ?1
             ORDER BY orden ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![subvencion_id], |row| {
            Ok(SubvencionSeccion {
                id: row.get(0)?,
                subvencion_id: row.get(1)?,
                clave_seccion: row.get(2)?,
                titulo: row.get(3)?,
                orden: row.get(4)?,
                contenido: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                max_caracteres: row.get(6)?,
                actualizado_en: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
            })
        })?;
        rows.collect()
    }

    pub fn upsert_subvencion_seccion(
        &self,
        subvencion_id: i64,
        clave_seccion: &str,
        titulo: &str,
        orden: i32,
        contenido: &str,
        max_caracteres: Option<i32>,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO subvencion_secciones (
                    subvencion_id, clave_seccion, titulo, orden, contenido, max_caracteres, actualizado_en
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, datetime('now'))
                 ON CONFLICT(subvencion_id, clave_seccion) DO UPDATE SET
                    titulo = excluded.titulo,
                    orden = excluded.orden,
                    contenido = excluded.contenido,
                    max_caracteres = COALESCE(excluded.max_caracteres, subvencion_secciones.max_caracteres),
                    actualizado_en = datetime('now')",
                params![
                    subvencion_id,
                    clave_seccion.trim(),
                    titulo.trim(),
                    orden,
                    contenido,
                    max_caracteres,
                ],
            )
            .map_err(|e| format!("Error guardando sección de memoria: {}", e))?;
        Ok(())
    }

    pub fn list_subvencion_documentos(
        &self,
        subvencion_id: i64,
    ) -> Result<Vec<SubvencionDocumento>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, subvencion_id, tipo_documento, nombre, obligatorio, estado,
                    fecha_caducidad, ruta_archivo, notas, creado_en
             FROM subvencion_documentos
             WHERE subvencion_id = ?1
             ORDER BY obligatorio DESC, id ASC",
        )?;
        let rows = stmt.query_map(params![subvencion_id], |row| {
            Ok(SubvencionDocumento {
                id: row.get(0)?,
                subvencion_id: row.get(1)?,
                tipo_documento: row.get(2)?,
                nombre: row.get(3)?,
                obligatorio: row.get::<_, i64>(4).unwrap_or(1) != 0,
                estado: row
                    .get::<_, Option<String>>(5)?
                    .unwrap_or_else(|| "Pendiente".to_string()),
                fecha_caducidad: row.get(6)?,
                ruta_archivo: row.get(7)?,
                notas: row.get(8)?,
                creado_en: row.get::<_, Option<String>>(9)?.unwrap_or_default(),
            })
        })?;
        rows.collect()
    }

    pub fn upsert_subvencion_documento(&self, doc: &SubvencionDocumento) -> Result<(), String> {
        if doc.id > 0 {
            self.conn
                .execute(
                    "UPDATE subvencion_documentos
                     SET tipo_documento = ?1, nombre = ?2, obligatorio = ?3, estado = ?4,
                         fecha_caducidad = ?5, ruta_archivo = ?6, notas = ?7
                     WHERE id = ?8",
                    params![
                        doc.tipo_documento.trim(),
                        doc.nombre.trim(),
                        if doc.obligatorio { 1 } else { 0 },
                        doc.estado.trim(),
                        clean_opt_option_string(&doc.fecha_caducidad),
                        clean_opt_option_string(&doc.ruta_archivo),
                        clean_opt_option_string(&doc.notas),
                        doc.id,
                    ],
                )
                .map_err(|e| format!("Error actualizando documento de subvención: {}", e))?;
        } else {
            self.conn
                .execute(
                    "INSERT INTO subvencion_documentos (
                        subvencion_id, tipo_documento, nombre, obligatorio, estado,
                        fecha_caducidad, ruta_archivo, notas
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        doc.subvencion_id,
                        doc.tipo_documento.trim(),
                        doc.nombre.trim(),
                        if doc.obligatorio { 1 } else { 0 },
                        doc.estado.trim(),
                        clean_opt_option_string(&doc.fecha_caducidad),
                        clean_opt_option_string(&doc.ruta_archivo),
                        clean_opt_option_string(&doc.notas),
                    ],
                )
                .map_err(|e| format!("Error insertando documento de subvención: {}", e))?;
        }
        Ok(())
    }

    pub fn list_subvencion_imputaciones(
        &self,
        subvencion_id: i64,
    ) -> Result<Vec<SubvencionImputacion>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, subvencion_id, partida_id, concepto, categoria_gasto, fecha,
                    importe_total, importe_imputado, justificado, notas
             FROM subvencion_imputaciones
             WHERE subvencion_id = ?1
             ORDER BY fecha DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![subvencion_id], |row| {
            Ok(SubvencionImputacion {
                id: row.get(0)?,
                subvencion_id: row.get(1)?,
                partida_id: row.get(2)?,
                concepto: row.get(3)?,
                categoria_gasto: row
                    .get::<_, Option<String>>(4)?
                    .unwrap_or_else(|| "Directo".to_string()),
                fecha: row.get(5)?,
                importe_total: row.get::<_, f64>(6).unwrap_or(0.0),
                importe_imputado: row.get::<_, f64>(7).unwrap_or(0.0),
                justificado: row.get::<_, i64>(8).unwrap_or(0) != 0,
                notas: row.get(9)?,
            })
        })?;
        rows.collect()
    }

    pub fn insert_subvencion_imputacion(&self, imp: &SubvencionImputacion) -> Result<(), String> {
        if let Some(ej) = Self::extraer_ejercicio_iso(&imp.fecha) {
            if self.is_ejercicio_cerrado(ej)? {
                return Err(format!(
                    "El ejercicio {} está cerrado; no se pueden imputar gastos de esa fecha.",
                    ej
                ));
            }
        }
        let partida_id = imp.partida_id.filter(|&id| id > 0);
        self.conn
            .execute(
                "INSERT INTO subvencion_imputaciones (
                    subvencion_id, partida_id, concepto, categoria_gasto, fecha,
                    importe_total, importe_imputado, justificado, notas
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    imp.subvencion_id,
                    partida_id,
                    imp.concepto.trim(),
                    clean_opt_string(&imp.categoria_gasto).unwrap_or_else(|| "Directo".to_string()),
                    imp.fecha.trim(),
                    imp.importe_total.max(0.0),
                    imp.importe_imputado.max(0.0),
                    if imp.justificado { 1 } else { 0 },
                    clean_opt_option_string(&imp.notas),
                ],
            )
            .map_err(|e| format!("Error guardando imputación de subvención: {}", e))?;
        Ok(())
    }

    pub fn get_resumen_subvencion(&self, subvencion_id: i64) -> Result<ResumenSubvencion, String> {
        let (
            importe_solicitado,
            importe_concedido,
            aportacion_propia,
            limite_ind_pct,
            fecha_limite,
            dias_aviso,
        ): (f64, f64, f64, Option<f64>, Option<String>, i32) = self
            .conn
            .query_row(
                "SELECT importe_solicitado, importe_concedido, aportacion_propia,
                        limite_gastos_indirectos_pct, fecha_limite_justificacion, dias_aviso
                 FROM subvenciones WHERE id = ?1",
                params![subvencion_id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get::<_, i32>(5).unwrap_or(15),
                    ))
                },
            )
            .map_err(|e| format!("Subvención #{} no encontrada: {}", subvencion_id, e))?;

        let imputaciones = self
            .list_subvencion_imputaciones(subvencion_id)
            .map_err(|e| format!("Error leyendo imputaciones: {}", e))?;

        let total_imputado: f64 = imputaciones.iter().map(|i| i.importe_imputado).sum();
        let total_justificado: f64 = imputaciones
            .iter()
            .filter(|i| i.justificado)
            .map(|i| i.importe_imputado)
            .sum();
        let gastos_indirectos_imputados: f64 = imputaciones
            .iter()
            .filter(|i| i.categoria_gasto.eq_ignore_ascii_case("Indirecto"))
            .map(|i| i.importe_imputado)
            .sum();

        let base_referencia = if importe_concedido > 0.0 {
            importe_concedido
        } else {
            importe_solicitado
        };
        let pendiente_justificar = (base_referencia - total_justificado).max(0.0);

        let exceso_indirectos = match limite_ind_pct {
            Some(pct) if pct >= 0.0 => {
                let tope = base_referencia * (pct / 100.0);
                (gastos_indirectos_imputados - tope).max(0.0)
            }
            _ => 0.0,
        };

        let docs = self
            .list_subvencion_documentos(subvencion_id)
            .map_err(|e| format!("Error leyendo documentos: {}", e))?;
        let docs_obligatorios_total = docs.iter().filter(|d| d.obligatorio).count() as i64;
        let docs_obligatorios_ok = docs
            .iter()
            .filter(|d| d.obligatorio && d.estado.eq_ignore_ascii_case("Presentado"))
            .count() as i64;

        let hoy = Local::now().date_naive();
        let dias_hasta_justificacion = fecha_limite.as_deref().and_then(|f| {
            NaiveDate::parse_from_str(f.trim(), "%Y-%m-%d")
                .ok()
                .map(|d| (d - hoy).num_days())
        });
        let alerta_plazo = dias_hasta_justificacion
            .map(|d| d <= dias_aviso as i64)
            .unwrap_or(false);

        Ok(ResumenSubvencion {
            subvencion_id,
            importe_solicitado,
            importe_concedido,
            aportacion_propia,
            total_imputado,
            total_justificado,
            pendiente_justificar,
            gastos_indirectos_imputados,
            exceso_indirectos,
            docs_obligatorios_ok,
            docs_obligatorios_total,
            dias_hasta_justificacion,
            alerta_plazo,
        })
    }

    pub fn generar_memoria_subvencion_html(&self, subvencion_id: i64) -> Result<String, String> {
        let sub = self
            .list_subvenciones()
            .map_err(|e| format!("Error cargando subvención: {}", e))?
            .into_iter()
            .find(|s| s.id == subvencion_id)
            .ok_or_else(|| format!("Subvención #{} no encontrada", subvencion_id))?;

        let cfg = self.get_configuracion().unwrap_or_default();
        let secciones = self
            .list_subvencion_secciones(subvencion_id)
            .map_err(|e| format!("Error cargando secciones: {}", e))?;
        let resumen = self.get_resumen_subvencion(subvencion_id)?;

        let dir_memorias = self.base_dir.join("memorias_subvenciones");
        fs::create_dir_all(&dir_memorias)
            .map_err(|e| format!("No se pudo crear carpeta de memorias: {}", e))?;

        let file_name = format!(
            "memoria_subvencion_{}_{}.html",
            subvencion_id,
            Local::now().format("%Y%m%d_%H%M%S")
        );
        let ruta_doc = dir_memorias.join(&file_name);

        let bloques_html = secciones
            .iter()
            .map(|sec| {
                format!(
                    "<div class=\"box\"><h3>{}</h3><p>{}</p></div>",
                    escape_html(&sec.titulo),
                    escape_html(&sec.contenido).replace('\n', "<br>")
                )
            })
            .collect::<Vec<_>>()
            .join("");

        let nif_texto = cfg
            .nif_cif
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Pendiente");

        let html = format!(
            "<!doctype html><html lang=\"es\"><head><meta charset=\"utf-8\"><title>Memoria — {}</title>\
             <style>body{{font-family:system-ui,sans-serif;max-width:840px;margin:2rem auto;color:#18222f;}}\
             h1{{border-bottom:2px solid #1f5fa5;padding-bottom:.4rem;}}\
             .box{{border:1px solid #d9e1e8;border-radius:8px;padding:1rem;margin:1rem 0;}}\
             .grid{{display:grid;grid-template-columns:repeat(3,1fr);gap:.75rem;}}\
             @media print{{.no-print{{display:none;}}}}</style></head><body>\
             <div class=\"no-print\" style=\"margin-bottom:1rem;\"><button onclick=\"window.print()\">Imprimir / Guardar PDF</button></div>\
             <h1>{}</h1>\
             <p><strong>Entidad:</strong> {} (NIF/CIF: {}) · <strong>Ejercicio:</strong> {} · <strong>Estado:</strong> {}</p>\
             <p><strong>Convocatoria:</strong> {} · <strong>Órgano:</strong> {} · <strong>Expediente:</strong> {}</p>\
             <div class=\"box grid\">\
             <div><strong>Solicitado:</strong> {:.2} €</div>\
             <div><strong>Concedido:</strong> {:.2} €</div>\
             <div><strong>Aportación propia:</strong> {:.2} €</div>\
             <div><strong>Imputado:</strong> {:.2} €</div>\
             <div><strong>Justificado:</strong> {:.2} €</div>\
             <div><strong>Pendiente justificar:</strong> {:.2} €</div>\
             </div>{}</body></html>",
            escape_html(&sub.titulo),
            escape_html(&sub.titulo),
            escape_html(&cfg.nombre_asociacion),
            escape_html(nif_texto),
            sub.ejercicio,
            escape_html(&sub.estado),
            escape_html(&sub.convocatoria),
            escape_html(&sub.organo_concedente),
            escape_html(sub.expediente_ref.as_deref().unwrap_or("Pendiente")),
            resumen.importe_solicitado,
            resumen.importe_concedido,
            resumen.aportacion_propia,
            resumen.total_imputado,
            resumen.total_justificado,
            resumen.pendiente_justificar,
            bloques_html,
        );

        fs::write(&ruta_doc, html.as_bytes())
            .map_err(|e| format!("Error escribiendo memoria HTML: {}", e))?;

        Ok(ruta_doc.to_string_lossy().to_string())
    }

    pub fn asiento_automatico_cuota_activo(&self) -> bool {
        self.conn
            .query_row(
                "SELECT COALESCE(asiento_automatico_cuotas, 1) FROM configuracion_asociacion WHERE id = 1",
                params![],
                |row| row.get::<_, i64>(0),
            )
            .map(|v| v != 0)
            .unwrap_or(true)
    }

    pub fn registrar_partida_cuota_si_activa(
        &self,
        cuota_id: i64,
        fecha_pago: &str,
        referencia_recibo: &str,
    ) -> Result<bool, String> {
        if !self.asiento_automatico_cuota_activo() {
            return Ok(false);
        }

        let ref_cuota = format!("CUOTA-{}", cuota_id);
        let ya_existe: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM partidas WHERE referencia IN (?1, ?2)",
                params![ref_cuota, referencia_recibo],
                |row| row.get(0),
            )
            .map_err(|e| format!("Error comprobando asiento previo: {}", e))?;

        if ya_existe > 0 {
            return Ok(false);
        }

        let (socio_nombre, importe, mes, ano): (String, f64, i32, i32) = self
            .conn
            .query_row(
                "SELECT socio_nombre, importe, mes, año FROM cuotas WHERE id = ?1",
                params![cuota_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .map_err(|e| format!("Cuota no encontrada para asiento: {}", e))?;

        let partida = Partida {
            id: 0,
            fecha: fecha_pago.to_string(),
            descripcion: format!("Cobro cuota {:02}/{} — {}", mes, ano, socio_nombre),
            importe,
            tipo: TipoPartida::Ingreso,
            referencia: Some(ref_cuota),
            proyecto_id: None,
            proyecto_nombre: None,
        };

        self.insert_partida(&partida)?;
        Ok(true)
    }

    pub fn asignar_numero_recibo(&self, ejercicio: i32) -> Result<String, rusqlite::Error> {
        // Con `SAVEPOINT` (en lugar de `BEGIN`) se puede llamar desde otra
        // operación que ya esté dentro de una transacción, como la conciliación.
        self.en_transaccion(|| {
            self.conn.execute(
                "INSERT INTO contadores_recibos (ejercicio, ultimo_numero)
                 VALUES (?1, 0)
                 ON CONFLICT(ejercicio) DO NOTHING",
                params![ejercicio],
            )?;
            self.conn.execute(
                "UPDATE contadores_recibos
                 SET ultimo_numero = ultimo_numero + 1
                 WHERE ejercicio = ?1",
                params![ejercicio],
            )?;
            let numero: i64 = self.conn.query_row(
                "SELECT ultimo_numero FROM contadores_recibos WHERE ejercicio = ?1",
                params![ejercicio],
                |row| row.get(0),
            )?;
            Ok(format!("REC-{}-{:04}", ejercicio, numero))
        })
    }

    /// Copia la base de datos a `ruta_destino` (si es un nombre suelto se guarda
    /// en la carpeta de backups) y devuelve la ruta final utilizada.
    pub fn crear_backup(&self, ruta_destino: &str) -> Result<String, String> {
        let trimmed = ruta_destino.trim();
        if trimmed.is_empty() {
            return Err("La ruta de destino del backup está vacía".to_string());
        }
        let mut destino = PathBuf::from(trimmed);
        if destino.is_relative()
            && destino
                .parent()
                .map(|p| p.as_os_str().is_empty())
                .unwrap_or(true)
        {
            destino = self.backups_dir().join(destino);
        }
        if destino.is_dir() {
            return Err("La ruta de destino es una carpeta, indica un fichero .db".to_string());
        }
        if !destino
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("db"))
            .unwrap_or(false)
        {
            return Err(format!(
                "El fichero de backup debe terminar en .db: {}",
                destino.display()
            ));
        }
        if let Some(parent) = destino.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("No se pudo crear el directorio de backup: {}", e))?;
            }
        }

        // Primero se escriben los datos en un fichero provisional y al final se
        // coloca en su sitio: si algo falla (disco lleno, ruta sin permisos...) el
        // backup anterior sigue intacto.
        let temporal = ruta_provisional(&destino, "backup_tmp");
        let _ = fs::remove_file(&temporal);
        let resultado = (|| -> Result<(), String> {
            self.conn
                .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
                .map_err(|e| format!("Error consolidando la base de datos: {}", e))?;
            // `VACUUM INTO` copia la base de datos sin bloquear el uso del programa.
            let mut stmt = self
                .conn
                .prepare_cached("VACUUM INTO ?1")
                .map_err(|e| format!("Error preparando la copia: {}", e))?;
            stmt.execute(params![temporal.to_string_lossy().as_ref()])
                .map_err(|e| format!("Error creando el backup: {}", e))?;
            Ok(())
        })();
        match resultado {
            Ok(()) => {
                fs::rename(&temporal, &destino).map_err(|e| {
                    let _ = fs::remove_file(&temporal);
                    format!("No se pudo colocar el fichero de backup: {}", e)
                })?;
                Ok(destino.to_string_lossy().to_string())
            }
            Err(e) => {
                let _ = fs::remove_file(&temporal);
                Err(e)
            }
        }
    }

    pub fn listar_backups(
        &self,
        carpeta_opcional: Option<&str>,
    ) -> Result<Vec<BackupInfo>, String> {
        let dir = match carpeta_opcional.map(str::trim).filter(|s| !s.is_empty()) {
            Some(r) => PathBuf::from(r),
            None => self.backups_dir(),
        };
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let entries = fs::read_dir(&dir)
            .map_err(|e| format!("No se pudo leer la carpeta de backups: {}", e))?;

        let mut lista = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            if ext != "db" && ext != "zip" {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let modificado_en = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| {
                    DateTime::<Local>::from(UNIX_EPOCH + d)
                        .format("%Y-%m-%d %H:%M:%S")
                        .to_string()
                })
                .unwrap_or_default();

            let integridad_ok = if ext == "db" {
                Connection::open(&path)
                    .and_then(|c| {
                        c.query_row("PRAGMA integrity_check;", params![], |r| {
                            r.get::<_, String>(0)
                        })
                    })
                    .map(|v| v.eq_ignore_ascii_case("ok"))
                    .ok()
            } else {
                None
            };

            lista.push(BackupInfo {
                nombre: path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                ruta: path.to_string_lossy().to_string(),
                formato: ext,
                tamano_bytes: meta.len(),
                modificado_en,
                integridad_ok,
            });
        }

        lista.sort_by(|a, b| {
            b.modificado_en
                .cmp(&a.modificado_en)
                .then_with(|| a.nombre.cmp(&b.nombre))
        });
        Ok(lista)
    }

    pub fn eliminar_backup(&self, ruta_archivo: &str) -> Result<(), String> {
        let path = PathBuf::from(ruta_archivo.trim());
        if !path.exists() || !path.is_file() {
            return Err("El fichero de backup no existe".to_string());
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if ext != "db" && ext != "zip" {
            return Err("Solo se pueden eliminar ficheros de backup .db o .zip".to_string());
        }
        fs::remove_file(&path).map_err(|e| format!("No se pudo eliminar el backup: {}", e))
    }

    pub fn restaurar_backup(&mut self, ruta_origen: &str) -> Result<(), String> {
        let origen = PathBuf::from(ruta_origen.trim());
        if !origen.exists() || !origen.is_file() {
            return Err(format!("El fichero de backup no existe: {}", ruta_origen));
        }

        let ext = origen
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if ext != "zip" && ext != "db" {
            return Err(format!(
                "El backup debe ser un fichero .db o .zip: {}",
                ruta_origen
            ));
        }

        let (origen_db, temp_extraido) = if ext == "zip" {
            let file = File::open(&origen)
                .map_err(|e| format!("No se pudo abrir el ZIP de backup: {}", e))?;
            let mut archive =
                ZipArchive::new(file).map_err(|e| format!("El fichero ZIP no es válido: {}", e))?;
            let mut entry = archive
                .by_name("asociacion.db")
                .map_err(|e| format!("El ZIP no contiene asociacion.db: {}", e))?;
            let mut buf = Vec::new();
            entry
                .read_to_end(&mut buf)
                .map_err(|e| format!("Error leyendo asociacion.db del ZIP: {}", e))?;
            let temp_path = std::env::temp_dir().join(format!(
                "restore_asociacion_{}_{}.db",
                std::process::id(),
                Utc::now().timestamp_millis()
            ));
            fs::write(&temp_path, &buf)
                .map_err(|e| format!("Error escribiendo DB temporal desde ZIP: {}", e))?;
            (temp_path.clone(), Some(temp_path))
        } else {
            (origen, None)
        };

        let cand_res = Connection::open(&origen_db).and_then(|cand_conn| {
            let integrity: String =
                cand_conn.query_row("PRAGMA integrity_check;", params![], |row| row.get(0))?;
            Ok(integrity)
        });

        let integrity = match cand_res {
            Ok(v) => v,
            Err(e) => {
                if let Some(t) = temp_extraido {
                    let _ = fs::remove_file(t);
                }
                return Err(format!("Error verificando integridad del backup: {}", e));
            }
        };

        if !integrity.eq_ignore_ascii_case("ok") {
            if let Some(t) = temp_extraido {
                let _ = fs::remove_file(t);
            }
            return Err(format!("El backup falló integrity_check: {}", integrity));
        }

        let destino = self.db_path();
        if let Some(parent) = destino.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("No se pudo crear el directorio de datos: {}", e))?;
        }

        // Copia de la base actual por si la restauración se tuerce a mitad de camino.
        let pre_backup = destino.with_extension(format!(
            "pre_restore_{}.bak",
            Utc::now().format("%Y%m%d_%H%M%S")
        ));
        if destino.exists() {
            let _ = fs::copy(&destino, &pre_backup);
        }

        // Se copia a un fichero provisional de la misma carpeta y después se
        // sustituye de golpe, con la base ya cerrada: así una copia interrumpida
        // (disco lleno, programa caído) no puede dejar la base inservible.
        let temporal = ruta_provisional(&destino, "restore_tmp");
        let _ = fs::remove_file(&temporal);
        let copia = fs::copy(&origen_db, &temporal);
        if let Some(t) = temp_extraido {
            let _ = fs::remove_file(t);
        }
        copia.map_err(|e| {
            let _ = fs::remove_file(&temporal);
            format!("Error al copiar el fichero de backup: {}", e)
        })?;

        // Cerrar la conexión antes de tocar el fichero (soltar la conexión
        // anterior abriendo una provisional en memoria).
        self.conn = Connection::open_in_memory()
            .map_err(|e| format!("Error cerrando la base de datos: {}", e))?;
        for auxiliar in ficheros_auxiliares_de_la_base(&destino) {
            let _ = fs::remove_file(&auxiliar);
        }

        if let Err(e) = fs::rename(&temporal, &destino) {
            let _ = fs::remove_file(&temporal);
            self.conn = Connection::open(&destino)
                .map_err(|e2| format!("Error reabriendo la base de datos: {}", e2))?;
            configurar_conexion(&self.conn, &destino);
            return Err(format!("No se pudo sustituir la base de datos: {}", e));
        }

        let abierta = Connection::open(&destino).inspect(|conn| {
            configurar_conexion(conn, &destino);
        });
        self.conn = match abierta {
            Ok(conn) => conn,
            Err(e) => {
                // La base restaurada no se puede abrir: recuperamos la copia previa.
                let _ = fs::remove_file(&destino);
                for auxiliar in ficheros_auxiliares_de_la_base(&destino) {
                    let _ = fs::remove_file(&auxiliar);
                }
                if pre_backup.exists() {
                    let _ = fs::rename(&pre_backup, &destino);
                }
                self.conn = Connection::open(&destino).map_err(|e2| {
                    format!(
                        "Error al restaurar ({}); no se pudo recuperar la base anterior, que está en {}: {}",
                        e,
                        pre_backup.display(),
                        e2
                    )
                })?;
                configurar_conexion(&self.conn, &destino);
                return Err(format!(
                    "La base de datos restaurada no se pudo abrir; se ha recuperado la anterior (copia en {})",
                    pre_backup.display()
                ));
            }
        };

        self.init_schema()
            .map_err(|e| format!("Error al verificar el esquema: {}", e))?;
        Ok(())
    }

    pub fn desfragmentar_db(&self) -> Result<(), rusqlite::Error> {
        self.conn.execute_batch("VACUUM; PRAGMA optimize;")?;
        Ok(())
    }

    pub fn get_configuracion(&self) -> Result<ConfiguracionAsociacion, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT nombre_asociacion, nif_cif, subtitulo_asociacion, icono_tipo,
                    icono_valor, icono_data_url, directorio_actas_pdf, directorio_instancias_pdf
             FROM configuracion_asociacion
             WHERE id = 1",
        )?;
        let mut rows = stmt.query(params![])?;
        if let Some(row) = rows.next()? {
            Ok(ConfiguracionAsociacion {
                nombre_asociacion: row
                    .get::<_, Option<String>>(0)?
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "Gestor Asociación".to_string()),
                nif_cif: row.get(1)?,
                subtitulo_asociacion: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                icono_tipo: row
                    .get::<_, Option<String>>(3)?
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "texto".to_string()),
                icono_valor: row
                    .get::<_, Option<String>>(4)?
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "GA".to_string()),
                icono_data_url: row.get(5)?,
                directorio_actas_pdf: row
                    .get::<_, Option<String>>(6)?
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "actas_asamblea".to_string()),
                directorio_instancias_pdf: row
                    .get::<_, Option<String>>(7)?
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "instancias_organismos".to_string()),
            })
        } else {
            Ok(ConfiguracionAsociacion::default())
        }
    }

    pub fn save_configuracion(
        &self,
        cfg: &ConfiguracionAsociacion,
        icono_bytes: Option<&[u8]>,
        icono_ext: Option<&str>,
    ) -> Result<ConfiguracionAsociacion, String> {
        let nombre = clean_opt_string(&cfg.nombre_asociacion)
            .unwrap_or_else(|| "Gestor Asociación".to_string());
        let subtitulo = cfg.subtitulo_asociacion.trim().to_string();
        let dir_actas =
            crate::rutas::normalizar_dir_config(&cfg.directorio_actas_pdf, "actas_asamblea")?;
        let dir_instancias = crate::rutas::normalizar_dir_config(
            &cfg.directorio_instancias_pdf,
            "instancias_organismos",
        )?;
        let nif_cif = clean_opt_option_string(&cfg.nif_cif);

        let mut icono_tipo = if cfg.icono_tipo.trim() == "imagen" {
            "imagen".to_string()
        } else {
            "texto".to_string()
        };
        let mut icono_valor =
            clean_opt_string(&cfg.icono_valor).unwrap_or_else(|| "GA".to_string());
        let icono_data_url = clean_opt_option_string(&cfg.icono_data_url);

        if let Some(bytes) = icono_bytes {
            let cfg_dir = self.base_dir.join("configuracion_asociacion");
            fs::create_dir_all(&cfg_dir)
                .map_err(|e| format!("No se pudo crear el directorio de configuración: {}", e))?;
            // La extensión llega del interfaz: solo se admiten alfanuméricos para
            // que no pueda escribirse el icono fuera del directorio de configuración.
            let ext_limpia: String = icono_ext
                .unwrap_or("png")
                .trim()
                .trim_start_matches('.')
                .to_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(5)
                .collect();
            let ext_final = if ext_limpia.is_empty() {
                "png".to_string()
            } else {
                ext_limpia
            };
            let ruta_icono = cfg_dir.join(format!("icono_asociacion.{}", ext_final));
            fs::write(&ruta_icono, bytes)
                .map_err(|e| format!("No se pudo guardar el icono en disco: {}", e))?;
            icono_tipo = "imagen".to_string();
            icono_valor = ruta_icono.to_string_lossy().to_string();
        } else if icono_tipo == "imagen" && icono_data_url.is_none() && icono_valor == "GA" {
            icono_tipo = "texto".to_string();
        }

        self.conn
            .execute(
                "INSERT INTO configuracion_asociacion (
                    id, nombre_asociacion, nif_cif, subtitulo_asociacion, icono_tipo,
                    icono_valor, icono_data_url, directorio_actas_pdf, directorio_instancias_pdf
                ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ON CONFLICT(id) DO UPDATE SET
                    nombre_asociacion = excluded.nombre_asociacion,
                    nif_cif = excluded.nif_cif,
                    subtitulo_asociacion = excluded.subtitulo_asociacion,
                    icono_tipo = excluded.icono_tipo,
                    icono_valor = excluded.icono_valor,
                    icono_data_url = excluded.icono_data_url,
                    directorio_actas_pdf = excluded.directorio_actas_pdf,
                    directorio_instancias_pdf = excluded.directorio_instancias_pdf",
                params![
                    nombre,
                    nif_cif,
                    subtitulo,
                    icono_tipo,
                    icono_valor,
                    icono_data_url,
                    dir_actas,
                    dir_instancias
                ],
            )
            .map_err(|e| format!("Error guardando configuración en SQLite: {}", e))?;

        Ok(ConfiguracionAsociacion {
            nombre_asociacion: nombre,
            nif_cif,
            subtitulo_asociacion: subtitulo,
            icono_tipo,
            icono_valor,
            icono_data_url,
            directorio_actas_pdf: dir_actas,
            directorio_instancias_pdf: dir_instancias,
        })
    }

    pub fn insert_socio(&self, socio: &Socio) -> Result<(), rusqlite::Error> {
        let periodicidad = socio.periodicidad_cuota_normalizada();
        let estado_str = texto_estado_socio(&socio.estado);
        self.en_transaccion(|| {
        self.conn.execute(
            "INSERT INTO socios (
                nombre, apellidos, dni, email, telefono, direccion, fecha_alta, fecha_baja,
                cuota_mensual, periodicidad_cuota, es_familia, estado,
                motivo_estado, rgpd_consentimiento_fecha, rgpd_version
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                socio.nombre.trim(),
                socio.apellidos.trim(),
                clean_opt_string(&socio.dni).unwrap_or_default(),
                clean_opt_string(&socio.email).unwrap_or_default(),
                clean_opt_string(&socio.telefono).unwrap_or_default(),
                clean_opt_string(&socio.direccion).unwrap_or_default(),
                socio.fecha_alta.trim(),
                clean_opt_option_string(&socio.fecha_baja),
                socio.cuota_mensual,
                periodicidad,
                socio.es_familia,
                estado_str,
                clean_opt_option_string(&socio.motivo_estado),
                clean_opt_option_string(&socio.rgpd_consentimiento_fecha),
                clean_opt_option_string(&socio.rgpd_version),
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        // El historial forma parte del alta: si no se guarda, tampoco el socio.
        self.conn.execute(
            "INSERT INTO socio_historial_estados (socio_id, estado_anterior, estado_nuevo, motivo, fecha)
             VALUES (?1, NULL, ?2, ?3, ?4)",
            params![
                id,
                estado_str,
                clean_opt_option_string(&socio.motivo_estado),
                socio.fecha_alta.trim()
            ],
        )?;
        Ok(())
        })
    }

    pub fn list_socios(&self) -> Result<Vec<Socio>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, nombre, apellidos, dni, email, telefono, direccion, fecha_alta, fecha_baja,
                    cuota_mensual, periodicidad_cuota, es_familia, estado,
                    motivo_estado, rgpd_consentimiento_fecha, rgpd_version
             FROM socios ORDER BY apellidos, nombre",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(Socio {
                id: row.get(0)?,
                nombre: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                apellidos: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                dni: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                email: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                telefono: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                direccion: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
                fecha_alta: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
                fecha_baja: row.get(8)?,
                cuota_mensual: row.get(9)?,
                periodicidad_cuota: row.get::<_, u8>(10).unwrap_or(1),
                es_familia: row.get(11)?,
                estado: estado_socio_desde_texto(&row.get::<_, String>(12)?).unwrap_or_else(|| {
                    eprintln!(
                        "[gestión de asociación] Valor de estado de socio desconocido en socios: '{}'.",
                        row.get::<_, String>(12).unwrap_or_default()
                    );
                    SocioEstado::Suspension
                }),
                motivo_estado: row.get(13)?,
                rgpd_consentimiento_fecha: row.get(14)?,
                rgpd_version: row.get(15)?,
            })
        })?;
        rows.collect()
    }

    pub fn update_socio(&self, socio: &Socio) -> Result<(), String> {
        if socio.id <= 0 {
            return Err("ID de socio no válido para editar".to_string());
        }

        let periodicidad = socio.periodicidad_cuota_normalizada();
        let estado_str = texto_estado_socio(&socio.estado);

        let estado_anterior: String = self
            .conn
            .query_row(
                "SELECT estado FROM socios WHERE id = ?1",
                params![socio.id],
                |row| row.get(0),
            )
            .map_err(|e| format!("Socio no encontrado: {}", e))?;

        let fecha_baja_limpia = clean_opt_option_string(&socio.fecha_baja);
        let motivo_limpio = clean_opt_option_string(&socio.motivo_estado);
        let rgpd_fecha_limpia = clean_opt_option_string(&socio.rgpd_consentimiento_fecha);
        let rgpd_ver_limpia = clean_opt_option_string(&socio.rgpd_version);

        self.en_transaccion(|| {
        self.conn
            .execute(
                "UPDATE socios SET
                    nombre = ?1,
                    apellidos = ?2,
                    dni = ?3,
                    email = ?4,
                    telefono = ?5,
                    direccion = ?6,
                    fecha_alta = ?7,
                    fecha_baja = ?8,
                    cuota_mensual = ?9,
                    periodicidad_cuota = ?10,
                    es_familia = ?11,
                    estado = ?12,
                    motivo_estado = ?13,
                    rgpd_consentimiento_fecha = ?14,
                    rgpd_version = ?15
                 WHERE id = ?16",
                params![
                    socio.nombre.trim(),
                    socio.apellidos.trim(),
                    clean_opt_string(&socio.dni).unwrap_or_default(),
                    clean_opt_string(&socio.email).unwrap_or_default(),
                    clean_opt_string(&socio.telefono).unwrap_or_default(),
                    clean_opt_string(&socio.direccion).unwrap_or_default(),
                    socio.fecha_alta.trim(),
                    fecha_baja_limpia,
                    socio.cuota_mensual,
                    periodicidad,
                    socio.es_familia,
                    estado_str,
                    motivo_limpio,
                    rgpd_fecha_limpia,
                    rgpd_ver_limpia,
                    socio.id,
                ],
            )
            .map_err(|e| format!("Error actualizando socio: {}", e))?;

        if estado_anterior != estado_str {
            let fecha_hist = fecha_baja_limpia.unwrap_or_else(hoy_iso);
            self.conn
                .execute(
                    "INSERT INTO socio_historial_estados (socio_id, estado_anterior, estado_nuevo, motivo, fecha)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![socio.id, estado_anterior, estado_str, motivo_limpio, fecha_hist],
                )
                .map_err(|e| format!("Error registrando cambio de estado en historial: {}", e))?;
        }

        // Las cuotas guardan el nombre del socio (para listados y recibos), así que
        // al cambiar nombre o apellidos se actualizan también ellas.
        self.conn
            .execute(
                "UPDATE cuotas SET socio_nombre = ?1 WHERE socio_id = ?2",
                params![
                    format!("{}, {}", socio.apellidos.trim(), socio.nombre.trim()),
                    socio.id
                ],
            )
            .map_err(|e| format!("Error actualizando el nombre en las cuotas: {}", e))?;

        Ok(())
        })
    }

    /// Guarda la cuota. Si ya existe una cuota del mismo socio para el mismo mes
    /// y año no hace nada (la restricción `idx_cuotas_socio_periodo` lo evita).
    pub fn insert_cuota(&self, cuota: &Cuota) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO cuotas (
                socio_id, socio_nombre, importe, mes, año, fecha_pago, estado,
                referencia_bancaria, forma_pago, numero_recibo, fecha_emision_recibo, ruta_recibo_pdf
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(socio_id, mes, año) DO NOTHING",
            params![
                cuota.socio_id,
                cuota.socio_nombre,
                cuota.importe,
                cuota.mes,
                cuota.año,
                cuota.fecha_pago,
                texto_estado_cuota(&cuota.estado),
                cuota.referencia_bancaria,
                forma_pago_sql(&cuota.forma_pago),
                cuota.numero_recibo,
                cuota.fecha_emision_recibo,
                cuota.ruta_recibo_pdf,
            ],
        )?;
        Ok(())
    }

    /// Crea en una sola transacción las cuotas que corresponden a los socios
    /// activos en `mes`/`ano`. Devuelve cuántas se han creado.
    ///
    /// Se comprueba al insertar (no leyendo las cuotas de antes), así lanzar el
    /// generador dos veces seguidas no crea duplicados.
    pub fn crear_cuotas_periodo(&self, mes: u32, ano: u32) -> Result<usize, String> {
        if !(1..=12).contains(&mes) {
            return Err(format!("El mes {} no es válido.", mes));
        }
        if self
            .is_ejercicio_cerrado(ano as i32)
            .map_err(|e| format!("Error comprobando el cierre del ejercicio: {}", e))?
        {
            return Err(format!(
                "El ejercicio {} está cerrado; no se pueden generar cuotas de ese año.",
                ano
            ));
        }

        let socios = self
            .list_socios()
            .map_err(|e| format!("Error leyendo socios: {}", e))?;

        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("Error iniciando la creación de cuotas: {}", e))?;

        let mut creadas = 0usize;
        for s in socios {
            if s.estado != SocioEstado::Activo || s.cuota_mensual <= 0.0 {
                continue;
            }
            if !s.le_toca_cuota_en_mes(mes) {
                continue;
            }

            let creadas_aqui = tx
                .execute(
                    "INSERT INTO cuotas (
                        socio_id, socio_nombre, importe, mes, año, fecha_pago, estado,
                        referencia_bancaria, forma_pago, numero_recibo, fecha_emision_recibo, ruta_recibo_pdf
                     ) VALUES (?1, ?2, ?3, ?4, ?5, NULL, 'Pendiente', NULL, 'Transferencia', NULL, NULL, NULL)
                     ON CONFLICT(socio_id, mes, año) DO NOTHING",
                    params![
                        s.id,
                        format!("{}, {}", s.apellidos, s.nombre),
                        s.cuota_mensual,
                        mes,
                        ano
                    ],
                )
                .map_err(|e| format!("Error creando la cuota de {}: {}", s.nombre, e))?;
            creadas += creadas_aqui;
        }

        tx.commit()
            .map_err(|e| format!("Error confirmando la creación de cuotas: {}", e))?;
        Ok(creadas)
    }

    pub fn registrar_informe_emitido(
        &self,
        tipo: &str,
        ejercicio: Option<i32>,
        proyecto_id: Option<i64>,
        formato: &str,
        ruta_archivo: Option<&str>,
    ) -> Result<i64, rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO informes_emitidos (tipo, ejercicio, proyecto_id, formato, ruta_archivo)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![tipo, ejercicio, proyecto_id, formato, ruta_archivo],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn list_cuotas(&self, estado_filtro: Option<&str>) -> Result<Vec<Cuota>, rusqlite::Error> {
        let normalizado = estado_filtro.map(|s| s.trim().to_lowercase());
        let sql = match normalizado.as_deref() {
            Some("pendiente") | Some("pendientes") => {
                "SELECT id, socio_id, socio_nombre, importe, mes, año, fecha_pago, estado,
                        referencia_bancaria, forma_pago, numero_recibo, fecha_emision_recibo, ruta_recibo_pdf
                 FROM cuotas
                 WHERE estado IN ('Pendiente', 'Atrasada')
                 ORDER BY año DESC, mes DESC, id DESC"
            }
            Some("pagada") | Some("pagadas") => {
                "SELECT id, socio_id, socio_nombre, importe, mes, año, fecha_pago, estado,
                        referencia_bancaria, forma_pago, numero_recibo, fecha_emision_recibo, ruta_recibo_pdf
                 FROM cuotas
                 WHERE estado = 'Pagada'
                 ORDER BY fecha_pago DESC, año DESC, mes DESC, id DESC"
            }
            _ => {
                "SELECT id, socio_id, socio_nombre, importe, mes, año, fecha_pago, estado,
                        referencia_bancaria, forma_pago, numero_recibo, fecha_emision_recibo, ruta_recibo_pdf
                 FROM cuotas
                 ORDER BY año DESC, mes DESC, id DESC"
            }
        };

        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params![], |row| {
            Ok(Cuota {
                id: row.get(0)?,
                socio_id: row.get(1)?,
                socio_nombre: row.get(2)?,
                importe: row.get(3)?,
                mes: row.get(4)?,
                año: row.get(5)?,
                fecha_pago: row.get(6)?,
                estado: estado_cuota_de_bd(
                    &row.get::<_, String>(7)?,
                    EstadoCuota::Pendiente,
                    "cuotas",
                ),
                referencia_bancaria: row.get(8)?,
                forma_pago: forma_pago_de_bd(
                    row.get::<_, Option<String>>(9)?.as_deref(),
                    FormaPago::Transferencia,
                    "cuotas",
                ),
                numero_recibo: row.get(10)?,
                fecha_emision_recibo: row.get(11)?,
                ruta_recibo_pdf: row.get(12)?,
            })
        })?;
        rows.collect()
    }

    pub fn generar_recibo_cuota(&self, cuota_id: i64) -> Result<String, String> {
        // Fila de la cuota tal y como se lee para anotar el cobro a mano.
        type FilaCuota = (
            String,
            f64,
            i32,
            i32,
            Option<String>,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        );
        let (
            socio_nombre,
            importe,
            mes,
            ano,
            fecha_pago,
            estado,
            referencia_bancaria,
            forma_pago,
            numero_recibo_opt,
            fecha_emision_opt,
        ): FilaCuota = self
            .conn
            .query_row(
                "SELECT socio_nombre, importe, mes, año, fecha_pago, estado,
                        referencia_bancaria, forma_pago, numero_recibo, fecha_emision_recibo
                 FROM cuotas WHERE id = ?1",
                params![cuota_id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                    ))
                },
            )
            .map_err(|e| format!("Cuota #{} no encontrada: {}", cuota_id, e))?;

        let cfg = self.get_configuracion().unwrap_or_default();
        let direccion_cfg: Option<String> = self
            .conn
            .query_row(
                "SELECT direccion FROM configuracion_asociacion WHERE id = 1",
                params![],
                |row| row.get(0),
            )
            .unwrap_or(None);

        let ejercicio = fecha_pago
            .as_deref()
            .and_then(Self::extraer_ejercicio_iso)
            .unwrap_or(ano);

        let numero_recibo = match clean_opt_option_string(&numero_recibo_opt) {
            Some(num) => num,
            None => self
                .asignar_numero_recibo(ejercicio)
                .map_err(|e| format!("Error asignando número de recibo: {}", e))?,
        };

        let fecha_emision = clean_opt_option_string(&fecha_emision_opt).unwrap_or_else(hoy_iso);

        let dir_recibos = self.base_dir.join("recibos");
        fs::create_dir_all(&dir_recibos)
            .map_err(|e| format!("No se pudo crear carpeta de recibos: {}", e))?;

        let nombre_seguro: String = numero_recibo
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let ruta_archivo = dir_recibos.join(format!("{}.html", nombre_seguro));
        let ruta_str = ruta_archivo.to_string_lossy().to_string();

        let nif_cif_texto = cfg
            .nif_cif
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Pendiente");

        let separador_dir = match direccion_cfg.as_deref().map(str::trim) {
            Some(d) if !d.is_empty() => format!(" · {}", escape_html(d)),
            _ => String::new(),
        };

        let html = format!(
            "<!doctype html><html lang=\"es\"><head><meta charset=\"utf-8\"><title>Recibo {}</title>\
             <style>body{{font-family:system-ui,sans-serif;max-width:720px;margin:2rem auto;color:#18222f;}}\
             .recibo{{border:1px solid #d9e1e8;border-radius:10px;padding:1.5rem;}}\
             .top{{display:flex;justify-content:space-between;border-bottom:2px solid #1f5fa5;padding-bottom:.8rem;margin-bottom:1rem;}}\
             table{{width:100%;border-collapse:collapse;margin:1rem 0;}}th,td{{border-bottom:1px solid #e5ecf2;padding:.55rem;text-align:left;}}\
             .total{{font-size:1.15rem;font-weight:700;text-align:right;margin-top:.8rem;}}\
             @media print{{.no-print{{display:none;}}body{{margin:0;}}}}</style></head><body>\
             <div class=\"no-print\" style=\"margin-bottom:1rem;\"><button onclick=\"window.print()\">Imprimir / Guardar PDF</button></div>\
             <div class=\"recibo\"><div class=\"top\"><div><h2 style=\"margin:0;\">{}</h2>\
             <div>NIF/CIF: {}{}</div></div>\
             <div style=\"text-align:right;\"><strong>Recibo:</strong> {}<br><strong>Emisión:</strong> {}<br><strong>Estado:</strong> {}</div></div>\
             <p><strong>Socio/a:</strong> {}</p>\
             <table><thead><tr><th>Concepto</th><th>Forma de pago</th><th>Referencia</th><th>Fecha pago</th><th>Importe</th></tr></thead>\
             <tbody><tr><td>Cuota {:02}/{}</td><td>{}</td><td>{}</td><td>{}</td><td>{:.2} €</td></tr></tbody></table>\
             <div class=\"total\">Total: {:.2} €</div></div></body></html>",
            escape_html(&numero_recibo),
            escape_html(&cfg.nombre_asociacion),
            escape_html(nif_cif_texto),
            separador_dir,
            escape_html(&numero_recibo),
            escape_html(&fecha_emision),
            escape_html(&estado),
            escape_html(&socio_nombre),
            mes,
            ano,
            escape_html(forma_pago.as_deref().unwrap_or("Transferencia")),
            escape_html(referencia_bancaria.as_deref().unwrap_or("-")),
            escape_html(fecha_pago.as_deref().unwrap_or("-")),
            importe,
            importe,
        );

        fs::write(&ruta_archivo, html.as_bytes())
            .map_err(|e| format!("Error escribiendo recibo: {}", e))?;

        self.conn
            .execute(
                "UPDATE cuotas
                 SET numero_recibo = ?2,
                     fecha_emision_recibo = COALESCE(fecha_emision_recibo, ?3),
                     ruta_recibo_pdf = ?4
                 WHERE id = ?1",
                params![cuota_id, numero_recibo, fecha_emision, ruta_str],
            )
            .map_err(|e| format!("Error guardando ruta del recibo: {}", e))?;

        Ok(ruta_str)
    }

    pub fn list_cuotas_pendientes(&self) -> Result<Vec<Cuota>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, socio_id, socio_nombre, importe, mes, año, fecha_pago, estado,
                    referencia_bancaria, forma_pago, numero_recibo, fecha_emision_recibo, ruta_recibo_pdf
             FROM cuotas
             WHERE estado IN ('Pendiente', 'Atrasada')",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(Cuota {
                id: row.get(0)?,
                socio_id: row.get(1)?,
                socio_nombre: row.get(2)?,
                importe: row.get(3)?,
                mes: row.get(4)?,
                año: row.get(5)?,
                fecha_pago: row.get(6)?,
                estado: estado_cuota_de_bd(
                    &row.get::<_, String>(7)?,
                    EstadoCuota::Pendiente,
                    "cuotas",
                ),
                referencia_bancaria: row.get(8)?,
                forma_pago: forma_pago_de_bd(
                    row.get::<_, Option<String>>(9)?.as_deref(),
                    FormaPago::Transferencia,
                    "cuotas",
                ),
                numero_recibo: row.get(10)?,
                fecha_emision_recibo: row.get(11)?,
                ruta_recibo_pdf: row.get(12)?,
            })
        })?;
        rows.collect()
    }

    pub fn pagar_cuota(&self, cuota_id: i64, fecha_pago: &str) -> Result<(), String> {
        // La fecha puede llegar como `2027-01-05` o como `05/01/2027`; se guarda
        // siempre en el formato del programa para que el cierre y los informes
        // encuentren el cobro y su asiento.
        let fecha_pago = if fecha_pago.trim().is_empty() {
            Local::now().date_naive().to_string()
        } else {
            fecha_a_iso(fecha_pago).ok_or_else(|| {
                format!(
                    "La fecha de pago «{}» no se entiende; use AAAA-MM-DD (por ejemplo, 2027-01-05).",
                    fecha_pago.trim()
                )
            })?
        };
        let anio_pago: i32 = Self::extraer_ejercicio_iso(&fecha_pago).unwrap_or_else(anio_actual);

        if self.is_ejercicio_cerrado(anio_pago)? {
            return Err(format!(
                "El ejercicio {} está cerrado; no se pueden cobrar cuotas en esa fecha.",
                anio_pago
            ));
        }

        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("Error iniciando transacción de pago: {}", e))?;

        tx.execute(
            "INSERT INTO contadores_recibos (ejercicio, ultimo_numero)
             VALUES (?1, 0)
             ON CONFLICT(ejercicio) DO NOTHING",
            params![anio_pago],
        )
        .map_err(|e| format!("Error inicializando contador de recibos: {}", e))?;

        tx.execute(
            "UPDATE contadores_recibos
             SET ultimo_numero = ultimo_numero + 1
             WHERE ejercicio = ?1",
            params![anio_pago],
        )
        .map_err(|e| format!("Error incrementando contador de recibos: {}", e))?;

        let numero: i64 = tx
            .query_row(
                "SELECT ultimo_numero FROM contadores_recibos WHERE ejercicio = ?1",
                params![anio_pago],
                |row| row.get(0),
            )
            .map_err(|e| format!("Error leyendo número de recibo: {}", e))?;

        let numero_recibo = format!("REC-{}-{:04}", anio_pago, numero);

        let afectadas = tx
            .execute(
                "UPDATE cuotas
                 SET estado = 'Pagada',
                     fecha_pago = ?2,
                     numero_recibo = COALESCE(numero_recibo, ?3),
                     fecha_emision_recibo = COALESCE(fecha_emision_recibo, ?2)
                 WHERE id = ?1",
                params![cuota_id, fecha_pago, numero_recibo],
            )
            .map_err(|e| format!("Error marcando cuota pagada: {}", e))?;

        if afectadas == 0 {
            return Err(format!("No se encontró la cuota #{}", cuota_id));
        }

        let (socio_nombre, importe, mes, ano, ref_efectiva): (String, f64, i32, i32, String) = tx
            .query_row(
                "SELECT socio_nombre, importe, mes, año, COALESCE(numero_recibo, ?2)
                 FROM cuotas WHERE id = ?1",
                params![cuota_id, numero_recibo],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .map_err(|e| format!("Error leyendo cuota tras actualizar: {}", e))?;

        let asiento_activo: bool = tx
            .query_row(
                "SELECT COALESCE(asiento_automatico_cuotas, 1) FROM configuracion_asociacion WHERE id = 1",
                params![],
                |row| row.get::<_, i64>(0),
            )
            .map(|v| v != 0)
            .unwrap_or(true);

        if asiento_activo {
            let ref_cuota = format!("CUOTA-{}", cuota_id);
            let ya_existe: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM partidas WHERE referencia IN (?1, ?2)",
                    params![ref_cuota, ref_efectiva],
                    |row| row.get(0),
                )
                .map_err(|e| format!("Error comprobando asiento previo: {}", e))?;

            if ya_existe == 0 {
                tx.execute(
                    "INSERT INTO partidas (fecha, descripcion, importe, tipo, referencia, proyecto_id)
                     VALUES (?1, ?2, ?3, 'Ingreso', ?4, NULL)",
                    params![
                        fecha_pago,
                        format!("Cobro cuota {:02}/{} — {}", mes, ano, socio_nombre),
                        importe,
                        ref_cuota,
                    ],
                )
                .map_err(|e| format!("Error insertando asiento automático: {}", e))?;
            }
        }

        tx.commit()
            .map_err(|e| format!("Error confirmando transacción de pago: {}", e))?;
        Ok(())
    }

    pub fn list_informes_emitidos(&self) -> Result<Vec<InformeEmitido>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, tipo, ejercicio, proyecto_id, formato, ruta_archivo, generado_en
             FROM informes_emitidos
             ORDER BY generado_en DESC, id DESC
             LIMIT 100",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(InformeEmitido {
                id: row.get(0)?,
                tipo: row.get(1)?,
                ejercicio: row.get(2)?,
                proyecto_id: row.get(3)?,
                formato: row.get(4)?,
                ruta_archivo: row.get(5)?,
                generado_en: row.get(6)?,
            })
        })?;
        rows.collect()
    }

    pub fn eliminar_informe_emitido(&self, id: i64) -> Result<(), rusqlite::Error> {
        self.conn
            .execute("DELETE FROM informes_emitidos WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn insert_partida(&self, partida: &Partida) -> Result<(), String> {
        if let Some(ej) = Self::extraer_ejercicio_iso(&partida.fecha) {
            if self.is_ejercicio_cerrado(ej)? {
                return Err(format!(
                    "El ejercicio {} está cerrado; no se pueden añadir partidas.",
                    ej
                ));
            }
        }
        let proyecto_id_limpio = partida.proyecto_id.filter(|&id| id > 0);
        self.conn
            .execute(
                "INSERT INTO partidas (fecha, descripcion, importe, tipo, referencia, proyecto_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    partida.fecha,
                    partida.descripcion,
                    partida.importe,
                    match partida.tipo {
                        TipoPartida::Ingreso => "Ingreso",
                        TipoPartida::Gasto => "Gasto",
                    },
                    partida.referencia,
                    proyecto_id_limpio
                ],
            )
            .map_err(|e| format!("Error insertando partida: {}", e))?;
        Ok(())
    }

    pub fn list_partidas(&self) -> Result<Vec<Partida>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT p.id, p.fecha, p.descripcion, p.importe, p.tipo, p.referencia, p.proyecto_id, pr.nombre
             FROM partidas p
             LEFT JOIN proyectos pr ON pr.id = p.proyecto_id
             ORDER BY p.fecha DESC, p.id DESC",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(Partida {
                id: row.get(0)?,
                fecha: row.get(1)?,
                descripcion: row.get(2)?,
                importe: row.get(3)?,
                tipo: match row.get::<_, String>(4)?.as_str() {
                    "Gasto" => TipoPartida::Gasto,
                    _ => TipoPartida::Ingreso,
                },
                referencia: row.get(5)?,
                proyecto_id: row.get(6)?,
                proyecto_nombre: row.get(7)?,
            })
        })?;
        rows.collect()
    }

    pub fn get_ejecucion_proyectos(&self) -> Result<Vec<EjecucionProyecto>, rusqlite::Error> {
        let proyectos = self.list_proyectos()?;
        let partidas = self.list_partidas()?;

        let resultado = proyectos
            .into_iter()
            .map(|pr| {
                let mut ingresos = 0.0;
                let mut gastos = 0.0;
                for p in &partidas {
                    if p.proyecto_id == Some(pr.id) {
                        match p.tipo {
                            TipoPartida::Ingreso => ingresos += p.importe,
                            TipoPartida::Gasto => gastos += p.importe,
                        }
                    }
                }
                let saldo = ingresos - gastos;
                let pct = if pr.presupuesto > 0.0 {
                    (gastos / pr.presupuesto) * 100.0
                } else {
                    0.0
                };
                EjecucionProyecto {
                    proyecto_id: pr.id,
                    proyecto_nombre: pr.nombre,
                    presupuesto: pr.presupuesto,
                    ingresos_asociados: ingresos,
                    gastos_asociados: gastos,
                    saldo_proyecto: saldo,
                    porcentaje_presupuesto_ejecutado: pct,
                }
            })
            .collect();

        Ok(resultado)
    }

    /// Situación económica: por un lado el saldo de la cuenta (movimientos del
    /// banco) y por otro el resultado del libro (partidas de ingresos y gastos).
    /// Se indican aparte porque sumar los dos contaría dos veces el mismo dinero:
    /// un cobro suele estar a la vez en el banco y en el libro.
    pub fn get_balance(&self) -> Result<Balance, rusqlite::Error> {
        let total_ingresos: f64 = self.conn.query_row(
            "SELECT ROUND(COALESCE(SUM(importe), 0), 2) FROM partidas WHERE tipo = 'Ingreso'",
            params![],
            |row| row.get(0),
        )?;
        let total_gastos: f64 = self.conn.query_row(
            "SELECT ROUND(COALESCE(SUM(importe), 0), 2) FROM partidas WHERE tipo = 'Gasto'",
            params![],
            |row| row.get(0),
        )?;
        // Los movimientos marcados como ignorados se excluyen: son los que se
        // descartaron al importar (nóminas, transferencias internas...).
        let saldo_cuenta: f64 = self.conn.query_row(
            "SELECT ROUND(
                COALESCE(SUM(CASE WHEN tipo = 'Entrada' THEN importe ELSE -importe END), 0),
                2
             )
             FROM movimientos_bancarios
             WHERE estado_conciliacion != 'ignorado'",
            params![],
            |row| row.get(0),
        )?;
        Ok(Balance {
            fecha: hoy_iso(),
            activo_total: saldo_cuenta,
            pasivo_total: 0.0,
            patrimonio_neto: redondear_dos(total_ingresos - total_gastos),
        })
    }

    fn sugerir_socio_id(
        &self,
        texto_busqueda: &str,
        aliases: &[(String, i64)],
        socios: &[(i64, String)],
    ) -> Option<i64> {
        let hay = texto_busqueda.to_lowercase();
        if hay.trim().is_empty() {
            return None;
        }
        for (patron, socio_id) in aliases {
            if !patron.is_empty() && hay.contains(&patron.to_lowercase()) {
                return Some(*socio_id);
            }
        }
        for (socio_id, nombre_completo) in socios {
            let nc = nombre_completo.trim().to_lowercase();
            if nc.len() >= 5 && hay.contains(&nc) {
                return Some(*socio_id);
            }
        }
        None
    }

    pub fn list_movimientos_bancarios(&self) -> Result<Vec<MovimientoBancario>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT m.id, m.fecha, m.concepto, m.importe, m.tipo, m.cuenta_origen, m.cuenta_destino,
                    m.socio_id, TRIM(COALESCE(s.nombre, '') || ' ' || COALESCE(s.apellidos, '')),
                    m.cuota_id, m.ordenante, m.referencia_externa, m.estado_conciliacion, m.fingerprint
             FROM movimientos_bancarios m
             LEFT JOIN socios s ON s.id = m.socio_id
             ORDER BY m.fecha DESC, m.id DESC",
        )?;
        let rows = stmt.query_map(params![], |row| {
            let socio_nombre_raw: Option<String> = row.get(8)?;
            let socio_nombre = socio_nombre_raw.and_then(|s| clean_opt_string(&s));
            Ok(MovimientoBancario {
                id: row.get(0)?,
                fecha: row.get(1)?,
                concepto: row.get(2)?,
                importe: row.get(3)?,
                tipo: match row.get::<_, String>(4)?.as_str() {
                    "Salida" => TipoMovimiento::Salida,
                    _ => TipoMovimiento::Entrada,
                },
                cuenta_origen: row.get(5)?,
                cuenta_destino: row.get(6)?,
                socio_id: row.get(7)?,
                socio_nombre,
                cuota_id: row.get(9)?,
                ordenante: row.get(10)?,
                referencia_externa: row.get(11)?,
                estado_conciliacion: row
                    .get::<_, Option<String>>(12)?
                    .unwrap_or_else(|| "sin_asignar".to_string()),
                fingerprint: row.get(13)?,
            })
        })?;
        rows.collect()
    }

    pub fn importar_movimientos_csv(
        &self,
        contenido: &str,
    ) -> Result<ImportacionMovimientosResumen, rusqlite::Error> {
        let aliases = self.cargar_aliases_bancarios()?;
        let socios = self.cargar_socios_busqueda()?;
        let mut importados = 0usize;
        let mut omitidos = 0usize;

        // Algunos bancos (y nuestras propias exportaciones) empiezan con el
        // indicador de UTF-8; si no se quita, la cabecera se toma por movimiento.
        let contenido = contenido.strip_prefix('\u{feff}').unwrap_or(contenido);

        for raw_line in dividir_registros_csv(contenido) {
            let line = raw_line.trim();
            if line.is_empty() || line.to_lowercase().starts_with("fecha") {
                continue;
            }
            let sep = if line.matches(';').count() >= line.matches(',').count() {
                ';'
            } else {
                ','
            };
            let cols = parsear_linea_csv(line, sep);
            if cols.len() < 3 {
                continue;
            }
            let importe_val = match importe_a_f64(&cols[2]) {
                Some(v) => v,
                None => {
                    omitidos += 1;
                    continue;
                }
            };
            // La fecha del banco puede venir como 05/01/2027; se guarda en
            // AAAA-MM-DD, que es el formato con el que se comparan los periodos.
            let fecha_iso = fecha_a_iso(&cols[0]).unwrap_or_else(|| cols[0].trim().to_string());
            let tipo_str = if importe_val < 0.0
                || cols
                    .get(3)
                    .map(|s| s.to_lowercase())
                    .unwrap_or_default()
                    .starts_with("sal")
            {
                "Salida"
            } else {
                "Entrada"
            };
            let ordenante_opt = cols.get(4).and_then(|s| clean_opt_string(s));
            let fp = calcular_fingerprint(&cols[0], tipo_str, importe_val.abs(), None, &cols[1]);
            let combinado = format!("{} {}", cols[1], ordenante_opt.as_deref().unwrap_or(""));
            let socio_sugerido = self.sugerir_socio_id(&combinado, &aliases, &socios);
            let estado = if socio_sugerido.is_some() {
                "coincidencia_sugerida"
            } else {
                "sin_asignar"
            };

            let inserted = self.conn.execute(
                "INSERT OR IGNORE INTO movimientos_bancarios (
                    fecha, concepto, importe, tipo, cuenta_origen, cuenta_destino,
                    socio_id, ordenante, referencia_externa, estado_conciliacion, fingerprint
                 ) VALUES (?1, ?2, ?3, ?4, NULL, NULL, ?5, ?6, NULL, ?7, ?8)",
                params![
                    fecha_iso,
                    cols[1],
                    importe_val.abs(),
                    tipo_str,
                    socio_sugerido,
                    ordenante_opt,
                    estado,
                    fp
                ],
            )?;
            if inserted > 0 {
                importados += 1;
            } else {
                omitidos += 1;
            }
        }
        let balance = self.get_balance()?;
        Ok(ImportacionMovimientosResumen {
            importados,
            omitidos,
            errores: Vec::new(),
            balance,
        })
    }

    pub fn importar_movimientos_norma43(
        &self,
        contenido: &str,
    ) -> Result<ImportacionMovimientosResumen, rusqlite::Error> {
        let aliases = self.cargar_aliases_bancarios()?;
        let socios = self.cargar_socios_busqueda()?;
        let drafts = parsear_norma43(contenido);
        let mut importados = 0usize;
        let mut omitidos = 0usize;

        for d in drafts {
            let fp = calcular_fingerprint(
                &d.fecha,
                &d.tipo,
                d.importe.abs(),
                d.referencia_externa.as_deref(),
                &d.concepto,
            );
            let combinado = format!(
                "{} {} {}",
                d.concepto,
                d.ordenante.as_deref().unwrap_or(""),
                d.referencia_externa.as_deref().unwrap_or("")
            );
            let socio_sugerido = self.sugerir_socio_id(&combinado, &aliases, &socios);
            let estado = if socio_sugerido.is_some() {
                "coincidencia_sugerida"
            } else {
                "sin_asignar"
            };

            let inserted = self.conn.execute(
                "INSERT OR IGNORE INTO movimientos_bancarios (
                    fecha, concepto, importe, tipo, cuenta_origen, cuenta_destino,
                    socio_id, ordenante, referencia_externa, estado_conciliacion, fingerprint
                 ) VALUES (?1, ?2, ?3, ?4, NULL, NULL, ?5, ?6, ?7, ?8, ?9)",
                params![
                    d.fecha,
                    d.concepto,
                    d.importe.abs(),
                    d.tipo,
                    socio_sugerido,
                    d.ordenante,
                    d.referencia_externa,
                    estado,
                    fp
                ],
            )?;
            if inserted > 0 {
                importados += 1;
            } else {
                omitidos += 1;
            }
        }
        let balance = self.get_balance()?;
        Ok(ImportacionMovimientosResumen {
            importados,
            omitidos,
            errores: Vec::new(),
            balance,
        })
    }

    pub fn asignar_socio_movimiento_bancario(
        &self,
        movimiento_id: i64,
        socio_id: Option<i64>,
        guardar_alias: bool,
    ) -> Result<(), rusqlite::Error> {
        let estado = if socio_id.is_some() {
            "asignado"
        } else {
            "sin_asignar"
        };
        self.conn.execute(
            "UPDATE movimientos_bancarios
             SET socio_id = ?1,
                 cuota_id = CASE WHEN ?1 IS NULL THEN NULL ELSE cuota_id END,
                 estado_conciliacion = ?2
             WHERE id = ?3",
            params![socio_id, estado, movimiento_id],
        )?;

        if guardar_alias {
            if let Some(sid) = socio_id {
                let (ordenante, concepto): (Option<String>, String) = self.conn.query_row(
                    "SELECT ordenante, concepto FROM movimientos_bancarios WHERE id = ?1",
                    params![movimiento_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
                let patron = ordenante
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(concepto);
                let patron_limpio = patron.trim();
                if !patron_limpio.is_empty() {
                    self.conn.execute(
                        "INSERT INTO alias_bancarios (patron, socio_id)
                         VALUES (?1, ?2)
                         ON CONFLICT(patron) DO UPDATE SET socio_id = excluded.socio_id",
                        params![patron_limpio, sid],
                    )?;
                }
            }
        }
        Ok(())
    }

    pub fn marcar_movimiento_ignorado(
        &self,
        movimiento_id: i64,
        ignorar: bool,
    ) -> Result<(), rusqlite::Error> {
        if ignorar {
            self.conn.execute(
                "UPDATE movimientos_bancarios
                 SET estado_conciliacion = 'ignorado'
                 WHERE id = ?1",
                params![movimiento_id],
            )?;
        } else {
            self.conn.execute(
                "UPDATE movimientos_bancarios
                 SET socio_id = NULL,
                     cuota_id = NULL,
                     estado_conciliacion = 'sin_asignar'
                 WHERE id = ?1",
                params![movimiento_id],
            )?;
        }
        Ok(())
    }

    pub fn sugerir_cuotas_para_movimiento(&self, movimiento_id: i64) -> Result<Vec<Cuota>, String> {
        let (socio_id_opt, importe): (Option<i64>, f64) = self
            .conn
            .query_row(
                "SELECT socio_id, importe FROM movimientos_bancarios WHERE id = ?1",
                params![movimiento_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(|e| format!("Movimiento no encontrado: {}", e))?;

        let mut cuotas = self
            .list_cuotas_pendientes()
            .map_err(|e| format!("Error consultando cuotas: {}", e))?;

        if let Some(sid) = socio_id_opt {
            cuotas.retain(|c| c.socio_id == sid);
        }
        cuotas.sort_by(|a, b| {
            let da = (a.importe - importe).abs();
            let db = (b.importe - importe).abs();
            da.partial_cmp(&db)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.año.cmp(&b.año))
                .then_with(|| a.mes.cmp(&b.mes))
        });
        Ok(cuotas)
    }

    pub fn conciliar_movimiento_con_cuota(
        &self,
        movimiento_id: i64,
        socio_id: i64,
        cuota_id_opt: Option<i64>,
        guardar_alias: bool,
    ) -> Result<i64, String> {
        let (fecha_mov, importe_mov, ref_ext): (String, f64, Option<String>) = self
            .conn
            .query_row(
                "SELECT fecha, importe, referencia_externa FROM movimientos_bancarios WHERE id = ?1",
                params![movimiento_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(|e| format!("Movimiento no encontrado: {}", e))?;

        let anio_pago: i32 = Self::extraer_ejercicio_iso(&fecha_mov).unwrap_or_else(anio_actual);

        if self.is_ejercicio_cerrado(anio_pago)? {
            return Err(format!(
                "El ejercicio {} está cerrado; no se pueden conciliar cuotas en esa fecha.",
                anio_pago
            ));
        }

        let cuota_id = match cuota_id_opt {
            Some(cid) => cid,
            None => {
                let candidatos = self.sugerir_cuotas_para_movimiento(movimiento_id)?;
                let match_exacto = candidatos
                    .iter()
                    .find(|c| c.socio_id == socio_id && (c.importe - importe_mov).abs() <= 0.02)
                    .or_else(|| candidatos.iter().find(|c| c.socio_id == socio_id));
                match match_exacto {
                    Some(c) => c.id,
                    None => {
                        return Err("No hay cuotas pendientes para ese socio.".to_string());
                    }
                }
            }
        };

        let numero_recibo = self
            .asignar_numero_recibo(anio_pago)
            .map_err(|e| format!("Error asignando recibo: {}", e))?;
        let ref_final = ref_ext.unwrap_or_else(|| format!("MOV-{}", movimiento_id));

        self.conn
            .execute(
                "UPDATE cuotas
                 SET estado = 'Pagada',
                     fecha_pago = ?1,
                     referencia_bancaria = ?2,
                     forma_pago = 'Transferencia',
                     numero_recibo = COALESCE(numero_recibo, ?3),
                     fecha_emision_recibo = COALESCE(fecha_emision_recibo, ?1)
                 WHERE id = ?4",
                params![fecha_mov, ref_final, numero_recibo, cuota_id],
            )
            .map_err(|e| format!("Error marcando cuota pagada: {}", e))?;

        let ref_efectiva: String = self
            .conn
            .query_row(
                "SELECT COALESCE(numero_recibo, ?2) FROM cuotas WHERE id = ?1",
                params![cuota_id, numero_recibo],
                |row| row.get(0),
            )
            .unwrap_or(numero_recibo);

        self.registrar_partida_cuota_si_activa(cuota_id, &fecha_mov, &ref_efectiva)?;

        self.conn
            .execute(
                "UPDATE movimientos_bancarios
                 SET socio_id = ?1,
                     cuota_id = ?2,
                     estado_conciliacion = 'conciliado'
                 WHERE id = ?3",
                params![socio_id, cuota_id, movimiento_id],
            )
            .map_err(|e| format!("Error actualizando movimiento conciliado: {}", e))?;

        if guardar_alias {
            self.asignar_socio_movimiento_bancario(movimiento_id, Some(socio_id), true)
                .map_err(|e| format!("Error guardando alias bancario: {}", e))?;
            self.conn
                .execute(
                    "UPDATE movimientos_bancarios
                     SET cuota_id = ?1, estado_conciliacion = 'conciliado'
                     WHERE id = ?2",
                    params![cuota_id, movimiento_id],
                )
                .map_err(|e| format!("Error re-aplicando conciliación tras alias: {}", e))?;
        }

        Ok(cuota_id)
    }

    fn cargar_aliases_bancarios(&self) -> Result<Vec<(String, i64)>, rusqlite::Error> {
        let mut stmt = self
            .conn
            .prepare("SELECT patron, socio_id FROM alias_bancarios")?;
        let rows = stmt.query_map(params![], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    fn cargar_socios_busqueda(&self) -> Result<Vec<(i64, String)>, rusqlite::Error> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, nombre, apellidos FROM socios")?;
        let rows = stmt.query_map(params![], |row| {
            let id: i64 = row.get(0)?;
            let nom: String = row.get::<_, Option<String>>(1)?.unwrap_or_default();
            let ape: String = row.get::<_, Option<String>>(2)?.unwrap_or_default();
            Ok((id, format!("{} {}", nom.trim(), ape.trim())))
        })?;
        rows.collect()
    }

    pub fn insert_proyecto(&self, proyecto: &Proyecto) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO proyectos (nombre, descripcion, fecha_inicio, fecha_fin, estado, presupuesto) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![proyecto.nombre, proyecto.descripcion, proyecto.fecha_inicio, proyecto.fecha_fin, "Planeacion", proyecto.presupuesto],
        )?;
        Ok(())
    }

    pub fn list_proyectos(&self) -> Result<Vec<Proyecto>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, nombre, descripcion, fecha_inicio, fecha_fin, estado, presupuesto FROM proyectos ORDER BY fecha_inicio DESC",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(Proyecto {
                id: row.get(0)?,
                nombre: row.get(1)?,
                descripcion: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                fecha_inicio: row.get(3)?,
                fecha_fin: row.get(4)?,
                estado: match row.get::<_, String>(5)?.as_str() {
                    "EnCurso" => EstadoProyecto::EnCurso,
                    "Finalizado" => EstadoProyecto::Finalizado,
                    "Cancelado" => EstadoProyecto::Cancelado,
                    _ => EstadoProyecto::Planeacion,
                },
                presupuesto: row.get(6)?,
            })
        })?;
        rows.collect()
    }

    pub fn insert_activo(&self, activo: &Activo) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO activos (nombre, descripcion, tipo, valor_compra, fecha_compra, estado) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                activo.nombre,
                activo.descripcion,
                match activo.tipo {
                    TipoActivo::Material => "Material",
                    TipoActivo::Inmueble => "Inmueble",
                    TipoActivo::Equipo => "Equipo",
                    TipoActivo::Vehiculo => "Vehiculo",
                    TipoActivo::Otro => "Otro",
                },
                activo.valor_compra,
                activo.fecha_compra,
                activo.estado
            ],
        )?;
        Ok(())
    }

    pub fn list_activos(&self) -> Result<Vec<Activo>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, nombre, descripcion, tipo, valor_compra, fecha_compra, estado FROM activos ORDER BY fecha_compra DESC",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(Activo {
                id: row.get(0)?,
                nombre: row.get(1)?,
                descripcion: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                tipo: match row.get::<_, String>(3)?.as_str() {
                    "Inmueble" => TipoActivo::Inmueble,
                    "Equipo" => TipoActivo::Equipo,
                    "Vehiculo" => TipoActivo::Vehiculo,
                    "Otro" => TipoActivo::Otro,
                    _ => TipoActivo::Material,
                },
                valor_compra: row.get(4)?,
                fecha_compra: row.get(5)?,
                estado: row.get(6)?,
            })
        })?;
        rows.collect()
    }

    pub fn insert_prestamo(&self, prestamo: &PrestamoActivo) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO prestamos (activo_id, activo_nombre, prestatario_id, prestatario_nombre, fecha_prestamo, fecha_devolucion, estado, notas) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![prestamo.activo_id, prestamo.activo_nombre, prestamo.prestatario_id, prestamo.prestatario_nombre, prestamo.fecha_prestamo, prestamo.fecha_devolucion, "Activo", prestamo.notas],
        )?;
        Ok(())
    }

    pub fn list_prestamos(&self) -> Result<Vec<PrestamoActivo>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, activo_id, activo_nombre, prestatario_id, prestatario_nombre, fecha_prestamo, fecha_devolucion, estado, notas FROM prestamos ORDER BY fecha_prestamo DESC",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(PrestamoActivo {
                id: row.get(0)?,
                activo_id: row.get(1)?,
                activo_nombre: row.get(2)?,
                prestatario_id: row.get(3)?,
                prestatario_nombre: row.get(4)?,
                fecha_prestamo: row.get(5)?,
                fecha_devolucion: row.get(6)?,
                estado: match row.get::<_, String>(7)?.as_str() {
                    "Devuelto" => EstadoPrestamo::Devuelto,
                    "Perdido" => EstadoPrestamo::Perdido,
                    _ => EstadoPrestamo::Activo,
                },
                notas: row.get(8)?,
            })
        })?;
        rows.collect()
    }

    pub fn devolver_activo(
        &self,
        prestamo_id: i64,
        fecha_devolucion: &str,
    ) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "UPDATE prestamos SET fecha_devolucion = ?1, estado = 'Devuelto' WHERE id = ?2",
            params![fecha_devolucion, prestamo_id],
        )?;
        Ok(())
    }

    pub fn guardar_pdf_en_directorio_con_defecto(
        &self,
        directorio_ref: &str,
        default_dir: &str,
        pdf_nombre: &str,
        pdf_bytes: &[u8],
    ) -> Result<String, String> {
        let dir_limpio = directorio_ref.trim();
        let raw_dir = if dir_limpio.is_empty() {
            PathBuf::from(default_dir)
        } else {
            PathBuf::from(dir_limpio)
        };
        let target_dir = if raw_dir.is_absolute() {
            raw_dir
        } else {
            self.base_dir.join(raw_dir)
        };
        fs::create_dir_all(&target_dir).map_err(|e| {
            format!(
                "No se pudo crear el directorio '{}': {}",
                target_dir.display(),
                e
            )
        })?;
        let nombre_limpio: String = pdf_nombre
            .trim()
            .chars()
            .map(|c| match c {
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
                other => other,
            })
            .collect();
        let nombre_final = if nombre_limpio.is_empty() {
            "documento.pdf".to_string()
        } else if nombre_limpio.to_lowercase().ends_with(".pdf") {
            nombre_limpio
        } else {
            format!("{}.pdf", nombre_limpio)
        };
        let destino = target_dir.join(&nombre_final);
        fs::write(&destino, pdf_bytes).map_err(|e| {
            format!(
                "No se pudo guardar el PDF en '{}': {}",
                destino.display(),
                e
            )
        })?;
        Ok(destino.to_string_lossy().to_string())
    }

    fn cargar_etiquetas_por_instancia(&self) -> Result<HashMap<i64, Vec<String>>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT ie.instancia_id, e.nombre
             FROM instancia_etiquetas ie
             INNER JOIN etiquetas_instancia e ON e.id = ie.etiqueta_id
             ORDER BY e.nombre ASC",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut mapa: HashMap<i64, Vec<String>> = HashMap::new();
        for row in rows {
            let (instancia_id, nombre) = row?;
            mapa.entry(instancia_id).or_default().push(nombre);
        }
        Ok(mapa)
    }

    pub fn insert_instancia(
        &self,
        instancia: &InstanciaOrganismo,
        pdf_bytes: Option<&[u8]>,
    ) -> Result<InstanciaOrganismo, String> {
        let cfg_dir = self
            .get_configuracion()
            .map(|c| c.directorio_instancias_pdf)
            .unwrap_or_else(|_| "instancias_organismos".to_string());
        let dir_ref = if instancia.directorio_ref.trim().is_empty() {
            cfg_dir
        } else {
            instancia.directorio_ref.trim().to_string()
        };
        let mut pdf_nombre_guardado = clean_opt_option_string(&instancia.pdf_nombre);
        let mut pdf_ruta_guardada = clean_opt_option_string(&instancia.pdf_ruta);
        if let Some(bytes) = pdf_bytes {
            let nombre_base = pdf_nombre_guardado
                .clone()
                .unwrap_or_else(|| "instancia.pdf".to_string());
            let ruta_fisica = self.guardar_pdf_en_directorio_con_defecto(
                &dir_ref,
                "instancias_organismos",
                &nombre_base,
                bytes,
            )?;
            let nombre_archivo = std::path::Path::new(&ruta_fisica)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or(nombre_base);
            pdf_nombre_guardado = Some(nombre_archivo);
            pdf_ruta_guardada = Some(ruta_fisica);
        }
        let plazo_dias = if instancia.plazo_dias > 0 {
            instancia.plazo_dias
        } else {
            30
        };
        let dias_aviso = if instancia.dias_aviso >= 0 {
            instancia.dias_aviso
        } else {
            5
        };
        let estado_limpio =
            clean_opt_string(&instancia.estado).unwrap_or_else(|| "Presentada".to_string());
        let ejercicio_calc = instancia
            .ejercicio
            .or_else(|| Self::extraer_ejercicio_iso(&instancia.fecha_envio));
        let expediente_limpio = clean_opt_option_string(&instancia.expediente_ref);
        self.conn
            .execute(
                "INSERT INTO instancias (
                    organismo, fecha_envio, asunto, descripcion,
                    es_transparencia, plazo_dias, dias_aviso, fecha_limite_transparencia,
                    directorio_ref, pdf_nombre, pdf_ruta, estado, ejercicio, expediente_ref
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    instancia.organismo.trim(),
                    instancia.fecha_envio.trim(),
                    instancia.asunto.trim(),
                    instancia.descripcion.trim(),
                    instancia.es_transparencia,
                    plazo_dias,
                    dias_aviso,
                    clean_opt_option_string(&instancia.fecha_limite_transparencia),
                    dir_ref,
                    pdf_nombre_guardado,
                    pdf_ruta_guardada,
                    estado_limpio,
                    ejercicio_calc,
                    expediente_limpio,
                ],
            )
            .map_err(|e| format!("Error guardando instancia en SQLite: {}", e))?;
        let id = self.conn.last_insert_rowid();
        let mut etiquetas_guardadas = Vec::new();
        for raw_tag in &instancia.etiquetas {
            let tag = raw_tag.trim();
            if tag.is_empty() {
                continue;
            }
            self.conn
                .execute(
                    "INSERT INTO etiquetas_instancia (nombre, color) VALUES (?1, NULL) ON CONFLICT(nombre) DO NOTHING",
                    params![tag],
                )
                .map_err(|e| format!("Error guardando etiqueta '{}': {}", tag, e))?;
            let etiqueta_id: i64 = self
                .conn
                .query_row(
                    "SELECT id FROM etiquetas_instancia WHERE nombre = ?1 COLLATE NOCASE",
                    params![tag],
                    |row| row.get(0),
                )
                .map_err(|e| format!("Error consultando etiqueta '{}': {}", tag, e))?;
            self.conn
                .execute(
                    "INSERT OR IGNORE INTO instancia_etiquetas (instancia_id, etiqueta_id) VALUES (?1, ?2)",
                    params![id, etiqueta_id],
                )
                .map_err(|e| format!("Error asociando etiqueta a instancia: {}", e))?;
            if !etiquetas_guardadas
                .iter()
                .any(|e: &String| e.eq_ignore_ascii_case(tag))
            {
                etiquetas_guardadas.push(tag.to_string());
            }
        }
        Ok(InstanciaOrganismo {
            id,
            organismo: instancia.organismo.trim().to_string(),
            fecha_envio: instancia.fecha_envio.trim().to_string(),
            asunto: instancia.asunto.trim().to_string(),
            descripcion: instancia.descripcion.trim().to_string(),
            es_transparencia: instancia.es_transparencia,
            plazo_dias,
            dias_aviso,
            fecha_limite_transparencia: clean_opt_option_string(
                &instancia.fecha_limite_transparencia,
            ),
            directorio_ref: dir_ref,
            pdf_nombre: pdf_nombre_guardado,
            pdf_ruta: pdf_ruta_guardada,
            estado: estado_limpio,
            ejercicio: ejercicio_calc,
            expediente_ref: expediente_limpio,
            etiquetas: etiquetas_guardadas,
        })
    }

    pub fn list_instancias(&self) -> Result<Vec<InstanciaOrganismo>, rusqlite::Error> {
        let mut etiquetas_map = self.cargar_etiquetas_por_instancia()?;
        let mut stmt = self.conn.prepare(
            "SELECT id, organismo, fecha_envio, asunto, descripcion,
                    es_transparencia, plazo_dias, dias_aviso, fecha_limite_transparencia,
                    directorio_ref, pdf_nombre, pdf_ruta, estado, ejercicio, expediente_ref
             FROM instancias ORDER BY fecha_envio DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![], |row| {
            let id: i64 = row.get(0)?;
            Ok(InstanciaOrganismo {
                id,
                organismo: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                fecha_envio: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                asunto: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                descripcion: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                es_transparencia: row.get(5)?,
                plazo_dias: row.get::<_, i32>(6).unwrap_or(30),
                dias_aviso: row.get::<_, i32>(7).unwrap_or(5),
                fecha_limite_transparencia: row.get(8)?,
                directorio_ref: row
                    .get::<_, Option<String>>(9)?
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "instancias_organismos".to_string()),
                pdf_nombre: row.get(10)?,
                pdf_ruta: row.get(11)?,
                estado: row
                    .get::<_, Option<String>>(12)?
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "Presentada".to_string()),
                ejercicio: row.get(13)?,
                expediente_ref: row.get(14)?,
                etiquetas: etiquetas_map.remove(&id).unwrap_or_default(),
            })
        })?;
        rows.collect()
    }

    pub fn insert_acta(&self, acta: &Acta, pdf_bytes: Option<&[u8]>) -> Result<Acta, String> {
        let cfg_dir = self
            .get_configuracion()
            .map(|c| c.directorio_actas_pdf)
            .unwrap_or_else(|_| "actas_asamblea".to_string());
        let dir_ref = if acta.directorio_ref.trim().is_empty() {
            cfg_dir
        } else {
            acta.directorio_ref.trim().to_string()
        };
        let mut pdf_nombre_guardado = clean_opt_option_string(&acta.pdf_nombre);
        let mut pdf_ruta_guardada = clean_opt_option_string(&acta.pdf_ruta);
        if let Some(bytes) = pdf_bytes {
            let nombre_base = pdf_nombre_guardado
                .clone()
                .unwrap_or_else(|| "acta.pdf".to_string());
            let ruta_fisica = self.guardar_pdf_en_directorio_con_defecto(
                &dir_ref,
                "actas_asamblea",
                &nombre_base,
                bytes,
            )?;
            let nombre_archivo = std::path::Path::new(&ruta_fisica)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or(nombre_base);
            pdf_nombre_guardado = Some(nombre_archivo);
            pdf_ruta_guardada = Some(ruta_fisica);
        }
        let tipo_limpio =
            clean_opt_string(&acta.tipo).unwrap_or_else(|| "Asamblea General".to_string());
        self.conn.execute(
            "INSERT INTO actas (titulo, tipo, fecha, asistentes, acuerdos, directorio_ref, pdf_nombre, pdf_ruta) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![acta.titulo.trim(), tipo_limpio, acta.fecha.trim(), acta.asistentes.trim(), acta.acuerdos.trim(), dir_ref, pdf_nombre_guardado, pdf_ruta_guardada],
        ).map_err(|e| format!("Error guardando acta en SQLite: {}", e))?;
        let id = self.conn.last_insert_rowid();
        Ok(Acta {
            id,
            titulo: acta.titulo.trim().to_string(),
            tipo: tipo_limpio,
            fecha: acta.fecha.trim().to_string(),
            asistentes: acta.asistentes.trim().to_string(),
            acuerdos: acta.acuerdos.trim().to_string(),
            directorio_ref: dir_ref,
            pdf_nombre: pdf_nombre_guardado,
            pdf_ruta: pdf_ruta_guardada,
        })
    }

    pub fn list_actas(&self) -> Result<Vec<Acta>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, titulo, tipo, fecha, asistentes, acuerdos, directorio_ref, pdf_nombre, pdf_ruta FROM actas ORDER BY fecha DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(Acta {
                id: row.get(0)?,
                titulo: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                tipo: row
                    .get::<_, Option<String>>(2)?
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "Asamblea General".to_string()),
                fecha: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                asistentes: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                acuerdos: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                directorio_ref: row
                    .get::<_, Option<String>>(6)?
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "actas_asamblea".to_string()),
                pdf_nombre: row.get(7)?,
                pdf_ruta: row.get(8)?,
            })
        })?;
        rows.collect()
    }

    pub fn insert_comunicado(
        &self,
        comunicado: &Comunicado,
    ) -> Result<Comunicado, rusqlite::Error> {
        let canal_limpio =
            clean_opt_string(&comunicado.canal).unwrap_or_else(|| "Correo electrónico".to_string());
        let acta_titulo_limpio = clean_opt_option_string(&comunicado.acta_titulo);
        self.conn.execute(
            "INSERT INTO comunicados (asunto, fecha, canal, acta_id, acta_titulo, mensaje) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![comunicado.asunto.trim(), comunicado.fecha.trim(), canal_limpio, comunicado.acta_id, acta_titulo_limpio, comunicado.mensaje.trim()],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(Comunicado {
            id,
            asunto: comunicado.asunto.trim().to_string(),
            fecha: comunicado.fecha.trim().to_string(),
            canal: canal_limpio,
            acta_id: comunicado.acta_id,
            acta_titulo: acta_titulo_limpio,
            mensaje: comunicado.mensaje.trim().to_string(),
        })
    }

    pub fn list_comunicados(&self) -> Result<Vec<Comunicado>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, asunto, fecha, canal, acta_id, acta_titulo, mensaje FROM comunicados ORDER BY fecha DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(Comunicado {
                id: row.get(0)?,
                asunto: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                fecha: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                canal: row
                    .get::<_, Option<String>>(3)?
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "Correo electrónico".to_string()),
                acta_id: row.get(4)?,
                acta_titulo: row.get(5)?,
                mensaje: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
            })
        })?;
        rows.collect()
    }

    // ========================================================================
    // v0.4.0: Actividades, Monitores y Generador de papeleo municipal
    // ========================================================================

    pub fn list_actividades(&self) -> Result<Vec<Actividad>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, nombre, tipo, fecha_inicio, fecha_fin, horario, ubicacion,
                    aforo_maximo, inscritos, via_publica, requiere_plan_emergencia,
                    expediente_ayto, estado, proyecto_id, notas
             FROM actividades ORDER BY fecha_inicio DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(Actividad {
                id: row.get(0)?,
                nombre: row.get(1)?,
                tipo: row
                    .get::<_, Option<String>>(2)?
                    .unwrap_or_else(|| "General".to_string()),
                fecha_inicio: row.get(3)?,
                fecha_fin: row.get(4)?,
                horario: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                ubicacion: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
                aforo_maximo: row.get::<_, i64>(7).unwrap_or(0),
                inscritos: row.get::<_, i64>(8).unwrap_or(0),
                via_publica: row.get::<_, i64>(9).unwrap_or(0) != 0,
                requiere_plan_emergencia: row.get::<_, i64>(10).unwrap_or(0) != 0,
                expediente_ayto: row.get(11)?,
                estado: row
                    .get::<_, Option<String>>(12)?
                    .unwrap_or_else(|| "Planificada".to_string()),
                proyecto_id: row.get(13)?,
                notas: row.get(14)?,
            })
        })?;
        rows.collect()
    }

    pub fn insert_actividad(&self, act: &Actividad) -> Result<Actividad, rusqlite::Error> {
        let proyecto_id = act.proyecto_id.filter(|&id| id > 0);
        let estado = clean_opt_string(&act.estado).unwrap_or_else(|| "Planificada".to_string());
        self.conn.execute(
            "INSERT INTO actividades (
                nombre, tipo, fecha_inicio, fecha_fin, horario, ubicacion,
                aforo_maximo, inscritos, via_publica, requiere_plan_emergencia,
                expediente_ayto, estado, proyecto_id, notas
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                act.nombre.trim(),
                clean_opt_string(&act.tipo).unwrap_or_else(|| "General".to_string()),
                act.fecha_inicio.trim(),
                act.fecha_fin.trim(),
                act.horario.trim(),
                act.ubicacion.trim(),
                act.aforo_maximo.max(0),
                act.inscritos.max(0),
                if act.via_publica { 1 } else { 0 },
                if act.requiere_plan_emergencia { 1 } else { 0 },
                clean_opt_option_string(&act.expediente_ayto),
                estado,
                proyecto_id,
                clean_opt_option_string(&act.notas),
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(Actividad {
            id,
            nombre: act.nombre.trim().to_string(),
            tipo: clean_opt_string(&act.tipo).unwrap_or_else(|| "General".to_string()),
            fecha_inicio: act.fecha_inicio.trim().to_string(),
            fecha_fin: act.fecha_fin.trim().to_string(),
            horario: act.horario.trim().to_string(),
            ubicacion: act.ubicacion.trim().to_string(),
            aforo_maximo: act.aforo_maximo.max(0),
            inscritos: act.inscritos.max(0),
            via_publica: act.via_publica,
            requiere_plan_emergencia: act.requiere_plan_emergencia,
            expediente_ayto: clean_opt_option_string(&act.expediente_ayto),
            estado,
            proyecto_id,
            notas: clean_opt_option_string(&act.notas),
        })
    }

    pub fn list_monitores(&self) -> Result<Vec<Monitor>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, nombre, apellidos, dni, telefono, email, titulacion,
                    caducidad_titulo, cert_delitos_sexuales_fecha, seguro_ok, estado
             FROM monitores ORDER BY apellidos, nombre",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(Monitor {
                id: row.get(0)?,
                nombre: row.get(1)?,
                apellidos: row.get(2)?,
                dni: row.get(3)?,
                telefono: row.get(4)?,
                email: row.get(5)?,
                titulacion: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
                caducidad_titulo: row.get(7)?,
                cert_delitos_sexuales_fecha: row.get(8)?,
                seguro_ok: row.get::<_, i64>(9).unwrap_or(0) != 0,
                estado: row
                    .get::<_, Option<String>>(10)?
                    .unwrap_or_else(|| "Activo".to_string()),
            })
        })?;
        rows.collect()
    }

    pub fn insert_monitor(&self, mon: &Monitor) -> Result<Monitor, rusqlite::Error> {
        let estado = clean_opt_string(&mon.estado).unwrap_or_else(|| "Activo".to_string());
        self.conn.execute(
            "INSERT INTO monitores (
                nombre, apellidos, dni, telefono, email, titulacion,
                caducidad_titulo, cert_delitos_sexuales_fecha, seguro_ok, estado
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                mon.nombre.trim(),
                mon.apellidos.trim(),
                mon.dni.trim(),
                clean_opt_option_string(&mon.telefono),
                clean_opt_option_string(&mon.email),
                mon.titulacion.trim(),
                clean_opt_option_string(&mon.caducidad_titulo),
                clean_opt_option_string(&mon.cert_delitos_sexuales_fecha),
                if mon.seguro_ok { 1 } else { 0 },
                estado,
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(Monitor {
            id,
            nombre: mon.nombre.trim().to_string(),
            apellidos: mon.apellidos.trim().to_string(),
            dni: mon.dni.trim().to_string(),
            telefono: clean_opt_option_string(&mon.telefono),
            email: clean_opt_option_string(&mon.email),
            titulacion: mon.titulacion.trim().to_string(),
            caducidad_titulo: clean_opt_option_string(&mon.caducidad_titulo),
            cert_delitos_sexuales_fecha: clean_opt_option_string(&mon.cert_delitos_sexuales_fecha),
            seguro_ok: mon.seguro_ok,
            estado,
        })
    }

    pub fn list_actividad_monitores(
        &self,
        actividad_id: i64,
    ) -> Result<Vec<ActividadMonitor>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT am.id, am.actividad_id, am.monitor_id,
                    TRIM(m.apellidos || ', ' || m.nombre), am.rol, am.horas
             FROM actividad_monitores am
             INNER JOIN monitores m ON m.id = am.monitor_id
             WHERE am.actividad_id = ?1
             ORDER BY am.id ASC",
        )?;
        let rows = stmt.query_map(params![actividad_id], |row| {
            Ok(ActividadMonitor {
                id: row.get(0)?,
                actividad_id: row.get(1)?,
                monitor_id: row.get(2)?,
                monitor_nombre: row.get(3)?,
                rol: row
                    .get::<_, Option<String>>(4)?
                    .unwrap_or_else(|| "Monitor".to_string()),
                horas: row.get::<_, f64>(5).unwrap_or(0.0),
            })
        })?;
        rows.collect()
    }

    pub fn asignar_monitor_actividad(
        &self,
        actividad_id: i64,
        monitor_id: i64,
        rol: &str,
        horas: f64,
    ) -> Result<ActividadMonitor, String> {
        let (nombre, apellidos, cad_titulo, cert_sex, seguro_ok): (
            String,
            String,
            Option<String>,
            Option<String>,
            i64,
        ) = self
            .conn
            .query_row(
                "SELECT nombre, apellidos, caducidad_titulo, cert_delitos_sexuales_fecha, seguro_ok
                 FROM monitores WHERE id = ?1",
                params![monitor_id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .map_err(|e| format!("Monitor no encontrado: {}", e))?;

        let hoy = hoy_iso();
        if seguro_ok == 0 {
            return Err("El monitor no tiene el seguro en regla (seguro_ok = false).".to_string());
        }
        if let Some(cad) = cad_titulo.as_deref().filter(|s| !s.trim().is_empty()) {
            if cad < hoy.as_str() {
                return Err(format!("La titulación del monitor caducó el {}.", cad));
            }
        }
        if cert_sex
            .as_deref()
            .map(|s| s.trim().is_empty())
            .unwrap_or(true)
        {
            return Err(
                "Falta la fecha del certificado de delitos sexuales del monitor.".to_string(),
            );
        }

        let rol_limpio = clean_opt_string(rol).unwrap_or_else(|| "Monitor".to_string());
        self.conn
            .execute(
                "INSERT INTO actividad_monitores (actividad_id, monitor_id, rol, horas)
                 VALUES (?1, ?2, ?3, ?4)",
                params![actividad_id, monitor_id, rol_limpio, horas.max(0.0)],
            )
            .map_err(|e| format!("Error asignando monitor a actividad: {}", e))?;
        let id = self.conn.last_insert_rowid();
        Ok(ActividadMonitor {
            id,
            actividad_id,
            monitor_id,
            monitor_nombre: format!("{}, {}", apellidos, nombre),
            rol: rol_limpio,
            horas: horas.max(0.0),
        })
    }

    pub fn list_tramites_municipales(&self) -> Result<Vec<TramiteMunicipal>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT tm.id, tm.actividad_id, COALESCE(a.nombre, ''), tm.tipo_tramite,
                    tm.fecha_borrador, tm.cumplimiento_ok, tm.observaciones_normativa, tm.ruta_documento
             FROM tramites_municipales tm
             LEFT JOIN actividades a ON a.id = tm.actividad_id
             ORDER BY tm.id DESC",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(TramiteMunicipal {
                id: row.get(0)?,
                actividad_id: row.get(1)?,
                actividad_nombre: row.get(2)?,
                tipo_tramite: row.get(3)?,
                fecha_borrador: row.get(4)?,
                cumplimiento_ok: row.get::<_, i64>(5).unwrap_or(0) != 0,
                observaciones_normativa: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
                ruta_documento: row.get(7)?,
            })
        })?;
        rows.collect()
    }

    pub fn generar_tramite_municipal(
        &self,
        actividad_id: i64,
        tipo_tramite: &str,
        checklist: &ChecklistNormativa,
    ) -> Result<TramiteMunicipal, String> {
        let cfg = self.get_configuracion().unwrap_or_default();
        // Datos de la actividad que necesita el trámite municipal.
        type FilaActividad = (
            String,
            String,
            String,
            String,
            String,
            String,
            i64,
            i64,
            i64,
            i64,
            Option<String>,
        );
        let (
            nombre,
            tipo_act,
            f_ini,
            f_fin,
            horario,
            ubicacion,
            aforo,
            inscritos,
            via_pub,
            plan_em,
            exp_ayto,
        ): FilaActividad = self
            .conn
            .query_row(
                "SELECT nombre, tipo, fecha_inicio, fecha_fin, horario, ubicacion,
                        aforo_maximo, inscritos, via_publica, requiere_plan_emergencia, expediente_ayto
                 FROM actividades WHERE id = ?1",
                params![actividad_id],
                |row| {
                    Ok((
                        row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?,
                        row.get(5)?, row.get(6)?, row.get(7)?, row.get(8)?, row.get(9)?, row.get(10)?,
                    ))
                },
            )
            .map_err(|e| format!("Actividad no encontrada: {}", e))?;

        let monitores_asignados = self
            .list_actividad_monitores(actividad_id)
            .map_err(|e| format!("Error consultando monitores: {}", e))?;
        let n_monitores = monitores_asignados.len() as i64;
        let ratio_requerido = if inscritos > 0 {
            ((inscritos as f64) / 10.0).ceil() as i64
        } else {
            0
        };
        let ratio_ok = n_monitores >= ratio_requerido;

        let mut incidencias = Vec::new();
        if !checklist.seguro_rc {
            incidencias.push("Falta confirmar seguro de RC.");
        }
        if !checklist.primeros_auxilios {
            incidencias.push("Falta confirmar botiquín / primeros auxilios.");
        }
        if !checklist.rgpd_inscripciones {
            incidencias.push("Falta confirmar cláusula RGPD en inscripciones.");
        }
        if plan_em != 0 && !checklist.plan_autoproteccion {
            incidencias.push("Actividad con plan de emergencia requerido sin marcar.");
        }
        if !ratio_ok {
            incidencias.push("Ratio de monitores insuficiente (orientativo 1:10).");
        }

        let cumplimiento_ok = incidencias.is_empty();
        let obs = if cumplimiento_ok {
            format!(
                "Cumplimiento OK. Monitores asignados: {} (ratio orientativo 1:10 para {} inscritos).",
                n_monitores, inscritos
            )
        } else {
            incidencias.join(" ")
        };

        let dir_tramites = self.base_dir.join("tramites_municipales");
        fs::create_dir_all(&dir_tramites)
            .map_err(|e| format!("No se pudo crear carpeta de trámites: {}", e))?;
        let fecha_borrador = hoy_iso();
        let tipo_limpio =
            clean_opt_string(tipo_tramite).unwrap_or_else(|| "Declaración responsable".to_string());
        let slug_tipo: String = tipo_limpio
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let file_name = format!(
            "tramite_act{}_{}_{}.html",
            actividad_id,
            slug_tipo,
            Local::now().format("%Y%m%d_%H%M%S")
        );
        let ruta_doc = dir_tramites.join(&file_name);

        let filas_monitores = if monitores_asignados.is_empty() {
            "<li>Sin monitores asignados</li>".to_string()
        } else {
            monitores_asignados
                .iter()
                .map(|m| {
                    format!(
                        "<li>{} — {} ({:.1} h)</li>",
                        escape_html(&m.monitor_nombre),
                        escape_html(&m.rol),
                        m.horas
                    )
                })
                .collect::<Vec<_>>()
                .join("")
        };

        let html = format!(
            "<!doctype html><html lang=\"es\"><head><meta charset=\"utf-8\"><title>{}</title>\
             <style>body{{font-family:system-ui,sans-serif;max-width:820px;margin:2rem auto;color:#18222f;}}\
             h1{{border-bottom:2px solid #1f5fa5;padding-bottom:.4rem;}}\
             .box{{border:1px solid #d9e1e8;border-radius:8px;padding:1rem;margin:1rem 0;}}\
             .ok{{color:#067647;font-weight:700;}}.warn{{color:#b42318;font-weight:700;}}\
             @media print{{.no-print{{display:none;}}}}</style></head><body>\
             <div class=\"no-print\" style=\"margin-bottom:1rem;\"><button onclick=\"window.print()\">Imprimir / Guardar PDF</button></div>\
             <h1>{}</h1>\
             <p><strong>Entidad:</strong> {} · <strong>Fecha borrador:</strong> {}</p>\
             <div class=\"box\"><h3>Datos de la actividad</h3>\
             <p><strong>Actividad:</strong> {} ({}) · <strong>Expediente:</strong> {}</p>\
             <p><strong>Fechas:</strong> {} a {} · <strong>Horario:</strong> {}</p>\
             <p><strong>Ubicación:</strong> {} · <strong>Aforo:</strong> {} · <strong>Inscritos:</strong> {}</p>\
             <p><strong>Vía pública:</strong> {} · <strong>Plan emergencia:</strong> {}</p></div>\
             <div class=\"box\"><h3>Equipo y habilitaciones</h3><ul>{}</ul></div>\
             <div class=\"box\"><h3>Checklist normativo</h3>\
             <ul><li>Seguro RC: {}</li><li>Primeros auxilios: {}</li><li>RGPD inscripciones: {}</li><li>Plan autoprotección: {}</li></ul>\
             <p class=\"{}\">{}</p></div></body></html>",
            escape_html(&tipo_limpio),
            escape_html(&tipo_limpio),
            escape_html(&cfg.nombre_asociacion),
            escape_html(&fecha_borrador),
            escape_html(&nombre),
            escape_html(&tipo_act),
            escape_html(exp_ayto.as_deref().unwrap_or("Pendiente")),
            escape_html(&f_ini),
            escape_html(&f_fin),
            escape_html(&horario),
            escape_html(&ubicacion),
            aforo,
            inscritos,
            if via_pub != 0 { "Sí" } else { "No" },
            if plan_em != 0 { "Sí" } else { "No" },
            filas_monitores,
            if checklist.seguro_rc { "OK" } else { "Pendiente" },
            if checklist.primeros_auxilios { "OK" } else { "Pendiente" },
            if checklist.rgpd_inscripciones { "OK" } else { "Pendiente" },
            if checklist.plan_autoproteccion { "OK" } else { "Pendiente" },
            if cumplimiento_ok { "ok" } else { "warn" },
            escape_html(&obs),
        );

        fs::write(&ruta_doc, html.as_bytes())
            .map_err(|e| format!("Error escribiendo documento municipal: {}", e))?;

        let ruta_str = ruta_doc.to_string_lossy().to_string();
        self.conn
            .execute(
                "INSERT INTO tramites_municipales (
                    actividad_id, tipo_tramite, fecha_borrador, cumplimiento_ok,
                    observaciones_normativa, ruta_documento
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    actividad_id,
                    tipo_limpio,
                    fecha_borrador,
                    if cumplimiento_ok { 1 } else { 0 },
                    obs,
                    ruta_str,
                ],
            )
            .map_err(|e| format!("Error guardando trámite municipal: {}", e))?;

        let id = self.conn.last_insert_rowid();
        Ok(TramiteMunicipal {
            id,
            actividad_id,
            actividad_nombre: nombre,
            tipo_tramite: tipo_limpio,
            fecha_borrador,
            cumplimiento_ok,
            observaciones_normativa: obs,
            ruta_documento: ruta_str,
        })
    }
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS configuracion_asociacion (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    nombre_asociacion TEXT NOT NULL DEFAULT 'Gestor Asociación',
    subtitulo_asociacion TEXT NOT NULL DEFAULT 'Socios, Actas e Instancias',
    icono_tipo TEXT NOT NULL DEFAULT 'texto',
    icono_valor TEXT NOT NULL DEFAULT 'GA',
    icono_data_url TEXT,
    directorio_actas_pdf TEXT NOT NULL DEFAULT 'actas_asamblea',
    directorio_instancias_pdf TEXT NOT NULL DEFAULT 'instancias_organismos'
);

CREATE TABLE IF NOT EXISTS socios (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    nombre TEXT NOT NULL DEFAULT '',
    apellidos TEXT NOT NULL DEFAULT '',
    dni TEXT DEFAULT '',
    email TEXT,
    telefono TEXT,
    direccion TEXT,
    fecha_alta TEXT NOT NULL,
    fecha_baja TEXT,
    cuota_mensual REAL NOT NULL,
    periodicidad_cuota INTEGER NOT NULL DEFAULT 1,
    es_familia INTEGER NOT NULL DEFAULT 1,
    estado TEXT NOT NULL,
    motivo_estado TEXT,
    rgpd_consentimiento_fecha TEXT,
    rgpd_version TEXT
);

CREATE TABLE IF NOT EXISTS familiares (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    socio_id INTEGER NOT NULL,
    nombre TEXT NOT NULL DEFAULT '',
    apellido1 TEXT NOT NULL DEFAULT '',
    apellido2 TEXT,
    relacion TEXT NOT NULL DEFAULT 'Otro familiar',
    dni TEXT,
    fecha_nacimiento TEXT,
    activo INTEGER NOT NULL DEFAULT 1,
    FOREIGN KEY (socio_id) REFERENCES socios(id)
);

CREATE TABLE IF NOT EXISTS cuotas (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    socio_id INTEGER NOT NULL,
    socio_nombre TEXT NOT NULL,
    importe REAL NOT NULL,
    mes INTEGER NOT NULL,
    año INTEGER NOT NULL,
    fecha_pago TEXT,
    estado TEXT NOT NULL,
    referencia_bancaria TEXT,
    forma_pago TEXT,
    numero_recibo TEXT,
    fecha_emision_recibo TEXT,
    ruta_recibo_pdf TEXT,
    FOREIGN KEY (socio_id) REFERENCES socios(id)
);

CREATE TABLE IF NOT EXISTS movimientos_bancarios (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    fecha TEXT NOT NULL,
    concepto TEXT NOT NULL,
    importe REAL NOT NULL,
    tipo TEXT NOT NULL,
    cuenta_origen TEXT,
    cuenta_destino TEXT,
    socio_id INTEGER REFERENCES socios(id),
    cuota_id INTEGER REFERENCES cuotas(id),
    ordenante TEXT,
    referencia_externa TEXT,
    estado_conciliacion TEXT NOT NULL DEFAULT 'sin_asignar',
    fingerprint TEXT
);

CREATE TABLE IF NOT EXISTS partidas (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    fecha TEXT NOT NULL,
    descripcion TEXT NOT NULL,
    importe REAL NOT NULL,
    tipo TEXT NOT NULL,
    referencia TEXT,
    proyecto_id INTEGER,
    FOREIGN KEY (proyecto_id) REFERENCES proyectos(id)
);

CREATE TABLE IF NOT EXISTS proyectos (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    nombre TEXT NOT NULL,
    descripcion TEXT,
    fecha_inicio TEXT NOT NULL,
    fecha_fin TEXT,
    estado TEXT NOT NULL,
    presupuesto REAL NOT NULL
);

CREATE TABLE IF NOT EXISTS participantes_proyecto (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    proyecto_id INTEGER NOT NULL,
    persona_id INTEGER NOT NULL,
    nombre TEXT NOT NULL,
    es_socio INTEGER NOT NULL,
    rol TEXT,
    aportacion REAL DEFAULT 0,
    FOREIGN KEY (proyecto_id) REFERENCES proyectos(id)
);

CREATE TABLE IF NOT EXISTS activos (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    nombre TEXT NOT NULL,
    descripcion TEXT,
    tipo TEXT NOT NULL,
    valor_compra REAL NOT NULL,
    fecha_compra TEXT NOT NULL,
    estado TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS prestamos (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    activo_id INTEGER NOT NULL,
    activo_nombre TEXT NOT NULL,
    prestatario_id INTEGER NOT NULL,
    prestatario_nombre TEXT NOT NULL,
    fecha_prestamo TEXT NOT NULL,
    fecha_devolucion TEXT,
    estado TEXT NOT NULL,
    notas TEXT,
    FOREIGN KEY (activo_id) REFERENCES activos(id)
);

CREATE TABLE IF NOT EXISTS instancias (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    organismo TEXT NOT NULL,
    fecha_envio TEXT NOT NULL,
    asunto TEXT NOT NULL,
    descripcion TEXT NOT NULL DEFAULT '',
    es_transparencia INTEGER NOT NULL DEFAULT 0,
    plazo_dias INTEGER NOT NULL DEFAULT 30,
    dias_aviso INTEGER NOT NULL DEFAULT 5,
    fecha_limite_transparencia TEXT,
    directorio_ref TEXT NOT NULL DEFAULT 'instancias_organismos',
    pdf_nombre TEXT,
    pdf_ruta TEXT,
    estado TEXT NOT NULL DEFAULT 'Presentada',
    ejercicio INTEGER,
    expediente_ref TEXT
);

CREATE TABLE IF NOT EXISTS actas (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    titulo TEXT NOT NULL,
    tipo TEXT NOT NULL DEFAULT 'Asamblea General',
    fecha TEXT NOT NULL,
    asistentes TEXT NOT NULL DEFAULT '',
    acuerdos TEXT NOT NULL DEFAULT '',
    directorio_ref TEXT NOT NULL DEFAULT 'actas_asamblea',
    pdf_nombre TEXT,
    pdf_ruta TEXT
);

CREATE TABLE IF NOT EXISTS comunicados (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    asunto TEXT NOT NULL,
    fecha TEXT NOT NULL,
    canal TEXT NOT NULL DEFAULT 'Correo electrónico',
    acta_id INTEGER,
    acta_titulo TEXT,
    mensaje TEXT NOT NULL DEFAULT '',
    FOREIGN KEY (acta_id) REFERENCES actas(id)
);

CREATE TABLE IF NOT EXISTS actividades (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    nombre TEXT NOT NULL,
    tipo TEXT NOT NULL DEFAULT 'General',
    fecha_inicio TEXT NOT NULL,
    fecha_fin TEXT NOT NULL,
    horario TEXT NOT NULL DEFAULT '',
    ubicacion TEXT NOT NULL DEFAULT '',
    aforo_maximo INTEGER NOT NULL DEFAULT 0,
    inscritos INTEGER NOT NULL DEFAULT 0,
    via_publica INTEGER NOT NULL DEFAULT 0,
    requiere_plan_emergencia INTEGER NOT NULL DEFAULT 0,
    expediente_ayto TEXT,
    estado TEXT NOT NULL DEFAULT 'Planificada',
    proyecto_id INTEGER,
    notas TEXT
);

CREATE TABLE IF NOT EXISTS monitores (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    nombre TEXT NOT NULL,
    apellidos TEXT NOT NULL,
    dni TEXT NOT NULL,
    telefono TEXT,
    email TEXT,
    titulacion TEXT NOT NULL DEFAULT '',
    caducidad_titulo TEXT,
    cert_delitos_sexuales_fecha TEXT,
    seguro_ok INTEGER NOT NULL DEFAULT 0,
    estado TEXT NOT NULL DEFAULT 'Activo'
);

CREATE TABLE IF NOT EXISTS actividad_monitores (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    actividad_id INTEGER NOT NULL,
    monitor_id INTEGER NOT NULL,
    rol TEXT NOT NULL DEFAULT 'Monitor',
    horas REAL NOT NULL DEFAULT 0,
    FOREIGN KEY (actividad_id) REFERENCES actividades(id) ON DELETE CASCADE,
    FOREIGN KEY (monitor_id) REFERENCES monitores(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS tramites_municipales (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    actividad_id INTEGER NOT NULL,
    tipo_tramite TEXT NOT NULL,
    fecha_borrador TEXT NOT NULL,
    cumplimiento_ok INTEGER NOT NULL DEFAULT 0,
    observaciones_normativa TEXT NOT NULL DEFAULT '',
    ruta_documento TEXT NOT NULL,
    FOREIGN KEY (actividad_id) REFERENCES actividades(id) ON DELETE CASCADE
);
"#;

// ============================================================================
// Pruebas
// ============================================================================

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Socio sencillo para las pruebas de cuota.
    fn socio(nombre: &str, cuota_mensual: f64, periodicidad: u8) -> Socio {
        Socio {
            id: 0,
            nombre: nombre.to_string(),
            apellidos: "Apellidos".to_string(),
            dni: String::new(),
            email: String::new(),
            telefono: String::new(),
            direccion: String::new(),
            fecha_alta: "2027-01-01".to_string(),
            fecha_baja: None,
            cuota_mensual,
            periodicidad_cuota: periodicidad,
            es_familia: false,
            estado: SocioEstado::Activo,
            motivo_estado: None,
            rgpd_consentimiento_fecha: None,
            rgpd_version: None,
        }
    }

    fn id_socio(db: &Database, nombre: &str) -> i64 {
        db.list_socios()
            .unwrap()
            .into_iter()
            .find(|s| s.nombre == nombre)
            .map(|s| s.id)
            .expect("el socio debería existir")
    }

    fn insertar_cuota(
        db: &Database,
        socio_id: i64,
        mes: u32,
        ano: u32,
        importe: f64,
        estado: &str,
        numero_recibo: Option<&str>,
    ) -> i64 {
        db.conn
            .execute(
                "INSERT INTO cuotas (socio_id, socio_nombre, importe, mes, año, estado, numero_recibo)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![socio_id, "Apellidos, ", importe, mes, ano, estado, numero_recibo],
            )
            .unwrap();
        db.conn.last_insert_rowid()
    }

    #[test]
    fn cuotas_del_periodo_solo_para_socios_activos() {
        let db = Database::nueva_para_pruebas().unwrap();
        db.insert_socio(&socio("Ana", 20.0, 1)).unwrap();
        db.insert_socio(&socio("Luis", 0.0, 1)).unwrap();

        assert_eq!(db.crear_cuotas_periodo(1, 2027).unwrap(), 1);

        let cuotas = db.list_cuotas(None).unwrap();
        assert_eq!(cuotas.len(), 1);
        assert_eq!(cuotas[0].importe, 20.0);
        assert_eq!(cuotas[0].mes, 1);
        assert_eq!(cuotas[0].año, 2027);
    }

    #[test]
    fn generar_cuotas_dos_veces_no_crea_duplicados() {
        let db = Database::nueva_para_pruebas().unwrap();
        db.insert_socio(&socio("Ana", 20.0, 1)).unwrap();

        assert_eq!(db.crear_cuotas_periodo(2, 2027).unwrap(), 1);
        // Segunda vez: no crea nada y no deja dos cuotas del mismo mes.
        assert_eq!(db.crear_cuotas_periodo(2, 2027).unwrap(), 0);
        assert_eq!(db.list_cuotas(None).unwrap().len(), 1);

        // Aunque se intente a mano por otro camino.
        let socio_id = id_socio(&db, "Ana");
        let cuota = Cuota {
            id: 0,
            socio_id,
            socio_nombre: "Apellidos, Ana".to_string(),
            importe: 20.0,
            mes: 2,
            año: 2027,
            fecha_pago: None,
            estado: EstadoCuota::Pendiente,
            referencia_bancaria: None,
            forma_pago: FormaPago::Transferencia,
            numero_recibo: None,
            fecha_emision_recibo: None,
            ruta_recibo_pdf: None,
        };
        db.insert_cuota(&cuota).unwrap();
        assert_eq!(db.list_cuotas(None).unwrap().len(), 1);
    }

    #[test]
    fn la_semestral_solo_toca_en_enero_y_julio() {
        let db = Database::nueva_para_pruebas().unwrap();
        db.insert_socio(&socio("Ana", 60.0, 2)).unwrap();

        assert_eq!(db.crear_cuotas_periodo(3, 2027).unwrap(), 0);
        assert_eq!(db.crear_cuotas_periodo(7, 2027).unwrap(), 1);
        assert_eq!(db.crear_cuotas_periodo(1, 2028).unwrap(), 1);
    }

    #[test]
    fn un_mes_invalido_se_reporta_como_error() {
        let db = Database::nueva_para_pruebas().unwrap();
        assert!(db.crear_cuotas_periodo(13, 2027).is_err());
    }

    #[test]
    fn los_importes_del_banco_se_entienden_como_se_escriben() {
        assert_eq!(importe_a_f64("1.234,56"), Some(1234.56));
        assert_eq!(importe_a_f64("-25,00"), Some(-25.0));
        assert_eq!(importe_a_f64("1234"), Some(1234.0));
        assert_eq!(importe_a_f64("1.234.567,89"), Some(1234567.89));
        assert_eq!(importe_a_f64("20,00 €"), Some(20.0));
        // Con un solo punto se deja como está (puede ser decimal)
        assert_eq!(importe_a_f64("1.234"), Some(1.234));
        assert_eq!(importe_a_f64("sin importe"), None);
        assert_eq!(importe_a_f64(""), None);
    }

    #[test]
    fn las_fechas_de_los_bancos_se_guardan_al_formato_del_programa() {
        assert_eq!(fecha_a_iso("05/01/2027").as_deref(), Some("2027-01-05"));
        assert_eq!(fecha_a_iso("2027-01-05").as_deref(), Some("2027-01-05"));
        assert_eq!(fecha_a_iso("5-1-2027").as_deref(), Some("2027-01-05"));
        assert_eq!(fecha_a_iso("el mes pasado"), None);
        assert_eq!(fecha_a_iso(""), None);
    }

    #[test]
    fn los_totales_sal_sin_decimales_sueltos() {
        let db = Database::nueva_para_pruebas().unwrap();
        db.conn
            .execute_batch(
                "INSERT INTO partidas (fecha, descripcion, importe, tipo)
                 VALUES ('2027-01-10', 'cuota 1', 0.1, 'Ingreso'),
                        ('2027-01-11', 'cuota 2', 0.2, 'Ingreso');",
            )
            .unwrap();
        let balance = db.get_balance().unwrap();
        assert_eq!(balance.patrimonio_neto, 0.3);
    }

    #[test]
    fn el_saldo_del_banco_no_se_suma_al_resultado_del_libro() {
        let db = Database::nueva_para_pruebas().unwrap();
        db.conn
            .execute_batch(
                "INSERT INTO partidas (fecha, descripcion, importe, tipo)
                 VALUES ('2027-01-10', 'cuota cobrada', 30.0, 'Ingreso');
                 INSERT INTO movimientos_bancarios (fecha, concepto, importe, tipo, estado_conciliacion, fingerprint)
                 VALUES ('2027-01-10', 'cuota cobrada', 30.0, 'Entrada', 'conciliada', 'fp-único');",
            )
            .unwrap();
        let balance = db.get_balance().unwrap();
        assert_eq!(balance.activo_total, 30.0, "saldo de la cuenta");
        assert_eq!(
            balance.patrimonio_neto, 30.0,
            "resultado del libro, sin sumar otra vez el banco"
        );
    }

    #[test]
    fn cambiar_el_nombre_del_socio_actualiza_tambien_sus_cuotas() {
        let db = Database::nueva_para_pruebas().unwrap();
        db.insert_socio(&socio("Ana", 20.0, 1)).unwrap();
        assert_eq!(db.crear_cuotas_periodo(1, 2027).unwrap(), 1);

        let mut socio = db.list_socios().unwrap().remove(0);
        socio.nombre = "Ana María".to_string();
        db.update_socio(&socio).unwrap();

        let cuotas = db.list_cuotas(None).unwrap();
        assert_eq!(cuotas.len(), 1);
        assert_eq!(cuotas[0].socio_nombre, "Apellidos, Ana María");
    }

    /// Simula una base de datos anterior a la 0.6.9, donde sí podían existir
    /// varias cuotas del mismo socio y mes.
    #[test]
    fn las_cuotas_repetidas_de_antes_se_unifican_sin_perder_el_movimiento() {
        let db = Database::nueva_para_pruebas().unwrap();
        db.insert_socio(&socio("Ana", 20.0, 1)).unwrap();
        db.conn
            .execute_batch("DROP INDEX idx_cuotas_socio_periodo;")
            .unwrap();

        let socio_id = id_socio(&db, "Ana");
        let pendiente_vieja = insertar_cuota(&db, socio_id, 1, 2027, 20.0, "Pendiente", None);
        let pagada = insertar_cuota(
            &db,
            socio_id,
            1,
            2027,
            20.0,
            "Pagada",
            Some("REC-2027-0001"),
        );
        let pendiente_nueva = insertar_cuota(&db, socio_id, 1, 2027, 20.0, "Pendiente", None);

        db.conn
            .execute(
                "INSERT INTO movimientos_bancarios (fecha, concepto, importe, tipo, cuota_id)
                 VALUES ('2027-01-05', 'Cuota Ana', 20.0, 'ingreso', ?1)",
                params![pendiente_vieja],
            )
            .unwrap();

        db.run_migrations_v069().unwrap();

        let cuotas = db.list_cuotas(None).unwrap();
        assert_eq!(cuotas.len(), 1, "debe quedar una sola cuota del mes");
        assert_eq!(cuotas[0].id, pagada, "se conserva la cuota pagada");
        assert_eq!(cuotas[0].numero_recibo.as_deref(), Some("REC-2027-0001"));

        // El movimiento del banco sigue apuntando a la cuota que queda.
        let cuota_del_movimiento: i64 = db
            .conn
            .query_row(
                "SELECT cuota_id FROM movimientos_bancarios WHERE fecha = '2027-01-05'",
                params![],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(cuota_del_movimiento, pagada);

        // Y a partir de ahora el índice único impide repetir el fallo.
        assert!(db
            .conn
            .execute(
                "INSERT INTO cuotas (socio_id, socio_nombre, importe, mes, año, estado)
                 VALUES (?1, 'Ana', 20.0, 1, 2027, 'Pendiente')",
                params![socio_id],
            )
            .is_err());
        let _ = pendiente_nueva;
    }

    /// Carpeta temporal solo para una prueba, con nombre único.
    fn carpeta_temporal(nombre: &str) -> PathBuf {
        let nanos = Utc::now().timestamp_nanos_opt().unwrap_or(0);
        let ruta = std::env::temp_dir().join(format!(
            "gestion_asociacion_{}_{}_{}",
            std::process::id(),
            nombre,
            nanos
        ));
        fs::create_dir_all(&ruta).unwrap();
        ruta
    }

    #[test]
    fn una_copia_se_guarda_y_se_puede_restaurar() {
        let dir = carpeta_temporal("copia_ok");
        let mut db = Database::new_in_dir(dir.clone()).unwrap();
        db.insert_socio(&socio("Ana", 20.0, 1)).unwrap();

        let copia = db.crear_backup("copia.db").unwrap();
        assert!(Path::new(&copia).is_file(), "la copia debe existir");

        // Datos nuevos que no están en la copia.
        db.insert_socio(&socio("Luis", 30.0, 1)).unwrap();
        assert_eq!(db.list_socios().unwrap().len(), 2);

        db.restaurar_backup(&copia).unwrap();
        let socios = db.list_socios().unwrap();
        assert_eq!(socios.len(), 1, "se recupera el estado de la copia");
        assert_eq!(socios[0].nombre, "Ana");

        // Y el programa sigue pudiendo escribir en la base restaurada.
        db.insert_socio(&socio("Luis", 30.0, 1)).unwrap();
        assert_eq!(db.list_socios().unwrap().len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn una_copia_con_nombre_incorrecto_se_rechaza() {
        let dir = carpeta_temporal("copia_nombre");
        let db = Database::new_in_dir(dir.clone()).unwrap();
        assert!(db.crear_backup("").is_err());
        assert!(db.crear_backup("copia.txt").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn una_copia_estropeada_no_destruye_los_datos() {
        let dir = carpeta_temporal("copia_mala");
        let mut db = Database::new_in_dir(dir.clone()).unwrap();
        db.insert_socio(&socio("Ana", 20.0, 1)).unwrap();

        let mala = dir.join("mala.db");
        fs::write(&mala, "esto no es una base de datos").unwrap();
        assert!(db.restaurar_backup(&mala.to_string_lossy()).is_err());
        assert!(db.restaurar_backup("/ruta/que/no/existe.db").is_err());

        assert_eq!(
            db.list_socios().unwrap().len(),
            1,
            "los datos no se han tocado"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_csv_con_comillas_se_importa_como_se_escribe() {
        let db = Database::nueva_para_pruebas().unwrap();
        // Como lo genera el programa: con indicador UTF-8 y textos entrecomillados.
        let csv = "\u{feff}fecha;concepto;importe\n\
                   2027-01-05;\"Cuota de Ana; en efectivo\";25,00\n\
                   2027-01-06;\"Cuota de Luis;\nmensual\";30,00\n";

        let resumen = db.importar_movimientos_csv(csv).unwrap();
        assert_eq!(resumen.importados, 2, "ambos movimientos deben entrar");

        let movimientos = db.list_movimientos_bancarios().unwrap();
        assert_eq!(movimientos.len(), 2);
        let fechas: Vec<&str> = movimientos.iter().map(|m| m.fecha.as_str()).collect();
        assert_eq!(fechas, vec!["2027-01-06", "2027-01-05"], "en AAAA-MM-DD");
        let conceptos: Vec<&str> = movimientos.iter().map(|m| m.concepto.as_str()).collect();
        assert!(conceptos.contains(&"Cuota de Ana; en efectivo"));
        assert!(conceptos.contains(&"Cuota de Luis;\nmensual"));
    }

    #[test]
    fn el_ejercicio_de_una_fecha_se_lee_aunque_esté_al_revés() {
        assert_eq!(Database::extraer_ejercicio_iso("2027-01-05"), Some(2027));
        assert_eq!(Database::extraer_ejercicio_iso("05/01/2027"), Some(2027));
        assert_eq!(Database::extraer_ejercicio_iso("31-12-2026"), Some(2026));
        // Una cadena suelta no debe inventarse un ejercicio.
        assert_eq!(Database::extraer_ejercicio_iso("mañana"), None);
    }

    #[test]
    fn el_pago_de_una_cuota_guarda_la_fecha_al_formato_del_programa() {
        let db = Database::nueva_para_pruebas().unwrap();
        db.insert_socio(&socio("Ana", 20.0, 1)).unwrap();
        let cuota_id = insertar_cuota(&db, id_socio(&db, "Ana"), 1, 2027, 20.0, "Pendiente", None);

        db.pagar_cuota(cuota_id, "05/01/2027").unwrap();

        let pagadas = db.list_cuotas(Some("pagada")).unwrap();
        assert_eq!(pagadas.len(), 1);
        assert_eq!(pagadas[0].fecha_pago.as_deref(), Some("2027-01-05"));
        // El número de recibo se saca del ejercicio de la fecha, no del día.
        assert_eq!(pagadas[0].numero_recibo.as_deref(), Some("REC-2027-0001"));

        // Y el asiento automático del cobro lleva esa misma fecha.
        let fecha_asiento: String = db
            .conn
            .query_row(
                "SELECT fecha FROM partidas WHERE referencia = ?1",
                params![format!("CUOTA-{}", cuota_id)],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(fecha_asiento, "2027-01-05");
    }

    #[test]
    fn una_fecha_de_pago_que_no_se_entiende_se_avisa_en_lugar_de_guardarla() {
        let db = Database::nueva_para_pruebas().unwrap();
        db.insert_socio(&socio("Ana", 20.0, 1)).unwrap();
        let cuota_id = insertar_cuota(&db, id_socio(&db, "Ana"), 1, 2027, 20.0, "Pendiente", None);

        let error = db.pagar_cuota(cuota_id, "el mes que viene").unwrap_err();
        assert!(
            error.contains("no se entiende"),
            "aviso recibido: {}",
            error
        );
        assert!(
            db.list_cuotas(Some("pagada")).unwrap().is_empty(),
            "la cuota no debería haberse cobrado"
        );
    }
}
