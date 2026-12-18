use crate::*;
use rusqlite::{params, Connection};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

pub struct Database {
    conn: Connection,
    base_dir: PathBuf,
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

impl Database {
    pub fn new() -> Result<Self, rusqlite::Error> {
        Self::new_in_dir(PathBuf::from("."))
    }

    pub fn new_in_dir(base_dir: PathBuf) -> Result<Self, rusqlite::Error> {
        let _ = fs::create_dir_all(&base_dir);
        let db_path = base_dir.join("asociacion.db");
        let conn = Connection::open(&db_path)?;
        let mut db = Database { conn, base_dir };
        db.init_schema()?;
        Ok(db)
    }

    pub fn db_path(&self) -> PathBuf {
        self.base_dir.join("asociacion.db")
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

    pub fn asignar_numero_recibo(&self, ejercicio: i32) -> Result<String, rusqlite::Error> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO contadores_recibos (ejercicio, ultimo_numero)
             VALUES (?1, 0)
             ON CONFLICT(ejercicio) DO NOTHING",
            params![ejercicio],
        )?;
        tx.execute(
            "UPDATE contadores_recibos
             SET ultimo_numero = ultimo_numero + 1
             WHERE ejercicio = ?1",
            params![ejercicio],
        )?;
        let numero: i64 = tx.query_row(
            "SELECT ultimo_numero FROM contadores_recibos WHERE ejercicio = ?1",
            params![ejercicio],
            |row| row.get(0),
        )?;
        tx.commit()?;
        Ok(format!("REC-{}-{:04}", ejercicio, numero))
    }

    pub fn crear_backup(&self, ruta_destino: &str) -> Result<(), rusqlite::Error> {
        let escaped = ruta_destino.replace('\'', "''");
        let sql = format!("VACUUM INTO '{}'", escaped);
        self.conn.execute_batch(&sql)?;
        Ok(())
    }

