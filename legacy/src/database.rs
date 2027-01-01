use crate::models::*;
use rusqlite::{params, Connection};

pub struct Database {
    conn: Connection,
}

impl Database {
    pub fn new() -> Result<Self, rusqlite::Error> {
        let conn = Connection::open("asociacion.db")?;
        let mut db = Database { conn };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&mut self) -> Result<(), rusqlite::Error> {
        self.conn.execute_batch(SCHEMA)?;
        let _ = self.conn.execute(
            "ALTER TABLE socios ADD COLUMN periodicidad_cuota INTEGER NOT NULL DEFAULT 1",
            params![],
        );
        Ok(())
    }

    // ============== MÉTODOS SOCIOS ==============

    pub fn insert_socio(&self, socio: &Socio) -> Result<(), rusqlite::Error> {
        let periodicidad = if socio.periodicidad_cuota == 2 { 2 } else { 1 };
        self.conn.execute(
            "INSERT INTO socios (nombre, apellidos, dni, email, telefono, direccion, fecha_alta, fecha_baja, cuota_mensual, periodicidad_cuota, es_familia, estado)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                socio.nombre,
                socio.apellidos,
                socio.dni,
                socio.email,
                socio.telefono,
                socio.direccion,
                socio.fecha_alta,
                socio.fecha_baja,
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

    pub fn get_socio_by_id(&self, id: i64) -> Result<Option<Socio>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, nombre, apellidos, dni, email, telefono, direccion, fecha_alta, fecha_baja, cuota_mensual, periodicidad_cuota, es_familia, estado FROM socios WHERE id = ?1"
        )?;

        let socio_opt = stmt
            .query_row(params![id], |row| {
                Ok(Socio {
                    id: row.get(0)?,
                    nombre: row.get(1)?,
                    apellidos: row.get(2)?,
                    dni: row.get(3)?,
                    email: row.get(4)?,
                    telefono: row.get(5)?,
                    direccion: row.get(6)?,
                    fecha_alta: row.get(7)?,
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
            })
            .ok();

        Ok(socio_opt)
    }

    pub fn list_socios(&self) -> Result<Vec<Socio>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, nombre, apellidos, dni, email, telefono, direccion, fecha_alta, fecha_baja, cuota_mensual, periodicidad_cuota, es_familia, estado FROM socios ORDER BY apellidos, nombre"
        )?;

        let socios = stmt
            .query_map(params![], |row| {
                Ok(Socio {
                    id: row.get(0)?,
                    nombre: row.get(1)?,
                    apellidos: row.get(2)?,
                    dni: row.get(3)?,
                    email: row.get(4)?,
                    telefono: row.get(5)?,
                    direccion: row.get(6)?,
                    fecha_alta: row.get(7)?,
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
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(socios)
    }

    pub fn insert_familiar(&self, familiar: &Familiar) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO familiares (socio_id, nombre, apellido1, apellido2, relacion, dni, fecha_nacimiento, activo)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                familiar.socio_id,
                familiar.nombre,
                familiar.apellido1,
                familiar.apellido2,
                familiar.relacion,
                familiar.dni,
                familiar.fecha_nacimiento,
                familiar.activo
            ],
        )?;
        Ok(())
    }

    pub fn list_familiares(&self, socio_id: i64) -> Result<Vec<Familiar>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, socio_id, nombre, apellido1, apellido2, relacion, dni, fecha_nacimiento, activo 
             FROM familiares WHERE socio_id = ?1 ORDER BY fecha_nacimiento"
        )?;

