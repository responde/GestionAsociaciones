use std::sync::Mutex;
use tauri::State;

pub mod database;
pub mod models;

pub use database::Database;
pub use models::*;

pub mod backup_zip {
    use base64::{engine::general_purpose, Engine as _};
    use serde::{Deserialize, Serialize};
    use std::fs::{self, File};
    use std::io::{Read, Write};
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use tauri::State;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    pub struct DbState(pub Mutex<crate::Database>);

    #[derive(Debug, Deserialize)]
    pub struct ActaZipInput {
        pub id: Option<i64>,
        pub titulo: Option<String>,
        pub tipo: Option<String>,
        pub fecha: Option<String>,
        pub asistentes: Option<String>,
        pub acuerdos: Option<String>,
        pub directorio_ref: Option<String>,
        pub pdf_nombre: Option<String>,
        pub pdf_ruta: Option<String>,
        pub pdf_data_url: Option<String>,
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct ComunicadoZipInput {
        pub id: Option<i64>,
        pub asunto: Option<String>,
        pub fecha: Option<String>,
        pub canal: Option<String>,
        pub acta_id: Option<i64>,
        pub acta_titulo: Option<String>,
        pub mensaje: Option<String>,
    }

    #[derive(Debug, Serialize)]
    pub struct ActaManifestItem {
        pub id: Option<i64>,
        pub titulo: Option<String>,
        pub tipo: Option<String>,
        pub fecha: Option<String>,
        pub asistentes: Option<String>,
        pub acuerdos: Option<String>,
        pub directorio_ref: String,
        pub pdf_nombre: Option<String>,
        pub pdf_ruta: Option<String>,
        pub zip_archivo: Option<String>,
    }

    #[derive(Debug, Serialize)]
    pub struct BackupZipManifest {
        pub generado_en: String,
        pub base_datos_incluida: String,
        pub directorio_referencia_actas: String,
        pub total_actas: usize,
        pub pdfs_incluidos: usize,
        pub actas: Vec<ActaManifestItem>,
        pub comunicados: Vec<ComunicadoZipInput>,
    }

    #[derive(Debug, Serialize)]
    pub struct BackupZipResultado {
        pub ruta_zip: String,
        pub db_incluida: bool,
        pub pdfs_incluidos: usize,
        pub total_actas: usize,
    }

    fn extraer_bytes_pdf(acta: &ActaZipInput) -> Result<Option<Vec<u8>>, String> {
        if let Some(ref data_url) = acta.pdf_data_url {
            let trimmed = data_url.trim();
            if !trimmed.is_empty() {
                let b64_part = trimmed.split(',').nth(1).unwrap_or(trimmed);
                let bytes = general_purpose::STANDARD
                    .decode(b64_part.trim())
                    .map_err(|e| format!("Error decodificando PDF base64: {}", e))?;
                if !bytes.is_empty() {
                    return Ok(Some(bytes));
                }
            }
        }
        if let Some(ref ruta_ref) = acta.pdf_ruta {
            let p = Path::new(ruta_ref);
            if p.exists() && p.is_file() {
                let mut buf = Vec::new();
                File::open(p)
                    .map_err(|e| format!("No se pudo abrir PDF en {}: {}", ruta_ref, e))?
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("Error leyendo PDF en {}: {}", ruta_ref, e))?;
                return Ok(Some(buf));
            }
        }
        Ok(None)
    }

    fn sanear_carpeta_zip(dir_ref: &str) -> String {
        let limpio: String = dir_ref
            .trim()
            .chars()
            .map(|c| match c {
                '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
                '\\' => '/',
                other => other,
            })
            .collect();
        let sin_bordes = limpio.trim_matches('/');
        if sin_bordes.is_empty() {
            "actas_referencia".to_string()
        } else {
            sin_bordes.to_string()
        }
    }

    fn sanear_nombre_archivo(nombre: &str) -> String {
        let limpio: String = nombre
            .trim()
            .chars()
            .map(|c| match c {
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
                other => other,
            })
            .collect();
        if limpio.is_empty() {
            "acta.pdf".to_string()
        } else {
            limpio
        }
    }

    fn chrono_like_stamp() -> u128 {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    }

