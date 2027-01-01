mod database;
mod models;
mod rutas;

use base64::Engine;
use chrono::Local;
use database::{BackupInfo, Database};
use models::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use tauri::Manager;
use tauri::State;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

/// Estado compartido de la aplicación.
pub struct DbState {
    /// Base de datos. Si no se pudo abrir la real se usa una base de datos vacía
    /// en memoria y `error_arranque` guarda el motivo, de forma que la
    /// aplicación arranca avisando del problema en lugar de cerrarse de golpe.
    pub db: Mutex<Database>,
    pub error_arranque: Option<String>,
    /// Aviso sobre el directorio de datos elegido (modo portable o datos
    /// copiados a los datos de la aplicación).
    pub aviso_datos: Option<String>,
    pub directorio_datos: PathBuf,
}

const SUBVENCIONES_BRIDGE_JS: &str = r#"
(() => {
  const invokeCmd = (cmd, args) => {
    const invoke =
      window.__TAURI__?.core?.invoke ??
      window.__TAURI_INTERNALS__?.invoke;
    if (!invoke) {
      return Promise.reject("Tauri invoke no disponible en este contexto");
    }
    return invoke(cmd, args);
  };

  window.subvencionesBridge = {
    update: (subvencion) => invokeCmd("update_subvencion", { subvencion }),
    remove: (subvencionId) => invokeCmd("delete_subvencion", { subvencionId }),
    removeDocumento: (documentoId) =>
      invokeCmd("delete_subvencion_documento", { documentoId }),
    removeImputacion: (imputacionId) =>
      invokeCmd("delete_subvencion_imputacion", { imputacionId }),
    generarInforme: (formato = "html", rutaSalida = null) =>
      invokeCmd("generar_informe", {
        tipo: "subvenciones",
        formato,
        rutaSalida,
      }),
  };
})();
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InformeGenerado {
    pub id: i64,
    pub ruta_archivo: String,
    pub tipo: String,
    pub formato: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupZipResultado {
    pub ruta_zip: String,
    pub pdfs_incluidos: usize,
    pub total_actas: usize,
}

/// Cabecera de los CSV: indica a las hojas de cálculo que el texto va en UTF-8
/// (sin ella, los acentos y las eñes se ven como caracteres sueltos).
const CSV_BOM: &str = "\u{feff}";

fn lock_db<'r>(
    state: &'r State<'_, DbState>,
) -> Result<std::sync::MutexGuard<'r, Database>, String> {
    if let Some(error) = state.error_arranque.as_ref() {
        return Err(error.clone());
    }
    state
        .db
        .lock()
        .map_err(|_| "Error bloqueando la base de datos".to_string())
}

/// Carpetas de documentos configuradas por la asociación, usadas para validar
/// rutas de lectura/apertura de documentos.
fn carpetas_de_documentos(db: &Database) -> Vec<PathBuf> {
    let config = db.get_configuracion().ok();
    let mut carpetas = vec![
        db.backups_dir(),
        db.base_dir().join("informes"),
        db.base_dir().join("recibos"),
        db.base_dir().join("memorias_subvenciones"),
    ];
    if let Some(config) = config {
        carpetas.push(db.base_dir().join(&config.directorio_actas_pdf));
        carpetas.push(db.base_dir().join(&config.directorio_instancias_pdf));
    }
    carpetas
}

fn decode_base64_archivo(b64: &str) -> Result<Vec<u8>, String> {
    let trimmed = b64.trim();
    let payload = trimmed
        .split_once(",")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed);
    base64::engine::general_purpose::STANDARD
        .decode(payload)
        .map_err(|e| format!("Error decodificando archivo base64: {}", e))
}

/// Caracteres que no pueden aparecer en una ruta que se vaya a pasar al visor del
/// sistema: en Windows la orden se interpreta con `cmd`, y una comilla o un salto
/// de línea en el nombre del fichero cambiaría lo que se ejecuta.
fn ruta_apta_para_abrir(ruta: &Path) -> bool {
    let texto = ruta.to_string_lossy();
    !texto.trim().is_empty() && !texto.contains('"') && !texto.chars().any(|c| c.is_control())
}

fn abrir_en_sistema(ruta: &Path) -> Result<(), String> {
    if !ruta.exists() {
        return Err(format!("El archivo no existe: {}", ruta.display()));
    }
    if !ruta_apta_para_abrir(ruta) {
        return Err(format!(
            "La ruta contiene caracteres que no se pueden abrir: {}",
            ruta.display()
        ));
    }

    #[cfg(target_os = "windows")]
    let status = Command::new("cmd")
        .args(["/C", "start", "", &ruta.to_string_lossy()])
        .status();

    #[cfg(target_os = "macos")]
    let status = Command::new("open").arg(ruta).status();

    #[cfg(all(unix, not(target_os = "macos")))]
    let status = Command::new("xdg-open").arg(ruta).status();

    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("El visor del sistema devolvió estado {}", s)),
        Err(e) => Err(format!("No se pudo lanzar el visor del sistema: {}", e)),
    }
}

// ============================================================================
// Configuración y Socios
// ============================================================================

#[tauri::command]
fn get_configuracion(state: State<'_, DbState>) -> Result<ConfiguracionAsociacion, String> {
    let db = lock_db(&state)?;
    db.get_configuracion()
        .map_err(|e| format!("Error leyendo configuración: {}", e))
}

#[tauri::command]
fn leer_icono_config_data_url(state: State<'_, DbState>, ruta: String) -> Result<String, String> {
    let path = ruta_de_documento(&state, &ruta)?;
    let bytes = fs::read(&path).map_err(|e| format!("Error leyendo icono: {}", e))?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_lowercase();
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => "image/png",
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:{};base64,{}", mime, b64))
}

#[tauri::command]
fn save_configuracion(
    state: State<'_, DbState>,
    configuracion: ConfiguracionAsociacion,
    icono_base64: Option<String>,
    icono_ext: Option<String>,
) -> Result<ConfiguracionAsociacion, String> {
    let icono_bytes = icono_base64
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(decode_base64_archivo)
        .transpose()?;
    let db = lock_db(&state)?;
    db.save_configuracion(&configuracion, icono_bytes.as_deref(), icono_ext.as_deref())
}

