use crate::database::Database;
use crate::models::*;
use console::{style, Term};
use std::io::{self, Write};

fn read_line(prompt: &str) -> String {
    print!("{}", prompt);
    io::stdout().flush().ok();
    let mut input = String::new();
    io::stdin().read_line(&mut input).ok();
    input.trim().to_string()
}

fn pause() {
    println!("\nPulsa Enter para continuar...");
    let mut buf = String::new();
    io::stdin().read_line(&mut buf).ok();
}

pub fn show_menu(db: &Database) {
    let term = Term::stdout();

    loop {
        term.clear_screen().ok();
        println!("\n{}", style("=== GESTIÓN DE ASOCIACIÓN ===").bold().blue());
        println!("\n1. Gestionar Socios");
        println!("2. Gestionar Cuotas");
        println!("3. Contabilidad");
        println!("4. Gestionar Proyectos");
        println!("5. Gestión de Activos y Préstamos");
        println!("6. Salir");

        match read_line("\nElige una opción: ").as_str() {
            "1" => show_socios_menu(db),
            "2" => show_cuotas_menu(db),
            "3" => show_contabilidad_menu(db),
            "4" => show_proyectos_menu(db),
            "5" => show_activos_menu(db),
            "6" => {
                println!("\n¡Hasta luego!");
                break;
            }
            _ => {
                println!("\nOpción no válida.");
                pause();
            }
        }
    }
}

// ============== SOCIOS ==============

fn show_socios_menu(db: &Database) {
    let term = Term::stdout();

    loop {
        term.clear_screen().ok();
        println!("\n{}", style("=== GESTIÓN DE SOCIOS ===").bold().blue());
        println!("\n1. Listar Socios");
        println!("2. Añadir Socio");
        println!("3. Añadir Familiar");
        println!("4. Ver Familiares de un Socio");
        println!("5. Volver");

        match read_line("\nElige una opción: ").as_str() {
            "1" => list_socios(db),
            "2" => add_socio(db),
            "3" => add_familiar(db),
            "4" => list_familiares(db),
            "5" => break,
            _ => {
                println!("\nOpción no válida.");
                pause();
            }
        }
    }
}

fn list_socios(db: &Database) {
    Term::stdout().clear_screen().ok();
    println!("\n{}", style("=== LISTA DE SOCIOS ===").bold().blue());

    match db.list_socios() {
        Ok(socios) if socios.is_empty() => println!("\nNo hay socios registrados."),
        Ok(socios) => {
            println!(
                "\n{:<5} {:<25} {:<15} {:<12} {:<10}",
                style("ID").bold(),
                style("Nombre").bold(),
                style("DNI").bold(),
                style("Estado").bold(),
                style("Cuota").bold()
            );
            println!("{}", "-".repeat(70));
            for s in &socios {
                println!(
                    "{:<5} {:<25} {:<15} {:<12} {:<10.2}",
                    s.id,
                    format!("{} {}", s.nombre, s.apellidos),
                    s.dni,
                    format!("{:?}", s.estado),
                    s.cuota_mensual
                );
            }
        }
        Err(e) => println!("Error: {}", e),
    }

    pause();
}

fn add_socio(db: &Database) {
    println!("\n{}", style("=== AÑADIR SOCIO ===").bold().blue());

    let nombre = read_line("Nombre: ");
    let apellidos = read_line("Apellidos: ");
    let dni = read_line("DNI: ");
    let email = read_line("Email: ");
    let telefono = read_line("Teléfono: ");
    let direccion = read_line("Dirección: ");
    let cuota_mensual: f64 = read_line("Cuota mensual: ").parse().unwrap_or(0.0);
    let es_familia = read_line("¿Es familia? (s/n): ").to_lowercase() == "s";
    let fecha_alta = chrono::Utc::now().format("%Y-%m-%d").to_string();

    let socio = Socio {
        id: 0,
        nombre,
        apellidos,
        dni,
        email,
        telefono,
        direccion,
        fecha_alta,
        fecha_baja: None,
        cuota_mensual,
        es_familia,
        estado: SocioEstado::Activo,
    };

    if db.insert_socio(&socio).is_ok() {
        println!("\n{}", style("Socio añadido correctamente.").green());
    } else {
        println!("\n{}", style("Error al añadir socio.").red());
    }

    pause();
}