    #[tauri::command]
    pub fn crear_backup_zip_con_db(
        db_state: State<'_, DbState>,
        ruta_zip: String,
        directorio_actas_ref: Option<String>,
        actas: Option<Vec<ActaZipInput>>,
        comunicados: Option<Vec<ComunicadoZipInput>>,
    ) -> Result<BackupZipResultado, String> {
        let dir_ref = directorio_actas_ref
            .unwrap_or_else(|| "actas_asamblea".to_string())
            .trim()
            .to_string();
        let dir_ref_final = if dir_ref.is_empty() {
            "actas_asamblea".to_string()
        } else {
            dir_ref
        };

        let temp_db_path: PathBuf = std::env::temp_dir().join(format!(
            "asociacion_snapshot_{}_{}.db",
            std::process::id(),
            chrono_like_stamp()
        ));

        {
            let db = db_state
                .0
                .lock()
                .map_err(|_| "No se pudo bloquear el estado de la base de datos".to_string())?;
            let temp_str = temp_db_path.to_string_lossy().to_string();
            db.crear_backup(&temp_str)
                .map_err(|e| format!("Error al generar snapshot de asociacion.db: {}", e))?;
        }

        let db_bytes = fs::read(&temp_db_path).map_err(|e| {
            let _ = fs::remove_file(&temp_db_path);
            format!("Error leyendo snapshot temporal de asociacion.db: {}", e)
        })?;
        let _ = fs::remove_file(&temp_db_path);

        let zip_file = File::create(&ruta_zip)
            .map_err(|e| format!("No se pudo crear el archivo ZIP en {}: {}", ruta_zip, e))?;
        let mut zip = ZipWriter::new(zip_file);
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        zip.start_file("asociacion.db", options)
            .map_err(|e| format!("Error iniciando asociacion.db en ZIP: {}", e))?;
        zip.write_all(&db_bytes)
            .map_err(|e| format!("Error escribiendo asociacion.db en ZIP: {}", e))?;

        let safe_folder = sanear_carpeta_zip(&dir_ref_final);
        let actas_entrada = actas.unwrap_or_default();
        let mut actas_manifest = Vec::with_capacity(actas_entrada.len());
        let mut pdfs_incluidos = 0usize;

        for (idx, acta) in actas_entrada.into_iter().enumerate() {
            let raw_name = acta
                .pdf_nombre
                .clone()
                .unwrap_or_else(|| format!("acta_{}.pdf", acta.id.unwrap_or((idx + 1) as i64)));
            let safe_pdf = sanear_nombre_archivo(&raw_name);
            let zip_pdf_path = format!("{}/{}", safe_folder, safe_pdf);

            let pdf_bytes_opt = extraer_bytes_pdf(&acta)?;
            let zip_archivo = if let Some(bytes) = pdf_bytes_opt {
                zip.start_file(&zip_pdf_path, options)
                    .map_err(|e| format!("Error añadiendo {} al ZIP: {}", zip_pdf_path, e))?;
                zip.write_all(&bytes)
                    .map_err(|e| format!("Error escribiendo {} en ZIP: {}", zip_pdf_path, e))?;
                pdfs_incluidos += 1;
                Some(zip_pdf_path)
            } else {
                None
            };

            let dir_acta = acta
                .directorio_ref
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| dir_ref_final.clone());
            let ruta_acta = acta.pdf_ruta.clone().unwrap_or_else(|| {
                let sep = if dir_acta.contains('\\') { '\\' } else { '/' };
                format!("{}{}{}", dir_acta.trim_end_matches(&['\\', '/'][..]), sep, safe_pdf)
            });

            actas_manifest.push(ActaManifestItem {
                id: acta.id,
                titulo: acta.titulo,
                tipo: acta.tipo,
                fecha: acta.fecha,
                asistentes: acta.asistentes,
                acuerdos: acta.acuerdos,
                directorio_ref: dir_acta,
                pdf_nombre: acta.pdf_nombre.or(Some(safe_pdf)),
                pdf_ruta: Some(ruta_acta),
                zip_archivo,
            });
        }

        let manifest = BackupZipManifest {
            generado_en: "2026-12-18T00:00:00Z".to_string(),
            base_datos_incluida: "asociacion.db".to_string(),
            directorio_referencia_actas: dir_ref_final,
            total_actas: actas_manifest.len(),
            pdfs_incluidos,
            actas: actas_manifest,
            comunicados: comunicados.unwrap_or_default(),
        };

        let manifest_json = serde_json::to_string_pretty(&manifest)
            .map_err(|e| format!("Error serializando manifiesto JSON: {}", e))?;