#[tauri::command]
fn list_socios(state: State<'_, DbState>) -> Result<Vec<Socio>, String> {
    let db = lock_db(&state)?;
    db.list_socios()
        .map_err(|e| format!("Error listando socios: {}", e))
}

#[tauri::command]
fn insert_socio(state: State<'_, DbState>, socio: Socio) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.insert_socio(&socio)
        .map_err(|e| format!("Error insertando socio: {}", e))
}

#[tauri::command]
fn update_socio(state: State<'_, DbState>, socio: Socio) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.update_socio(&socio)
}

// ============================================================================
// Cuotas, Contabilidad, Bancos, Proyectos y Activos
// ============================================================================

#[tauri::command]
fn list_cuotas_pendientes(state: State<'_, DbState>) -> Result<Vec<Cuota>, String> {
    let db = lock_db(&state)?;
    db.list_cuotas_pendientes()
        .map_err(|e| format!("Error listando cuotas: {}", e))
}

#[tauri::command]
fn generar_cuotas_mensuales(
    state: State<'_, DbState>,
    mes: u32,
    ano: u32,
) -> Result<usize, String> {
    let db = lock_db(&state)?;
    db.crear_cuotas_periodo(mes, ano)
}

#[tauri::command]
fn list_cierres_ejercicio(state: State<'_, DbState>) -> Result<Vec<CierreEjercicio>, String> {
    let db = lock_db(&state)?;
    db.list_cierres_ejercicio()
        .map_err(|e| format!("Error listando cierres de ejercicio: {}", e))
}

#[tauri::command]
fn cerrar_ejercicio(
    state: State<'_, DbState>,
    ejercicio: i32,
    notas: Option<String>,
) -> Result<CierreEjercicio, String> {
    let db = lock_db(&state)?;
    db.cerrar_ejercicio(ejercicio, notas)
}

#[tauri::command]
fn reabrir_ejercicio(state: State<'_, DbState>, ejercicio: i32) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.reabrir_ejercicio(ejercicio)
}

#[tauri::command]
fn pagar_cuota(state: State<'_, DbState>, cuota_id: i64, fecha_pago: String) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.pagar_cuota(cuota_id, &fecha_pago)
        .map_err(|e| format!("Error pagando cuota #{}: {}", cuota_id, e))
}

#[tauri::command]
fn generar_recibo_cuota(state: State<'_, DbState>, cuota_id: i64) -> Result<String, String> {
    let db = lock_db(&state)?;
    db.generar_recibo_cuota(cuota_id)
}

#[tauri::command]
fn list_cuotas(state: State<'_, DbState>, estado: Option<String>) -> Result<Vec<Cuota>, String> {
    let db = lock_db(&state)?;
    db.list_cuotas(estado.as_deref())
        .map_err(|e| format!("Error listando cuotas: {}", e))
}

#[tauri::command]
fn get_balance(state: State<'_, DbState>) -> Result<Balance, String> {
    let db = lock_db(&state)?;
    db.get_balance()
        .map_err(|e| format!("Error calculando balance: {}", e))
}

#[tauri::command]
fn list_partidas(state: State<'_, DbState>) -> Result<Vec<Partida>, String> {
    let db = lock_db(&state)?;
    db.list_partidas()
        .map_err(|e| format!("Error listando partidas: {}", e))
}

#[tauri::command]
fn insert_partida(state: State<'_, DbState>, partida: Partida) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.insert_partida(&partida)
        .map_err(|e| format!("Error insertando partida: {}", e))
}

#[tauri::command]
fn list_movimientos_bancarios(
    state: State<'_, DbState>,
) -> Result<Vec<MovimientoBancario>, String> {
    let db = lock_db(&state)?;
    db.list_movimientos_bancarios()
        .map_err(|e| format!("Error listando movimientos: {}", e))
}

#[tauri::command]
fn importar_extracto_bancario(
    state: State<'_, DbState>,
    contenido: String,
    formato: String,
) -> Result<ImportacionMovimientosResumen, String> {
    let db = lock_db(&state)?;
    let fmt = formato.trim().to_lowercase();
    let es_n43 = fmt == "norma43"
        || fmt == "n43"
        || (fmt == "auto"
            && contenido
                .lines()
                .any(|l| l.starts_with("22") && l.len() >= 48));

    if es_n43 {
        db.importar_movimientos_norma43(&contenido)
            .map_err(|e| format!("Error importando Norma 43: {}", e))
    } else {
        db.importar_movimientos_csv(&contenido)
            .map_err(|e| format!("Error importando CSV: {}", e))
    }
}

#[tauri::command]
fn asignar_socio_movimiento_bancario(
    state: State<'_, DbState>,
    movimiento_id: i64,
    socio_id: Option<i64>,
    guardar_alias: bool,
) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.en_transaccion(|| {
        db.asignar_socio_movimiento_bancario(movimiento_id, socio_id, guardar_alias)
            .map_err(|e| format!("Error asignando socio al movimiento: {}", e))
    })
}

#[tauri::command]
fn marcar_movimiento_ignorado(
    state: State<'_, DbState>,
    movimiento_id: i64,
    ignorar: bool,
) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.en_transaccion(|| {
        db.marcar_movimiento_ignorado(movimiento_id, ignorar)
            .map_err(|e| format!("Error actualizando estado del movimiento: {}", e))
    })
}

#[tauri::command]
fn sugerir_cuotas_para_movimiento(
    state: State<'_, DbState>,
    movimiento_id: i64,
) -> Result<Vec<Cuota>, String> {
    let db = lock_db(&state)?;
    db.sugerir_cuotas_para_movimiento(movimiento_id)
}

#[tauri::command]
fn conciliar_movimiento_con_cuota(
    state: State<'_, DbState>,
    movimiento_id: i64,
    socio_id: i64,
    cuota_id: Option<i64>,
    guardar_alias: bool,
) -> Result<i64, String> {
    let db = lock_db(&state)?;
    // Varios cambios (cuota, apunte contable, movimiento y alias) juntos: si uno
    // falla, no se guarda ninguno.
    db.en_transaccion(|| {
        db.conciliar_movimiento_con_cuota(movimiento_id, socio_id, cuota_id, guardar_alias)
    })
}