fn add_familiar(db: &Database) {
    println!("\n{}", style("=== AÑADIR FAMILIAR ===").bold().blue());

    let socio_id: i64 = read_line("ID del socio: ").parse().unwrap_or(0);
    if !matches!(db.get_socio_by_id(socio_id), Ok(Some(_))) {
        println!("\n{}", style("Socio no encontrado.").red());
        pause();
        return;
    }

    let nombre = read_line("Nombre: ");
    let apellido1 = read_line("Primer apellido: ");
    let apellido2 = read_line("Segundo apellido (opcional): ");
    let relacion = read_line("Relación: ");
    let dni_in = read_line("DNI (opcional): ");
    let dni = if dni_in.is_empty() { None } else { Some(dni_in) };

    let familiar = Familiar {
        id: 0,
        socio_id,
        nombre,
        apellido1,
        apellido2,
        relacion,
        dni,
        fecha_nacimiento: None,
        activo: true,
    };

    if db.insert_familiar(&familiar).is_ok() {
        println!("\n{}", style("Familiar añadido correctamente.").green());
    } else {
        println!("\n{}", style("Error al añadir familiar.").red());
    }

    pause();
}

fn list_familiares(db: &Database) {
    println!("\n{}", style("=== FAMILIARES DE UN SOCIO ===").bold().blue());
    let socio_id: i64 = read_line("ID del socio: ").parse().unwrap_or(0);

    match db.list_familiares(socio_id) {
        Ok(familiares) if familiares.is_empty() => {
            println!("\nNo hay familiares registrados para este socio.");
        }
        Ok(familiares) => {
            println!(
                "\n{:<5} {:<20} {:<15} {:<10}",
                style("ID").bold(),
                style("Nombre").bold(),
                style("Relación").bold(),
                style("DNI").bold()
            );
            println!("{}", "-".repeat(60));
            for f in &familiares {
                println!(
                    "{:<5} {:<20} {:<15} {:<10}",
                    f.id,
                    format!("{} {}", f.nombre, f.apellido1),
                    f.relacion,
                    f.dni.as_deref().unwrap_or("-")
                );
            }
        }
        Err(e) => println!("Error: {}", e),
    }

    pause();
}

// ============== CUOTAS ==============

fn show_cuotas_menu(db: &Database) {
    let term = Term::stdout();

    loop {
        term.clear_screen().ok();
        println!("\n{}", style("=== GESTIÓN DE CUOTAS ===").bold().blue());
        println!("\n1. Listar Cuotas Pendientes");
        println!("2. Pagar Cuota");
        println!("3. Registrar Movimiento Bancario");
        println!("4. Volver");

        match read_line("\nElige una opción: ").as_str() {
            "1" => list_cuotas_pendientes(db),
            "2" => pagar_cuota(db),
            "3" => registrar_movimiento_bancario(db),
            "4" => break,
            _ => {
                println!("\nOpción no válida.");
                pause();
            }
        }
    }
}

fn list_cuotas_pendientes(db: &Database) {
    Term::stdout().clear_screen().ok();
    println!("\n{}", style("=== CUOTAS PENDIENTES ===").bold().blue());

    match db.list_cuotas_pendientes() {
        Ok(cuotas) if cuotas.is_empty() => println!("\nNo hay cuotas pendientes."),
        Ok(cuotas) => {
            let mut total_pendiente = 0.0;
            println!(
                "\n{:<5} {:<25} {:<8} {:<6} {:<10} {:<12}",
                style("ID").bold(),
                style("Socio").bold(),
                style("Mes").bold(),
                style("Año").bold(),
                style("Importe").bold(),
                style("Estado").bold()
            );
            println!("{}", "-".repeat(70));
            for c in &cuotas {
                println!(
                    "{:<5} {:<25} {:<8} {:<6} {:<10.2} {:<12}",
                    c.id,
                    format!("{} {}", c.socio_id, c.socio_nombre),
                    c.mes,
                    c.año,
                    c.importe,
                    format!("{:?}", c.estado)
                );
                total_pendiente += c.importe;
            }
            println!("\n{}", "-".repeat(70));
            println!(
                "{}: {:.2} €",
                style("Total Pendiente").bold().yellow(),
                total_pendiente
            );
        }
        Err(e) => println!("Error: {}", e),
    }

    pause();
}

