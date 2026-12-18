use crate::database::Database;
use crate::models::*;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Html,
    routing::{get, post},
    Json, Router,
};
use std::sync::{Arc, Mutex};

type AppState = Arc<Mutex<Database>>;

pub async fn run_server(db: Database) {
    let state: AppState = Arc::new(Mutex::new(db));

    let app = Router::new()
        .route("/", get(serve_index))
        .route("/api/socios", get(list_socios).post(insert_socio))
        .route(
            "/api/socios/{id}/familiares",
            get(list_familiares).post(insert_familiar),
        )
        .route("/api/cuotas/pendientes", get(list_cuotas_pendientes))
        .route("/api/cuotas/{id}/pagar", post(pagar_cuota))
        .route("/api/balance", get(get_balance))
        .route("/api/partidas", get(list_partidas).post(insert_partida))
        .route("/api/proyectos", get(list_proyectos).post(insert_proyecto))
        .route(
            "/api/proyectos/{id}/participantes",
            get(list_participantes).post(insert_participante),
        )
        .route("/api/activos", get(list_activos).post(insert_activo))
        .route("/api/prestamos", get(list_prestamos).post(insert_prestamo))
        .route("/api/prestamos/{id}/devolver", post(devolver_activo))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000")
        .await
        .expect("No se pudo abrir el puerto 3000");

    println!("🚀 Interfaz web activa en: http://127.0.0.1:3000");
    axum::serve(listener, app).await.unwrap();
}

async fn serve_index() -> Html<&'static str> {
    Html(include_str!("web/index.html"))
}

// --- SOCIOS ---
async fn list_socios(State(db): State<AppState>) -> Result<Json<Vec<Socio>>, StatusCode> {
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.list_socios()
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn insert_socio(
    State(db): State<AppState>,
    Json(mut socio): Json<Socio>,
) -> Result<StatusCode, StatusCode> {
    if socio.periodicidad_cuota != 2 {
        socio.periodicidad_cuota = 1;
    }
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.insert_socio(&socio)
        .map(|_| StatusCode::CREATED)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn list_familiares(
    State(db): State<AppState>,
    Path(socio_id): Path<i64>,
) -> Result<Json<Vec<Familiar>>, StatusCode> {
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.list_familiares(socio_id)
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn insert_familiar(
    State(db): State<AppState>,
    Path(socio_id): Path<i64>,
    Json(mut familiar): Json<Familiar>,
) -> Result<StatusCode, StatusCode> {
    familiar.socio_id = socio_id;
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.insert_familiar(&familiar)
        .map(|_| StatusCode::CREATED)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

// --- CUOTAS ---
async fn list_cuotas_pendientes(
    State(db): State<AppState>,
) -> Result<Json<Vec<Cuota>>, StatusCode> {
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.list_cuotas_pendientes()
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn pagar_cuota(
    State(db): State<AppState>,
    Path(cuota_id): Path<i64>,
) -> Result<StatusCode, StatusCode> {
    let fecha = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.pagar_cuota(cuota_id, &fecha)
        .map(|_| StatusCode::OK)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

// --- CONTABILIDAD ---
async fn get_balance(State(db): State<AppState>) -> Result<Json<Balance>, StatusCode> {
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.get_balance()
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn list_partidas(State(db): State<AppState>) -> Result<Json<Vec<Partida>>, StatusCode> {
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.list_partidas()
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn insert_partida(
    State(db): State<AppState>,
    Json(partida): Json<Partida>,
) -> Result<StatusCode, StatusCode> {
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.insert_partida(&partida)
        .map(|_| StatusCode::CREATED)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

// --- PROYECTOS ---
async fn list_proyectos(State(db): State<AppState>) -> Result<Json<Vec<Proyecto>>, StatusCode> {
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.list_proyectos()
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn insert_proyecto(
    State(db): State<AppState>,
    Json(proyecto): Json<Proyecto>,
) -> Result<StatusCode, StatusCode> {
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.insert_proyecto(&proyecto)
        .map(|_| StatusCode::CREATED)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn list_participantes(
    State(db): State<AppState>,
    Path(proyecto_id): Path<i64>,
) -> Result<Json<Vec<ParticipanteProyecto>>, StatusCode> {
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.list_participantes_proyecto(proyecto_id)
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn insert_participante(
    State(db): State<AppState>,
    Path(proyecto_id): Path<i64>,
    Json(mut part): Json<ParticipanteProyecto>,
) -> Result<StatusCode, StatusCode> {
    part.proyecto_id = proyecto_id;
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.insert_participante_proyecto(&part)
        .map(|_| StatusCode::CREATED)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

// --- ACTIVOS Y PRÉSTAMOS ---
async fn list_activos(State(db): State<AppState>) -> Result<Json<Vec<Activo>>, StatusCode> {
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.list_activos()
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn insert_activo(
    State(db): State<AppState>,
    Json(activo): Json<Activo>,
) -> Result<StatusCode, StatusCode> {
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.insert_activo(&activo)
        .map(|_| StatusCode::CREATED)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn list_prestamos(
    State(db): State<AppState>,
) -> Result<Json<Vec<PrestamoActivo>>, StatusCode> {
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.list_prestamos()
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn insert_prestamo(
    State(db): State<AppState>,
    Json(prestamo): Json<PrestamoActivo>,
) -> Result<StatusCode, StatusCode> {
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.insert_prestamo(&prestamo)
        .map(|_| StatusCode::CREATED)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn devolver_activo(
    State(db): State<AppState>,
    Path(prestamo_id): Path<i64>,
) -> Result<StatusCode, StatusCode> {
    let fecha = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let db = db.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    db.devolver_activo(prestamo_id, &fecha)
        .map(|_| StatusCode::OK)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}