#[tauri::command]
fn get_ejecucion_proyectos(state: State<'_, DbState>) -> Result<Vec<EjecucionProyecto>, String> {
    let db = lock_db(&state)?;
    db.get_ejecucion_proyectos()
        .map_err(|e| format!("Error consultando proyectos: {}", e))
}

#[tauri::command]
fn insert_proyecto(state: State<'_, DbState>, proyecto: Proyecto) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.insert_proyecto(&proyecto)
        .map_err(|e| format!("Error creando proyecto: {}", e))
}

#[tauri::command]
fn list_activos(state: State<'_, DbState>) -> Result<Vec<Activo>, String> {
    let db = lock_db(&state)?;
    db.list_activos()
        .map_err(|e| format!("Error listando activos: {}", e))
}

#[tauri::command]
fn insert_activo(state: State<'_, DbState>, activo: Activo) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.insert_activo(&activo)
        .map_err(|e| format!("Error insertando activo: {}", e))
}

#[tauri::command]
fn list_prestamos(state: State<'_, DbState>) -> Result<Vec<PrestamoActivo>, String> {
    let db = lock_db(&state)?;
    db.list_prestamos()
        .map_err(|e| format!("Error listando préstamos: {}", e))
}

#[tauri::command]
fn insert_prestamo(state: State<'_, DbState>, prestamo: PrestamoActivo) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.insert_prestamo(&prestamo)
        .map_err(|e| format!("Error registrando préstamo: {}", e))
}

#[tauri::command]
fn devolver_activo(
    state: State<'_, DbState>,
    prestamo_id: i64,
    fecha_devolucion: String,
) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.devolver_activo(prestamo_id, &fecha_devolucion)
        .map_err(|e| format!("Error devolviendo activo: {}", e))
}

// ============================================================================
// Instancias, Actas y Comunicados
// ============================================================================

#[tauri::command]
fn list_instancias(state: State<'_, DbState>) -> Result<Vec<InstanciaOrganismo>, String> {
    let db = lock_db(&state)?;
    db.list_instancias()
        .map_err(|e| format!("Error listando instancias: {}", e))
}

#[tauri::command]
fn insert_instancia(
    state: State<'_, DbState>,
    instancia: InstanciaOrganismo,
    pdf_base64: Option<String>,
) -> Result<InstanciaOrganismo, String> {
    let pdf_bytes = pdf_base64
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(decode_base64_archivo)
        .transpose()?;
    let db = lock_db(&state)?;
    db.en_transaccion(|| db.insert_instancia(&instancia, pdf_bytes.as_deref()))
}

#[tauri::command]
fn list_actas(state: State<'_, DbState>) -> Result<Vec<Acta>, String> {
    let db = lock_db(&state)?;
    db.list_actas()
        .map_err(|e| format!("Error listando actas: {}", e))
}

#[tauri::command]
fn insert_acta(
    state: State<'_, DbState>,
    acta: Acta,
    pdf_base64: Option<String>,
) -> Result<Acta, String> {
    let pdf_bytes = pdf_base64
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(decode_base64_archivo)
        .transpose()?;
    let db = lock_db(&state)?;
    db.insert_acta(&acta, pdf_bytes.as_deref())
}

#[tauri::command]
fn list_comunicados(state: State<'_, DbState>) -> Result<Vec<Comunicado>, String> {
    let db = lock_db(&state)?;
    db.list_comunicados()
        .map_err(|e| format!("Error listando comunicados: {}", e))
}

#[tauri::command]
fn insert_comunicado(
    state: State<'_, DbState>,
    comunicado: Comunicado,
) -> Result<Comunicado, String> {
    let db = lock_db(&state)?;
    db.insert_comunicado(&comunicado)
        .map_err(|e| format!("Error insertando comunicado: {}", e))
}

#[tauri::command]
fn abrir_archivo_sistema(state: State<'_, DbState>, ruta_archivo: String) -> Result<(), String> {
    let ruta = ruta_de_documento(&state, &ruta_archivo)?;
    abrir_en_sistema(&ruta)
}

#[tauri::command]
fn abrir_ruta(state: State<'_, DbState>, ruta: String) -> Result<(), String> {
    let ruta = ruta_de_documento(&state, &ruta)?;
    abrir_en_sistema(&ruta)
}

/// Resuelve una ruta de documento dentro del área de datos de la aplicación.
fn ruta_de_documento(state: &State<'_, DbState>, ruta: &str) -> Result<PathBuf, String> {
    let db = lock_db(state)?;
    rutas::ruta_dentro_del_area_de_datos(db.base_dir(), &carpetas_de_documentos(&db), ruta)
}

// ============================================================================
// v0.4.0: Actividades, Monitores y Generador de papeleo municipal
// ============================================================================

#[tauri::command]
fn list_actividades(state: State<'_, DbState>) -> Result<Vec<Actividad>, String> {
    let db = lock_db(&state)?;
    db.list_actividades()
        .map_err(|e| format!("Error listando actividades: {}", e))
}

#[tauri::command]
fn insert_actividad(state: State<'_, DbState>, actividad: Actividad) -> Result<Actividad, String> {
    let db = lock_db(&state)?;
    db.insert_actividad(&actividad)
        .map_err(|e| format!("Error guardando actividad: {}", e))
}

#[tauri::command]
fn list_monitores(state: State<'_, DbState>) -> Result<Vec<Monitor>, String> {
    let db = lock_db(&state)?;
    db.list_monitores()
        .map_err(|e| format!("Error listando monitores: {}", e))
}

#[tauri::command]
fn insert_monitor(state: State<'_, DbState>, monitor: Monitor) -> Result<Monitor, String> {
    let db = lock_db(&state)?;
    db.insert_monitor(&monitor)
        .map_err(|e| format!("Error guardando monitor: {}", e))
}

#[tauri::command]
fn list_actividad_monitores(
    state: State<'_, DbState>,
    actividad_id: i64,
) -> Result<Vec<ActividadMonitor>, String> {
    let db = lock_db(&state)?;
    db.list_actividad_monitores(actividad_id)
        .map_err(|e| format!("Error listando monitores asignados: {}", e))
}

