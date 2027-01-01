//! Resolución del directorio de datos y validación de rutas de documentos.
//!
//! La aplicación guarda la base de datos y los documentos (actas, recibos,
//! informes, copias de seguridad...) en un único directorio base. Antes se usaba
//! el directorio de trabajo del proceso, que cambia según cómo se arranque la
//! app (al hacer doble clic en el `.exe` el directorio de trabajo es el del
//! `.exe`, pero no al lanzarla desde otro sitio), por lo que la base de datos
//! podía crearse en un sitio inesperado.

use std::fs;
use std::path::{Component, Path, PathBuf};

/// Nombre del fichero de la base de datos.
pub const ARCHIVO_BD: &str = "asociacion.db";

/// Variable de entorno para forzar el directorio de datos (úso técnico/soporte).
pub const ENV_DIR_DATOS: &str = "GESTION_ASOCIACIONES_DATOS";

/// Resultado de resolver el directorio de datos.
pub struct DirectorioDatos {
    /// Directorio donde se crearán la base de datos y los documentos.
    pub ruta: PathBuf,
    /// `true` cuando los datos quedan junto al ejecutable (modo portable).
    pub portable: bool,
    /// Aviso para el usuario si algo no se ha podido hacer (por ejemplo, no se
    /// pudo copiar la base de datos existente al directorio de datos).
    pub aviso: Option<String>,
}

/// Elige dónde deben guardarse los datos:
///
/// 1. Si se define `GESTION_ASOCIACIONES_DATOS`, se usa esa ruta.
/// 2. Si no hay base de datos junto al ejecutable pero sí en el directorio de
///    trabajo (datos creados por versiones anteriores), se siguen usando ahí.
/// 3. Si el directorio del ejecutable es escribible, se usa ese (modo portable:
///    `asociacion.db` junto al `.exe`).
/// 4. Si no es escribible (p. ej. `C:\Program Files`), se usa `alternativa`
///    (datos de la aplicación) y se copia ahí la base de datos que hubiera
///    junto al ejecutable, para no perder los datos ya introducidos.
pub fn resolver_directorio_datos(
    ejecutable: Option<PathBuf>,
    alternativa: &Path,
) -> DirectorioDatos {
    let dir_trabajo = std::env::current_dir().unwrap_or_default();
    resolver_con_directorio_de_trabajo(ejecutable, alternativa, &dir_trabajo)
}

fn resolver_con_directorio_de_trabajo(
    ejecutable: Option<PathBuf>,
    alternativa: &Path,
    dir_trabajo: &Path,
) -> DirectorioDatos {
    if let Some(forzado) = directorio_forzado_por_entorno(alternativa) {
        return forzado;
    }

    let dir_exe = ejecutable
        .as_deref()
        .and_then(|exe| exe.parent())
        .map(|padre| padre.to_path_buf());

    if let Some(dir_exe) = dir_exe {
        // Compatibilidad con versiones anteriores de la app: si no hay base de
        // datos junto al ejecutable pero sí en el directorio de trabajo (antes se
        // usaba "."), se mantienen esos datos para no perder lo ya introducido.
        let legado = directorio_de_datos_legado(&dir_exe, dir_trabajo);
        if let Some(legado) = legado {
            return DirectorioDatos {
                ruta: legado.clone(),
                portable: true,
                aviso: Some(format!(
                    "La aplicación ha encontrado sus datos en {}. Seguirá guardándolos ahí.",
                    legado.display()
                )),
            };
        }

        if directorio_es_escribible(&dir_exe) {
            return DirectorioDatos {
                ruta: dir_exe,
                portable: true,
                aviso: None,
            };
        }

        // El ejecutable está en una carpeta protegida: nos vamos a los datos de
        // la aplicación y arrastramos los datos que hubiera junto al .exe.
        let destino = alternativa;
        if !directorio_es_escribible(destino) {
            return DirectorioDatos {
                ruta: dir_exe,
                portable: true,
                aviso: Some(format!(
                    "No se pudo crear el directorio de datos {}. Se intentará usar la carpeta del programa.",
                    destino.display()
                )),
            };
        }

        let aviso = copiar_datos_existentes(&dir_exe, destino).err();
        return DirectorioDatos {
            ruta: destino.to_path_buf(),
            portable: false,
            aviso,
        };
    }

    DirectorioDatos {
        ruta: alternativa.to_path_buf(),
        portable: false,
        aviso: None,
    }
}

