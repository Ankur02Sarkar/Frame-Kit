//! Stdio JSON-RPC 2.0 helpers for runtime sidecars.
//!
//! Sidecar stdout is line-delimited JSON-RPC; stderr is reserved for logs. The desktop app uses
//! these helpers to frame requests and decode responses/notifications from `media-host`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const BRIDGE_PROTOCOL_VERSION: u32 = 1;

pub mod error_codes {
    pub const PARSE: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const INTERNAL: i64 = -32603;
    pub const NOT_IMPLEMENTED: i64 = -32000;
    pub const COMPONENT_MISSING: i64 = -32010;
    pub const NOT_INSTALLED: i64 = -32011;
    pub const CANCELLED: i64 = -32012;
    pub const RENDER_FAILED: i64 = -32020;
    pub const INVALID_PROJECT: i64 = -32021;
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RpcRequest {
    #[serde(default = "jsonrpc_version")]
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

fn jsonrpc_version() -> String {
    "2.0".into()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RpcNotification {
    #[serde(default = "jsonrpc_version")]
    pub jsonrpc: String,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RpcIncoming {
    Response {
        id: u64,
        result: Result<Value, RpcError>,
    },
    Notification {
        method: String,
        params: Option<Value>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BridgeError(pub String);

impl std::fmt::Display for BridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for BridgeError {}

pub fn encode_request(id: u64, method: &str, params: Option<Value>) -> Result<String, BridgeError> {
    let request = RpcRequest {
        jsonrpc: "2.0".into(),
        id,
        method: method.to_string(),
        params,
    };
    serde_json::to_string(&request)
        .map(|mut line| {
            line.push('\n');
            line
        })
        .map_err(|error| BridgeError(error.to_string()))
}

pub fn decode_incoming(line: &str) -> Result<RpcIncoming, BridgeError> {
    let value: Value = serde_json::from_str(line)
        .map_err(|error| BridgeError(format!("invalid JSON: {error}")))?;
    let object = value
        .as_object()
        .ok_or_else(|| BridgeError("message must be a JSON object".into()))?;
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err(BridgeError("message must use JSON-RPC 2.0".into()));
    }
    if let Some(method) = object.get("method").and_then(Value::as_str) {
        return Ok(RpcIncoming::Notification {
            method: method.to_string(),
            params: object.get("params").cloned(),
        });
    }
    let id = object
        .get("id")
        .and_then(Value::as_u64)
        .ok_or_else(|| BridgeError("response is missing a numeric id".into()))?;
    if let Some(error) = object.get("error") {
        let error: RpcError = serde_json::from_value(error.clone())
            .map_err(|error| BridgeError(format!("invalid error object: {error}")))?;
        return Ok(RpcIncoming::Response {
            id,
            result: Err(error),
        });
    }
    let result = object.get("result").cloned().unwrap_or(Value::Null);
    Ok(RpcIncoming::Response {
        id,
        result: Ok(result),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn request_encoding_and_response_decoding() {
        let line = encode_request(7, "preview.render", Some(json!({"projectDir": "/tmp/p"})))
            .expect("encode");
        assert!(line.ends_with('\n'));
        assert!(!line[..line.len() - 1].contains('\n'));
        let value: Value = serde_json::from_str(line.trim()).expect("json");
        assert_eq!(value["jsonrpc"], "2.0");
        assert_eq!(value["id"], 7);
        assert_eq!(value["method"], "preview.render");

        let ok = decode_incoming(r#"{"jsonrpc":"2.0","id":7,"result":{"ok":true}}"#).expect("ok");
        assert_eq!(
            ok,
            RpcIncoming::Response {
                id: 7,
                result: Ok(json!({"ok": true}))
            }
        );
        let err = decode_incoming(
            r#"{"jsonrpc":"2.0","id":8,"error":{"code":-32010,"message":"missing"}}"#,
        )
        .expect("err");
        match err {
            RpcIncoming::Response {
                id: 8,
                result: Err(error),
            } => {
                assert_eq!(error.code, error_codes::COMPONENT_MISSING);
                assert_eq!(error.message, "missing");
            }
            other => panic!("unexpected {other:?}"),
        }
        let notify =
            decode_incoming(r#"{"jsonrpc":"2.0","method":"render.progress","params":{"pct":5}}"#)
                .expect("notify");
        assert_eq!(
            notify,
            RpcIncoming::Notification {
                method: "render.progress".into(),
                params: Some(json!({"pct": 5}))
            }
        );
        assert!(decode_incoming("not json").is_err());
        assert!(decode_incoming(r#"{"jsonrpc":"1.0","id":1}"#).is_err());
    }
}
