//! Loopback-only Stellar replay server. All application assets are embedded.
use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, Method, Uri},
    response::{IntoResponse, Response},
};
use depthatlas::*;
use serde_json::{Value as V, json};
use std::{
    net::Ipv4Addr,
    sync::{Arc, LazyLock},
    time::Instant,
};
use tokio::sync::Semaphore;
static HOSTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
fn hosted() -> bool {
    HOSTED.get().copied().unwrap_or(false)
}
type App = (u16, Arc<Semaphore>);
fn failure(code: u16, message: &str) -> Response {
    (
        axum::http::StatusCode::from_u16(code).unwrap(),
        axum::Json(json!({"error":message,"execution_authorized":false})),
    )
        .into_response()
}
fn safe(mut r: Response) -> Response {
    let headers = r.headers_mut();
    for (k, v) in [
        (
            "content-security-policy",
            "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
        ),
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("x-frame-options", "DENY"),
    ] {
        headers.insert(k, v.parse().unwrap());
    }
    r
}
fn json(v: &V) -> Response {
    axum::Json(v).into_response()
}
fn get(uri: &Uri) -> Response {
    macro_rules! assets{($($path:literal=>$file:literal),*)=>{
 match uri.path(){$($path=>{
 let mime=if $file.ends_with(".js"){"text/javascript; charset=utf-8"}else if $file.ends_with(".css"){"text/css; charset=utf-8"}else{"text/html; charset=utf-8"};
 return ([("content-type",mime)],include_str!(concat!("../../web/",$file))).into_response()
 },)* _=>{}}
 }}
    if uri.path() == "/api/engine" && hosted() {
        let Some((pair, days)) = uri
            .query()
            .and_then(|q| q.strip_prefix("pair="))
            .and_then(|s| s.split_once("&days="))
        else {
            return failure(400, "QUERY");
        };
        if !KEYS.contains(&pair) || !matches!(days, "1" | "7" | "30") {
            return failure(400, "QUERY");
        }
        return match feed::read("timeline", pair, days.parse().unwrap()) {
            Ok(v) => json(&v),
            Err(_) => failure(503, "HISTORY_UNAVAILABLE"),
        };
    }
    if uri.path() == "/api/engine" {
        return match timeline::window(uri.query().unwrap_or("")) {
            Ok(value) => json(&value),
            Err(_) => failure(400, "HISTORY_SCOPE"),
        };
    }
    if uri.path() == "/api/pair-cache" {
        let k = uri
            .query()
            .unwrap_or("pair=xlm-usdc")
            .strip_prefix("pair=")
            .unwrap_or("");
        return if KEYS.contains(&k) {
            json(&DATA["cache"][k])
        } else {
            failure(400, "PAIR_SCOPE")
        };
    }
    if uri.path() == "/favicon.ico" {
        return ([("content-type","image/svg+xml")],r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40"><path fill="none" stroke="#174ed6" stroke-width="3.5" d="M5 4h12a16 16 0 0 1 0 32H5V4ZM11 10h6a10 10 0 0 1 0 20h-6V10ZM17 16a4 4 0 0 1 0 8Z"/></svg>"##).into_response();
    }
    if uri.query().is_some() {
        return failure(400, "QUERY");
    }
    if uri.path() == "/api/decision" {
        return (
            [("content-type", "application/json")],
            include_str!("../decision-result.json"),
        )
            .into_response();
    }
    assets!("/decision"=>"decision.html","/decision.js"=>"decision.js","/decision.css"=>"decision.css","/"=>"index.html","/workspace"=>"index.html","/atlas"=>"atlas.html","/performance"=>"atlas.html","/atlas.js"=>"atlas.js","/brief.js"=>"brief.js","/atlas.css"=>"atlas.css","/demo"=>"demo.html","/mainnet.css"=>"mainnet.css","/mainnet.js"=>"mainnet.js",
 "/decisions.js"=>"decisions.js","/planner.js"=>"planner.js","/health.js"=>"health.js","/strategy.js"=>"strategy.js",
 "/radar.js"=>"radar.js","/intelligence.js"=>"intelligence.js","/tour.js"=>"tour.js","/tour.css"=>"tour.css");
    match uri.path() {
        "/healthz" => json(
            &json!({"network":"MAINNET","state":"ALIVE","execution_authorized":false,"policy_id":POLICY}),
        ),
        "/readyz" if hosted() => match feed::read("status", "native", 1) {
            Ok(v) if v["ready"] == true => json(&v),
            Ok(v) => (axum::http::StatusCode::SERVICE_UNAVAILABLE, axum::Json(v)).into_response(),
            Err(_) => failure(503, "READER_UNAVAILABLE"),
        },
        "/readyz" => failure(503, "ARCHIVE_ONLY"),
        "/api/status" => json(
            &json!({"network":"MAINNET","mode":"READ_ONLY","source":"https://horizon.stellar.org/",
 "product":"DepthAtlas","build":BUILD,"decision_case":true,"engine":"Rust","historical_recovery":hosted()&&recovery::available(),"curve_reference":true,"issuer_launch":true,"route_analysis":true,"oracle_review":true,"judge_tour":true,"wallet_required":false,"signing_available":false,"submission_available":false,
 "execution_authorized":false,"testnet_flow_available":false,"public_reads_available":false,
 "recording_available":hosted(),"hosted_history":hosted(),"freshness_policy_id":POLICY,"snapshots_available":true,
 "pair_cache":true,"pair_catalog":true,"decision_dashboard":true,"strategy_lab":true,"intelligence":true,
 "liquidity_health":true,"demo_cases_available":true,"capital_efficiency":true,"liquidity_planner":true,"planner_v4":true,"planner_v3":false}),
        ),
        "/api/tour" => json(&tour::TOUR),
        "/api/pairs" => json(&DATA["pairs"]),
        "/api/demo-scenarios-v4" => json(&DATA["demo"]),
        "/api/snapshots" => json(&DATA["snapshots"]),
        "/api/health" => json(&DATA["health"]),
        _ => failure(403, "READ_ONLY_ARCHIVE"),
    }
}
fn post(path: &str, p: &V) -> Res<V> {
    if path == "/api/scanner" && p.get("model").is_some() {
        return launch::run(p, hosted());
    }
    if matches!(path, "/api/scanner" | "/api/performance") && p.get("allocator").is_some() {
        return allocation::run(p, path == "/api/performance", hosted());
    }
    if path == "/api/performance" {
        return performance::run(p, hosted());
    }
    let recorded = if hosted() && p["dataset"] == "history" {
        let data = match path {
            "/api/scanner" => feed::read("scanner", "native", 1)?,
            "/api/benchmark" => feed::read("benchmark", "native", 1)?,
            "/api/contagion" | "/api/lp-risk" => feed::read("comparison", "native", 1)?,
            "/api/intelligence" => {
                let days = p["days"].as_i64().ok_or("DAYS")?;
                let data = feed::read(
                    "intelligence",
                    if p["portfolio"]["include_aquarius"] == true {
                        "aqua"
                    } else {
                        "native"
                    },
                    days,
                )?;
                feed::fresh(&data, feed::now())?;
                let at = data["at"].as_i64().ok_or("FEED")?;
                feed::validate(&data["current"], at)?;
                for fold in arr(&data["folds"]) {
                    for frame in arr(fold) {
                        feed::validate(frame, at)?
                    }
                }
                let r = intel::run(p, Some(&data))?;
                feed::fresh(&data, feed::now())?;
                return Ok(r);
            }
            _ => return Err("SCOPE"),
        };
        Some(data)
    } else {
        None
    };
    let input = match recorded.as_ref() {
        Some(v) => feed::recorded(v)?,
        None => feed::archive(),
    };
    let result = match path {
        "/api/scanner" => scan::run(p, &input, &scan::graph_for(&input)),
        "/api/health/review" => planner::review(p),
        "/api/liquidity-plan-v4" => planner::plan(p),
        "/api/lp-risk" => strategy::lp(p, &input),
        "/api/backtest" => strategy::backtest(p),
        "/api/portfolio" => strategy::portfolio(p),
        "/api/intelligence" => intel::run(p, None),
        "/api/contagion" => contagion::run(p, &input, &scan::graph_for(&input)),
        "/api/benchmark" => benchmark::run(p, &scan::graph_for(&input), &input),
        _ => Err("UNAVAILABLE"),
    };
    if let Some(v) = recorded {
        feed::fresh(&v, feed::now())?
    }
    result
}
fn one<'a>(h: &'a HeaderMap, k: &str) -> Option<&'a str> {
    if h.get_all(k).iter().count() != 1 {
        return None;
    }
    h.get(k)?.to_str().ok()
}
async fn handle(
    State((port, limit)): State<App>,
    method: Method,
    uri: Uri,
    h: HeaderMap,
    body: Bytes,
) -> Response {
    let hosts = [format!("localhost:{port}"), format!("127.0.0.1:{port}")];
    if !hosts.iter().any(|x| Some(x.as_str()) == one(&h, "host"))
        || (h.contains_key("origin")
            && !hosts
                .iter()
                .any(|x| Some(format!("http://{x}").as_str()) == one(&h, "origin")))
    {
        return safe(failure(403, "LOCAL_ORIGIN_REQUIRED"));
    }
    if method == Method::GET && hosted() && matches!(uri.path(), "/api/engine" | "/readyz") {
        let Ok(guard) = limit.try_acquire_owned() else {
            return safe(failure(503, "BUSY"));
        };
        return safe(
            tokio::task::spawn_blocking(move || {
                let _guard = guard;
                get(&uri)
            })
            .await
            .unwrap_or_else(|_| failure(503, "READER_UNAVAILABLE")),
        );
    }
    if method == Method::GET {
        return safe(get(&uri));
    }
    if method != Method::POST
        || uri.query().is_some()
        || !matches!(
            uri.path(),
            "/api/scanner"
                | "/api/contagion"
                | "/api/benchmark"
                | "/api/performance"
                | "/api/lp-risk"
                | "/api/backtest"
                | "/api/portfolio"
                | "/api/intelligence"
                | "/api/liquidity-plan-v4"
                | "/api/health/review"
        )
    {
        return safe(failure(403, "READ_ONLY_ARCHIVE"));
    }
    if h.contains_key("transfer-encoding")
        || one(&h, "content-type").and_then(|x| x.split(';').next()) != Some("application/json")
    {
        return safe(failure(415, "JSON_REQUIRED"));
    }
    let Ok(guard) = limit.try_acquire_owned() else {
        return safe(failure(409, "ANALYSIS_BUSY"));
    };
    let result = tokio::task::spawn_blocking(move || {
        let _guard = guard;
        let p = wire::exact(&body)?;
        post(uri.path(), &p)
    })
    .await;
    safe(match result {
        Ok(Ok(value)) => json(&value),
        Ok(Err("FEED")) => failure(503, "RECORDING_NOT_READY"),
        _ => failure(400, "INVALID_ANALYSIS"),
    })
}
// Blocking collectors must not share Tokio's scheduler or its thread parker.
fn main() {
    match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [k] if k == "--verify-decision" => match allocation::receipt::verify() {
            Ok(v) => println!("{v}"),
            Err(e) => {
                eprintln!("case rejected {e}");
                std::process::exit(1)
            }
        },
        [k, db, a, b] if k == "--verify-recovery" => {
            if let Err(e) = recovery::verify(
                std::path::Path::new(db),
                std::path::Path::new(a),
                std::path::Path::new(b),
            ) {
                eprintln!("recovery {e}");
                std::process::exit(1)
            }
        }
        [k, db, out] if k == "--recover-bars" => {
            if let Err(e) =
                recovery::recover_bars(std::path::Path::new(db), std::path::Path::new(out))
            {
                eprintln!("bars {e}");
                std::process::exit(1)
            }
        }
        [k, db, out] if k == "--recover" => {
            if let Err(e) = recovery::build(std::path::Path::new(db), std::path::Path::new(out)) {
                eprintln!("recovery {e}");
                std::process::exit(1)
            }
        }
        [k] if k == "--tick" => match recorder::tick(std::path::Path::new(recorder::DB)) {
            Ok(v) => println!("{}", json!(v)),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1)
            }
        },
        [k] if k == "--record" => recorder::supervise(std::path::Path::new(recorder::DB)),
        [k] if k == "--books" => venues::collect(),
        _ => server(),
    }
}
#[tokio::main(worker_threads = 2)]
async fn server() {
    let start = Instant::now();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let db = std::path::Path::new(recorder::DB);
    let port = match args.as_slice() {
        [k] if k == "--backup" => {
            match snapshot::daily() {
                Ok(n) => println!("verified snapshot of {n} closed cycles"),
                Err(e) => {
                    eprintln!("snapshot {e}");
                    std::process::exit(1)
                }
            }
            return;
        }

        [k] if k == "--ready" => {
            let r = history::probe(db).unwrap_or(V::Null);
            println!("{r}");
            if r["ready"] != true {
                std::process::exit(1)
            }
            return;
        }
        [k] if k == "--web-health" => {
            use std::io::{Read, Write};
            let mut sock = std::net::TcpStream::connect(("127.0.0.1", 8766)).expect("loopback");
            sock.set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .unwrap();
            sock.write_all(
                b"GET /api/status HTTP/1.1\r\nHost: 127.0.0.1:8766\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
            let mut data = String::new();
            sock.take(8192).read_to_string(&mut data).unwrap();
            let body: V = serde_json::from_str(data.split_once("\r\n\r\n").unwrap().1).unwrap();
            if !data.starts_with("HTTP/1.1 200")
                || body["engine"] != "Rust"
                || body["hosted_history"] != true
                || body["execution_authorized"] != false
            {
                std::process::exit(1)
            }
            return;
        }
        [] => 8788,
        [k, v] if k == "--hosted-port" => {
            HOSTED.set(true).unwrap();
            v.parse::<u16>().expect("port")
        }
        [k, v] if k == "--port" => v.parse::<u16>().expect("port"),
        [k] if k == "--check" => {
            println!(
                "{} {}",
                tour::TOUR["report_id"],
                start.elapsed().as_millis()
            );
            return;
        }
        _ => {
            eprintln!("depthatlas [--port PORT | --check]");
            std::process::exit(2)
        }
    };
    let bind = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .await
        .expect("loopback port unavailable");
    let port = bind.local_addr().unwrap().port();
    LazyLock::force(&tour::TOUR);
    println!(
        "DepthAtlas Rust http://127.0.0.1:{port}/demo · MAINNET read only · {} ms",
        start.elapsed().as_millis()
    );
    let app = Router::new()
        .fallback(handle)
        .layer(DefaultBodyLimit::max(4096))
        .with_state((port, Arc::new(Semaphore::new(2))));
    axum::serve(bind, app).await.unwrap();
}
