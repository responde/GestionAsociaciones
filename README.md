<<<<<<< HEAD
# Gestión de Asociación

Aplicación de escritorio construida con **Rust**, **Tauri**, **SQLite** y una interfaz web ligera en **HTML/JS** para la gestión integral de una asociación.

## Características principales

* **Socios y cuotas:** alta y consulta de socios, cuotas mensuales o anuales, control de cuotas pendientes y registro de cobros.
* **Actas y comunicados:** archivo de actas de asamblea, junta o comisión con adjunto PDF, vista previa y redacción de comunicados vinculados.
* **Instancias a organismos:** registro de escritos presentados ante administraciones y entidades, con control de plazos de transparencia y avisos de vencimiento.
* **Contabilidad y proyectos:** registro de partidas de ingreso y gasto vinculadas a proyectos, seguimiento de ejecución presupuestaria, cierre/resumen anual y balance.
* **Inventario y préstamos:** alta y consulta de bienes, materiales y equipos de la asociación.
* **Personalización:** configuración del nombre, subtítulo, icono y carpetas por defecto para documentos PDF.
* **Copias de seguridad y mantenimiento (`Tools`):** copias de seguridad `.db`, restauración, compactación/desfragmentación (`VACUUM`) y exportación de paquetes `.zip` con base de datos, manifiesto, PDFs y comunicados.

## Estructura del proyecto

* `src-tauri/src/models.rs`: estructuras y modelos de datos de la aplicación.
* `src-tauri/src/database.rs`: acceso a SQLite (`asociacion.db`), creación/migración de tablas, consultas contables/anuales y gestión de archivos y backups.
* `src-tauri/src/lib.rs`: comandos de Tauri y generación de copias de seguridad en formato ZIP.
* `src-tauri/ui/index.html`: interfaz de usuario.
* `src-tauri/tauri.conf.json`: configuración de la ventana, rutas de frontend y empaquetado del instalador.

## Desarrollo y compilación del instalador

1. Asegúrate de tener instalados **Rust**, **Cargo** y las dependencias de **Tauri**.
2. Para ejecutar en modo desarrollo desde `src-tauri`:
   ```bash
   cargo tauri dev
=======
# GestionAsociaciones
software para Gestion de asociaciones. Ampas en rust
>>>>>>> 745c6bdfaa40253d174b04aac7b4176d483e45b70ad62bdb5d219a6802ee5c99
