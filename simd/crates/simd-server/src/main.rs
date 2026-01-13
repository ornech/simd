use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use clap::Parser;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
};
use tower_http::cors::{Any, CorsLayer};
use uuid::Uuid;

use simd_core::{
    cop::Cop,
    orders::OrdersEnvelope,
    scenario::{load_scenario, Scenario},
    sim::{Engine, SimError},
};

#[derive(Parser, Debug)]
struct Args {
    #[arg(long, default_value = "scenarios/grid_20x20.json")]
    scenario: String,
    #[arg(long, default_value_t = 42)]
    seed: u64,
    #[arg(long, default_value = "127.0.0.1:8080")]
    listen: String,
}

#[derive(Clone)]
struct AppState {
    scenario: Scenario,
    seed: u64,
    games: Arc<Mutex<HashMap<Uuid, Game>>>,
}

#[derive(Clone)]
struct Game {
    engine: Engine,
    tokens: HashMap<String, String>, // token -> player_id
}

#[derive(Debug, Serialize)]
struct ScenarioOut {
    name: String,
    tick_h: u32,
    regions: Vec<RegionOut>,
    corridors: Vec<CorridorOut>,
}
#[derive(Debug, Serialize)]
struct RegionOut {
    id: String,
    terrain: String,
}
#[derive(Debug, Serialize)]
struct CorridorOut {
    id: String,
    from: String,
    to: String,
    r#type: String,
    capacity: i64,
}

#[derive(Debug, Deserialize)]
struct CreateGameReq { player_id: String }

#[derive(Debug, Serialize)]
struct CreateGameResp {
    game_id: Uuid,
    player_id: String,
    token: String,
}

#[derive(Debug, Deserialize)]
struct JoinGameReq { player_id: String }

#[derive(Debug, Serialize)]
struct JoinGameResp {
    game_id: Uuid,
    player_id: String,
    token: String,
}

#[derive(Debug, Deserialize)]
struct SubmitOrdersReq { token: String, envelope: OrdersEnvelope }

#[derive(Debug, Serialize)]
struct SubmitOrdersResp { ok: bool }

#[derive(Debug, Deserialize)]
struct AdvanceReq { token: String }

#[derive(Debug, Serialize)]
struct AdvanceResp { turn: u32 }

#[derive(Debug, Deserialize)]
struct CopReq { token: String }

fn stable_game_seed(base: u64, game_id: &Uuid) -> u64 {
    let b = game_id.as_bytes();
    let mut first8 = [0u8; 8];
    first8.copy_from_slice(&b[0..8]);
    base ^ u64::from_le_bytes(first8)
}

fn corridor_id(a: &str, b: &str) -> String {
    if a <= b { format!("{a}-{b}") } else { format!("{b}-{a}") }
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    let args = Args::parse();

    let scenario = load_scenario(&args.scenario).unwrap_or_else(|e| {
        eprintln!("Failed to load scenario {}: {}", args.scenario, e);
        std::process::exit(2);
    });

    let st = AppState {
        scenario,
        seed: args.seed,
        games: Arc::new(Mutex::new(HashMap::new())),
    };

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/v1/scenario", get(get_scenario))
        .route("/v1/games", post(create_game))
        .route("/v1/games/:id/join", post(join_game))
        .route("/v1/games/:id/orders", post(submit_orders))
        .route("/v1/games/:id/advance", post(advance_turn))
        .route("/v1/games/:id/cop", post(get_cop))
        .layer(cors)
        .with_state(st);

    let addr: SocketAddr = args.listen.parse().expect("listen must be host:port");
    tracing::info!("simd-server listening on http://{}", addr);
    axum::serve(tokio::net::TcpListener::bind(addr).await.unwrap(), app)
        .await
        .unwrap();
}