/// Busca una base de datos creada por versiones antiguas de la aplicación en el
/// directorio de trabajo del proceso (antes se creaba `./asociacion.db`).
fn directorio_de_datos_legado(dir_exe: &Path, dir_trabajo: &Path) -> Option<PathBuf> {
    if dir_exe.join(ARCHIVO_BD).exists() {
        return None;
    }
    if !dir_trabajo.join(ARCHIVO_BD).exists() {
        return None;
    }
    let mismo_directorio = match (dir_trabajo.canonicalize(), dir_exe.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if mismo_directorio {
        return None;
    }
    Some(dir_trabajo.to_path_buf())
}

fn directorio_forzado_por_entorno(alternativa: &Path) -> Option<DirectorioDatos> {
    let valor = std::env::var(ENV_DIR_DATOS).ok()?;
    let valor = valor.trim();
    if valor.is_empty() {
        return None;
    }
    let ruta = PathBuf::from(valor);
    if let Err(e) = fs::create_dir_all(&ruta) {
        return Some(DirectorioDatos {
            ruta: alternativa.to_path_buf(),
            portable: false,
            aviso: Some(format!(
                "La ruta de {} no se pudo crear ({}). Se usará {}.",
                ENV_DIR_DATOS,
                e,
                alternativa.display()
            )),
        });
    }
    Some(DirectorioDatos {
        ruta,
        portable: false,
        aviso: None,
    })
}

/// Comprueba si se puede escribir en un directorio probando a crear un fichero.
fn directorio_es_escribible(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let prueba = dir.join(format!(".escritura_{}.tmp", std::process::id()));
    match fs::write(&prueba, b"") {
        Ok(_) => {
            let _ = fs::remove_file(&prueba);
            true
        }
        Err(_) => false,
    }
}

/// Copia la base de datos (y sus ficheros auxiliares) de `origen` a `destino`
/// cuando en `destino` todavía no hay base de datos.
fn copiar_datos_existentes(origen: &Path, destino: &Path) -> Result<(), String> {
    if destino.join(ARCHIVO_BD).exists() {
        return Ok(());
    }
    let origen_bd = origen.join(ARCHIVO_BD);
    if !origen_bd.exists() {
        return Ok(());
    }

    for sufijo in ["", "-wal", "-shm"] {
        let origen_fichero = PathBuf::from(format!("{}{}", origen_bd.display(), sufijo));
        if origen_fichero.exists() {
            let destino_fichero =
                PathBuf::from(format!("{}{}", destino.join(ARCHIVO_BD).display(), sufijo));
            fs::copy(&origen_fichero, &destino_fichero).map_err(|e| {
                format!(
                    "No se pudo copiar la base de datos de {} a {} ({}).",
                    origen_fichero.display(),
                    destino_fichero.display(),
                    e
                )
            })?;
        }
    }
    Ok(())
}

/// Normaliza una ruta de configuración de carpeta de documentos.
///
/// Se acepta una ruta relativa (respecto al directorio base) o absoluta, pero
/// nunca componentes `..`, para que la configuración no pueda sacar los
/// documentos del área de trabajo de la aplicación.
pub fn normalizar_dir_config(ruta: &str, valor_por_defecto: &str) -> Result<String, String> {
    let limpia = ruta.trim();
    if limpia.is_empty() {
        return Ok(valor_por_defecto.to_string());
    }
    if limpia.contains('\0') {
        return Err("La ruta de la carpeta no es válida".to_string());
    }
    let camino = Path::new(limpia);
    if camino
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("La ruta de la carpeta no puede contener '..'".to_string());
    }
    // Rutas relativas con un solo tramo ('actas_asamblea') o varios
    // ('documentos/actas'); se conservan tal cual.
    Ok(limpia.to_string())
}

