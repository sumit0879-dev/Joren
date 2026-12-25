use super::types::ToolExecutionError;
use serde_json::Value;

/// Evaluates and validates incoming tool argument payloads against strict JSON Schema contracts.
pub struct ArgumentValidator;

impl ArgumentValidator {
    pub fn validate(args: &Value, schema: &Value) -> Result<(), ToolExecutionError> {
        Self::validate_object("", args, schema)
    }

    fn validate_object(path: &str, args: &Value, schema: &Value) -> Result<(), ToolExecutionError> {
        // 1. Arguments payload must be a JSON Object
        let obj = args.as_object().ok_or_else(|| {
            if path.is_empty() {
                ToolExecutionError::InvalidArguments(
                    "Arguments payload must be a JSON object.".to_string(),
                )
            } else {
                ToolExecutionError::InvalidArguments(format!(
                    "Argument '{}' must be a JSON object.",
                    path
                ))
            }
        })?;

        // 2. Validate required properties
        if let Some(required_arr) = schema.get("required").and_then(|v| v.as_array()) {
            for req_val in required_arr {
                if let Some(req_key) = req_val.as_str() {
                    if !obj.contains_key(req_key) {
                        let label = if path.is_empty() {
                            req_key.to_string()
                        } else {
                            format!("{}.{}", path, req_key)
                        };
                        return Err(ToolExecutionError::InvalidArguments(format!(
                            "Missing required argument: '{}'.",
                            label
                        )));
                    }
                }
            }
        }

        // 3. Validate property types and bounds if declared
        if let Some(props) = schema.get("properties").and_then(|v| v.as_object()) {
            // Check additionalProperties if explicitly set to false
            if let Some(false) = schema.get("additionalProperties").and_then(|v| v.as_bool()) {
                for key in obj.keys() {
                    if !props.contains_key(key) {
                        let label = if path.is_empty() {
                            key.to_string()
                        } else {
                            format!("{}.{}", path, key)
                        };
                        return Err(ToolExecutionError::InvalidArguments(format!(
                            "Unrecognized argument '{}' rejected by strict schema.",
                            label
                        )));
                    }
                }
            }

            for (key, val) in obj {
                if let Some(prop_spec) = props.get(key) {
                    let label = if path.is_empty() {
                        key.to_string()
                    } else {
                        format!("{}.{}", path, key)
                    };
                    Self::validate_value(&label, val, prop_spec)?;
                }
            }
        }

        Ok(())
    }

    fn matches_type(val: &Value, expected_type: &str) -> bool {
        match expected_type {
            "string" => val.is_string(),
            "number" => val.is_number(),
            "integer" => val.as_i64().is_some(),
            "boolean" => val.is_boolean(),
            "array" => val.is_array(),
            "object" => val.is_object(),
            "null" => val.is_null(),
            _ => true,
        }
    }