async fn get_scenario(State(st): State<AppState>) -> impl IntoResponse {
    let sc = &st.scenario;

    let regions = sc.map.regions.iter().map(|(id, r)| RegionOut {
        id: id.clone(),
        terrain: r.terrain.clone(),
    }).collect();

    let corridors = sc.map.corridors.iter().map(|c| {
        let id = corridor_id(&c.from, &c.to);
        CorridorOut { id, from: c.from.clone(), to: c.to.clone(), r#type: c.r#type.clone(), capacity: c.capacity }
    }).collect();

    Json(ScenarioOut {
        name: sc.meta.name.clone(),
        tick_h: sc.meta.tick_h,
        regions,
        corridors,
    })
}

async fn create_game(State(st): State<AppState>, Json(req): Json<CreateGameReq>) -> impl IntoResponse {
    let game_id = Uuid::new_v4();
    let token = format!("tok_{}", Uuid::new_v4());
    let player_id = req.player_id;

    let seed = stable_game_seed(st.seed, &game_id);
    let mut engine = Engine::new(st.scenario.clone(), seed);
    engine.st.influence.entry(player_id.clone()).or_default();
    engine.st.intel_quality.entry(player_id.clone()).or_insert(0.6);

    let mut tokens = HashMap::new();
    tokens.insert(token.clone(), player_id.clone());

    let game = Game { engine, tokens };

    let mut games = st.games.lock().unwrap();
    games.insert(game_id, game);

    (StatusCode::CREATED, Json(CreateGameResp { game_id, player_id, token }))
}

async fn join_game(
    State(st): State<AppState>,
    Path(id): Path<Uuid>,
    Json(req): Json<JoinGameReq>,
) -> impl IntoResponse {
    let token = format!("tok_{}", Uuid::new_v4());
    let player_id = req.player_id;

    let mut games = st.games.lock().unwrap();
    let g = match games.get_mut(&id) {
        Some(x) => x,
        None => return (StatusCode::NOT_FOUND, "game not found").into_response(),
    };

    g.engine.st.influence.entry(player_id.clone()).or_default();
    g.engine.st.intel_quality.entry(player_id.clone()).or_insert(0.6);
    g.tokens.insert(token.clone(), player_id.clone());

    Json(JoinGameResp { game_id: id, player_id, token }).into_response()
}

async fn submit_orders(
    State(st): State<AppState>,
    Path(id): Path<Uuid>,
    Json(req): Json<SubmitOrdersReq>,
) -> impl IntoResponse {
    let mut games = st.games.lock().unwrap();
    let g = match games.get_mut(&id) {
        Some(x) => x,
        None => return (StatusCode::NOT_FOUND, "game not found").into_response(),
    };

    let player_id = match g.tokens.get(&req.token) {
        Some(p) => p.clone(),
        None => return (StatusCode::UNAUTHORIZED, "bad token").into_response(),
    };

    if let Err(e) = g.engine.apply_orders(&player_id, req.envelope.turn, &req.envelope.orders) {
        return map_sim_error(e).into_response();
    }

    Json(SubmitOrdersResp { ok: true }).into_response()
}

async fn advance_turn(
    State(st): State<AppState>,
    Path(id): Path<Uuid>,
    Json(req): Json<AdvanceReq>,
) -> impl IntoResponse {
    let mut games = st.games.lock().unwrap();
    let g = match games.get_mut(&id) {
        Some(x) => x,
        None => return (StatusCode::NOT_FOUND, "game not found").into_response(),
    };

    if !g.tokens.contains_key(&req.token) {
        return (StatusCode::UNAUTHORIZED, "bad token").into_response();
    }

    g.engine.advance_turn();
    Json(AdvanceResp { turn: g.engine.st.turn }).into_response()
}

async fn get_cop(
    State(st): State<AppState>,
    Path(id): Path<Uuid>,
    Json(req): Json<CopReq>,
) -> impl IntoResponse {
    let games = st.games.lock().unwrap();
    let g = match games.get(&id) {
        Some(x) => x,
        None => return (StatusCode::NOT_FOUND, "game not found").into_response(),
    };

    let player_id = match g.tokens.get(&req.token) {
        Some(p) => p.clone(),
        None => return (StatusCode::UNAUTHORIZED, "bad token").into_response(),
    };

    let mut cop: Cop = g.engine.cop_for(&player_id);
    cop.turn_hash = g.engine.hash_turn(&cop);

    Json(cop).into_response()
}

fn map_sim_error(e: SimError) -> (StatusCode, String) {
    match e {
        SimError::UnknownRegion(r) => (StatusCode::BAD_REQUEST, format!("unknown_region: {r}")),
        SimError::TurnMismatch { expected, got } => (StatusCode::CONFLICT, format!("turn_mismatch expected={expected} got={got}")),
        SimError::InvalidCombo { means, layer } => (StatusCode::UNPROCESSABLE_ENTITY, format!("invalid_combo {means:?}/{layer:?}")),
    }
}
