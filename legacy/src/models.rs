use serde::{Deserialize, Serialize};

fn default_periodicidad_cuota() -> u8 {
    1
}

fn default_es_familia() -> bool {
    true
}

// ============== SOCIOS Y FAMILIAS ==============

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Socio {
    pub id: i64,
    pub nombre: String,
    pub apellidos: String,
    pub dni: String,
    pub email: String,
    pub telefono: String,
    pub direccion: String,
    pub fecha_alta: String,
    pub fecha_baja: Option<String>,
    pub cuota_mensual: f64,
    /// 1 = una vez al año (por defecto), 2 = dos veces al año
    #[serde(default = "default_periodicidad_cuota")]
    pub periodicidad_cuota: u8,
    #[serde(default = "default_es_familia")]
    pub es_familia: bool,
    pub estado: SocioEstado,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SocioEstado {
    Activo,
    Inactivo,
    Suspension,
}

impl Default for SocioEstado {
    fn default() -> Self {
        SocioEstado::Activo
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponenteFamilia {
    pub id: i64,
    pub socio_id: i64,
    pub nombre: String,
    pub relacion: String,
    pub fecha_nacimiento: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Familiar {
    pub id: i64,
    pub socio_id: i64,
    pub nombre: String,
    pub apellido1: String,
    pub apellido2: String,
    pub relacion: String,
    pub dni: Option<String>,
    pub fecha_nacimiento: Option<String>,
    pub activo: bool,
}

// ============== CUOTAS ==============

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cuota {
    pub id: i64,
    pub socio_id: i64,
    pub socio_nombre: String,
    pub importe: f64,
    pub mes: u32,
    pub año: u32,
    pub fecha_pago: Option<String>,
    pub estado: EstadoCuota,
    pub referencia_bancaria: Option<String>,
    pub forma_pago: FormaPago,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum EstadoCuota {
    Pendiente,
    Pagada,
    Atrasada,
}

impl Default for EstadoCuota {
    fn default() -> Self {
        EstadoCuota::Pendiente
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum FormaPago {
    Efectivo,
    Transferencia,
    Bizum,
    Tarjeta,
}

impl Default for FormaPago {
    fn default() -> Self {
        FormaPago::Transferencia
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MovimientoBancario {
    pub id: i64,
    pub fecha: String,
    pub concepto: String,
    pub importe: f64,
    pub tipo: TipoMovimiento,
    pub cuenta_origen: Option<String>,
    pub cuenta_destino: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TipoMovimiento {
    Entrada,
    Salida,
}

impl Default for TipoMovimiento {
    fn default() -> Self {
        TipoMovimiento::Entrada
    }
}

// ============== CONTABILIDAD ==============

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Partida {
    pub id: i64,
    pub fecha: String,
    pub descripcion: String,
    pub importe: f64,
    pub tipo: TipoPartida,
    pub referencia: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TipoPartida {
    Ingreso,
    Gasto,
}

impl Default for TipoPartida {
    fn default() -> Self {
        TipoPartida::Ingreso
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Balance {
    pub fecha: String,
    pub activo_total: f64,
    pub pasivo_total: f64,
    pub patrimonio_neto: f64,
}

// ============== PROYECTOS ==============

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Proyecto {
    pub id: i64,
    pub nombre: String,
    pub descripcion: String,
    pub fecha_inicio: String,
    pub fecha_fin: Option<String>,
    pub estado: EstadoProyecto,
    pub presupuesto: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum EstadoProyecto {
    Planeacion,
    EnCurso,
    Finalizado,
    Cancelado,
}

impl Default for EstadoProyecto {
    fn default() -> Self {
        EstadoProyecto::Planeacion
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParticipanteProyecto {
    pub id: i64,
    pub proyecto_id: i64,
    pub persona_id: i64,
    pub nombre: String,
    pub es_socio: bool,
    pub rol: String,
    pub aportacion: f64,
}

// ============== PRESTAMOS DE ACTIVOS ==============

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activo {
    pub id: i64,
    pub nombre: String,
    pub descripcion: String,
    pub tipo: TipoActivo,
    pub valor_compra: f64,
    pub fecha_compra: String,
    pub estado: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TipoActivo {
    Material,
    Inmueble,
    Equipo,
    Vehiculo,
    Otro,
}

impl Default for TipoActivo {
    fn default() -> Self {
        TipoActivo::Material
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrestamoActivo {
    pub id: i64,
    pub activo_id: i64,
    pub activo_nombre: String,
    pub prestatario_id: i64,
    pub prestatario_nombre: String,
    pub fecha_prestamo: String,
    pub fecha_devolucion: Option<String>,
    pub estado: EstadoPrestamo,
    pub notas: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum EstadoPrestamo {
    Activo,
    Devuelto,
    Perdido,
}

impl Default for EstadoPrestamo {
    fn default() -> Self {
        EstadoPrestamo::Activo
    }
}

// ============== UTILES ==============

pub struct CuotasPendientes {
    pub socio_id: i64,
    pub socio_nombre: String,
    pub cuota_mensual: f64,
    pub meses_pendientes: u32,
}