fn pagar_cuota(db: &Database) {
    println!("\n{}", style("=== PAGAR CUOTA ===").bold().blue());
    let cuota_id: i64 = read_line("ID de la cuota: ").parse().unwrap_or(0);
    let fecha_pago = chrono::Utc::now().format("%Y-%m-%d").to_string();

    if db.pagar_cuota(cuota_id, &fecha_pago).is_ok() {
        println!("\n{}", style("Cuota pagada correctamente.").green());
    } else {
        println!("\n{}", style("Error al pagar la cuota.").red());
    }

    pause();
}

fn registrar_movimiento_bancario(db: &Database) {
    println!("\n{}", style("=== REGISTRAR MOVIMIENTO ===").bold().blue());
    let concepto = read_line("Concepto: ");
    let importe: f64 = read_line("Importe: ").parse().unwrap_or(0.0);
    let tipo = if read_line("Tipo (1=Entrada, 2=Salida): ") == "2" {
        TipoMovimiento::Salida
    } else {
        TipoMovimiento::Entrada
    };
    let cuenta_in = read_line("Cuenta (opcional): ");
    let cuenta = if cuenta_in.is_empty() {
        None
    } else {
        Some(cuenta_in)
    };
    let fecha = chrono::Utc::now().format("%Y-%m-%d").to_string();

    let mov = MovimientoBancario {
        id: 0,
        fecha,
        concepto,
        importe,
        tipo,
        cuenta_origen: cuenta.clone(),
        cuenta_destino: cuenta,
    };

    if db.insert_movimiento_bancario(&mov).is_ok() {
        println!("\n{}", style("Movimiento registrado correctamente.").green());
    } else {
        println!("\n{}", style("Error al registrar el movimiento.").red());
    }

    pause();
}

// ============== CONTABILIDAD ==============

fn show_contabilidad_menu(db: &Database) {
    let term = Term::stdout();

    loop {
        term.clear_screen().ok();
        println!("\n{}", style("=== CONTABILIDAD ===").bold().blue());
        println!("\n1. Ver Balance General");
        println!("2. Listar Partidas");
        println!("3. Añadir Partida");
        println!("4. Volver");

        match read_line("\nElige una opción: ").as_str() {
            "1" => show_balance(db),
            "2" => list_partidas(db),
            "3" => add_partida(db),
            "4" => break,
            _ => {
                println!("\nOpción no válida.");
                pause();
            }
        }
    }
}

fn show_balance(db: &Database) {
    Term::stdout().clear_screen().ok();
    println!("\n{}", style("=== BALANCE GENERAL ===").bold().blue());

    match db.get_balance() {
        Ok(balance) => {
            println!("\nFecha: {}", balance.fecha);
            println!("\nACTIVO:");
            println!("  Saldo en cuenta: {:.2} €", balance.activo_total);
            println!("\nPATRIMONIO:");
            println!("  Patrimonio neto: {:.2} €", balance.patrimonio_neto);
            println!("\n{}", "-".repeat(40));
            println!(
                "{}: {:.2} €",
                style("Total Activo + Patrimonio").bold().green(),
                balance.activo_total + balance.patrimonio_neto
            );
        }
        Err(e) => println!("Error: {}", e),
    }

    pause();
}

fn list_partidas(db: &Database) {
    Term::stdout().clear_screen().ok();
    println!("\n{}", style("=== LISTA DE PARTIDAS ===").bold().blue());

    match db.list_partidas() {
        Ok(partidas) if partidas.is_empty() => println!("\nNo hay partidas registradas."),
        Ok(partidas) => {
            let mut total_ingresos = 0.0;
            let mut total_gastos = 0.0;

            println!(
                "\n{:<12} {:<30} {:<15} {:<10}",
                style("Fecha").bold(),
                style("Descripción").bold(),
                style("Importe").bold(),
                style("Tipo").bold()
            );
            println!("{}", "-".repeat(70));

            for p in &partidas {
                let signo = if p.tipo == TipoPartida::Ingreso {
                    total_ingresos += p.importe;
                    "+"
                } else {
                    total_gastos += p.importe;
                    "-"
                };
                println!(
                    "{:<12} {:<30} {:<15} {:<10}",
                    p.fecha,
                    &p.descripcion[..p.descripcion.len().min(30)],
                    format!("{}{:.2} €", signo, p.importe),
                    format!("{:?}", p.tipo)
                );
            }

            println!("\n{}", "-".repeat(70));
            println!("{}: {:.2} €", style("Total Ingresos").bold(), total_ingresos);
            println!("{}: {:.2} €", style("Total Gastos").bold(), total_gastos);
            println!(
                "{}: {:.2} €",
                style("Resultado").bold(),
                total_ingresos - total_gastos
            );
        }
        Err(e) => println!("Error: {}", e),
    }

    pause();
}