        zip.start_file("backup_manifest.json", options)
            .map_err(|e| format!("Error iniciando backup_manifest.json en ZIP: {}", e))?;
        zip.write_all(manifest_json.as_bytes())
            .map_err(|e| format!("Error escribiendo backup_manifest.json en ZIP: {}", e))?;

        zip.finish()
            .map_err(|e| format!("Error finalizando archivo ZIP: {}", e))?;

        let total_actas = manifest.total_actas;
        Ok(BackupZipResultado {
            ruta_zip,
            db_incluida: true,
            pdfs_incluidos,
            total_actas,
        })
    }
}

pub use backup_zip::{crear_backup_zip_con_db, BackupZipResultado, DbState};

fn decodificar_pdf_base64(pdf_base64: Option<String>) -> Result<Option<Vec<u8>>, String> {
    if let Some(b64_raw) = pdf_base64 {
        let trimmed = b64_raw.trim();
        if !trimmed.is_empty() {
            use base64::{engine::general_purpose, Engine as _};
            let b64_data = trimmed.split(',').nth(1).unwrap_or(trimmed).trim();
            let decoded = general_purpose::STANDARD
                .decode(b64_data)
                .map_err(|e| format!("Error decodificando PDF en base64: {}", e))?;
            if !decoded.is_empty() {
                return Ok(Some(decoded));
            }
        }
    }
    Ok(None)
}

#[tauri::command]
fn get_configuracion(state: State<'_, DbState>) -> Result<ConfiguracionAsociacion, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.get_configuracion().map_err(|e| e.to_string())
}

#[tauri::command]
fn save_configuracion(
    state: State<'_, DbState>,
    configuracion: ConfiguracionAsociacion,
    icono_base64: Option<String>,
    icono_ext: Option<String>,
) -> Result<ConfiguracionAsociacion, String> {
    let icono_bytes_opt = decodificar_pdf_base64(icono_base64)?;
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.save_configuracion(&configuracion, icono_bytes_opt.as_deref(), icono_ext.as_deref())
}

#[tauri::command]
fn list_socios(state: State<'_, DbState>) -> Result<Vec<Socio>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_socios().map_err(|e| e.to_string())
}

#[tauri::command]
fn insert_socio(state: State<'_, DbState>, socio: Socio) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.insert_socio(&socio).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_familiares(state: State<'_, DbState>, socio_id: i64) -> Result<Vec<Familiar>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_familiares(socio_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn insert_familiar(state: State<'_, DbState>, familiar: Familiar) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.insert_familiar(&familiar).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_cuotas_pendientes(state: State<'_, DbState>) -> Result<Vec<Cuota>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_cuotas_pendientes().map_err(|e| e.to_string())
}

#[tauri::command]
fn pagar_cuota(state: State<'_, DbState>, cuota_id: i64, fecha_pago: Option<String>) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    let fecha = fecha_pago.unwrap_or_else(|| "2026-12-18".to_string());
    db.pagar_cuota(cuota_id, &fecha).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_balance(state: State<'_, DbState>) -> Result<Balance, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.get_balance().map_err(|e| e.to_string())
}

#[tauri::command]
fn list_partidas(state: State<'_, DbState>) -> Result<Vec<Partida>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_partidas().map_err(|e| e.to_string())
}

#[tauri::command]
fn insert_partida(state: State<'_, DbState>, partida: Partida) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.insert_partida(&partida).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_ejecucion_proyectos(state: State<'_, DbState>) -> Result<Vec<EjecucionProyecto>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.get_ejecucion_proyectos().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_resumen_anual(state: State<'_, DbState>) -> Result<Vec<ResumenAnual>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.get_resumen_anual().map_err(|e| e.to_string())
}

#[tauri::command]
fn list_movimientos_bancarios(state: State<'_, DbState>) -> Result<Vec<MovimientoBancario>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_movimientos_bancarios().map_err(|e| e.to_string())
}

#[tauri::command]
fn importar_movimientos_bancarios(state: State<'_, DbState>, contenido: String) -> Result<ImportacionMovimientosResumen, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.importar_movimientos_csv(&contenido).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_proyectos(state: State<'_, DbState>) -> Result<Vec<Proyecto>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_proyectos().map_err(|e| e.to_string())
}