        let familiares = stmt
            .query_map(params![socio_id], |row| {
                Ok(Familiar {
                    id: row.get(0)?,
                    socio_id: row.get(1)?,
                    nombre: row.get(2)?,
                    apellido1: row.get(3)?,
                    apellido2: row.get(4)?,
                    relacion: row.get(5)?,
                    dni: row.get(6)?,
                    fecha_nacimiento: row.get(7)?,
                    activo: row.get(8)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(familiares)
    }

    // ============== MÉTODOS CUOTAS ==============

    pub fn insert_cuota(&self, cuota: &Cuota) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO cuotas (socio_id, socio_nombre, importe, mes, año, fecha_pago, estado, referencia_bancaria, forma_pago)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                cuota.socio_id,
                cuota.socio_nombre,
                cuota.importe,
                cuota.mes,
                cuota.año,
                cuota.fecha_pago,
                match cuota.estado {
                    EstadoCuota::Pendiente => "Pendiente",
                    EstadoCuota::Pagada => "Pagada",
                    EstadoCuota::Atrasada => "Atrasada",
                },
                cuota.referencia_bancaria,
                match cuota.forma_pago {
                    FormaPago::Efectivo => "Efectivo",
                    FormaPago::Transferencia => "Transferencia",
                    FormaPago::Bizum => "Bizum",
                    FormaPago::Tarjeta => "Tarjeta",
                }
            ],
        )?;
        Ok(())
    }