    pub fn restaurar_backup(&mut self, ruta_origen: &str) -> Result<(), String> {
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        let destino = self.db_path();
        if let Some(parent) = destino.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("No se pudo crear el directorio de datos: {}", e))?;
        }
        fs::copy(ruta_origen, &destino)
            .map_err(|e| format!("Error al copiar el fichero de backup: {}", e))?;
        let conn = Connection::open(&destino)
            .map_err(|e| format!("Error al reabrir la base de datos: {}", e))?;
        self.conn = conn;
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
            "SELECT nombre_asociacion, subtitulo_asociacion, icono_tipo,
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
                subtitulo_asociacion: row
                    .get::<_, Option<String>>(1)?
                    .unwrap_or_default(),
                icono_tipo: row
                    .get::<_, Option<String>>(2)?
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "texto".to_string()),
                icono_valor: row
                    .get::<_, Option<String>>(3)?
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "GA".to_string()),
                icono_data_url: row.get(4)?,
                directorio_actas_pdf: row
                    .get::<_, Option<String>>(5)?
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "actas_asamblea".to_string()),
                directorio_instancias_pdf: row
                    .get::<_, Option<String>>(6)?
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
        let dir_actas = clean_opt_string(&cfg.directorio_actas_pdf)
            .unwrap_or_else(|| "actas_asamblea".to_string());
        let dir_instancias = clean_opt_string(&cfg.directorio_instancias_pdf)
            .unwrap_or_else(|| "instancias_organismos".to_string());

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
            let ext_limpia = icono_ext
                .unwrap_or("png")
                .trim()
                .trim_start_matches('.')
                .to_lowercase();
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
                    id, nombre_asociacion, subtitulo_asociacion, icono_tipo,
                    icono_valor, icono_data_url, directorio_actas_pdf, directorio_instancias_pdf
                ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7)
                ON CONFLICT(id) DO UPDATE SET
                    nombre_asociacion = excluded.nombre_asociacion,
                    subtitulo_asociacion = excluded.subtitulo_asociacion,
                    icono_tipo = excluded.icono_tipo,
                    icono_valor = excluded.icono_valor,
                    icono_data_url = excluded.icono_data_url,
                    directorio_actas_pdf = excluded.directorio_actas_pdf,
                    directorio_instancias_pdf = excluded.directorio_instancias_pdf",
                params![
                    nombre,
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
            subtitulo_asociacion: subtitulo,
            icono_tipo,
            icono_valor,
            icono_data_url,
            directorio_actas_pdf: dir_actas,
            directorio_instancias_pdf: dir_instancias,
        })
    }

    pub fn insert_socio(&self, socio: &Socio) -> Result<(), rusqlite::Error> {
        let periodicidad = if socio.periodicidad_cuota == 2 { 2 } else { 1 };
        self.conn.execute(
            "INSERT INTO socios (nombre, apellidos, dni, email, telefono, direccion, fecha_alta, fecha_baja, cuota_mensual, periodicidad_cuota, es_familia, estado)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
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
                match socio.estado {
                    SocioEstado::Activo => "Activo",
                    SocioEstado::Inactivo => "Inactivo",
                    SocioEstado::Suspension => "Suspension",
                }
            ],
        )?;
        Ok(())
    }

    pub fn list_socios(&self) -> Result<Vec<Socio>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, nombre, apellidos, dni, email, telefono, direccion, fecha_alta, fecha_baja, cuota_mensual, periodicidad_cuota, es_familia, estado FROM socios ORDER BY apellidos, nombre",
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
                estado: match row.get::<_, String>(12)?.as_str() {
                    "Activo" => SocioEstado::Activo,
                    "Inactivo" => SocioEstado::Inactivo,
                    _ => SocioEstado::Suspension,
                },
            })
        })?;
        rows.collect()
    }

    pub fn insert_familiar(&self, familiar: &Familiar) -> Result<(), rusqlite::Error> {
        let relacion_limpia =
            clean_opt_string(&familiar.relacion).unwrap_or_else(|| "Otro familiar".to_string());
        self.conn.execute(
            "INSERT INTO familiares (socio_id, nombre, apellido1, apellido2, relacion, dni, fecha_nacimiento, activo)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                familiar.socio_id,
                clean_opt_string(&familiar.nombre).unwrap_or_default(),
                clean_opt_string(&familiar.apellido1).unwrap_or_default(),
                clean_opt_string(&familiar.apellido2).unwrap_or_default(),
                relacion_limpia,
                clean_opt_option_string(&familiar.dni),
                clean_opt_option_string(&familiar.fecha_nacimiento),
                familiar.activo
            ],
        )?;
        Ok(())
    }

    pub fn list_familiares(&self, socio_id: i64) -> Result<Vec<Familiar>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, socio_id, nombre, apellido1, apellido2, relacion, dni, fecha_nacimiento, activo FROM familiares WHERE socio_id = ?1 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![socio_id], |row| {
            Ok(Familiar {
                id: row.get(0)?,
                socio_id: row.get(1)?,
                nombre: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                apellido1: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                apellido2: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                relacion: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                dni: row.get(6)?,
                fecha_nacimiento: row.get(7)?,
                activo: row.get(8)?,
            })
        })?;
        rows.collect()
    }

    pub fn list_cuotas_pendientes(&self) -> Result<Vec<Cuota>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, socio_id, socio_nombre, importe, mes, año, fecha_pago, estado,
                    referencia_bancaria, forma_pago, numero_recibo, fecha_emision_recibo, ruta_recibo_pdf
             FROM cuotas
             WHERE estado = 'Pendiente'",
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
                estado: match row.get::<_, String>(7)?.as_str() {
                    "Pagada" => EstadoCuota::Pagada,
                    "Atrasada" => EstadoCuota::Atrasada,
                    _ => EstadoCuota::Pendiente,
                },
                referencia_bancaria: row.get(8)?,
                forma_pago: match row.get::<_, String>(9)?.as_str() {
                    "Efectivo" => FormaPago::Efectivo,
                    "Bizum" => FormaPago::Bizum,
                    "Tarjeta" => FormaPago::Tarjeta,
                    _ => FormaPago::Transferencia,
                },
                numero_recibo: row.get(10)?,
                fecha_emision_recibo: row.get(11)?,
                ruta_recibo_pdf: row.get(12)?,
            })
        })?;
        rows.collect()
    }

    pub fn pagar_cuota(&self, cuota_id: i64, fecha_pago: &str) -> Result<(), rusqlite::Error> {
        let anio_pago: i32 = fecha_pago
            .split('-')
            .next()
            .and_then(|s| s.trim().parse::<i32>().ok())
            .unwrap_or(2026);
        let numero_recibo = self.asignar_numero_recibo(anio_pago)?;
        self.conn.execute(
            "UPDATE cuotas
             SET estado = 'Pagada',
                 fecha_pago = ?2,
                 numero_recibo = COALESCE(numero_recibo, ?3),
                 fecha_emision_recibo = COALESCE(fecha_emision_recibo, ?2)
             WHERE id = ?1",
            params![cuota_id, fecha_pago, numero_recibo],
        )?;
        Ok(())
    }

    pub fn obtener_cuota_para_recibo(&self, cuota_id: i64) -> Result<Cuota, rusqlite::Error> {
        self.conn.query_row(
            "SELECT id, socio_id, socio_nombre, importe, mes, año, fecha_pago, estado,
                    referencia_bancaria, forma_pago, numero_recibo, fecha_emision_recibo, ruta_recibo_pdf
             FROM cuotas WHERE id = ?1",
            params![cuota_id],
            |row| {
                Ok(Cuota {
                    id: row.get(0)?,
                    socio_id: row.get(1)?,
                    socio_nombre: row.get(2)?,
                    importe: row.get(3)?,
                    mes: row.get(4)?,
                    año: row.get(5)?,
                    fecha_pago: row.get(6)?,
                    estado: match row.get::<_, String>(7)?.as_str() {
                        "Pagada" => EstadoCuota::Pagada,
                        "Atrasada" => EstadoCuota::Atrasada,
                        _ => EstadoCuota::Pendiente,
                    },
                    referencia_bancaria: row.get(8)?,
                    forma_pago: match row.get::<_, String>(9)?.as_str() {
                        "Efectivo" => FormaPago::Efectivo,
                        "Bizum" => FormaPago::Bizum,
                        "Tarjeta" => FormaPago::Tarjeta,
                        _ => FormaPago::Transferencia,
                    },
                    numero_recibo: row.get(10)?,
                    fecha_emision_recibo: row.get(11)?,
                    ruta_recibo_pdf: row.get(12)?,
                })
            },
        )
    }

    pub fn guardar_recibo_cuota(
        &self,
        cuota_id: i64,
        numero_recibo: &str,
        fecha_emision: &str,
        ruta_pdf: &str,
    ) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "UPDATE cuotas
             SET estado = 'Pagada',
                 fecha_pago = COALESCE(fecha_pago, ?2),
                 numero_recibo = COALESCE(numero_recibo, ?1),
                 fecha_emision_recibo = ?2,
                 ruta_recibo_pdf = ?3
             WHERE id = ?4",
            params![numero_recibo, fecha_emision, ruta_pdf, cuota_id],
        )?;
        Ok(())
    }

    pub fn registrar_informe_emitido(
        &self,
        tipo: &str,
        ejercicio: Option<i32>,
        proyecto_id: Option<i64>,
        formato: &str,
        ruta_archivo: Option<&str>,
    ) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO informes_emitidos (tipo, ejercicio, proyecto_id, formato, ruta_archivo)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![tipo, ejercicio, proyecto_id, formato, ruta_archivo],
        )?;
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

    pub fn insert_partida(&self, partida: &Partida) -> Result<(), rusqlite::Error> {
        let proyecto_id_limpio = partida.proyecto_id.filter(|&id| id > 0);
        self.conn.execute(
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
        )?;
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

    pub fn get_resumen_anual(&self) -> Result<Vec<ResumenAnual>, rusqlite::Error> {
        let mut mapa: BTreeMap<String, (f64, f64, f64)> = BTreeMap::new();

        let partidas = self.list_partidas()?;
        for p in partidas {
            let anio = p.fecha.split('-').next().unwrap_or("2026").trim().to_string();
            let entry = mapa.entry(anio).or_insert((0.0, 0.0, 0.0));
            match p.tipo {
                TipoPartida::Ingreso => entry.0 += p.importe,
                TipoPartida::Gasto => entry.1 += p.importe,
            }
        }

        let mut stmt = self.conn.prepare(
            "SELECT año, fecha_pago, importe FROM cuotas WHERE estado = 'Pagada'",
        )?;
        let cuotas_rows = stmt.query_map(params![], |row| {
            let anio_cuota: u32 = row.get::<_, u32>(0).unwrap_or(2026);
            let fecha_pago: Option<String> = row.get(1)?;
            let importe: f64 = row.get(2)?;
            let anio_str = fecha_pago
                .as_deref()
                .and_then(|f| f.split('-').next())
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|| anio_cuota.to_string());
            Ok((anio_str, importe))
        })?;

        for row in cuotas_rows {
            let (anio_str, importe) = row?;
            let entry = mapa.entry(anio_str).or_insert((0.0, 0.0, 0.0));
            entry.2 += importe;
        }

        let mut lista: Vec<ResumenAnual> = mapa
            .into_iter()
            .map(|(anio, (ingresos, gastos, cuotas))| ResumenAnual {
                anio,
                ingresos_partidas: ingresos,
                gastos_partidas: gastos,
                cuotas_cobradas: cuotas,
                resultado_neto: (ingresos + cuotas) - gastos,
            })
            .collect();

        lista.reverse();
        Ok(lista)
    }

    pub fn get_balance(&self) -> Result<Balance, rusqlite::Error> {
        let total_ingresos: f64 = self.conn.query_row(
            "SELECT COALESCE(SUM(importe), 0) FROM partidas WHERE tipo = 'Ingreso'",
            params![],
            |row| row.get(0),
        )?;
        let total_gastos: f64 = self.conn.query_row(
            "SELECT COALESCE(SUM(importe), 0) FROM partidas WHERE tipo = 'Gasto'",
            params![],
            |row| row.get(0),
        )?;
        let saldo_cuenta: f64 = self.conn.query_row(
            "SELECT COALESCE(SUM(CASE WHEN tipo = 'Entrada' THEN importe ELSE -importe END), 0) FROM movimientos_bancarios",
            params![],
            |row| row.get(0),
        )?;
        Ok(Balance {
            fecha: "2026-12-18".to_string(),
            activo_total: saldo_cuenta,
            pasivo_total: 0.0,
            patrimonio_neto: (total_ingresos - total_gastos) + saldo_cuenta,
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
                    m.ordenante, m.referencia_externa, m.estado_conciliacion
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
                ordenante: row.get(9)?,
                referencia_externa: row.get(10)?,
                estado_conciliacion: row
                    .get::<_, Option<String>>(11)?
                    .unwrap_or_else(|| "sin_asignar".to_string()),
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

        for raw_line in contenido.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.to_lowercase().starts_with("fecha") {
                continue;
            }
            let sep = if line.matches(';').count() >= line.matches(',').count() {
                ';'
            } else {
                ','
            };
            let cols: Vec<&str> = line.split(sep).map(|s| s.trim()).collect();
            if cols.len() < 3 {
                continue;
            }
            let importe_val = cols[2]
                .replace('€', "")
                .replace(',', ".")
                .parse::<f64>()
                .unwrap_or(0.0);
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
            let combinado = format!("{} {}", cols[1], ordenante_opt.as_deref().unwrap_or(""));
            let socio_sugerido = self.sugerir_socio_id(&combinado, &aliases, &socios);
            let estado = if socio_sugerido.is_some() {
                "coincidencia_sugerida"
            } else {
                "sin_asignar"
            };

            self.conn.execute(
                "INSERT INTO movimientos_bancarios (
                    fecha, concepto, importe, tipo, cuenta_origen, cuenta_destino,
                    socio_id, ordenante, referencia_externa, estado_conciliacion
                 ) VALUES (?1, ?2, ?3, ?4, NULL, NULL, ?5, ?6, NULL, ?7)",
                params![
                    cols[0],
                    cols[1],
                    importe_val.abs(),
                    tipo_str,
                    socio_sugerido,
                    ordenante_opt,
                    estado
                ],
            )?;
            importados += 1;
        }
        let balance = self.get_balance()?;
        Ok(ImportacionMovimientosResumen {
            importados,
            omitidos: 0,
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

        for d in drafts {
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

            self.conn.execute(
                "INSERT INTO movimientos_bancarios (
                    fecha, concepto, importe, tipo, cuenta_origen, cuenta_destino,
                    socio_id, ordenante, referencia_externa, estado_conciliacion
                 ) VALUES (?1, ?2, ?3, ?4, NULL, NULL, ?5, ?6, ?7, ?8)",
                params![
                    d.fecha,
                    d.concepto,
                    d.importe.abs(),
                    d.tipo,
                    socio_sugerido,
                    d.ordenante,
                    d.referencia_externa,
                    estado
                ],
            )?;
            importados += 1;
        }
        let balance = self.get_balance()?;
        Ok(ImportacionMovimientosResumen {
            importados,
            omitidos: 0,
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
             SET socio_id = ?1, estado_conciliacion = ?2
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
                let patron = ordenante.filter(|s| !s.trim().is_empty()).unwrap_or(concepto);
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

    // Resto de métodos de proyectos, activos, instancias, actas y comunicados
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

    pub fn insert_participante_proyecto(
        &self,
        part: &ParticipanteProyecto,
    ) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO participantes_proyecto (proyecto_id, persona_id, nombre, es_socio, rol, aportacion) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![part.proyecto_id, part.persona_id, part.nombre, part.es_socio, part.rol, part.aportacion],
        )?;
        Ok(())
    }

    pub fn list_participantes_proyecto(
        &self,
        proyecto_id: i64,
    ) -> Result<Vec<ParticipanteProyecto>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, proyecto_id, persona_id, nombre, es_socio, rol, aportacion FROM participantes_proyecto WHERE proyecto_id = ?1",
        )?;
        let rows = stmt.query_map(params![proyecto_id], |row| {
            Ok(ParticipanteProyecto {
                id: row.get(0)?,
                proyecto_id: row.get(1)?,
                persona_id: row.get(2)?,
                nombre: row.get(3)?,
                es_socio: row.get(4)?,
                rol: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                aportacion: row.get(6)?,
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
        fs::create_dir_all(&target_dir)
            .map_err(|e| format!("No se pudo crear el directorio '{}': {}", target_dir.display(), e))?;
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
        fs::write(&destino, pdf_bytes)
            .map_err(|e| format!("No se pudo guardar el PDF en '{}': {}", destino.display(), e))?;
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

    pub fn list_etiquetas_instancia(&self) -> Result<Vec<EtiquetaInstancia>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, nombre, color FROM etiquetas_instancia ORDER BY nombre ASC",
        )?;
        let rows = stmt.query_map(params![], |row| {
            Ok(EtiquetaInstancia {
                id: row.get(0)?,
                nombre: row.get(1)?,
                color: row.get(2)?,
            })
        })?;
        rows.collect()
    }

    pub fn actualizar_instancia_estado_y_etiquetas(
        &self,
        instancia_id: i64,
        estado: &str,
        expediente_ref: Option<&str>,
        etiquetas: &[String],
    ) -> Result<(), String> {
        let estado_limpio = clean_opt_string(estado).unwrap_or_else(|| "Presentada".to_string());
        let exp_limpio = expediente_ref.and_then(clean_opt_string);
        self.conn
            .execute(
                "UPDATE instancias SET estado = ?1, expediente_ref = ?2 WHERE id = ?3",
                params![estado_limpio, exp_limpio, instancia_id],
            )
            .map_err(|e| format!("Error actualizando instancia: {}", e))?;
        self.conn
            .execute(
                "DELETE FROM instancia_etiquetas WHERE instancia_id = ?1",
                params![instancia_id],
            )
            .map_err(|e| format!("Error limpiando etiquetas de instancia: {}", e))?;
        for raw_tag in etiquetas {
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
                    params![instancia_id, etiqueta_id],
                )
                .map_err(|e| format!("Error vinculando etiqueta: {}", e))?;
        }
        Ok(())
    }

    pub fn list_instancia_eventos(
        &self,
        instancia_id: i64,
    ) -> Result<Vec<InstanciaEvento>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, instancia_id, fecha, tipo, resumen, ruta_adjunto_pdf, creado_en
             FROM instancia_eventos WHERE instancia_id = ?1 ORDER BY fecha DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![instancia_id], |row| {
            Ok(InstanciaEvento {
                id: row.get(0)?,
                instancia_id: row.get(1)?,
                fecha: row.get(2)?,
                tipo: row.get(3)?,
                resumen: row.get(4)?,
                ruta_adjunto_pdf: row.get(5)?,
                creado_en: row.get(6)?,
            })
        })?;
        rows.collect()
    }

    pub fn insert_instancia_evento(
        &self,
        instancia_id: i64,
        fecha: &str,
        tipo: &str,
        resumen: &str,
        pdf_bytes: Option<&[u8]>,
        pdf_nombre: Option<&str>,
    ) -> Result<InstanciaEvento, String> {
        let tipo_limpio = clean_opt_string(tipo).unwrap_or_else(|| "nota".to_string());
        let resumen_limpio = resumen.trim().to_string();
        if resumen_limpio.is_empty() {
            return Err("El resumen del evento no puede estar vacío".to_string());
        }
        let ruta_adjunto = if let Some(bytes) = pdf_bytes {
            let cfg_dir = self
                .get_configuracion()
                .map(|c| c.directorio_instancias_pdf)
                .unwrap_or_else(|_| "instancias_organismos".to_string());
            let nombre = pdf_nombre
                .and_then(clean_opt_string)
                .unwrap_or_else(|| format!("evento_instancia_{}.pdf", instancia_id));
            Some(self.guardar_pdf_en_directorio_con_defecto(
                &cfg_dir,
                "instancias_organismos",
                &nombre,
                bytes,
            )?)
        } else {
            None
        };
        self.conn
            .execute(
                "INSERT INTO instancia_eventos (instancia_id, fecha, tipo, resumen, ruta_adjunto_pdf) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![instancia_id, fecha.trim(), tipo_limpio, resumen_limpio, ruta_adjunto],
            )
            .map_err(|e| format!("Error guardando evento de instancia: {}", e))?;
        let id = self.conn.last_insert_rowid();
        let creado_en: String = self
            .conn
            .query_row(
                "SELECT creado_en FROM instancia_eventos WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .unwrap_or_default();
        Ok(InstanciaEvento {
            id,
            instancia_id,
            fecha: fecha.trim().to_string(),
            tipo: tipo_limpio,
            resumen: resumen_limpio,
            ruta_adjunto_pdf: ruta_adjunto,
            creado_en,
        })
    }

    pub fn delete_instancia_evento(&self, evento_id: i64) -> Result<(), rusqlite::Error> {
        self.conn
            .execute("DELETE FROM instancia_eventos WHERE id = ?1", params![evento_id])?;
        Ok(())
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
        let plazo_dias = if instancia.plazo_dias > 0 { instancia.plazo_dias } else { 30 };
        let dias_aviso = if instancia.dias_aviso >= 0 { instancia.dias_aviso } else { 5 };
        let estado_limpio = clean_opt_string(&instancia.estado).unwrap_or_else(|| "Presentada".to_string());
        let ejercicio_calc = instancia.ejercicio.or_else(|| {
            instancia.fecha_envio.split('-').next().and_then(|s| s.trim().parse::<i32>().ok())
        });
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
            if tag.is_empty() { continue; }
            self.conn.execute(
                "INSERT INTO etiquetas_instancia (nombre, color) VALUES (?1, NULL) ON CONFLICT(nombre) DO NOTHING",
                params![tag],
            ).map_err(|e| format!("Error guardando etiqueta '{}': {}", tag, e))?;
            let etiqueta_id: i64 = self.conn.query_row(
                "SELECT id FROM etiquetas_instancia WHERE nombre = ?1 COLLATE NOCASE",
                params![tag],
                |row| row.get(0),
            ).map_err(|e| format!("Error consultando etiqueta '{}': {}", tag, e))?;
            self.conn.execute(
                "INSERT OR IGNORE INTO instancia_etiquetas (instancia_id, etiqueta_id) VALUES (?1, ?2)",
                params![id, etiqueta_id],
            ).map_err(|e| format!("Error asociando etiqueta a instancia: {}", e))?;
            if !etiquetas_guardadas.iter().any(|e: &String| e.eq_ignore_ascii_case(tag)) {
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
            fecha_limite_transparencia: clean_opt_option_string(&instancia.fecha_limite_transparencia),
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
                directorio_ref: row.get::<_, Option<String>>(9)?.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "instancias_organismos".to_string()),
                pdf_nombre: row.get(10)?,
                pdf_ruta: row.get(11)?,
                estado: row.get::<_, Option<String>>(12)?.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Presentada".to_string()),
                ejercicio: row.get(13)?,
                expediente_ref: row.get(14)?,
                etiquetas: etiquetas_map.remove(&id).unwrap_or_default(),
            })
        })?;
        rows.collect()
    }

    pub fn delete_instancia(&self, instancia_id: i64) -> Result<(), rusqlite::Error> {
        self.conn.execute("DELETE FROM instancias WHERE id = ?1", params![instancia_id])?;
        Ok(())
    }

    pub fn insert_acta(&self, acta: &Acta, pdf_bytes: Option<&[u8]>) -> Result<Acta, String> {
        let cfg_dir = self.get_configuracion().map(|c| c.directorio_actas_pdf).unwrap_or_else(|_| "actas_asamblea".to_string());
        let dir_ref = if acta.directorio_ref.trim().is_empty() { cfg_dir } else { acta.directorio_ref.trim().to_string() };
        let mut pdf_nombre_guardado = clean_opt_option_string(&acta.pdf_nombre);
        let mut pdf_ruta_guardada = clean_opt_option_string(&acta.pdf_ruta);
        if let Some(bytes) = pdf_bytes {
            let nombre_base = pdf_nombre_guardado.clone().unwrap_or_else(|| "acta.pdf".to_string());
            let ruta_fisica = self.guardar_pdf_en_directorio_con_defecto(&dir_ref, "actas_asamblea", &nombre_base, bytes)?;
            let nombre_archivo = std::path::Path::new(&ruta_fisica).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(nombre_base);
            pdf_nombre_guardado = Some(nombre_archivo);
            pdf_ruta_guardada = Some(ruta_fisica);
        }
        let tipo_limpio = clean_opt_string(&acta.tipo).unwrap_or_else(|| "Asamblea General".to_string());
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
                tipo: row.get::<_, Option<String>>(2)?.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Asamblea General".to_string()),
                fecha: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                asistentes: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                acuerdos: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                directorio_ref: row.get::<_, Option<String>>(6)?.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "actas_asamblea".to_string()),
                pdf_nombre: row.get(7)?,
                pdf_ruta: row.get(8)?,
            })
        })?;
        rows.collect()
    }

    pub fn delete_acta(&self, acta_id: i64) -> Result<(), rusqlite::Error> {
        self.conn.execute("DELETE FROM actas WHERE id = ?1", params![acta_id])?;
        Ok(())
    }

    pub fn insert_comunicado(&self, comunicado: &Comunicado) -> Result<Comunicado, rusqlite::Error> {
        let canal_limpio = clean_opt_string(&comunicado.canal).unwrap_or_else(|| "Correo electrónico".to_string());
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
                fecha: row.get::<_, Option<String>>(2)?.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Correo electrónico".to_string()),
                canal: row.get::<_, Option<String>>(3)?.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Correo electrónico".to_string()),
                acta_id: row.get(4)?,
                acta_titulo: row.get(5)?,
                mensaje: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
            })
        })?;
        rows.collect()
    }

    pub fn delete_comunicado(&self, comunicado_id: i64) -> Result<(), rusqlite::Error> {
        self.conn.execute("DELETE FROM comunicados WHERE id = ?1", params![comunicado_id])?;
        Ok(())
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
    estado TEXT NOT NULL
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
    ordenante TEXT,
    referencia_externa TEXT,
    estado_conciliacion TEXT NOT NULL DEFAULT 'sin_asignar'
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
"#;