#[tauri::command]
fn insert_proyecto(state: State<'_, DbState>, proyecto: Proyecto) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.insert_proyecto(&proyecto).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_participantes(state: State<'_, DbState>, proyecto_id: i64) -> Result<Vec<ParticipanteProyecto>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_participantes_proyecto(proyecto_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn insert_participante(state: State<'_, DbState>, part: ParticipanteProyecto) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.insert_participante_proyecto(&part).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_activos(state: State<'_, DbState>) -> Result<Vec<Activo>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_activos().map_err(|e| e.to_string())
}

#[tauri::command]
fn insert_activo(state: State<'_, DbState>, activo: Activo) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.insert_activo(&activo).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_prestamos(state: State<'_, DbState>) -> Result<Vec<PrestamoActivo>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_prestamos().map_err(|e| e.to_string())
}

#[tauri::command]
fn insert_prestamo(state: State<'_, DbState>, prestamo: PrestamoActivo) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.insert_prestamo(&prestamo).map_err(|e| e.to_string())
}

#[tauri::command]
fn devolver_activo(state: State<'_, DbState>, prestamo_id: i64, fecha_devolucion: Option<String>) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    let fecha = fecha_devolucion.unwrap_or_else(|| "2026-12-18".to_string());
    db.devolver_activo(prestamo_id, &fecha).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_instancias(state: State<'_, DbState>) -> Result<Vec<InstanciaOrganismo>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_instancias().map_err(|e| e.to_string())
}

#[tauri::command]
fn insert_instancia(
    state: State<'_, DbState>,
    instancia: InstanciaOrganismo,
    pdf_base64: Option<String>,
) -> Result<InstanciaOrganismo, String> {
    let pdf_bytes_opt = decodificar_pdf_base64(pdf_base64)?;
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.insert_instancia(&instancia, pdf_bytes_opt.as_deref())
}

#[tauri::command]
fn delete_instancia(state: State<'_, DbState>, instancia_id: i64) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.delete_instancia(instancia_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_actas(state: State<'_, DbState>) -> Result<Vec<Acta>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_actas().map_err(|e| e.to_string())
}

#[tauri::command]
fn insert_acta(
    state: State<'_, DbState>,
    acta: Acta,
    pdf_base64: Option<String>,
) -> Result<Acta, String> {
    let pdf_bytes_opt = decodificar_pdf_base64(pdf_base64)?;
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.insert_acta(&acta, pdf_bytes_opt.as_deref())
}

#[tauri::command]
fn delete_acta(state: State<'_, DbState>, acta_id: i64) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.delete_acta(acta_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_comunicados(state: State<'_, DbState>) -> Result<Vec<Comunicado>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_comunicados().map_err(|e| e.to_string())
}

#[tauri::command]
fn insert_comunicado(state: State<'_, DbState>, comunicado: Comunicado) -> Result<Comunicado, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.insert_comunicado(&comunicado).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_comunicado(state: State<'_, DbState>, comunicado_id: i64) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.delete_comunicado(comunicado_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn crear_backup(state: State<'_, DbState>, ruta_destino: String) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.crear_backup(&ruta_destino).map_err(|e| e.to_string())
}

#[tauri::command]
fn restaurar_backup(state: State<'_, DbState>, ruta_origen: String) -> Result<(), String> {
    let mut db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.restaurar_backup(&ruta_origen)
}

#[tauri::command]
fn desfragmentar_db(state: State<'_, DbState>) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.desfragmentar_db().map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let db = Database::new().expect("No se pudo inicializar asociacion.db");

    tauri::Builder::default()
        .manage(DbState(Mutex::new(db)))
        .invoke_handler(tauri::generate_handler![
            get_configuracion,
            save_configuracion,
            list_socios,
            insert_socio,
            list_familiares,
            insert_familiar,
            list_cuotas_pendientes,
            pagar_cuota,
            get_balance,
            list_partidas,
            insert_partida,
            get_ejecucion_proyectos,
            get_resumen_anual,
            list_movimientos_bancarios,
            importar_movimientos_bancarios,
            list_proyectos,
            insert_proyecto,
            list_participantes,
            insert_participante,
            list_activos,
            insert_activo,
            list_prestamos,
            insert_prestamo,
            devolver_activo,
            list_instancias,
            insert_instancia,
            delete_instancia,
            list_actas,
            insert_acta,
            delete_acta,
            list_comunicados,
            insert_comunicado,
            delete_comunicado,
            crear_backup,
            restaurar_backup,
            desfragmentar_db,
            crear_backup_zip_con_db
        ])
        .run(tauri::generate_context!())
        .expect("Error al ejecutar la aplicación Tauri");
}