    fn validate_value(key: &str, val: &Value, spec: &Value) -> Result<(), ToolExecutionError> {
        // Determine allowed type(s)
        let allowed_types: Option<Vec<&str>> = match spec.get("type") {
            Some(Value::String(s)) => Some(vec![s.as_str()]),
            Some(Value::Array(arr)) => {
                let types: Vec<&str> = arr.iter().filter_map(|v| v.as_str()).collect();
                if types.is_empty() {
                    None
                } else {
                    Some(types)
                }
            }
            _ => None,
        };

        if let Some(ref types) = allowed_types {
            if !types.iter().any(|t| Self::matches_type(val, t)) {
                if types.len() == 1 {
                    let msg = match types[0] {
                        "string" => format!("Argument '{}' must be a string.", key),
                        "number" => format!("Argument '{}' must be a number.", key),
                        "integer" => format!("Argument '{}' must be an integer.", key),
                        "boolean" => format!("Argument '{}' must be a boolean.", key),
                        "array" => format!("Argument '{}' must be an array.", key),
                        "object" => format!("Argument '{}' must be a JSON object.", key),
                        "null" => format!("Argument '{}' must be null.", key),
                        other => format!("Argument '{}' must be of type {}.", key, other),
                    };
                    return Err(ToolExecutionError::InvalidArguments(msg));
                }
                return Err(ToolExecutionError::InvalidArguments(format!(
                    "Argument '{}' must match one of types: {:?}.",
                    key, types
                )));
            }
        }

        // Apply type-specific constraints based on the actual value kind
        match val {
            Value::String(s) => {
                let char_len = s.chars().count() as u64;
                if let Some(min_len) = spec.get("minLength").and_then(|v| v.as_u64()) {
                    if char_len < min_len {
                        return Err(ToolExecutionError::InvalidArguments(format!(
                            "Argument '{}' length must be at least {} characters.",
                            key, min_len
                        )));
                    }
                }

                if let Some(max_len) = spec.get("maxLength").and_then(|v| v.as_u64()) {
                    if char_len > max_len {
                        return Err(ToolExecutionError::InvalidArguments(format!(
                            "Argument '{}' length must not exceed {} characters.",
                            key, max_len
                        )));
                    }
                }

                if let Some(enum_vals) = spec.get("enum").and_then(|v| v.as_array()) {
                    let allowed_strings: Vec<&str> =
                        enum_vals.iter().filter_map(|e| e.as_str()).collect();
                    if !allowed_strings.is_empty() && !allowed_strings.contains(&s.as_str()) {
                        return Err(ToolExecutionError::InvalidArguments(format!(
                            "Argument '{}' value '{}' is not one of allowed enum values: {:?}",
                            key, s, allowed_strings
                        )));
                    }
                }
            }
            Value::Number(_) => {
                if allowed_types
                    .as_ref()
                    .is_some_and(|t| t.len() == 1 && t[0] == "integer")
                {
                    if let Some(i) = val.as_i64() {
                        if let Some(min) = spec.get("minimum").and_then(|v| v.as_i64()) {
                            if i < min {
                                return Err(ToolExecutionError::InvalidArguments(format!(
                                    "Argument '{}' value {} is below minimum bound {}.",
                                    key, i, min
                                )));
                            }
                        }

                        if let Some(max) = spec.get("maximum").and_then(|v| v.as_i64()) {
                            if i > max {
                                return Err(ToolExecutionError::InvalidArguments(format!(
                                    "Argument '{}' value {} exceeds maximum bound {}.",
                                    key, i, max
                                )));
                            }
                        }
                    }
                } else if let Some(n) = val.as_f64() {
                    if let Some(min) = spec.get("minimum").and_then(|v| v.as_f64()) {
                        if n < min {
                            return Err(ToolExecutionError::InvalidArguments(format!(
                                "Argument '{}' value {} is below minimum bound {}.",
                                key, n, min
                            )));
                        }
                    }

                    if let Some(max) = spec.get("maximum").and_then(|v| v.as_f64()) {
                        if n > max {
                            return Err(ToolExecutionError::InvalidArguments(format!(
                                "Argument '{}' value {} exceeds maximum bound {}.",
                                key, n, max
                            )));
                        }
                    }
                }
            }
            Value::Array(arr) => {
                if let Some(min_items) = spec.get("minItems").and_then(|v| v.as_u64()) {
                    if (arr.len() as u64) < min_items {
                        return Err(ToolExecutionError::InvalidArguments(format!(
                            "Argument '{}' array must contain at least {} items.",
                            key, min_items
                        )));
                    }
                }

                if let Some(max_items) = spec.get("maxItems").and_then(|v| v.as_u64()) {
                    if (arr.len() as u64) > max_items {
                        return Err(ToolExecutionError::InvalidArguments(format!(
                            "Argument '{}' array must not exceed {} items.",
                            key, max_items
                        )));
                    }
                }

                if let Some(item_spec) = spec.get("items") {
                    for (idx, item) in arr.iter().enumerate() {
                        let item_label = format!("{}[{}]", key, idx);
                        Self::validate_value(&item_label, item, item_spec)?;
                    }
                }
            }
            Value::Object(_) => {
                if spec.get("required").is_some()
                    || spec.get("properties").is_some()
                    || spec.get("additionalProperties").is_some()
                {
                    Self::validate_object(key, val, spec)?;
                }
            }
            _ => {}
        }

        Ok(())
    }
}