#[tauri::command]
fn asignar_monitor_actividad(
    state: State<'_, DbState>,
    actividad_id: i64,
    monitor_id: i64,
    rol: String,
    horas: f64,
) -> Result<ActividadMonitor, String> {
    let db = lock_db(&state)?;
    db.asignar_monitor_actividad(actividad_id, monitor_id, &rol, horas)
}

#[tauri::command]
fn list_tramites_municipales(state: State<'_, DbState>) -> Result<Vec<TramiteMunicipal>, String> {
    let db = lock_db(&state)?;
    db.list_tramites_municipales()
        .map_err(|e| format!("Error listando trámites municipales: {}", e))
}

#[tauri::command]
fn generar_tramite_municipal(
    state: State<'_, DbState>,
    actividad_id: i64,
    tipo_tramite: String,
    checklist: ChecklistNormativa,
) -> Result<TramiteMunicipal, String> {
    let db = lock_db(&state)?;
    db.generar_tramite_municipal(actividad_id, &tipo_tramite, &checklist)
}

// ============================================================================
// v0.6.0: Gestión de Subvenciones y Redacción de Memorias
// ============================================================================

#[tauri::command]
fn list_subvenciones(state: State<'_, DbState>) -> Result<Vec<Subvencion>, String> {
    let db = lock_db(&state)?;
    db.list_subvenciones()
        .map_err(|e| format!("Error listando subvenciones: {}", e))
}

#[tauri::command]
fn insert_subvencion(
    state: State<'_, DbState>,
    subvencion: Subvencion,
) -> Result<Subvencion, String> {
    let db = lock_db(&state)?;
    db.en_transaccion(|| db.insert_subvencion(&subvencion))
}

#[tauri::command]
fn update_subvencion(state: State<'_, DbState>, subvencion: Subvencion) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.update_subvencion(&subvencion)
}

#[tauri::command]
fn delete_subvencion(state: State<'_, DbState>, subvencion_id: i64) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.delete_subvencion(subvencion_id)
}

#[tauri::command]
fn update_subvencion_estado(
    state: State<'_, DbState>,
    id: i64,
    estado: String,
    importe_concedido: Option<f64>,
    expediente_ref: Option<String>,
) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.update_subvencion_estado(id, &estado, importe_concedido, expediente_ref)
}

#[tauri::command]
fn list_subvencion_secciones(
    state: State<'_, DbState>,
    subvencion_id: i64,
) -> Result<Vec<SubvencionSeccion>, String> {
    let db = lock_db(&state)?;
    db.list_subvencion_secciones(subvencion_id)
        .map_err(|e| format!("Error cargando secciones de subvención: {}", e))
}

#[tauri::command]
fn upsert_subvencion_seccion(
    state: State<'_, DbState>,
    subvencion_id: i64,
    clave_seccion: String,
    titulo: String,
    orden: i32,
    contenido: String,
    max_caracteres: Option<i32>,
) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.upsert_subvencion_seccion(
        subvencion_id,
        &clave_seccion,
        &titulo,
        orden,
        &contenido,
        max_caracteres,
    )
}

#[tauri::command]
fn list_subvencion_documentos(
    state: State<'_, DbState>,
    subvencion_id: i64,
) -> Result<Vec<SubvencionDocumento>, String> {
    let db = lock_db(&state)?;
    db.list_subvencion_documentos(subvencion_id)
        .map_err(|e| format!("Error cargando documentos de subvención: {}", e))
}

#[tauri::command]
fn upsert_subvencion_documento(
    state: State<'_, DbState>,
    documento: SubvencionDocumento,
) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.en_transaccion(|| db.upsert_subvencion_documento(&documento))
}

#[tauri::command]
fn delete_subvencion_documento(state: State<'_, DbState>, documento_id: i64) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.delete_subvencion_documento(documento_id)
}

#[tauri::command]
fn list_subvencion_imputaciones(
    state: State<'_, DbState>,
    subvencion_id: i64,
) -> Result<Vec<SubvencionImputacion>, String> {
    let db = lock_db(&state)?;
    db.list_subvencion_imputaciones(subvencion_id)
        .map_err(|e| format!("Error cargando imputaciones de subvención: {}", e))
}

#[tauri::command]
fn insert_subvencion_imputacion(
    state: State<'_, DbState>,
    imputacion: SubvencionImputacion,
) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.insert_subvencion_imputacion(&imputacion)
}

#[tauri::command]
fn delete_subvencion_imputacion(
    state: State<'_, DbState>,
    imputacion_id: i64,
) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.delete_subvencion_imputacion(imputacion_id)
}

#[tauri::command]
fn get_resumen_subvencion(
    state: State<'_, DbState>,
    subvencion_id: i64,
) -> Result<ResumenSubvencion, String> {
    let db = lock_db(&state)?;
    db.get_resumen_subvencion(subvencion_id)
}

#[tauri::command]
fn generar_memoria_subvencion_html(
    state: State<'_, DbState>,
    subvencion_id: i64,
) -> Result<String, String> {
    let db = lock_db(&state)?;
    db.generar_memoria_subvencion_html(subvencion_id)
}

// ============================================================================
// Informes (generar, listar, leer, eliminar)
// ============================================================================