fn add_partida(db: &Database) {
    println!("\n{}", style("=== AÑADIR PARTIDA ===").bold().blue());
    let descripcion = read_line("Descripción: ");
    let importe: f64 = read_line("Importe: ").parse().unwrap_or(0.0);
    let tipo = if read_line("Tipo (1=Ingreso, 2=Gasto): ") == "2" {
        TipoPartida::Gasto
    } else {
        TipoPartida::Ingreso
    };
    let fecha = chrono::Utc::now().format("%Y-%m-%d").to_string();

    let partida = Partida {
        id: 0,
        fecha,
        descripcion,
        importe,
        tipo,
        referencia: None,
    };

    if db.insert_partida(&partida).is_ok() {
        println!("\n{}", style("Partida añadida correctamente.").green());
    } else {
        println!("\n{}", style("Error al añadir partida.").red());
    }

    pause();
}

// ============== PROYECTOS ==============

fn show_proyectos_menu(db: &Database) {
    let term = Term::stdout();

    loop {
        term.clear_screen().ok();
        println!("\n{}", style("=== GESTIÓN DE PROYECTOS ===").bold().blue());
        println!("\n1. Listar Proyectos");
        println!("2. Añadir Proyecto");
        println!("3. Ver Participantes de Proyecto");
        println!("4. Añadir Participante");
        println!("5. Volver");

        match read_line("\nElige una opción: ").as_str() {
            "1" => list_proyectos(db),
            "2" => add_proyecto(db),
            "3" => list_participantes_proyecto(db),
            "4" => add_participante_proyecto(db),
            "5" => break,
            _ => {
                println!("\nOpción no válida.");
                pause();
            }
        }
    }
}

fn list_proyectos(db: &Database) {
    Term::stdout().clear_screen().ok();
    println!("\n{}", style("=== LISTA DE PROYECTOS ===").bold().blue());

    match db.list_proyectos() {
        Ok(proyectos) if proyectos.is_empty() => println!("\nNo hay proyectos registrados."),
        Ok(proyectos) => {
            println!(
                "\n{:<5} {:<20} {:<12} {:<15} {:<10}",
                style("ID").bold(),
                style("Nombre").bold(),
                style("Inicio").bold(),
                style("Estado").bold(),
                style("Presupuesto").bold()
            );
            println!("{}", "-".repeat(70));
            for p in &proyectos {
                println!(
                    "{:<5} {:<20} {:<12} {:<15} {:<10.2}",
                    p.id,
                    &p.nombre[..p.nombre.len().min(20)],
                    p.fecha_inicio,
                    format!("{:?}", p.estado),
                    p.presupuesto
                );
            }
        }
        Err(e) => println!("Error: {}", e),
    }

    pause();
}

fn add_proyecto(db: &Database) {
    println!("\n{}", style("=== AÑADIR PROYECTO ===").bold().blue());
    let nombre = read_line("Nombre: ");
    let descripcion = read_line("Descripción: ");
    let fecha_inicio = read_line("Fecha inicio (YYYY-MM-DD): ");
    let presupuesto: f64 = read_line("Presupuesto: ").parse().unwrap_or(0.0);

    let proyecto = Proyecto {
        id: 0,
        nombre,
        descripcion,
        fecha_inicio,
        fecha_fin: None,
        estado: EstadoProyecto::Planeacion,
        presupuesto,
    };

    if db.insert_proyecto(&proyecto).is_ok() {
        println!("\n{}", style("Proyecto añadido correctamente.").green());
    } else {
        println!("\n{}", style("Error al añadir proyecto.").red());
    }

    pause();
}

