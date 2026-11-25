use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashMap;

pub mod header_map {
    use super::*;

    /// JSON 载荷双格式兼容：
    /// - `Pairs`（现行为）：`[["name","value"], ...]` 保序且保留同名多值（多条 Set-Cookie）
    /// - `Map`（旧格式）：`{"name":"value"}` —— 历史文件向后兼容（多值语义在旧格式中已不可恢复）
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum RawHeaders {
        Pairs(Vec<(String, String)>),
        Map(HashMap<String, String>),
    }

    pub fn serialize<S>(headers: &HeaderMap, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        // 保序键值对：同名多值（HeaderMap::append 语义）逐条产出，绝不折叠。
        // lossy 读回：UTF-8（含 obs-text 非 ASCII）无损，真损坏字节显式替换——
        // 旧 to_str().unwrap_or("") 使非 ASCII 值静默变空串（审查 P1-3 第四层）
        let pairs: Vec<(String, String)> = headers
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str().to_string(),
                    String::from_utf8_lossy(v.as_bytes()).into_owned(),
                )
            })
            .collect();
        pairs.serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<HeaderMap, D::Error>
    where
        D: Deserializer<'de>,
    {
        // append（而非 insert）：同名多值全部回填，反序列化不再折叠
        fn push(headers: &mut HeaderMap, k: &str, v: &str) {
            if let (Ok(name), Ok(value)) = (
                HeaderName::from_bytes(k.as_bytes()),
                HeaderValue::from_str(v),
            ) {
                headers.append(name, value);
            }
        }
        let mut headers = HeaderMap::new();
        match RawHeaders::deserialize(deserializer)? {
            RawHeaders::Pairs(pairs) => {
                for (k, v) in pairs {
                    push(&mut headers, &k, &v);
                }
            }
            RawHeaders::Map(map) => {
                for (k, v) in map {
                    push(&mut headers, &k, &v);
                }
            }
        }
        Ok(headers)
    }
}

#[cfg(test)]
mod tests {
    use reqwest::header::{HeaderMap, HeaderValue};
    /// 非 ASCII header 序列化往返（审查 P1-3 第四层）：真实流量落盘路径
    /// （history record → JSON → 回读）中文值必须无损
    #[test]
    fn test_non_ascii_header_serialization_round_trip() {
        #[derive(serde::Serialize, serde::Deserialize)]
        struct W {
            #[serde(with = "super::header_map")]
            headers: HeaderMap,
        }
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-note",
            HeaderValue::from_bytes("中文备注".as_bytes()).unwrap(),
        );
        let w = W { headers };

        let json = serde_json::to_string(&w).unwrap();
        assert!(json.contains("中文备注"), "serialize must preserve: {json}");

        let back: W = serde_json::from_str(&json).unwrap();
        assert_eq!(
            String::from_utf8_lossy(back.headers.get("x-note").unwrap().as_bytes()),
            "中文备注"
        );
    }

    /// 损坏字节分支锁定（审查 P2①）：0xFF（合法 obs-text 但非 UTF-8）序列化为
    /// U+FFFD（数据改写、非静默丢失），回读 from_str 对 U+FFFD 成功——不丢头
    #[test]
    fn test_damaged_bytes_serialize_to_replacement_char() {
        #[derive(serde::Serialize, serde::Deserialize)]
        struct W {
            #[serde(with = "super::header_map")]
            headers: HeaderMap,
        }
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-bin",
            HeaderValue::from_bytes(&[0x48, 0xFF, 0x49]).unwrap(),
        );
        let w = W { headers };

        let json = serde_json::to_string(&w).unwrap();
        assert!(
            json.contains("\u{fffd}") || json.contains("�"),
            "damaged bytes must serialize visibly as U+FFFD: {json}"
        );

        let back: W = serde_json::from_str(&json).unwrap();
        assert!(
            back.headers.contains_key("x-bin"),
            "header must survive round trip (no silent drop)"
        );
    }

    /// 同名多值 Header 往返（wedge P0 保真门禁 T1）：两条 Set-Cookie 序列化为
    /// 保序 pairs、反序列化 append 回填——录制→落盘→回读全程不折叠
    #[test]
    fn test_multi_value_header_round_trip_preserves_all() {
        #[derive(serde::Serialize, serde::Deserialize)]
        struct W {
            #[serde(with = "super::header_map")]
            headers: HeaderMap,
        }
        let mut headers = HeaderMap::new();
        headers.append("set-cookie", HeaderValue::from_static("session_id=abc"));
        headers.append("set-cookie", HeaderValue::from_static("csrf_token=xyz"));
        let w = W { headers };

        let json = serde_json::to_string(&w).unwrap();
        assert!(
            json.contains("session_id=abc") && json.contains("csrf_token=xyz"),
            "both set-cookie values must be serialized: {json}"
        );

        let back: W = serde_json::from_str(&json).unwrap();
        let cookies: Vec<String> = back
            .headers
            .get_all("set-cookie")
            .iter()
            .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned())
            .collect();
        assert_eq!(
            cookies.len(),
            2,
            "multi-value must not collapse: {cookies:?}"
        );
        assert_eq!(cookies[0], "session_id=abc");
        assert_eq!(cookies[1], "csrf_token=xyz");
    }

    /// 旧版 map 形态 JSON 向后兼容（wedge P0 T1）：既有 history.jsonl / 快照
    /// 文件必须继续可读——单值 map 反序列化成功且值无损
    #[test]
    fn test_legacy_map_format_still_deserializes() {
        #[derive(serde::Serialize, serde::Deserialize)]
        struct W {
            #[serde(with = "super::header_map")]
            headers: HeaderMap,
        }
        let json = r#"{"headers":{"x-a":"1","x-note":"中文"}}"#;
        let back: W = serde_json::from_str(json).expect("legacy map format must parse");
        assert_eq!(back.headers.get("x-a").unwrap(), "1");
        assert_eq!(
            String::from_utf8_lossy(back.headers.get("x-note").unwrap().as_bytes()),
            "中文"
        );
    }
}
