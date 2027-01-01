use serde::{Deserialize, Serialize};

/// Escapa los valores que se escriben dentro de un informe HTML (socios,
/// conceptos, nombres de fichero...) para que no estropeen la tabla ni permitan
/// código suelto en la página.
pub fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Separa los campos de los CSV que genera el programa. Se usa `;` en lugar de
/// coma porque es lo que esperan las hojas de cálculo en español.
pub const SEPARADOR_CSV: char = ';';

/// Escribe un valor de texto dentro de un CSV entrecomillando lo que haga falta
/// (comillas dobles dentro, el separador o saltos de línea) para que la hoja de
/// cálculo no parta la fila por error.
pub fn campo_csv(valor: &str) -> String {
    let necesita_comillas = valor.contains(SEPARADOR_CSV)
        || valor.contains('"')
        || valor.contains('\n')
        || valor.contains('\r');
    if !necesita_comillas {
        return valor.to_string();
    }
    format!("\"{}\"", valor.replace('"', "\"\""))
}

/// Estado de la cuota tal y como se guarda en la base de datos y se muestra.
pub fn texto_estado_cuota(estado: &EstadoCuota) -> &'static str {
    match estado {
        EstadoCuota::Pendiente => "Pendiente",
        EstadoCuota::Pagada => "Pagada",
        EstadoCuota::Atrasada => "Atrasada",
    }
}

/// Estado del socio tal y como se guarda en la base de datos y se muestra.
pub fn texto_estado_socio(estado: &SocioEstado) -> &'static str {
    match estado {
        SocioEstado::Activo => "Activo",
        SocioEstado::Inactivo => "Inactivo",
        SocioEstado::Suspension => "Suspension",
    }
}

/// Forma de pago tal y como se guarda en la base de datos.
pub fn forma_pago_sql(forma: &FormaPago) -> &'static str {
    match forma {
        FormaPago::Efectivo => "Efectivo",
        FormaPago::Transferencia => "Transferencia",
        FormaPago::Bizum => "Bizum",
        FormaPago::Tarjeta => "Tarjeta",
    }
}

/// Lee un estado de cuota guardado en la base de datos. Si el valor no es
/// conocido se devuelve `None` y el llamador decide el valor por defecto, de
/// forma que un texto raro no pase desapercibido.
pub fn estado_cuota_desde_texto(texto: &str) -> Option<EstadoCuota> {
    match texto {
        "Pendiente" => Some(EstadoCuota::Pendiente),
        "Pagada" => Some(EstadoCuota::Pagada),
        "Atrasada" => Some(EstadoCuota::Atrasada),
        _ => None,
    }
}

/// Lee una forma de pago guardada en la base de datos.
pub fn forma_pago_desde_texto(texto: &str) -> Option<FormaPago> {
    match texto {
        "Efectivo" => Some(FormaPago::Efectivo),
        "Transferencia" => Some(FormaPago::Transferencia),
        "Bizum" => Some(FormaPago::Bizum),
        "Tarjeta" => Some(FormaPago::Tarjeta),
        _ => None,
    }
}

/// Estado del socio guardado en la base de datos.
pub fn estado_socio_desde_texto(texto: &str) -> Option<SocioEstado> {
    match texto {
        "Activo" => Some(SocioEstado::Activo),
        "Inactivo" => Some(SocioEstado::Inactivo),
        "Suspension" | "Suspended" => Some(SocioEstado::Suspension),
        _ => None,
    }
}

/// Convierte un texto de la base de datos en un estado de cuota, avisando por
/// consola si el valor no es conocido y usando `por_defecto`.
pub fn estado_cuota_de_bd(texto: &str, por_defecto: EstadoCuota, contexto: &str) -> EstadoCuota {
    estado_cuota_desde_texto(texto).unwrap_or_else(|| {
        eprintln!(
            "[gestión de asociación] Valor de estado de cuota desconocido en {}: '{}'.",
            contexto, texto
        );
        por_defecto
    })
}

/// Igual que `estado_cuota_de_bd` pero para la forma de pago. Acepta `NULL`
/// (cuotas antiguas sin forma de pago) y avisa cuando el texto no es conocido.
pub fn forma_pago_de_bd(texto: Option<&str>, por_defecto: FormaPago, contexto: &str) -> FormaPago {
    match texto {
        None => por_defecto,
        Some(valor) => forma_pago_desde_texto(valor).unwrap_or_else(|| {
            eprintln!(
                "[gestión de asociación] Valor de forma de pago desconocido en {}: '{}'.",
                contexto, valor
            );
            por_defecto
        }),
    }
}

