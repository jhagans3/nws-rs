use anyhow::{Context, Result};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, put},
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use tokio::time::Duration;

#[derive(Deserialize, Serialize, Clone)]
struct LocationQuery {
    lat: f64,
    lon: f64,
}

#[derive(Serialize, Deserialize)]
struct WeatherResponse {
    forecast: String,
    temperature_class: &'static str,
    temperature: i64,
}

struct AppState {
    cities: RwLock<HashMap<String, LocationQuery>>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let state = Arc::new(AppState {
        cities: RwLock::new(HashMap::new()),
    });

    let app = Router::new()
        .route("/weather", get(get_weather))
        .route("/weather/{city}", get(get_weather_by_city))
        .route("/city/{name}", put(put_city))
        .with_state(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], 3000));
    println!("Server running on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn put_city(
    Path(name): Path<String>,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<LocationQuery>,
) -> Json<String> {
    let mut cities = state.cities.write().unwrap();
    cities.insert(name.to_lowercase(), payload);
    Json(format!("Stored coordinates for {}", name))
}

async fn get_weather(Query(params): Query<LocationQuery>) -> Result<Json<WeatherResponse>, String> {
    fetch_nws_weather(params.lat, params.lon)
        .await
        .map(Json)
        .map_err(|e| e.to_string())
}

async fn get_weather_by_city(
    Path(city): Path<String>,
    State(state): State<Arc<AppState>>,
) -> Result<Json<WeatherResponse>, (StatusCode, String)> {
    let coords = {
        let cities = state.cities.read().unwrap();
        cities.get(&city.to_lowercase()).cloned()
    };

    if let Some(LocationQuery { lat, lon }) = coords {
        fetch_nws_weather(lat, lon)
            .await
            .map(Json)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
    } else {
        Err((StatusCode::NOT_FOUND, format!("City '{}' not found", city)))
    }
}

async fn fetch_nws_weather(lat: f64, lon: f64) -> Result<WeatherResponse> {
    let client = reqwest::Client::builder()
        .user_agent("RustWeatherApp/1.0 (contact: your@email.com)")
        .timeout(Duration::from_secs(5))
        .build()?;

    // 1. Get NWS grid points
    let points_url = format!("https://api.weather.gov/points/{:.4},{:.4}", lat, lon);
    let points_data: serde_json::Value = client
        .get(&points_url)
        .send()
        .await
        .with_context(|| format!("Failed to fetch data from {}", points_url))?
        .json()
        .await?;

    let forecast_url = points_data["properties"]["forecastHourly"]
        .as_str()
        .context("Failed to get forecast URL")?;

    // 2. Get forecast
    let forecast_data: serde_json::Value = client
        .get(forecast_url)
        .send()
        .await
        .with_context(|| format!("Failed to fetch data from {}", forecast_url))?
        .json()
        .await?;

    // 3. Extract today's first forecast
    let periods = forecast_data["properties"]["periods"]
        .as_array()
        .context("No periods found")?;
    let today = &periods[0];

    let short_forecast = today["shortForecast"]
        .as_str()
        .unwrap_or("Unknown")
        .to_string();
    let temp = today["temperature"].as_i64().unwrap_or(0);
    let temp_unit = today["temperatureUnit"].as_str().unwrap_or("F");

    // 4. Characterize temperature
    let temp_class = match (temp_unit, temp) {
        ("F", t) if t < 50 => "cold",
        ("F", t) if t >= 80 => "hot",
        ("F", _) => "moderate",
        ("C", t) if t < 10 => "cold",
        ("C", t) if t > 24 => "hot",
        ("C", _) => "moderate",
        _ => "unknown",
    };

    Ok(WeatherResponse {
        forecast: short_forecast,
        temperature_class: temp_class,
        temperature: temp,
    })
}

#[cfg(test)]
use axum_test::TestServer;

#[cfg(test)]
fn new_test_app() -> TestServer {
    let state = Arc::new(AppState {
        cities: RwLock::new(HashMap::new()),
    });
    let app = Router::new()
        .route("/weather", get(get_weather))
        .route("/weather/{city}", get(get_weather_by_city))
        .route("/city/{name}", put(put_city))
        .with_state(state);

    TestServer::builder()
        .save_cookies()
        .expect_success_by_default()
        .build(app)
}

#[cfg(test)]
mod test_weather {
    use super::*;

    #[tokio::test]
    async fn test_get_weather() {
        let server = new_test_app();

        let resp = server.get("/weather?lat=37.7749&lon=-122.4194").await;
        assert_eq!(resp.status_code(), 200);
    }

    #[tokio::test]
    async fn test_city_workflow() {
        let server = new_test_app();

        // 1. Store a city
        let city_data = LocationQuery {
            lat: 45.523062,
            lon: -122.676482,
        };
        let put_resp = server.put("/city/portland").json(&city_data).await;
        assert_eq!(put_resp.status_code(), 200);
        assert_eq!(put_resp.json::<String>(), "Stored coordinates for portland");

        // 2. Get weather for that city
        let get_resp = server.get("/weather/portland").await;
        assert_eq!(get_resp.status_code(), 200);

        // let weather: WeatherResponse = get_resp.json();
        // assert!(!weather.forecast.is_empty());
    }

    #[tokio::test]
    async fn test_city_not_found() {
        let server = new_test_app();
        let resp = server.get("/weather/nowhere").await;
        assert_eq!(resp.status_code(), 400); // Axum Result<T, String> returns 400 for Err
    }
}
