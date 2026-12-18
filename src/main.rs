mod database;
mod models;
mod ui;
mod web;

use crate::database::Database;
use clap::Parser;
use std::process;

#[derive(Parser, Debug)]
#[command(name = "asociacion")]
#[command(about = "Sistema de gestión para asociaciones", long_about = None)]
struct Args {
    /// Modo de operación: web o interactive
    #[arg(short, long, default_value = "web")]
    mode: String,
}

#[tokio::main]
async fn main() {
    let args = Args::parse();

    let db = match Database::new() {
        Ok(db) => db,
        Err(e) => {
            eprintln!("Error al inicializar la base de datos: {}", e);
            process::exit(1);
        }
    };

    match args.mode.as_str() {
        "web" => web::run_server(db).await,
        "interactive" => ui::show_menu(&db),
        _ => {
            eprintln!("Modo no válido. Usa --mode web o --mode interactive.");
            process::exit(1);
        }
    }
}