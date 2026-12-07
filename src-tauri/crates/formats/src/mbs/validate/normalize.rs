use serde_json::{Map, Value};

use crate::mbs::quad::bitflag_attr;

pub(crate) fn php_blend() -> Value {
    serde_json::json!([{
        "name": "normal",
        "mode_rgb": ["FUNC_ADD", "SRC_ALPHA", "ONE_MINUS_SRC_ALPHA"],
        "mode_alpha": ["FUNC_ADD", "ONE", "ONE_MINUS_SRC_ALPHA"],
        "debug": [
            "SRC.rgb * SRC.a + DST.rgb * (1 - SRC.a)",
            "SRC.a           + DST.a   * (1 - SRC.a)",
        ],
    }])
}

pub(crate) fn padded_list(value: Option<&Value>, shape: fn(&Value) -> Value) -> Value {
    let empty = Vec::new();
    let items = value.and_then(Value::as_array).unwrap_or(&empty);
    Value::Array(
        items
            .iter()
            .map(|item| {
                if item.is_null() {
                    Value::from(0)
                } else {
                    shape(item)
                }
            })
            .collect(),
    )
}

pub(crate) fn norm_keyframe(item: &Value) -> Value {
    serde_json::json!({
        "debug": field(item, "debug"),
        "name": field(item, "name"),
        "layer": padded_list(item.get("layer"), norm_keyframe_layer),
    })
}

pub(crate) fn norm_keyframe_layer(item: &Value) -> Value {
    let mut layer = Map::new();
    layer.insert("debug".to_string(), field(item, "debug"));
    layer.insert("dstquad".to_string(), field(item, "dstquad"));
    layer.insert("blend_id".to_string(), field(item, "blend_id"));

    if let Some(fog) = item.get("fogquad") {
        if !fog.is_null() && fog.as_str() != Some("#ffffffff") {
            layer.insert("fogquad".to_string(), fog.clone());
        }
    }
    for key in ["tex_id", "srcquad"] {
        if let Some(value) = item.get(key) {
            if !value.is_null() {
                layer.insert(key.to_string(), value.clone());
            }
        }
    }
    if let Some(number) = item.get("attribute").and_then(Value::as_u64) {
        if number > 0 {
            let attribute = bitflag_attr(number, "keyattr");
            layer.insert(
                "attribute".to_string(),
                serde_json::to_value(attribute).unwrap_or(Value::Null),
            );
        }
    }
    if let Some(value) = item.get("colorize") {
        if !value.is_null() {
            layer.insert("colorize".to_string(), value.clone());
        }
    }
    Value::Object(layer)
}

pub(crate) fn norm_hitbox(item: &Value) -> Value {
    serde_json::json!({
        "name": field(item, "name"),
        "layer": padded_list(item.get("layer"), |layer| serde_json::json!({
            "debug": field(layer, "debug"),
            "hitquad": field(layer, "hitquad"),
        })),
    })
}

pub(crate) fn norm_animation(item: &Value) -> Value {
    let empty = Vec::new();
    let timeline = item
        .get("timeline")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    serde_json::json!({
        "name": field(item, "name"),
        "timeline": timeline.iter().map(norm_timeline).collect::<Vec<_>>(),
        "loop_id": field(item, "loop_id"),
    })
}

pub(crate) fn norm_timeline(item: &Value) -> Value {
    let mut entry = Map::new();
    for key in [
        "debug",
        "time",
        "matrix_mix_id",
        "color_mix_id",
        "dstquad_mix_id",
        "fogquad_mix_id",
        "hitquad_mix_id",
    ] {
        entry.insert(key.to_string(), field(item, key));
    }
    for key in ["attach", "color"] {
        if let Some(value) = item.get(key) {
            if !value.is_null() {
                entry.insert(key.to_string(), value.clone());
            }
        }
    }
    let matrix = match item.get("matrix") {
        Some(Value::Array(items)) => Value::Array(items.clone()),
        _ => Value::Array(Vec::new()),
    };
    entry.insert("matrix".to_string(), matrix);
    Value::Object(entry)
}

pub(crate) fn norm_skeleton(item: &Value) -> Value {
    let empty = Vec::new();
    let bone = item.get("bone").and_then(Value::as_array).unwrap_or(&empty);
    serde_json::json!({
        "name": field(item, "name"),
        "bone": bone
            .iter()
            .map(|bone_item| serde_json::json!({"attach": field(bone_item, "attach")}))
            .collect::<Vec<_>>(),
    })
}

pub(crate) fn field(item: &Value, key: &str) -> Value {
    item.get(key).cloned().unwrap_or(Value::Null)
}