#[tauri::command]
fn generar_informe(
    state: State<'_, DbState>,
    tipo: String,
    formato: String,
    ruta_salida: Option<String>,
) -> Result<InformeGenerado, String> {
    let tipo_limpio = tipo.trim().to_lowercase();
    let fmt_limpio = formato.trim().to_lowercase();
    let ext = match fmt_limpio.as_str() {
        "csv" => "csv",
        "txt" => "txt",
        _ => "html",
    };

    let (cfg, contenido, db_base_dir) = {
        let db = lock_db(&state)?;
        let cfg = db
            .get_configuracion()
            .map_err(|e| format!("Error leyendo configuración: {}", e))?;
        let base_dir = db
            .db_path()
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));

        let texto = match tipo_limpio.as_str() {
            "socios" => {
                let socios = db
                    .list_socios()
                    .map_err(|e| format!("Error leyendo socios: {}", e))?;
                if ext == "csv" {
                    let mut out = String::from(CSV_BOM);
                    out.push_str(
                        "id;apellidos;nombre;dni;estado;cuota_mensual;rgpd_fecha;rgpd_version\n",
                    );
                    for s in socios {
                        out.push_str(&format!(
                            "{};{};{};{};{};{:.2};{};{}\n",
                            s.id,
                            campo_csv(&s.apellidos),
                            campo_csv(&s.nombre),
                            campo_csv(&s.dni),
                            campo_csv(texto_estado_socio(&s.estado)),
                            s.cuota_mensual,
                            campo_csv(s.rgpd_consentimiento_fecha.as_deref().unwrap_or("")),
                            campo_csv(s.rgpd_version.as_deref().unwrap_or("")),
                        ));
                    }
                    out
                } else if ext == "txt" {
                    let mut out = format!("INFORME DE SOCIOS — {}\n\n", cfg.nombre_asociacion);
                    for s in socios {
                        out.push_str(&format!(
                            "#{} {}, {} | DNI: {} | {} | {:.2} €\n",
                            s.id,
                            s.apellidos,
                            s.nombre,
                            s.dni,
                            texto_estado_socio(&s.estado),
                            s.cuota_mensual
                        ));
                    }
                    out
                } else {
                    let mut rows = String::new();
                    for s in socios {
                        rows.push_str(&format!(
                            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{:.2} €</td></tr>",
                            s.id,
                            escape_html(&format!("{}, {}", s.apellidos, s.nombre)),
                            escape_html(&s.dni),
                            texto_estado_socio(&s.estado),
                            s.cuota_mensual
                        ));
                    }
                    format!(
                        "<!doctype html><html lang=\"es\"><meta charset=\"utf-8\"><body><h1>Socios — {}</h1><table border=\"1\" cellpadding=\"6\"><tr><th>ID</th><th>Nombre</th><th>DNI</th><th>Estado</th><th>Cuota</th></tr>{}</table></body></html>",
                        escape_html(&cfg.nombre_asociacion),
                        rows
                    )
                }
            }
            "cuotas" => {
                let cuotas = db
                    .list_cuotas_pendientes()
                    .map_err(|e| format!("Error leyendo cuotas: {}", e))?;
                if ext == "csv" {
                    let mut out = String::from(CSV_BOM);
                    out.push_str("id;socio_id;socio_nombre;mes;ano;importe;estado;numero_recibo\n");
                    for c in cuotas {
                        out.push_str(&format!(
                            "{};{};{};{:02};{};{:.2};{};{}\n",
                            c.id,
                            c.socio_id,
                            campo_csv(&c.socio_nombre),
                            c.mes,
                            c.año,
                            c.importe,
                            campo_csv(texto_estado_cuota(&c.estado)),
                            campo_csv(c.numero_recibo.as_deref().unwrap_or(""))
                        ));
                    }
                    out
                } else {
                    let mut out = format!("CUOTAS PENDIENTES — {}\n\n", cfg.nombre_asociacion);
                    for c in cuotas {
                        out.push_str(&format!(
                            "#{} {} ({:02}/{}) — {:.2} € [{}]\n",
                            c.id,
                            c.socio_nombre,
                            c.mes,
                            c.año,
                            c.importe,
                            texto_estado_cuota(&c.estado)
                        ));
                    }
                    out
                }
            }
            "balance" => {
                let bal = db
                    .get_balance()
                    .map_err(|e| format!("Error leyendo balance: {}", e))?;
                let partidas = db
                    .list_partidas()
                    .map_err(|e| format!("Error leyendo partidas: {}", e))?;
                if ext == "csv" {
                    let mut out = String::from(CSV_BOM);
                    out.push_str("fecha;descripcion;tipo;importe;referencia\n");
                    for p in partidas {
                        let t = match p.tipo {
                            TipoPartida::Ingreso => "Ingreso",
                            TipoPartida::Gasto => "Gasto",
                        };
                        out.push_str(&format!(
                            "{};{};{};{:.2};{}\n",
                            campo_csv(&p.fecha),
                            campo_csv(&p.descripcion),
                            t,
                            p.importe,
                            campo_csv(p.referencia.as_deref().unwrap_or(""))
                        ));
                    }
                    out
                } else {
                    format!(
                        "BALANCE CONTABLE — {}\nFecha: {}\nSaldo en la cuenta: {:.2} €\n\
                         Resultado del libro (ingresos - gastos): {:.2} €\n\
                         Partidas registradas: {}\n",
                        cfg.nombre_asociacion,
                        bal.fecha,
                        bal.activo_total,
                        bal.patrimonio_neto,
                        partidas.len()
                    )
                }
            }
            "proyectos" => {
                let proys = db
                    .get_ejecucion_proyectos()
                    .map_err(|e| format!("Error leyendo proyectos: {}", e))?;
                let mut out = format!("EJECUCIÓN DE PROYECTOS — {}\n\n", cfg.nombre_asociacion);
                for p in proys {
                    out.push_str(&format!(
                        "#{} {} | Presupuesto: {:.2} € | Ingresos: {:.2} € | Gastos: {:.2} € | Saldo: {:.2} € ({:.1}%)\n",
                        p.proyecto_id,
                        p.proyecto_nombre,
                        p.presupuesto,
                        p.ingresos_asociados,
                        p.gastos_asociados,
                        p.saldo_proyecto,
                        p.porcentaje_presupuesto_ejecutado
                    ));
                }
                out
            }
            "activos" => {
                let activos = db
                    .list_activos()
                    .map_err(|e| format!("Error leyendo activos: {}", e))?;
                let mut out = format!("INVENTARIO DE ACTIVOS — {}\n\n", cfg.nombre_asociacion);
                for a in activos {
                    out.push_str(&format!(
                        "#{} {} | {:?} | {:.2} € | {}\n",
                        a.id, a.nombre, a.tipo, a.valor_compra, a.estado
                    ));
                }
                out
            }
            "instancias" => {
                let insts = db
                    .list_instancias()
                    .map_err(|e| format!("Error leyendo instancias: {}", e))?;
                let mut out = format!("REGISTRO DE INSTANCIAS — {}\n\n", cfg.nombre_asociacion);
                for i in insts {
                    out.push_str(&format!(
                        "#{} {} | {} | {} | {}\n",
                        i.id, i.fecha_envio, i.organismo, i.asunto, i.estado
                    ));
                }
                out
            }
            "subvenciones" => {
                let subs = db
                    .list_subvenciones()
                    .map_err(|e| format!("Error leyendo subvenciones: {}", e))?;
                if ext == "csv" {
                    let mut out = String::from(CSV_BOM);
                    out.push_str("id;ejercicio;titulo;organo_concedente;estado;solicitado;concedido;limite_justificacion\n");
                    for s in subs {
                        out.push_str(&format!(
                            "{};{};{};{};{};{:.2};{:.2};{}\n",
                            s.id,
                            s.ejercicio,
                            campo_csv(&s.titulo),
                            campo_csv(&s.organo_concedente),
                            campo_csv(&s.estado),
                            s.importe_solicitado,
                            s.importe_concedido,
                            campo_csv(s.fecha_limite_justificacion.as_deref().unwrap_or(""))
                        ));
                    }
                    out
                } else if ext == "html" {
                    let mut rows = String::new();
                    for s in subs {
                        rows.push_str(&format!(
                            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{:.2} €</td><td>{:.2} €</td><td>{}</td></tr>",
                            s.id,
                            s.ejercicio,
                            escape_html(&s.titulo),
                            escape_html(&s.estado),
                            s.importe_solicitado,
                            s.importe_concedido,
                            escape_html(s.fecha_limite_justificacion.as_deref().unwrap_or("-"))
                        ));
                    }
                    format!(
                        "<!doctype html><html lang=\"es\"><meta charset=\"utf-8\"><body><h1>Subvenciones — {}</h1><table border=\"1\" cellpadding=\"6\"><tr><th>ID</th><th>Ej.</th><th>Título</th><th>Estado</th><th>Solicitado</th><th>Concedido</th><th>Límite</th></tr>{}</table></body></html>",
                        escape_html(&cfg.nombre_asociacion),
                        rows
                    )
                } else {
                    let mut out =
                        format!("RESUMEN DE SUBVENCIONES — {}\n\n", cfg.nombre_asociacion);
                    for s in subs {
                        out.push_str(&format!(
                            "#{} [{}] {} ({}) | Solicitado: {:.2} € | Concedido: {:.2} € | Límite: {}\n",
                            s.id,
                            s.ejercicio,
                            s.titulo,
                            s.estado,
                            s.importe_solicitado,
                            s.importe_concedido,
                            s.fecha_limite_justificacion.as_deref().unwrap_or("-")
                        ));
                    }
                    out
                }
            }
            _ => {
                let socios = db
                    .list_socios()
                    .map_err(|e| format!("Error leyendo socios: {}", e))?;
                let con_rgpd = socios
                    .iter()
                    .filter(|s| s.rgpd_consentimiento_fecha.is_some())
                    .count();
                format!(
                    "INFORME TRANSPARENCIA Y RGPD — {}\nSocios totales: {}\nCon consentimiento RGPD: {}\n",
                    cfg.nombre_asociacion,
                    socios.len(),
                    con_rgpd
                )
            }
        };

        (cfg, texto, base_dir)
    };

    let _ = cfg;
    let ruta = match ruta_salida
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        Some(r) => PathBuf::from(r),
        None => {
            let dir = db_base_dir.join("informes");
            fs::create_dir_all(&dir)
                .map_err(|e| format!("Error creando carpeta de informes: {}", e))?;
            let stamp = Local::now().format("%Y%m%d_%H%M%S");
            dir.join(format!("informe_{}_{}.{}", tipo_limpio, stamp, ext))
        }
    };

    if let Some(parent) = ruta.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Error creando carpeta destino: {}", e))?;
        }
    }

    fs::write(&ruta, contenido.as_bytes())
        .map_err(|e| format!("Error escribiendo informe: {}", e))?;

    let ruta_str = ruta.to_string_lossy().to_string();
    let ejercicio = Local::now().format("%Y").to_string().parse::<i32>().ok();

    let id = {
        let db = lock_db(&state)?;
        db.registrar_informe_emitido(&tipo_limpio, ejercicio, None, &ext, Some(&ruta_str))
            .map_err(|e| format!("Error registrando informe emitido: {}", e))?
    };

    Ok(InformeGenerado {
        id,
        ruta_archivo: ruta_str,
        tipo: tipo_limpio,
        formato: ext.to_string(),
    })
}

