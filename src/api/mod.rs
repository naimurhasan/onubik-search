pub mod views;

use std::collections::HashSet;
use std::sync::Arc;

use anyhow::Result;
use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use crate::config::Paths;
use crate::index::search::Engine;
use crate::store::pack::PackReader;
use crate::text::segment::terms as analyze_terms;
use crate::types::{doc_id_from_hex, Results};

const CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; form-action 'self'";
const LIMIT: usize = 10;

struct AppState {
    engine: Engine,
    packs: PackReader,
}

#[derive(Deserialize)]
struct SearchParams {
    q: Option<String>,
    #[serde(default)]
    nocorrect: Option<String>,
}

#[derive(Deserialize)]
struct CacheParams {
    q: Option<String>,
    chunk: Option<u32>,
    view: Option<String>,
}

pub fn router(paths: &Paths) -> Result<Router> {
    let engine = Engine::open(paths)?;
    let state = Arc::new(AppState {
        engine,
        packs: PackReader::new(paths),
    });
    Ok(Router::new()
        .route("/", get(home))
        .route("/search", get(search_html))
        .route("/api/search", get(search_json))
        .route("/suggest", get(suggest))
        .route("/cache/{doc_id}", get(cache))
        .route("/healthz", get(|| async { "ok" }))
        .with_state(state))
}

async fn home(State(s): State<Arc<AppState>>) -> Response {
    let chunks = s.engine.chunk_count() as i64;
    let docs = s
        .engine
        .catalog()
        .ok()
        .and_then(|c| c.generation_counts(s.engine.generation).ok().flatten())
        .unwrap_or(0);
    Html(views::home(s.engine.generation, docs, chunks).into_string()).into_response()
}

async fn search_html(State(s): State<Arc<AppState>>, Query(p): Query<SearchParams>) -> Response {
    let q = p.q.unwrap_or_default();
    if q.trim().is_empty() {
        return home(State(s)).await;
    }
    match run_search(&s, &q, p.nocorrect.is_some()) {
        Ok(r) => Html(views::results(&r).into_string()).into_response(),
        Err(e) => error_page(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn search_json(
    State(s): State<Arc<AppState>>,
    Query(p): Query<SearchParams>,
) -> Result<Json<Results>, Response> {
    let q = p.q.unwrap_or_default();
    run_search(&s, &q, p.nocorrect.is_some())
        .map(Json)
        .map_err(|e| error_page(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))
}

async fn suggest(State(s): State<Arc<AppState>>, Query(p): Query<SearchParams>) -> Json<Vec<String>> {
    let q = p.q.unwrap_or_default();
    let last = q.split_whitespace().last().unwrap_or("").to_string();
    Json(s.engine.complete(&last, 8))
}

fn run_search(s: &AppState, q: &str, nocorrect: bool) -> Result<Results> {
    let mut r = s.engine.search(q, LIMIT)?;
    if nocorrect {
        r.correction = crate::types::Correction::None;
    }
    if let Ok(catalog) = s.engine.catalog() {
        let mode = match &r.correction {
            crate::types::Correction::AutoCorrected { .. } => "auto",
            crate::types::Correction::DidYouMean { .. } => "suggest",
            crate::types::Correction::None => "none",
        };
        let _ = catalog.log_query(q, Some(&r.effective_query), mode, r.hits.len(), r.took_ms * 1000);
    }
    Ok(r)
}

async fn cache(
    State(s): State<Arc<AppState>>,
    Path(doc_id): Path<String>,
    Query(p): Query<CacheParams>,
) -> Response {
    let Some(id) = doc_id_from_hex(&doc_id) else {
        return error_page(StatusCode::BAD_REQUEST, "Malformed document id.");
    };
    let catalog = match s.engine.catalog() {
        Ok(c) => c,
        Err(e) => return error_page(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let doc = match catalog.doc(&id) {
        Ok(Some(d)) => d,
        Ok(None) => return error_page(StatusCode::NOT_FOUND, "No such document in this index."),
        Err(e) => return error_page(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    if doc.noarchive || !doc.allow_cache {
        return error_page(
            StatusCode::FORBIDDEN,
            "This source opted out of cached snapshots.",
        );
    }
    let body = match s.packs.read(doc.location) {
        Ok(b) => b,
        Err(e) => return error_page(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let q = p.q.unwrap_or_default();
    let wanted: HashSet<String> = analyze_terms(&q, true).into_iter().collect();

    match p.view.as_deref() {
        Some("raw") => (
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            body,
        )
            .into_response(),
        Some("chunks") => {
            let rows = match catalog.chunks_of(&id) {
                Ok(rows) => rows
                    .into_iter()
                    .map(|c| views::ChunkView {
                        ord: c.ord,
                        preview: crate::highlight::snippet(
                            body.get(c.start_byte..c.end_byte).unwrap_or(""),
                            &wanted,
                            180,
                        ),
                        heading: c.heading_path,
                        anchor: c.anchor,
                        tokens: c.token_count,
                        lang: c.lang,
                    })
                    .collect::<Vec<_>>(),
                Err(e) => return error_page(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
            };
            html_with_csp(views::chunk_list(&doc, &rows).into_string())
        }
        Some("terms") => {
            let ord = p.chunk.unwrap_or(0);
            let text = match catalog.chunks_of(&id) {
                Ok(rows) => rows
                    .into_iter()
                    .find(|c| c.ord == ord)
                    .and_then(|c| body.get(c.start_byte..c.end_byte).map(|t| t.to_string()))
                    .unwrap_or_default(),
                Err(e) => return error_page(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
            };
            let terms = analyze_terms(&text, true);
            html_with_csp(views::term_list(&doc, ord, &terms).into_string())
        }
        _ => {
            let target = p.chunk.and_then(|ord| {
                catalog
                    .chunks_of(&id)
                    .ok()?
                    .into_iter()
                    .find(|c| c.ord == ord)
                    .map(|c| (c.start_byte, c.end_byte, c.ord))
            });
            let (rendered, hits) =
                crate::highlight::render_markdown_anchored(&body, &wanted, target);
            let page =
                views::cached(&doc, &q, maud::PreEscaped(rendered), hits, p.chunk).into_string();
            html_with_csp(page)
        }
    }
}

fn html_with_csp(body: String) -> Response {
    let mut response = Html(body).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY, CSP.parse().unwrap());
    headers.insert(
        axum::http::HeaderName::from_static("x-robots-tag"),
        "noindex, noarchive".parse().unwrap(),
    );
    response
}

fn error_page(code: StatusCode, text: &str) -> Response {
    (code, Html(views::message("Onubik", text).into_string())).into_response()
}