fn list_participantes_proyecto(db: &Database) {
    println!("\n{}", style("=== PARTICIPANTES DE PROYECTO ===").bold().blue());
    let proyecto_id: i64 = read_line("ID del proyecto: ").parse().unwrap_or(0);

    match db.list_participantes_proyecto(proyecto_id) {
        Ok(participantes) if participantes.is_empty() => {
            println!("\nNo hay participantes registrados para este proyecto.");
        }
        Ok(participantes) => {
            let mut total_aportacion = 0.0;
            println!(
                "\n{:<5} {:<25} {:<10} {:<15} {:<10}",
                style("ID").bold(),
                style("Nombre").bold(),
                style("Socio").bold(),
                style("Rol").bold(),
                style("Aportación").bold()
            );
            println!("{}", "-".repeat(70));
            for p in &participantes {
                total_aportacion += p.aportacion;
                println!(
                    "{:<5} {:<25} {:<10} {:<15} {:<10.2}",
                    p.id,
                    &p.nombre[..p.nombre.len().min(25)],
                    if p.es_socio { "Sí" } else { "No" },
                    &p.rol,
                    p.aportacion
                );
            }
            println!("\n{}", "-".repeat(70));
            println!(
                "{}: {:.2} €",
                style("Total Aportación").bold().yellow(),
                total_aportacion
            );
        }
        Err(e) => println!("Error: {}", e),
    }

    pause();
}

fn add_participante_proyecto(db: &Database) {
    println!("\n{}", style("=== AÑADIR PARTICIPANTE ===").bold().blue());
    let proyecto_id: i64 = read_line("ID del proyecto: ").parse().unwrap_or(0);
    let nombre = read_line("Nombre: ");
    let es_socio = read_line("¿Es socio? (s/n): ").to_lowercase() == "s";
    let rol = read_line("Rol: ");
    let aportacion: f64 = read_line("Aportación: ").parse().unwrap_or(0.0);
    let persona_id: i64 = if es_socio {
        read_line("ID del socio: ").parse().unwrap_or(0)
    } else {
        0
    };

    let participante = ParticipanteProyecto {
        id: 0,
        proyecto_id,
        persona_id,
        nombre,
        es_socio,
        rol,
        aportacion,
    };

    if db.insert_participante_proyecto(&participante).is_ok() {
        println!("\n{}", style("Participante añadido correctamente.").green());
    } else {
        println!("\n{}", style("Error al añadir participante.").red());
    }

    pause();
}

// ============== ACTIVOS Y PRÉSTAMOS ==============

fn show_activos_menu(db: &Database) {
    let term = Term::stdout();

    loop {
        term.clear_screen().ok();
        println!("\n{}", style("=== GESTIÓN DE ACTIVOS ===").bold().blue());
        println!("\n1. Listar Activos");
        println!("2. Añadir Activo");
        println!("3. Listar Préstamos");
        println!("4. Registrar Préstamo");
        println!("5. Devolver Activo");
        println!("6. Volver");

        match read_line("\nElige una opción: ").as_str() {
            "1" => list_activos(db),
            "2" => add_activo(db),
            "3" => list_prestamos(db),
            "4" => registrar_prestamo(db),
            "5" => devolver_activo(db),
            "6" => break,
            _ => {
                println!("\nOpción no válida.");
                pause();
            }
        }
    }
}

fn list_activos(db: &Database) {
    Term::stdout().clear_screen().ok();
    println!("\n{}", style("=== LISTA DE ACTIVOS ===").bold().blue());

    match db.list_activos() {
        Ok(activos) if activos.is_empty() => println!("\nNo hay activos registrados."),
        Ok(activos) => {
            let mut valor_total = 0.0;
            println!(
                "\n{:<5} {:<20} {:<12} {:<10} {:<10}",
                style("ID").bold(),
                style("Nombre").bold(),
                style("Tipo").bold(),
                style("Estado").bold(),
                style("Valor").bold()
            );
            println!("{}", "-".repeat(60));
            for a in &activos {
                valor_total += a.valor_compra;
                println!(
                    "{:<5} {:<20} {:<12} {:<10} {:<10.2}",
                    a.id,
                    &a.nombre[..a.nombre.len().min(20)],
                    format!("{:?}", a.tipo),
                    &a.estado,
                    a.valor_compra
                );
            }
            println!("\n{}", "-".repeat(60));
            println!("{}: {:.2} €", style("Valor Total").bold().yellow(), valor_total);
        }
        Err(e) => println!("Error: {}", e),
    }

    pause();
}