#[tauri::command]
fn list_informes_emitidos(state: State<'_, DbState>) -> Result<Vec<InformeEmitido>, String> {
    let db = lock_db(&state)?;
    db.list_informes_emitidos()
        .map_err(|e| format!("Error listando informes emitidos: {}", e))
}

#[tauri::command]
fn leer_informe(state: State<'_, DbState>, ruta_archivo: String) -> Result<String, String> {
    let path = ruta_de_documento(&state, &ruta_archivo)?;
    fs::read_to_string(&path).map_err(|e| format!("Error leyendo informe: {}", e))
}

#[tauri::command]
fn eliminar_informe_emitido(state: State<'_, DbState>, id: i64) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.eliminar_informe_emitido(id)
        .map_err(|e| format!("Error eliminando informe emitido: {}", e))
}

// ============================================================================
// Backups y mantenimiento SQLite
// ============================================================================

#[tauri::command]
fn listar_backups(
    state: State<'_, DbState>,
    carpeta: Option<String>,
) -> Result<Vec<BackupInfo>, String> {
    let db = lock_db(&state)?;
    db.listar_backups(carpeta.as_deref())
}

#[tauri::command]
fn crear_backup(state: State<'_, DbState>, ruta_destino: String) -> Result<String, String> {
    let db = lock_db(&state)?;
    db.crear_backup(&ruta_destino)
}

