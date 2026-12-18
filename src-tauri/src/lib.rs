use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Manager, State};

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
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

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
                let sep = if dir_acta.contains('\\') {
                    '\\'
                } else {
                    '/'
                };
                format!(
                    "{}{}{}",
                    dir_acta.trim_end_matches(&['\\', '/'][..]),
                    sep,
                    safe_pdf
                )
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

#[derive(Debug, Serialize)]
pub struct ReciboCuotaResultado {
    pub cuota_id: i64,
    pub numero_recibo: String,
    pub fecha_emision: String,
    pub ruta_pdf: String,
}

#[derive(Debug, Serialize)]
pub struct ExportacionInformeResultado {
    pub tipo: String,
    pub ruta_archivo: String,
    pub filas_exportadas: usize,
}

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

fn escapar_csv_semicolon(valor: &str) -> String {
    let limpio = valor.replace("\r\n", " ").replace(['\r', '\n'], " ");
    if limpio.contains(';') || limpio.contains('"') {
        format!("\"{}\"", limpio.replace('"', "\"\""))
    } else {
        limpio
    }
}

fn escapar_pdf_texto(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' => 'u',
            'Á' => 'A',
            'É' => 'E',
            'Í' => 'I',
            'Ó' => 'O',
            'Ú' => 'U',
            'ñ' => 'n',
            'Ñ' => 'N',
            '€' => 'E',
            '(' => '[',
            ')' => ']',
            '\\' => '/',
            other if other.is_ascii() => other,
            _ => ' ',
        })
        .collect()
}

fn construir_pdf_recibo(
    asociacion: &str,
    numero_recibo: &str,
    fecha_emision: &str,
    socio_nombre: &str,
    concepto: &str,
    importe: f64,
    forma_pago: &str,
) -> Vec<u8> {
    let lineas = [
        format!("RECIBO DE CUOTA - {}", escapar_pdf_texto(asociacion)),
        format!("Numero de recibo: {}", escapar_pdf_texto(numero_recibo)),
        format!("Fecha de emision: {}", escapar_pdf_texto(fecha_emision)),
        format!("Socio/a: {}", escapar_pdf_texto(socio_nombre)),
        format!("Concepto: {}", escapar_pdf_texto(concepto)),
        format!("Importe pagado: {:.2} EUR", importe),
        format!("Forma de pago: {}", escapar_pdf_texto(forma_pago)),
        "Estado: PAGADA".to_string(),
    ];

    let mut stream = String::from("BT\n/F1 12 Tf\n");
    let mut y = 740;
    for (idx, linea) in lineas.iter().enumerate() {
        let size = if idx == 0 { 15 } else { 12 };
        stream.push_str(&format!("/F1 {} Tf\n60 {} Td\n({}) Tj\n", size, y, linea));
        y -= if idx == 0 { 36 } else { 24 };
    }
    stream.push_str("ET\n");

    let obj1 = "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n";
    let obj2 = "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n";
    let obj3 = "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n";
    let obj4 = format!(
        "4 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
        stream.len(),
        stream
    );
    let obj5 = "5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n";

    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for obj in [obj1, obj2, obj3, obj4.as_str(), obj5] {
        offsets.push(pdf.len());
        pdf.push_str(obj);
    }

    let xref_pos = pdf.len();
    pdf.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1));
    for off in offsets {
        pdf.push_str(&format!("{:010} 00000 n \n", off));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        xref_pos
    ));

    pdf.into_bytes()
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
fn pagar_cuota(
    state: State<'_, DbState>,
    cuota_id: i64,
    fecha_pago: Option<String>,
) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    let fecha = fecha_pago.unwrap_or_else(|| "2026-12-18".to_string());
    db.pagar_cuota(cuota_id, &fecha).map_err(|e| e.to_string())
}

