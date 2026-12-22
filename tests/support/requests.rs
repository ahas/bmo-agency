//! A request of a server under test on the loopback, under a bearer token, answered with its status and its body,
//! `null` where it answered no JSON.

use reqwest::{Method, RequestBuilder};
use serde_json::Value;

pub async fn call(method: Method, port: u16, token: &str, path: &str, body: Option<Value>) -> (u16, Value) {
  let asked = request(method, port, token, path);

  answered(match body {
    Some(body) => asked.json(&body),
    None => asked,
  })
  .await
}

pub async fn get(port: u16, token: &str, path: &str) -> (u16, Value) {
  answered(request(Method::GET, port, token, path)).await
}

pub async fn post(port: u16, token: &str, path: &str, body: Value) -> (u16, Value) {
  answered(request(Method::POST, port, token, path).json(&body)).await
}

pub async fn patch(port: u16, token: &str, path: &str, body: Value) -> (u16, Value) {
  answered(request(Method::PATCH, port, token, path).json(&body)).await
}

pub async fn delete(port: u16, token: &str, path: &str) -> (u16, Value) {
  answered(request(Method::DELETE, port, token, path)).await
}

fn request(method: Method, port: u16, token: &str, path: &str) -> RequestBuilder {
  reqwest::Client::new()
    .request(method, format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(token)
}

async fn answered(request: RequestBuilder) -> (u16, Value) {
  let answer = request.send().await.unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}