#[tauri::command]
fn crear_backup_zip_con_db(
    state: State<'_, DbState>,
    ruta_zip: String,
    directorio_actas_ref: String,
    actas: Vec<Acta>,
    comunicados: Vec<Comunicado>,
) -> Result<BackupZipResultado, String> {
    let db = lock_db(&state)?;
    let trimmed = ruta_zip.trim();
    if trimmed.is_empty() {
        return Err("Indica una ruta de destino para el ZIP".to_string());
    }
    let mut destino = PathBuf::from(trimmed);
    if destino.is_relative()
        && destino
            .parent()
            .map(|p| p.as_os_str().is_empty())
            .unwrap_or(true)
    {
        destino = db.backups_dir().join(destino);
    }
    if let Some(parent) = destino.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("No se pudo crear carpeta de ZIP: {}", e))?;
        }
    }

    // Copia consistente de la base de datos en un fichero provisional.
    let snap_db = std::env::temp_dir().join(format!(
        "snap_asociacion_{}_{}.db",
        std::process::id(),
        chrono::Utc::now().timestamp_millis()
    ));
    db.crear_backup(&snap_db.to_string_lossy())?;
    // (La copia se hace en la ruta provisional de arriba; se lee y se borra.)
    let db_bytes = match fs::read(&snap_db) {
        Ok(bytes) => bytes,
        Err(e) => {
            let _ = fs::remove_file(&snap_db);
            return Err(format!("Error leyendo la copia de la base de datos: {}", e));
        }
    };
    let _ = fs::remove_file(&snap_db);

    // El ZIP se escribe primero en un fichero provisional: si algo falla, el
    // backup anterior no queda a medias.
    let nombre_zip = destino
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("backup.zip");
    let provisional = match destino.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.join(format!(
            "{}.zip_tmp_{}",
            nombre_zip,
            chrono::Utc::now().timestamp_millis()
        )),
        _ => PathBuf::from(format!("{}.zip_tmp", nombre_zip)),
    };

    let resultado_zip = (|| -> Result<usize, String> {
        let file = fs::File::create(&provisional)
            .map_err(|e| format!("No se pudo crear el ZIP: {}", e))?;
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default();

        zip.start_file("asociacion.db", opts)
            .map_err(|e| format!("Error añadiendo asociacion.db al ZIP: {}", e))?;
        zip.write_all(&db_bytes)
            .map_err(|e| format!("Error escribiendo asociacion.db en el ZIP: {}", e))?;

        // Carpeta de las actas dentro del ZIP, sin permitir rutas raras.
        let carpeta_actas: String = directorio_actas_ref
            .trim()
            .trim_matches('/')
            .split('/')
            .filter(|p| !p.is_empty() && *p != "..")
            .collect::<Vec<_>>()
            .join("/");
        let carpeta_actas = if carpeta_actas.is_empty() {
            "actas".to_string()
        } else {
            carpeta_actas
        };

        let mut pdfs_incluidos = 0usize;
        for a in &actas {
            if let Some(ruta_pdf) = a.pdf_ruta.as_deref().filter(|s| !s.trim().is_empty()) {
                let p = Path::new(ruta_pdf);
                if p.is_file() {
                    if let Ok(bytes) = fs::read(p) {
                        let nombre = p.file_name().and_then(|n| n.to_str()).unwrap_or("acta.pdf");
                        let entry_name = format!("{}/{}", carpeta_actas, nombre);
                        if zip.start_file(entry_name, opts).is_ok() {
                            let _ = zip.write_all(&bytes);
                            pdfs_incluidos += 1;
                        }
                    }
                }
            }
        }

        let resumen_json = serde_json::to_string_pretty(&serde_json::json!({
            "aplicacion": "Gestión de Asociación",
            "version": env!("CARGO_PKG_VERSION"),
            "fecha": chrono::Utc::now().to_rfc3339(),
            "actas": actas.len(),
            "comunicados": comunicados.len(),
            "directorio_actas_ref": carpeta_actas,
            "pdfs_incluidos": pdfs_incluidos,
        }))
        .unwrap_or_default();
        zip.start_file("resumen.json", opts)
            .map_err(|e| format!("Error añadiendo resumen.json al ZIP: {}", e))?;
        zip.write_all(resumen_json.as_bytes())
            .map_err(|e| format!("Error escribiendo resumen.json: {}", e))?;

        zip.finish()
            .map_err(|e| format!("Error cerrando el ZIP: {}", e))?;
        Ok(pdfs_incluidos)
    })();

    let pdfs_incluidos = match resultado_zip {
        Ok(pdfs) => pdfs,
        Err(e) => {
            let _ = fs::remove_file(&provisional);
            return Err(e);
        }
    };

    fs::rename(&provisional, &destino).map_err(|e| {
        let _ = fs::remove_file(&provisional);
        format!("No se pudo colocar el ZIP de backup: {}", e)
    })?;

    Ok(BackupZipResultado {
        ruta_zip: destino.to_string_lossy().to_string(),
        pdfs_incluidos,
        total_actas: actas.len(),
    })
}

#[tauri::command]
fn restaurar_backup(state: State<'_, DbState>, ruta_origen: String) -> Result<(), String> {
    let mut db = lock_db(&state)?;
    db.restaurar_backup(&ruta_origen)
}

#[tauri::command]
fn eliminar_backup(state: State<'_, DbState>, ruta_archivo: String) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.eliminar_backup(&ruta_archivo)
}

#[tauri::command]
fn desfragmentar_db(state: State<'_, DbState>) -> Result<(), String> {
    let db = lock_db(&state)?;
    db.desfragmentar_db()
        .map_err(|e| format!("Error desfragmentando DB: {}", e))
}

// ============================================================================
// Arranque Tauri
// ============================================================================