#[tauri::command]
fn emitir_recibo_cuota(
    state: State<'_, DbState>,
    cuota_id: i64,
    ruta_destino_pdf: Option<String>,
    fecha_emision: Option<String>,
) -> Result<ReciboCuotaResultado, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    let cuota = db
        .obtener_cuota_para_recibo(cuota_id)
        .map_err(|e| format!("No se encontró la cuota {}: {}", cuota_id, e))?;
    let cfg = db.get_configuracion().unwrap_or_default();

    let fecha = fecha_emision
        .filter(|s| !s.trim().is_empty())
        .or_else(|| cuota.fecha_pago.clone())
        .unwrap_or_else(|| "2026-12-18".to_string());
    let ejercicio: i32 = fecha
        .split('-')
        .next()
        .and_then(|s| s.trim().parse::<i32>().ok())
        .unwrap_or(cuota.año as i32);

    let numero_recibo = match cuota.numero_recibo.clone() {
        Some(num) if !num.trim().is_empty() => num,
        _ => db
            .asignar_numero_recibo(ejercicio)
            .map_err(|e| format!("Error asignando número de recibo: {}", e))?,
    };

    let pdf_bytes = construir_pdf_recibo(
        &cfg.nombre_asociacion,
        &numero_recibo,
        &fecha,
        &cuota.socio_nombre,
        &format!("Cuota {:02}/{}", cuota.mes, cuota.año),
        cuota.importe,
        &format!("{:?}", cuota.forma_pago),
    );

    let ruta_pdf = match ruta_destino_pdf.filter(|s| !s.trim().is_empty()) {
        Some(ruta) => {
            let p = PathBuf::from(&ruta);
            if let Some(parent) = p.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("Error creando carpeta del recibo: {}", e))?;
                }
            }
            fs::write(&p, &pdf_bytes)
                .map_err(|e| format!("Error escribiendo recibo PDF: {}", e))?;
            p.to_string_lossy().to_string()
        }
        None => db.guardar_pdf_en_directorio_con_defecto(
            "recibos_cuotas",
            "recibos_cuotas",
            &format!("{}.pdf", numero_recibo),
            &pdf_bytes,
        )?,
    };

    db.guardar_recibo_cuota(cuota_id, &numero_recibo, &fecha, &ruta_pdf)
        .map_err(|e| format!("Error actualizando cuota con recibo: {}", e))?;

    let _ = db.registrar_informe_emitido(
        "recibo_cuota",
        Some(ejercicio),
        None,
        "pdf",
        Some(&ruta_pdf),
    );

    Ok(ReciboCuotaResultado {
        cuota_id,
        numero_recibo,
        fecha_emision: fecha,
        ruta_pdf,
    })
}

#[tauri::command]
fn exportar_informe_csv(
    state: State<'_, DbState>,
    tipo: String,
    ruta_archivo: String,
    ejercicio: Option<i32>,
    proyecto_id: Option<i64>,
) -> Result<ExportacionInformeResultado, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    let mut csv = String::from("\u{FEFF}");
    let mut filas = 0usize;

    match tipo.as_str() {
        "morosos_cuotas" => {
            csv.push_str("id;socio_id;socio_nombre;mes;anio;importe;estado;forma_pago;numero_recibo\n");
            let cuotas = db
                .list_cuotas_pendientes()
                .map_err(|e| format!("Error consultando cuotas: {}", e))?;
            for c in cuotas {
                if let Some(ej) = ejercicio {
                    if c.año as i32 != ej {
                        continue;
                    }
                }
                csv.push_str(&format!(
                    "{};{};{};{:02};{};{:.2};{:?};{:?};{}\n",
                    c.id,
                    c.socio_id,
                    escapar_csv_semicolon(&c.socio_nombre),
                    c.mes,
                    c.año,
                    c.importe,
                    c.estado,
                    c.forma_pago,
                    escapar_csv_semicolon(c.numero_recibo.as_deref().unwrap_or(""))
                ));
                filas += 1;
            }
        }
        "balance_anual" => {
            csv.push_str("anio;ingresos_partidas;gastos_partidas;cuotas_cobradas;resultado_neto\n");
            let resumen = db
                .get_resumen_anual()
                .map_err(|e| format!("Error consultando resumen anual: {}", e))?;
            for r in resumen {
                if let Some(ej) = ejercicio {
                    if r.anio != ej.to_string() {
                        continue;
                    }
                }
                csv.push_str(&format!(
                    "{};{:.2};{:.2};{:.2};{:.2}\n",
                    escapar_csv_semicolon(&r.anio),
                    r.ingresos_partidas,
                    r.gastos_partidas,
                    r.cuotas_cobradas,
                    r.resultado_neto
                ));
                filas += 1;
            }
        }
        "proyectos" => {
            csv.push_str("proyecto_id;proyecto;presupuesto;ingresos;gastos;saldo;pct_ejecutado\n");
            let ejec = db
                .get_ejecucion_proyectos()
                .map_err(|e| format!("Error consultando proyectos: {}", e))?;
            for p in ejec {
                if let Some(pid) = proyecto_id {
                    if p.proyecto_id != pid {
                        continue;
                    }
                }
                csv.push_str(&format!(
                    "{};{};{:.2};{:.2};{:.2};{:.2};{:.2}\n",
                    p.proyecto_id,
                    escapar_csv_semicolon(&p.proyecto_nombre),
                    p.presupuesto,
                    p.ingresos_asociados,
                    p.gastos_asociados,
                    p.saldo_proyecto,
                    p.porcentaje_presupuesto_ejecutado
                ));
                filas += 1;
            }
        }
        "instancias" => {
            csv.push_str("id;organismo;fecha_envio;ejercicio;estado;expediente_ref;asunto;etiquetas\n");
            let instancias = db
                .list_instancias()
                .map_err(|e| format!("Error consultando instancias: {}", e))?;
            for inst in instancias {
                if let Some(ej) = ejercicio {
                    if inst.ejercicio != Some(ej) {
                        continue;
                    }
                }
                csv.push_str(&format!(
                    "{};{};{};{};{};{};{};{}\n",
                    inst.id,
                    escapar_csv_semicolon(&inst.organismo),
                    escapar_csv_semicolon(&inst.fecha_envio),
                    inst.ejercicio.map(|e| e.to_string()).unwrap_or_default(),
                    escapar_csv_semicolon(&inst.estado),
                    escapar_csv_semicolon(inst.expediente_ref.as_deref().unwrap_or("")),
                    escapar_csv_semicolon(&inst.asunto),
                    escapar_csv_semicolon(&inst.etiquetas.join(", "))
                ));
                filas += 1;
            }
        }
        _ => return Err(format!("Tipo de informe no soportado: {}", tipo)),
    }

    let destino = PathBuf::from(&ruta_archivo);
    if let Some(parent) = destino.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Error creando carpeta de exportación: {}", e))?;
        }
    }
    fs::write(&destino, csv.as_bytes())
        .map_err(|e| format!("Error escribiendo CSV: {}", e))?;

    let ruta_final = destino.to_string_lossy().to_string();
    let _ = db.registrar_informe_emitido(&tipo, ejercicio, proyecto_id, "csv", Some(&ruta_final));

    Ok(ExportacionInformeResultado {
        tipo,
        ruta_archivo: ruta_final,
        filas_exportadas: filas,
    })
}

