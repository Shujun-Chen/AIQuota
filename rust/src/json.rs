//! Minimal JSON writer mirroring the original hand-written serializer.
//! Every number is printed with two decimals so "98.50" never becomes "98.5"
//! (the panel contract expects two decimals).

pub enum Json {
    Str(String),
    Num(f64),
    Null,
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn text(&self) -> String {
        match self {
            Json::Str(s) => serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string()),
            Json::Num(v) => format!("{:.2}", v),
            Json::Null => "null".to_string(),
            Json::Arr(items) => {
                let parts: Vec<String> = items.iter().map(|i| i.text()).collect();
                format!("[{}]", parts.join(","))
            }
            Json::Obj(fields) => {
                let parts: Vec<String> = fields
                    .iter()
                    .map(|(k, v)| format!("{}:{}", serde_json::to_string(k).unwrap_or_default(), v.text()))
                    .collect();
                format!("{{{}}}", parts.join(","))
            }
        }
    }
}

pub fn str_field(v: Option<&str>) -> Json {
    match v {
        Some(s) => Json::Str(s.to_string()),
        None => Json::Null,
    }
}

pub fn num_field(v: Option<f64>) -> Json {
    match v {
        Some(n) => Json::Num(n),
        None => Json::Null,
    }
}