/// Devuelve la ruta absoluta de `ruta` (relativa o absoluta) siempre que apunte
/// dentro de `base` o de alguna de las carpetas adicionales permitidas.
///
/// La ruta debe existir: se normaliza para resolver `..` y enlaces simbólicos y
/// así impedir lecturas o aperturas fuera del área de la aplicación.
pub fn ruta_dentro_del_area_de_datos(
    base: &Path,
    carpetas_adicionales: &[PathBuf],
    ruta: &str,
) -> Result<PathBuf, String> {
    let limpia = ruta.trim();
    if limpia.is_empty() {
        return Err("No se ha indicado ninguna ruta".to_string());
    }
    if limpia.contains('\0') {
        return Err("La ruta no es válida".to_string());
    }

    let solicitada = Path::new(limpia);
    let candidata = if solicitada.is_absolute() {
        solicitada.to_path_buf()
    } else {
        base.join(solicitada)
    };

    let resuelta = candidata
        .canonicalize()
        .map_err(|_| format!("El archivo no existe: {}", candidata.display()))?;

    let raiz_base = base.canonicalize().map_err(|e| {
        format!(
            "No se pudo resolver el directorio de datos ({}): {}",
            base.display(),
            e
        )
    })?;

    let dentro_de_base = resuelta.starts_with(&raiz_base);
    let dentro_de_extra = carpetas_adicionales
        .iter()
        .filter_map(|c| c.canonicalize().ok())
        .any(|c| resuelta.starts_with(&c));

    if dentro_de_base || dentro_de_extra {
        Ok(resuelta)
    } else {
        Err(format!(
            "La ruta está fuera de las carpetas de datos de la aplicación: {}",
            candidata.display()
        ))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    fn dir_temporal(etiqueta: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "gestion_asociaciones_{}_{}_{}",
            etiqueta,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("crear directorio temporal");
        dir
    }

    #[test]
    fn ruta_relativa_se_resuelve_dentro_de_la_base() {
        let base = dir_temporal("base");
        fs::create_dir_all(base.join("informes")).unwrap();
        let fichero = base.join("informes").join("informe.html");
        fs::write(&fichero, "<html></html>").unwrap();

        let resuelta = ruta_dentro_del_area_de_datos(&base, &[], "informes/informe.html").unwrap();
        assert!(resuelta.ends_with("informe.html"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn no_se_permite_salir_del_area_de_datos() {
        let base = dir_temporal("base2");
        let fuera = dir_temporal("fuera");
        let secreto = fuera.join("secreto.txt");
        fs::write(&secreto, "confidencial").unwrap();

        // Ruta absoluta fuera del área.
        assert!(ruta_dentro_del_area_de_datos(&base, &[], &secreto.to_string_lossy()).is_err());
        // Intento de salida con '..'.
        let fuera_rel = fuera.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            ruta_dentro_del_area_de_datos(&base, &[], &format!("../{fuera_rel}/secreto.txt"))
                .is_err(),
            "no debe permitirse salir del área de datos con '..'"
        );

        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(&fuera);
    }

    #[test]
    fn las_carpetas_adicionales_tambien_valen() {
        let base = dir_temporal("base3");
        let extra = dir_temporal("extra");
        let fichero = extra.join("acta.pdf");
        fs::write(&fichero, "pdf").unwrap();

        let resuelta = ruta_dentro_del_area_de_datos(
            &base,
            std::slice::from_ref(&extra),
            &fichero.to_string_lossy(),
        )
        .unwrap();
        assert!(resuelta.ends_with("acta.pdf"));

        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(&extra);
    }

    #[test]
    fn las_carpetas_de_configuracion_no_pueden_contener_punto_punto() {
        assert_eq!(normalizar_dir_config("", "defecto").unwrap(), "defecto");
        assert_eq!(
            normalizar_dir_config("  documentos/actas ", "defecto").unwrap(),
            "documentos/actas"
        );
        assert!(normalizar_dir_config("../secretos", "defecto").is_err());
    }

    #[test]
    fn resuelve_el_directorio_de_datos_junto_al_ejecutable() {
        let exe_dir = dir_temporal("exe");
        let alternativa = dir_temporal("alternativa");
        let exe = exe_dir.join("asociacion.exe");
        fs::write(&exe, "bin").unwrap();

        let res = resolver_directorio_datos(Some(exe.clone()), &alternativa);
        assert_eq!(res.ruta, exe_dir);
        assert!(res.portable);
        assert!(res.aviso.is_none());

        let _ = fs::remove_dir_all(&exe_dir);
        let _ = fs::remove_dir_all(&alternativa);
    }

    #[cfg(unix)]
    #[test]
    fn mantiene_los_datos_del_directorio_de_trabajo_de_versiones_antiguas() {
        let exe = dir_temporal("antigua_exe");
        let trabajo = dir_temporal("antigua_trabajo");
        fs::write(trabajo.join(ARCHIVO_BD), "datos").unwrap();

        let resuelto = resolver_con_directorio_de_trabajo(
            Some(exe.join("app.exe")),
            &dir_temporal("antigua_alternativa"),
            &trabajo,
        );
        assert_eq!(resuelto.ruta, trabajo);
        assert!(resuelto.portable);
        assert!(resuelto.aviso.is_some());

        // Si ya hay base de datos junto al ejecutable, ese manda.
        fs::write(exe.join(ARCHIVO_BD), "datos").unwrap();
        let resuelto = resolver_con_directorio_de_trabajo(
            Some(exe.join("app.exe")),
            &dir_temporal("antigua_alternativa2"),
            &trabajo,
        );
        assert_eq!(resuelto.ruta, exe);

        let _ = fs::remove_dir_all(exe);
        let _ = fs::remove_dir_all(trabajo);
    }

    #[test]
    fn copia_los_datos_cuando_el_ejecutable_no_es_escribible() {
        let exe_dir = dir_temporal("exe4");
        let alternativa = dir_temporal("alternativa4");
        let exe = exe_dir.join("asociacion.exe");
        fs::write(&exe, "bin").unwrap();
        fs::write(exe_dir.join(ARCHIVO_BD), "datos").unwrap();

        // Marcamos la carpeta del ejecutable como no escribible.
        fs::set_permissions(&exe_dir, fs::Permissions::from_mode(0o555)).unwrap();

        let res = resolver_directorio_datos(Some(exe.clone()), &alternativa);
        if res.portable {
            // El sistema de ficheros no permite quitar permisos (p. ej. root):
            // nada que comprobar.
            let _ = fs::set_permissions(&exe_dir, fs::Permissions::from_mode(0o755));
            let _ = fs::remove_dir_all(&exe_dir);
            let _ = fs::remove_dir_all(&alternativa);
            return;
        }
        assert_eq!(res.ruta, alternativa);
        assert!(alternativa.join(ARCHIVO_BD).exists());

        let _ = fs::set_permissions(&exe_dir, fs::Permissions::from_mode(0o755));
        let _ = fs::remove_dir_all(&exe_dir);
        let _ = fs::remove_dir_all(&alternativa);
    }
}