/// Elige el directorio de datos y abre la base de datos.
///
/// Si la base de datos no puede abrirse la aplicación sigue arrancando, con el
/// motivo en `error_arranque`: así todos los comandos devuelven el problema en
/// lugar de cerrar la aplicación de golpe.
fn estado_inicial(app: &tauri::AppHandle) -> DbState {
    let alternativa = app.path().app_data_dir().unwrap_or_else(|e| {
        eprintln!(
            "[gestión de asociación] No se pudo obtener el directorio de datos de la aplicación ({}). Se usará el directorio actual.",
            e
        );
        PathBuf::from(".")
    });

    let datos = rutas::resolver_directorio_datos(std::env::current_exe().ok(), &alternativa);
    eprintln!(
        "[gestión de asociación] Datos de la aplicación en {} ({}).",
        datos.ruta.display(),
        if datos.portable {
            "junto al programa"
        } else {
            "datos de la aplicación"
        }
    );
    if let Some(aviso) = datos.aviso.as_ref() {
        eprintln!("[gestión de asociación] {aviso}");
    }

    let directorio_datos = datos.ruta.clone();
    match Database::new_in_dir(directorio_datos.clone()) {
        Ok(db) => DbState {
            db: Mutex::new(db),
            error_arranque: None,
            aviso_datos: datos.aviso,
            directorio_datos,
        },
        Err(e) => {
            let mensaje = format!(
                "No se pudo abrir la base de datos. Motivo: {}. Fichero: {}. Revisa los permisos de la carpeta o restaura una copia de seguridad.",
                e,
                directorio_datos.join(rutas::ARCHIVO_BD).display()
            );
            eprintln!("[gestión de asociación] {mensaje}");
            guardar_log_arranque(&directorio_datos, &mensaje);
            let db = Database::nuevo_en_memoria()
                .expect("No se pudo crear la base de datos de reserva en memoria");
            DbState {
                db: Mutex::new(db),
                error_arranque: Some(mensaje),
                aviso_datos: datos.aviso,
                directorio_datos,
            }
        }
    }
}

/// Escribe el error de arranque en un fichero de texto, junto a la base de datos
/// o en el directorio temporal si ahí tampoco se puede escribir.
fn guardar_log_arranque(dir_datos: &Path, mensaje: &str) {
    use std::fs::OpenOptions;
    let contenido = format!(
        "[{}] {}\n",
        Local::now().format("%Y-%m-%d %H:%M:%S"),
        mensaje
    );
    for ruta in [
        dir_datos.join("error_arranque.log"),
        std::env::temp_dir().join("gestion_asociaciones_error_arranque.log"),
    ] {
        if let Ok(mut fichero) = OpenOptions::new().create(true).append(true).open(&ruta) {
            let _ = fichero.write_all(contenido.as_bytes());
            return;
        }
    }
}

/// Información de la carpeta de datos que usa la aplicación (soporte/depuración).
#[derive(Serialize)]
pub struct Diagnostico {
    pub directorio_datos: String,
    pub ruta_base_datos: String,
    pub aviso_datos: Option<String>,
    pub error_arranque: Option<String>,
}

#[tauri::command]
fn diagnostico(state: State<'_, DbState>) -> Result<Diagnostico, String> {
    let (ruta_base_datos, error_arranque) = match state.error_arranque.as_ref() {
        Some(error) => (
            state
                .directorio_datos
                .join(rutas::ARCHIVO_BD)
                .to_string_lossy()
                .into_owned(),
            Some(error.clone()),
        ),
        None => {
            let db = lock_db(&state)?;
            (
                db.db_path().to_string_lossy().into_owned(),
                state.error_arranque.clone(),
            )
        }
    };

    Ok(Diagnostico {
        directorio_datos: state.directorio_datos.to_string_lossy().into_owned(),
        ruta_base_datos,
        aviso_datos: state.aviso_datos.clone(),
        error_arranque,
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            app.manage(estado_inicial(app.handle()));
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.eval(SUBVENCIONES_BRIDGE_JS);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            diagnostico,
            get_configuracion,
            leer_icono_config_data_url,
            save_configuracion,
            list_socios,
            insert_socio,
            update_socio,
            list_cuotas_pendientes,
            list_cuotas,
            generar_cuotas_mensuales,
            list_cierres_ejercicio,
            cerrar_ejercicio,
            reabrir_ejercicio,
            pagar_cuota,
            generar_recibo_cuota,
            get_balance,
            list_partidas,
            insert_partida,
            list_movimientos_bancarios,
            importar_extracto_bancario,
            asignar_socio_movimiento_bancario,
            marcar_movimiento_ignorado,
            sugerir_cuotas_para_movimiento,
            conciliar_movimiento_con_cuota,
            get_ejecucion_proyectos,
            insert_proyecto,
            list_activos,
            insert_activo,
            list_prestamos,
            insert_prestamo,
            devolver_activo,
            list_instancias,
            insert_instancia,
            list_actas,
            insert_acta,
            list_comunicados,
            insert_comunicado,
            list_actividades,
            insert_actividad,
            list_monitores,
            insert_monitor,
            list_actividad_monitores,
            asignar_monitor_actividad,
            list_tramites_municipales,
            generar_tramite_municipal,
            list_subvenciones,
            insert_subvencion,
            update_subvencion,
            delete_subvencion,
            update_subvencion_estado,
            list_subvencion_secciones,
            upsert_subvencion_seccion,
            list_subvencion_documentos,
            upsert_subvencion_documento,
            delete_subvencion_documento,
            list_subvencion_imputaciones,
            insert_subvencion_imputacion,
            delete_subvencion_imputacion,
            get_resumen_subvencion,
            generar_memoria_subvencion_html,
            abrir_archivo_sistema,
            abrir_ruta,
            generar_informe,
            list_informes_emitidos,
            leer_informe,
            eliminar_informe_emitido,
            listar_backups,
            crear_backup,
            crear_backup_zip_con_db,
            restaurar_backup,
            eliminar_backup,
            desfragmentar_db,
        ]);

    match builder.build(tauri::generate_context!()) {
        Ok(app) => app.run(|_app, _event| {}),
        Err(e) => {
            eprintln!("[gestión de asociación] No se pudo iniciar la aplicación: {e}");
            std::process::exit(1);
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
    fn las_rutas_raras_no_se_pasan_al_visor_del_sistema() {
        assert!(ruta_apta_para_abrir(Path::new("/datos/acta 1.pdf")));
        assert!(ruta_apta_para_abrir(Path::new("C:\\datos\\acta ñ.pdf")));
        // Una comilla cambiaría la orden que ejecuta `cmd` en Windows.
        assert!(!ruta_apta_para_abrir(Path::new("/datos/acta\".pdf")));
        assert!(!ruta_apta_para_abrir(Path::new("/datos/acta\n.pdf")));
        assert!(!ruta_apta_para_abrir(Path::new("   ")));
    }
}
