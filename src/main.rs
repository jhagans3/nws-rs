use anyhow::{Context, Result};
use axum::{Json, Router, extract::Query, routing::get};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use tokio::time::Duration;

#[derive(Deserialize)]
struct LocationQuery {
    lat: f64,
    lon: f64,
}

#[derive(Serialize)]
struct WeatherResponse {
    forecast: String,
    temperature_class: &'static str,
    temperature: i64,
}

#[tokio::main]
async fn main() -> Result<()> {
    let app = Router::new().route("/weather", get(get_weather));
    let addr = SocketAddr::from(([127, 0, 0, 1], 3000));
    println!("Server running on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn get_weather(query: Query<LocationQuery>) -> Result<Json<WeatherResponse>, String> {
    fetch_nws_weather(query.lat, query.lon)
        .await
        .map(Json)
        .map_err(|e| e.to_string())
}

async fn fetch_nws_weather(lat: f64, lon: f64) -> Result<WeatherResponse> {
    // let client = reqwest::Client::new();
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
    let app = Router::new().route("/weather", get(get_weather));
    TestServer::builder()
        .save_cookies()
        .expect_success_by_default()
        .build(app)
}

#[cfg(test)]
mod test_weather {
    use super::*;
    // use serde_json::json;

    #[tokio::test]
    async fn test_get_weather() {
        let server = new_test_app();

        let resp = server.get("/weather?lat=37.7749&lon=-122.4194").await;
        assert_eq!(resp.status_code(), 200);
    }
}