fn add_activo(db: &Database) {
    println!("\n{}", style("=== AÑADIR ACTIVO ===").bold().blue());
    let nombre = read_line("Nombre: ");
    let descripcion = read_line("Descripción: ");
    let tipo = match read_line("Tipo (1=Material, 2=Inmueble, 3=Equipo, 4=Vehiculo): ").as_str() {
        "2" => TipoActivo::Inmueble,
        "3" => TipoActivo::Equipo,
        "4" => TipoActivo::Vehiculo,
        _ => TipoActivo::Material,
    };
    let valor_compra: f64 = read_line("Valor de compra: ").parse().unwrap_or(0.0);
    let fecha_compra = read_line("Fecha de compra (YYYY-MM-DD): ");
    let estado = read_line("Estado: ");

    let activo = Activo {
        id: 0,
        nombre,
        descripcion,
        tipo,
        valor_compra,
        fecha_compra,
        estado,
    };

    if db.insert_activo(&activo).is_ok() {
        println!("\n{}", style("Activo añadido correctamente.").green());
    } else {
        println!("\n{}", style("Error al añadir activo.").red());
    }

    pause();
}

fn list_prestamos(db: &Database) {
    Term::stdout().clear_screen().ok();
    println!("\n{}", style("=== LISTA DE PRÉSTAMOS ===").bold().blue());

    match db.list_prestamos() {
        Ok(prestamos) if prestamos.is_empty() => println!("\nNo hay préstamos registrados."),
        Ok(prestamos) => {
            println!(
                "\n{:<5} {:<20} {:<20} {:<12} {:<10}",
                style("ID").bold(),
                style("Activo").bold(),
                style("Prestatario").bold(),
                style("Fecha").bold(),
                style("Estado").bold()
            );
            println!("{}", "-".repeat(70));
            for p in &prestamos {
                println!(
                    "{:<5} {:<20} {:<20} {:<12} {:<10}",
                    p.id,
                    &p.activo_nombre[..p.activo_nombre.len().min(20)],
                    &p.prestatario_nombre[..p.prestatario_nombre.len().min(20)],
                    &p.fecha_prestamo,
                    format!("{:?}", p.estado)
                );
            }
        }
        Err(e) => println!("Error: {}", e),
    }

    pause();
}

fn registrar_prestamo(db: &Database) {
    println!("\n{}", style("=== REGISTRAR PRÉSTAMO ===").bold().blue());
    let activo_id: i64 = read_line("ID del activo: ").parse().unwrap_or(0);
    let activo_nombre = read_line("Nombre del activo: ");
    let prestatario_id: i64 = read_line("ID del prestatario (0 si no es socio): ")
        .parse()
        .unwrap_or(0);
    let prestatario_nombre = read_line("Nombre del prestatario: ");
    let notas_in = read_line("Notas (opcional): ");
    let notas = if notas_in.is_empty() {
        None
    } else {
        Some(notas_in)
    };
    let fecha_prestamo = chrono::Utc::now().format("%Y-%m-%d").to_string();

    let prestamo = PrestamoActivo {
        id: 0,
        activo_id,
        activo_nombre,
        prestatario_id,
        prestatario_nombre,
        fecha_prestamo,
        fecha_devolucion: None,
        estado: EstadoPrestamo::Activo,
        notas,
    };

    if db.insert_prestamo(&prestamo).is_ok() {
        println!("\n{}", style("Préstamo registrado correctamente.").green());
    } else {
        println!("\n{}", style("Error al registrar el préstamo.").red());
    }

    pause();
}

fn devolver_activo(db: &Database) {
    println!("\n{}", style("=== DEVOLVER ACTIVO ===").bold().blue());
    let prestamo_id: i64 = read_line("ID del préstamo: ").parse().unwrap_or(0);
    let fecha_devolucion = chrono::Utc::now().format("%Y-%m-%d").to_string();

    if db.devolver_activo(prestamo_id, &fecha_devolucion).is_ok() {
        println!("\n{}", style("Activo devuelto correctamente.").green());
    } else {
        println!("\n{}", style("Error al devolver el activo.").red());
    }

    pause();
}