fn default_periodicidad_cuota() -> u8 {
    1
}

fn default_es_familia() -> bool {
    true
}

fn default_estado_instancia() -> String {
    "Presentada".to_string()
}

fn default_estado_conciliacion() -> String {
    "sin_asignar".to_string()
}

fn default_dias_aviso_subvencion() -> i32 {
    15
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum EstadoSubvencion {
    Borrador,
    Presentada,
    Subsanacion,
    Concedida,
    Denegada,
    EnEjecucion,
    Justificada,
    Cobrada,
    Reintegrada,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subvencion {
    pub id: i64,
    pub titulo: String,
    #[serde(default)]
    pub convocatoria: String,
    #[serde(default)]
    pub organo_concedente: String,
    #[serde(default)]
    pub expediente_ref: Option<String>,
    #[serde(default)]
    pub tipo_convocatoria: String,
    #[serde(default)]
    pub estado: String,
    pub ejercicio: i32,
    #[serde(default)]
    pub proyecto_id: Option<i64>,
    #[serde(default)]
    pub proyecto_nombre: Option<String>,
    #[serde(default)]
    pub importe_solicitado: f64,
    #[serde(default)]
    pub importe_concedido: f64,
    #[serde(default)]
    pub aportacion_propia: f64,
    #[serde(default)]
    pub limite_gastos_indirectos_pct: Option<f64>,
    #[serde(default)]
    pub fecha_solicitud: Option<String>,
    #[serde(default)]
    pub fecha_resolucion: Option<String>,
    #[serde(default)]
    pub fecha_fin_ejecucion: Option<String>,
    #[serde(default)]
    pub fecha_limite_justificacion: Option<String>,
    #[serde(default = "default_dias_aviso_subvencion")]
    pub dias_aviso: i32,
    #[serde(default)]
    pub cuenta_bancaria_ref: Option<String>,
    #[serde(default)]
    pub notas: Option<String>,
    #[serde(default)]
    pub creado_en: String,
    #[serde(default)]
    pub actualizado_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubvencionSeccion {
    pub id: i64,
    pub subvencion_id: i64,
    pub clave_seccion: String,
    pub titulo: String,
    #[serde(default)]
    pub orden: i32,
    #[serde(default)]
    pub contenido: String,
    #[serde(default)]
    pub max_caracteres: Option<i32>,
    #[serde(default)]
    pub actualizado_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubvencionDocumento {
    pub id: i64,
    pub subvencion_id: i64,
    pub tipo_documento: String,
    pub nombre: String,
    #[serde(default)]
    pub obligatorio: bool,
    #[serde(default)]
    pub estado: String,
    #[serde(default)]
    pub fecha_caducidad: Option<String>,
    #[serde(default)]
    pub ruta_archivo: Option<String>,
    #[serde(default)]
    pub notas: Option<String>,
    #[serde(default)]
    pub creado_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubvencionImputacion {
    pub id: i64,
    pub subvencion_id: i64,
    #[serde(default)]
    pub partida_id: Option<i64>,
    pub concepto: String,
    #[serde(default)]
    pub categoria_gasto: String,
    pub fecha: String,
    #[serde(default)]
    pub importe_total: f64,
    #[serde(default)]
    pub importe_imputado: f64,
    #[serde(default)]
    pub justificado: bool,
    #[serde(default)]
    pub notas: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResumenSubvencion {
    pub subvencion_id: i64,
    #[serde(default)]
    pub importe_solicitado: f64,
    #[serde(default)]
    pub importe_concedido: f64,
    #[serde(default)]
    pub aportacion_propia: f64,
    #[serde(default)]
    pub total_imputado: f64,
    #[serde(default)]
    pub total_justificado: f64,
    #[serde(default)]
    pub pendiente_justificar: f64,
    #[serde(default)]
    pub gastos_indirectos_imputados: f64,
    #[serde(default)]
    pub exceso_indirectos: f64,
    #[serde(default)]
    pub docs_obligatorios_ok: i64,
    #[serde(default)]
    pub docs_obligatorios_total: i64,
    #[serde(default)]
    pub dias_hasta_justificacion: Option<i64>,
    #[serde(default)]
    pub alerta_plazo: bool,
}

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
    #[serde(default = "default_periodicidad_cuota")]
    pub periodicidad_cuota: u8,
    #[serde(default = "default_es_familia")]
    pub es_familia: bool,
    pub estado: SocioEstado,
    #[serde(default)]
    pub motivo_estado: Option<String>,
    #[serde(default)]
    pub rgpd_consentimiento_fecha: Option<String>,
    #[serde(default)]
    pub rgpd_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SocioEstado {
    Activo,
    Inactivo,
    Suspension,
}

impl Socio {
    /// Periodicidad guardada en la base de datos: 1 mensual, 2 semestral y
    /// 3 anual. Cualquier otro valor se toma como mensual.
    pub fn periodicidad_cuota_normalizada(&self) -> u8 {
        match self.periodicidad_cuota {
            2 => 2,
            3 => 3,
            _ => 1,
        }
    }

    /// Si en `mes` (1-12) corresponde pasar la cuota de este socio: cada mes en
    /// la mensual, enero y julio en la semestral y solo enero en la anual.
    pub fn le_toca_cuota_en_mes(&self, mes: u32) -> bool {
        match self.periodicidad_cuota_normalizada() {
            2 => mes == 1 || mes == 7,
            3 => mes == 1,
            _ => true,
        }
    }
}

impl Default for SocioEstado {
    fn default() -> Self {
        SocioEstado::Activo
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocioHistorialEstado {
    pub id: i64,
    pub socio_id: i64,
    pub estado_anterior: Option<String>,
    pub estado_nuevo: String,
    pub motivo: Option<String>,
    pub fecha: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResumenMorosidadSocio {
    pub socio_id: i64,
    pub cuotas_pendientes: i64,
    pub deuda_total: f64,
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
    #[serde(default)]
    pub numero_recibo: Option<String>,
    #[serde(default)]
    pub fecha_emision_recibo: Option<String>,
    #[serde(default)]
    pub ruta_recibo_pdf: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum EstadoCuota {
    Pendiente,
    Pagada,
    Atrasada,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum FormaPago {
    Efectivo,
    Transferencia,
    Bizum,
    Tarjeta,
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
    #[serde(default)]
    pub socio_id: Option<i64>,
    #[serde(default)]
    pub socio_nombre: Option<String>,
    #[serde(default)]
    pub cuota_id: Option<i64>,
    #[serde(default)]
    pub ordenante: Option<String>,
    #[serde(default)]
    pub referencia_externa: Option<String>,
    #[serde(default = "default_estado_conciliacion")]
    pub estado_conciliacion: String,
    #[serde(default)]
    pub fingerprint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TipoMovimiento {
    Entrada,
    Salida,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportacionMovimientosResumen {
    pub importados: usize,
    pub omitidos: usize,
    pub errores: Vec<String>,
    pub balance: Balance,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Partida {
    pub id: i64,
    pub fecha: String,
    pub descripcion: String,
    pub importe: f64,
    pub tipo: TipoPartida,
    pub referencia: Option<String>,
    #[serde(default)]
    pub proyecto_id: Option<i64>,
    #[serde(default)]
    pub proyecto_nombre: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TipoPartida {
    Ingreso,
    Gasto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Balance {
    pub fecha: String,
    /// Saldo de la cuenta bancaria según los movimientos del banco.
    pub activo_total: f64,
    /// Deudas registradas: por ahora el programa no las lleva.
    pub pasivo_total: f64,
    /// Resultado del libro (ingresos menos gastos de las partidas registradas).
    pub patrimonio_neto: f64,
}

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EjecucionProyecto {
    pub proyecto_id: i64,
    pub proyecto_nombre: String,
    pub presupuesto: f64,
    pub ingresos_asociados: f64,
    pub gastos_asociados: f64,
    pub saldo_proyecto: f64,
    pub porcentaje_presupuesto_ejecutado: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResumenAnual {
    pub anio: String,
    pub ingresos_partidas: f64,
    pub gastos_partidas: f64,
    pub cuotas_cobradas: f64,
    pub resultado_neto: f64,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanciaOrganismo {
    pub id: i64,
    pub organismo: String,
    pub fecha_envio: String,
    pub asunto: String,
    pub descripcion: String,
    pub es_transparencia: bool,
    pub plazo_dias: i32,
    pub dias_aviso: i32,
    pub fecha_limite_transparencia: Option<String>,
    pub directorio_ref: String,
    pub pdf_nombre: Option<String>,
    pub pdf_ruta: Option<String>,
    #[serde(default = "default_estado_instancia")]
    pub estado: String,
    #[serde(default)]
    pub ejercicio: Option<i32>,
    #[serde(default)]
    pub expediente_ref: Option<String>,
    #[serde(default)]
    pub etiquetas: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EtiquetaInstancia {
    pub id: i64,
    pub nombre: String,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanciaEvento {
    pub id: i64,
    pub instancia_id: i64,
    pub fecha: String,
    pub tipo: String,
    pub resumen: String,
    pub ruta_adjunto_pdf: Option<String>,
    pub creado_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InformeEmitido {
    pub id: i64,
    pub tipo: String,
    pub ejercicio: Option<i32>,
    pub proyecto_id: Option<i64>,
    pub formato: String,
    pub ruta_archivo: Option<String>,
    pub generado_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Acta {
    pub id: i64,
    pub titulo: String,
    pub tipo: String,
    pub fecha: String,
    pub asistentes: String,
    pub acuerdos: String,
    pub directorio_ref: String,
    pub pdf_nombre: Option<String>,
    pub pdf_ruta: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comunicado {
    pub id: i64,
    pub asunto: String,
    pub fecha: String,
    pub canal: String,
    pub acta_id: Option<i64>,
    pub acta_titulo: Option<String>,
    pub mensaje: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfiguracionAsociacion {
    pub nombre_asociacion: String,
    #[serde(default)]
    pub nif_cif: Option<String>,
    pub subtitulo_asociacion: String,
    pub icono_tipo: String,
    pub icono_valor: String,
    pub icono_data_url: Option<String>,
    pub directorio_actas_pdf: String,
    pub directorio_instancias_pdf: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Actividad {
    pub id: i64,
    pub nombre: String,
    pub tipo: String,
    pub fecha_inicio: String,
    pub fecha_fin: String,
    pub horario: String,
    pub ubicacion: String,
    pub aforo_maximo: i64,
    pub inscritos: i64,
    pub via_publica: bool,
    pub requiere_plan_emergencia: bool,
    pub expediente_ayto: Option<String>,
    pub estado: String,
    pub proyecto_id: Option<i64>,
    pub notas: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Monitor {
    pub id: i64,
    pub nombre: String,
    pub apellidos: String,
    pub dni: String,
    pub telefono: Option<String>,
    pub email: Option<String>,
    pub titulacion: String,
    pub caducidad_titulo: Option<String>,
    pub cert_delitos_sexuales_fecha: Option<String>,
    pub seguro_ok: bool,
    pub estado: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActividadMonitor {
    pub id: i64,
    pub actividad_id: i64,
    pub monitor_id: i64,
    pub monitor_nombre: String,
    pub rol: String,
    pub horas: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TramiteMunicipal {
    pub id: i64,
    pub actividad_id: i64,
    pub actividad_nombre: String,
    pub tipo_tramite: String,
    pub fecha_borrador: String,
    pub cumplimiento_ok: bool,
    pub observaciones_normativa: String,
    pub ruta_documento: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChecklistNormativa {
    pub seguro_rc: bool,
    pub primeros_auxilios: bool,
    pub rgpd_inscripciones: bool,
    pub plan_autoproteccion: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CierreEjercicio {
    pub ejercicio: i32,
    pub fecha_cierre: String,
    pub total_ingresos: f64,
    pub total_gastos: f64,
    pub total_cuotas_cobradas: f64,
    pub resultado_neto: f64,
    pub notas: Option<String>,
}

impl Default for ConfiguracionAsociacion {
    fn default() -> Self {
        Self {
            nombre_asociacion: "Gestor Asociación".to_string(),
            nif_cif: None,
            subtitulo_asociacion: "Socios, Actas e Instancias".to_string(),
            icono_tipo: "texto".to_string(),
            icono_valor: "GA".to_string(),
            icono_data_url: None,
            directorio_actas_pdf: "actas_asamblea".to_string(),
            directorio_instancias_pdf: "instancias_organismos".to_string(),
        }
    }
}

// ============================================================================
// Pruebas
// ============================================================================

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_textos_de_csv_se_protegen_cuando_hace_falta() {
        assert_eq!(campo_csv("Ana Gómez"), "Ana Gómez");
        assert_eq!(campo_csv("Gómez; Ana"), "\"Gómez; Ana\"");
        assert_eq!(campo_csv("Deuda \"grande\""), "\"Deuda \"\"grande\"\"\"");
        assert_eq!(campo_csv("dos\nlíneas"), "\"dos\nlíneas\"");
        assert_eq!(campo_csv(""), "");
    }
}