#[tauri::command]
fn list_informes_emitidos(state: State<'_, DbState>) -> Result<Vec<InformeEmitido>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_informes_emitidos().map_err(|e| e.to_string())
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
fn importar_movimientos_bancarios(
    state: State<'_, DbState>,
    contenido: String,
) -> Result<ImportacionMovimientosResumen, String> {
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
fn list_participantes(
    state: State<'_, DbState>,
    proyecto_id: i64,
) -> Result<Vec<ParticipanteProyecto>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_participantes_proyecto(proyecto_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn insert_participante(
    state: State<'_, DbState>,
    part: ParticipanteProyecto,
) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.insert_participante_proyecto(&part)
        .map_err(|e| e.to_string())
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
fn devolver_activo(
    state: State<'_, DbState>,
    prestamo_id: i64,
    fecha_devolucion: Option<String>,
) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    let fecha = fecha_devolucion.unwrap_or_else(|| "2026-12-18".to_string());
    db.devolver_activo(prestamo_id, &fecha)
        .map_err(|e| e.to_string())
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
fn list_etiquetas_instancia(state: State<'_, DbState>) -> Result<Vec<EtiquetaInstancia>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_etiquetas_instancia().map_err(|e| e.to_string())
}

#[tauri::command]
fn actualizar_instancia_estado_y_etiquetas(
    state: State<'_, DbState>,
    instancia_id: i64,
    estado: String,
    expediente_ref: Option<String>,
    etiquetas: Vec<String>,
) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.actualizar_instancia_estado_y_etiquetas(
        instancia_id,
        &estado,
        expediente_ref.as_deref(),
        &etiquetas,
    )
}

#[tauri::command]
fn list_instancia_eventos(
    state: State<'_, DbState>,
    instancia_id: i64,
) -> Result<Vec<InstanciaEvento>, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.list_instancia_eventos(instancia_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn insert_instancia_evento(
    state: State<'_, DbState>,
    instancia_id: i64,
    fecha: String,
    tipo: String,
    resumen: String,
    pdf_base64: Option<String>,
    pdf_nombre: Option<String>,
) -> Result<InstanciaEvento, String> {
    let pdf_bytes_opt = decodificar_pdf_base64(pdf_base64)?;
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.insert_instancia_evento(
        instancia_id,
        &fecha,
        &tipo,
        &resumen,
        pdf_bytes_opt.as_deref(),
        pdf_nombre.as_deref(),
    )
}

#[tauri::command]
fn delete_instancia_evento(state: State<'_, DbState>, evento_id: i64) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.delete_instancia_evento(evento_id)
        .map_err(|e| e.to_string())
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
fn insert_comunicado(
    state: State<'_, DbState>,
    comunicado: Comunicado,
) -> Result<Comunicado, String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.insert_comunicado(&comunicado).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_comunicado(state: State<'_, DbState>, comunicado_id: i64) -> Result<(), String> {
    let db = state.0.lock().map_err(|_| "Error bloqueando DB".to_string())?;
    db.delete_comunicado(comunicado_id)
        .map_err(|e| e.to_string())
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
    tauri::Builder::default()
        .setup(|app| {
            let base_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
            let db = Database::new_in_dir(base_dir)
                .expect("No se pudo inicializar asociacion.db");
            app.manage(DbState(Mutex::new(db)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_configuracion,
            save_configuracion,
            list_socios,
            insert_socio,
            list_familiares,
            insert_familiar,
            list_cuotas_pendientes,
            pagar_cuota,
            emitir_recibo_cuota,
            exportar_informe_csv,
            list_informes_emitidos,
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
            list_etiquetas_instancia,
            actualizar_instancia_estado_y_etiquetas,
            list_instancia_eventos,
            insert_instancia_evento,
            delete_instancia_evento,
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