    pub fn list_cuotas_socio(&self, socio_id: i64) -> Result<Vec<Cuota>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, socio_id, socio_nombre, importe, mes, año, fecha_pago, estado, referencia_bancaria, forma_pago 
             FROM cuotas WHERE socio_id = ?1 ORDER BY año DESC, mes DESC"
        )?;

        let cuotas = stmt
            .query_map(params![socio_id], |row| {
                Ok(Cuota {
                    id: row.get(0)?,
                    socio_id: row.get(1)?,
                    socio_nombre: row.get(2)?,
                    importe: row.get(3)?,
                    mes: row.get(4)?,
                    año: row.get(5)?,
                    fecha_pago: row.get(6)?,
                    estado: match row.get::<_, String>(7)?.as_str() {
                        "Pendiente" => EstadoCuota::Pendiente,
                        "Pagada" => EstadoCuota::Pagada,
                        _ => EstadoCuota::Atrasada,
                    },
                    referencia_bancaria: row.get(8)?,
                    forma_pago: match row.get::<_, String>(9)?.as_str() {
                        "Efectivo" => FormaPago::Efectivo,
                        "Transferencia" => FormaPago::Transferencia,
                        "Bizum" => FormaPago::Bizum,
                        _ => FormaPago::Tarjeta,
                    },
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(cuotas)
    }

    pub fn list_cuotas_pendientes(&self) -> Result<Vec<Cuota>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, socio_id, socio_nombre, importe, mes, año, fecha_pago, estado, referencia_bancaria, forma_pago 
             FROM cuotas WHERE estado = 'Pendiente' ORDER BY año DESC, mes DESC"
        )?;

        let cuotas = stmt
            .query_map(params![], |row| {
                Ok(Cuota {
                    id: row.get(0)?,
                    socio_id: row.get(1)?,
                    socio_nombre: row.get(2)?,
                    importe: row.get(3)?,
                    mes: row.get(4)?,
                    año: row.get(5)?,
                    fecha_pago: row.get(6)?,
                    estado: match row.get::<_, String>(7)?.as_str() {
                        "Pendiente" => EstadoCuota::Pendiente,
                        "Pagada" => EstadoCuota::Pagada,
                        _ => EstadoCuota::Atrasada,
                    },
                    referencia_bancaria: row.get(8)?,
                    forma_pago: match row.get::<_, String>(9)?.as_str() {
                        "Efectivo" => FormaPago::Efectivo,
                        "Transferencia" => FormaPago::Transferencia,
                        "Bizum" => FormaPago::Bizum,
                        _ => FormaPago::Tarjeta,
                    },
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(cuotas)
    }

    pub fn pagar_cuota(&self, cuota_id: i64, fecha_pago: &str) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "UPDATE cuotas SET estado = 'Pagada', fecha_pago = ?2 WHERE id = ?1",
            params![cuota_id, fecha_pago],
        )?;
        Ok(())
    }

    pub fn insert_movimiento_bancario(&self, mov: &MovimientoBancario) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO movimientos_bancarios (fecha, concepto, importe, tipo, cuenta_origen, cuenta_destino)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                mov.fecha,
                mov.concepto,
                mov.importe,
                match mov.tipo {
                    TipoMovimiento::Entrada => "Entrada",
                    TipoMovimiento::Salida => "Salida",
                },
                mov.cuenta_origen,
                mov.cuenta_destino
            ],
        )?;
        Ok(())
    }

    // ============== MÉTODOS CONTABILIDAD ==============

    pub fn insert_partida(&self, partida: &Partida) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO partidas (fecha, descripcion, importe, tipo, referencia)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                partida.fecha,
                partida.descripcion,
                partida.importe,
                match partida.tipo {
                    TipoPartida::Ingreso => "Ingreso",
                    TipoPartida::Gasto => "Gasto",
                },
                partida.referencia
            ],
        )?;
        Ok(())
    }

    pub fn list_partidas(&self) -> Result<Vec<Partida>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, fecha, descripcion, importe, tipo, referencia FROM partidas ORDER BY fecha DESC"
        )?;

        let partidas = stmt
            .query_map(params![], |row| {
                Ok(Partida {
                    id: row.get(0)?,
                    fecha: row.get(1)?,
                    descripcion: row.get(2)?,
                    importe: row.get(3)?,
                    tipo: match row.get::<_, String>(4)?.as_str() {
                        "Ingreso" => TipoPartida::Ingreso,
                        _ => TipoPartida::Gasto,
                    },
                    referencia: row.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(partidas)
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

        let patrimonio_neto = total_ingresos - total_gastos;

        let saldo_cuenta: f64 = self.conn.query_row(
            "SELECT COALESCE(SUM(CASE WHEN tipo = 'Entrada' THEN importe ELSE -importe END), 0) FROM movimientos_bancarios",
            params![],
            |row| row.get(0),
        )?;

        Ok(Balance {
            fecha: chrono::Utc::now().format("%Y-%m-%d").to_string(),
            activo_total: saldo_cuenta,
            pasivo_total: 0.0,
            patrimonio_neto: patrimonio_neto + saldo_cuenta,
        })
    }

    // ============== MÉTODOS PROYECTOS ==============

    pub fn insert_proyecto(&self, proyecto: &Proyecto) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO proyectos (nombre, descripcion, fecha_inicio, fecha_fin, estado, presupuesto)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                proyecto.nombre,
                proyecto.descripcion,
                proyecto.fecha_inicio,
                proyecto.fecha_fin,
                match proyecto.estado {
                    EstadoProyecto::Planeacion => "Planeacion",
                    EstadoProyecto::EnCurso => "EnCurso",
                    EstadoProyecto::Finalizado => "Finalizado",
                    EstadoProyecto::Cancelado => "Cancelado",
                },
                proyecto.presupuesto
            ],
        )?;
        Ok(())
    }

    pub fn list_proyectos(&self) -> Result<Vec<Proyecto>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, nombre, descripcion, fecha_inicio, fecha_fin, estado, presupuesto FROM proyectos ORDER BY fecha_inicio DESC"
        )?;

        let proyectos = stmt
            .query_map(params![], |row| {
                Ok(Proyecto {
                    id: row.get(0)?,
                    nombre: row.get(1)?,
                    descripcion: row.get(2)?,
                    fecha_inicio: row.get(3)?,
                    fecha_fin: row.get(4)?,
                    estado: match row.get::<_, String>(5)?.as_str() {
                        "Planeacion" => EstadoProyecto::Planeacion,
                        "EnCurso" => EstadoProyecto::EnCurso,
                        "Finalizado" => EstadoProyecto::Finalizado,
                        _ => EstadoProyecto::Cancelado,
                    },
                    presupuesto: row.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(proyectos)
    }

    pub fn insert_participante_proyecto(&self, part: &ParticipanteProyecto) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO participantes_proyecto (proyecto_id, persona_id, nombre, es_socio, rol, aportacion)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                part.proyecto_id,
                part.persona_id,
                part.nombre,
                part.es_socio,
                part.rol,
                part.aportacion
            ],
        )?;
        Ok(())
    }

    pub fn list_participantes_proyecto(
        &self,
        proyecto_id: i64,
    ) -> Result<Vec<ParticipanteProyecto>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, proyecto_id, persona_id, nombre, es_socio, rol, aportacion 
             FROM participantes_proyecto WHERE proyecto_id = ?1"
        )?;

        let participantes = stmt
            .query_map(params![proyecto_id], |row| {
                Ok(ParticipanteProyecto {
                    id: row.get(0)?,
                    proyecto_id: row.get(1)?,
                    persona_id: row.get(2)?,
                    nombre: row.get(3)?,
                    es_socio: row.get(4)?,
                    rol: row.get(5)?,
                    aportacion: row.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(participantes)
    }

    // ============== MÉTODOS ACTIVOS ==============

    pub fn insert_activo(&self, activo: &Activo) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO activos (nombre, descripcion, tipo, valor_compra, fecha_compra, estado)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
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
            "SELECT id, nombre, descripcion, tipo, valor_compra, fecha_compra, estado FROM activos ORDER BY fecha_compra DESC"
        )?;

        let activos = stmt
            .query_map(params![], |row| {
                Ok(Activo {
                    id: row.get(0)?,
                    nombre: row.get(1)?,
                    descripcion: row.get(2)?,
                    tipo: match row.get::<_, String>(3)?.as_str() {
                        "Material" => TipoActivo::Material,
                        "Inmueble" => TipoActivo::Inmueble,
                        "Equipo" => TipoActivo::Equipo,
                        "Vehiculo" => TipoActivo::Vehiculo,
                        _ => TipoActivo::Otro,
                    },
                    valor_compra: row.get(4)?,
                    fecha_compra: row.get(5)?,
                    estado: row.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(activos)
    }

    pub fn insert_prestamo(&self, prestamo: &PrestamoActivo) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO prestamos (activo_id, activo_nombre, prestatario_id, prestatario_nombre, fecha_prestamo, fecha_devolucion, estado, notas)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                prestamo.activo_id,
                prestamo.activo_nombre,
                prestamo.prestatario_id,
                prestamo.prestatario_nombre,
                prestamo.fecha_prestamo,
                prestamo.fecha_devolucion,
                match prestamo.estado {
                    EstadoPrestamo::Activo => "Activo",
                    EstadoPrestamo::Devuelto => "Devuelto",
                    EstadoPrestamo::Perdido => "Perdido",
                },
                prestamo.notas
            ],
        )?;
        Ok(())
    }

    pub fn list_prestamos(&self) -> Result<Vec<PrestamoActivo>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, activo_id, activo_nombre, prestatario_id, prestatario_nombre, fecha_prestamo, fecha_devolucion, estado, notas 
             FROM prestamos ORDER BY fecha_prestamo DESC"
        )?;

        let prestamos = stmt
            .query_map(params![], |row| {
                Ok(PrestamoActivo {
                    id: row.get(0)?,
                    activo_id: row.get(1)?,
                    activo_nombre: row.get(2)?,
                    prestatario_id: row.get(3)?,
                    prestatario_nombre: row.get(4)?,
                    fecha_prestamo: row.get(5)?,
                    fecha_devolucion: row.get(6)?,
                    estado: match row.get::<_, String>(7)?.as_str() {
                        "Activo" => EstadoPrestamo::Activo,
                        "Devuelto" => EstadoPrestamo::Devuelto,
                        _ => EstadoPrestamo::Perdido,
                    },
                    notas: row.get(8)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(prestamos)
    }

    pub fn devolver_activo(&self, prestamo_id: i64, fecha_devolucion: &str) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "UPDATE prestamos SET fecha_devolucion = ?1, estado = 'Devuelto' WHERE id = ?2",
            params![fecha_devolucion, prestamo_id],
        )?;
        Ok(())
    }
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS socios (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    nombre TEXT NOT NULL,
    apellidos TEXT NOT NULL,
    dni TEXT UNIQUE,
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
    nombre TEXT NOT NULL,
    apellido1 TEXT NOT NULL,
    apellido2 TEXT,
    relacion TEXT NOT NULL,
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
    FOREIGN KEY (socio_id) REFERENCES socios(id)
);

CREATE TABLE IF NOT EXISTS movimientos_bancarios (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    fecha TEXT NOT NULL,
    concepto TEXT NOT NULL,
    importe REAL NOT NULL,
    tipo TEXT NOT NULL,
    cuenta_origen TEXT,
    cuenta_destino TEXT
);

CREATE TABLE IF NOT EXISTS partidas (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    fecha TEXT NOT NULL,
    descripcion TEXT NOT NULL,
    importe REAL NOT NULL,
    tipo TEXT NOT NULL,
    referencia TEXT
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
"#;