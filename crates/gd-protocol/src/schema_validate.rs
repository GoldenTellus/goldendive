//! Deterministic JSON Schema Draft 2020-12 subset validator.
//!
//! This harness deliberately depends only on `serde_json` (no external schema
//! or regex crates). It implements the keywords used by
//! `protocol/schema/goldendive.protocol.v1.json`, plus a few bounded neighbours
//! (`uniqueItems`, `minProperties`/`maxProperties`, `else`, `format`) so edge
//! fixtures can exercise them. Unknown validation keywords, non-local `$ref`s
//! and unsupported patterns/formats fail explicitly at construction time
//! instead of being silently treated as valid.
#![forbid(unsafe_code)]

use std::fmt;

use serde_json::Value;

pub const DRAFT_2020_12: &str = "https://json-schema.org/draft/2020-12/schema";

const MAX_DEPTH: usize = 256;
const MAX_REGEX_STEPS: usize = 250_000;
const MAX_REGEX_REPEAT: usize = 4096;

const SUPPORTED_KEYWORDS: &[&str] = &[
    "$comment",
    "$defs",
    "$id",
    "$ref",
    "$schema",
    "additionalProperties",
    "allOf",
    "anyOf",
    "const",
    "default",
    "dependentSchemas",
    "deprecated",
    "description",
    "else",
    "enum",
    "examples",
    "exclusiveMaximum",
    "exclusiveMinimum",
    "format",
    "if",
    "items",
    "maxItems",
    "maxLength",
    "maxProperties",
    "maximum",
    "minItems",
    "minLength",
    "minProperties",
    "minimum",
    "not",
    "oneOf",
    "pattern",
    "prefixItems",
    "properties",
    "readOnly",
    "required",
    "then",
    "title",
    "type",
    "uniqueItems",
    "writeOnly",
];

const SUPPORTED_FORMATS: &[&str] = &[
    "date-time",
    "email",
    "hostname",
    "ipv4",
    "regex",
    "uri",
    "uuid",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaError {
    UnsupportedKeyword {
        path: String,
        keyword: String,
    },
    InvalidSchema {
        path: String,
        message: String,
    },
    InvalidReference {
        path: String,
        reference: String,
        message: String,
    },
    UnsupportedFormat {
        path: String,
        format: String,
    },
    InvalidPattern {
        path: String,
        pattern: String,
        message: String,
    },
}

impl fmt::Display for SchemaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SchemaError::UnsupportedKeyword { path, keyword } => {
                write!(f, "unsupported schema keyword '{keyword}' at {path}")
            }
            SchemaError::InvalidSchema { path, message } => {
                write!(f, "invalid schema at {path}: {message}")
            }
            SchemaError::InvalidReference {
                path,
                reference,
                message,
            } => write!(f, "invalid $ref '{reference}' at {path}: {message}"),
            SchemaError::UnsupportedFormat { path, format } => {
                write!(f, "unsupported format '{format}' at {path}")
            }
            SchemaError::InvalidPattern {
                path,
                pattern,
                message,
            } => write!(f, "invalid pattern '{pattern}' at {path}: {message}"),
        }
    }
}

impl std::error::Error for SchemaError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    pub instance_path: String,
    pub schema_path: String,
    pub message: String,
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} (schema {}): {}",
            self.instance_path, self.schema_path, self.message
        )
    }
}

impl std::error::Error for ValidationError {}

impl ValidationError {
    fn new(
        instance_path: impl Into<String>,
        schema_path: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            instance_path: instance_path.into(),
            schema_path: schema_path.into(),
            message: message.into(),
        }
    }
}

/// A validated schema document that can be applied to instances deterministically.
#[derive(Debug, Clone)]
pub struct SchemaValidator {
    root: Value,
}

impl SchemaValidator {
    /// Parse and pre-check a schema. Fails for unsupported keywords, broken local
    /// references, unsupported formats, and unsupported pattern syntax.
    pub fn new(schema: &Value) -> Result<Self, SchemaError> {
        let root = schema.clone();
        check_root(&root)?;
        let validator = Self { root };
        validator.check_schema(&validator.root, "#")?;
        Ok(validator)
    }

    pub fn from_json(json: &str) -> Result<Self, SchemaError> {
        let value: Value = serde_json::from_str(json).map_err(|e| SchemaError::InvalidSchema {
            path: "#".into(),
            message: format!("schema is not valid JSON: {e}"),
        })?;
        Self::new(&value)
    }

    /// Validate an instance against the root schema.
    pub fn validate(&self, instance: &Value) -> Result<(), ValidationError> {
        self.validate_node(&self.root, instance, "$", "#", 0)
    }

    /// Validate an instance against a local reference such as `#/$defs/Say`.
    pub fn validate_ref(&self, reference: &str, instance: &Value) -> Result<(), ValidationError> {
        let schema = self.resolve_ref(reference).map_err(|e| {
            ValidationError::new(
                "$",
                reference.to_string(),
                format!("unresolvable $ref: {e}"),
            )
        })?;
        self.validate_node(schema, instance, "$", reference, 0)
    }

    /// Validate an instance against a named `$defs` entry.
    pub fn validate_def(&self, def: &str, instance: &Value) -> Result<(), ValidationError> {
        self.validate_ref(&format!("#/$defs/{def}"), instance)
    }

    fn resolve_ref(&self, reference: &str) -> Result<&Value, SchemaError> {
        resolve_pointer(&self.root, reference).map_err(|message| SchemaError::InvalidReference {
            path: "#".into(),
            reference: reference.to_string(),
            message,
        })
    }

    fn check_schema(&self, schema: &Value, path: &str) -> Result<(), SchemaError> {
        match schema {
            Value::Bool(_) => Ok(()),
            Value::Object(map) => {
                for (keyword, value) in map {
                    if keyword.starts_with("x-") {
                        continue;
                    }
                    if !SUPPORTED_KEYWORDS.contains(&keyword.as_str()) {
                        return Err(SchemaError::UnsupportedKeyword {
                            path: path.to_string(),
                            keyword: keyword.clone(),
                        });
                    }
                    let child_path = format!("{path}/{keyword}");
                    match keyword.as_str() {
                        "$schema" => {
                            let value = value.as_str().ok_or_else(|| {
                                invalid_schema(&child_path, "$schema must be a string")
                            })?;
                            if path == "#" && value != DRAFT_2020_12 {
                                return Err(invalid_schema(
                                    &child_path,
                                    format!("expected Draft 2020-12, got {value}"),
                                ));
                            }
                        }
                        "$id" => {
                            expect_string(&child_path, "$id", value)?;
                        }
                        "$ref" => {
                            let reference = expect_string(&child_path, "$ref", value)?;
                            resolve_pointer(&self.root, reference).map_err(|e| {
                                SchemaError::InvalidReference {
                                    path: child_path.clone(),
                                    reference: reference.to_string(),
                                    message: e.to_string(),
                                }
                            })?;
                        }
                        "$defs" => {
                            let defs = value.as_object().ok_or_else(|| {
                                invalid_schema(&child_path, "$defs must be an object")
                            })?;
                            for (name, subschema) in defs {
                                self.check_schema(
                                    subschema,
                                    &format!("{child_path}/{}", escape_pointer(name)),
                                )?;
                            }
                        }
                        "type" => check_type_keyword(&child_path, value)?,
                        "enum" => {
                            let options = value.as_array().ok_or_else(|| {
                                invalid_schema(&child_path, "enum must be an array")
                            })?;
                            if options.is_empty() {
                                return Err(invalid_schema(&child_path, "enum must not be empty"));
                            }
                        }
                        "const" | "default" | "examples" | "title" | "description" | "$comment"
                        | "deprecated" | "readOnly" | "writeOnly" => {}
                        "properties" => {
                            let properties = value.as_object().ok_or_else(|| {
                                invalid_schema(&child_path, "properties must be an object")
                            })?;
                            for (name, subschema) in properties {
                                self.check_schema(
                                    subschema,
                                    &format!("{child_path}/{}", escape_pointer(name)),
                                )?;
                            }
                        }
                        "required" => {
                            let required = value.as_array().ok_or_else(|| {
                                invalid_schema(&child_path, "required must be an array")
                            })?;
                            if !required.iter().all(Value::is_string) {
                                return Err(invalid_schema(
                                    &child_path,
                                    "required must contain only strings",
                                ));
                            }
                        }
                        "additionalProperties" | "items" | "not" | "if" | "then" | "else" => {
                            if keyword == "items" && value.is_array() {
                                return Err(SchemaError::UnsupportedKeyword {
                                    path: child_path,
                                    keyword: "items[] (use prefixItems)".into(),
                                });
                            }
                            self.check_schema(value, &child_path)?;
                        }
                        "prefixItems" | "allOf" | "anyOf" | "oneOf" => {
                            let schemas = value.as_array().ok_or_else(|| {
                                invalid_schema(&child_path, format!("{keyword} must be an array"))
                            })?;
                            if schemas.is_empty() {
                                return Err(invalid_schema(
                                    &child_path,
                                    format!("{keyword} must not be empty"),
                                ));
                            }
                            for (index, subschema) in schemas.iter().enumerate() {
                                self.check_schema(subschema, &format!("{child_path}/{index}"))?;
                            }
                        }
                        "dependentSchemas" => {
                            let schemas = value.as_object().ok_or_else(|| {
                                invalid_schema(&child_path, "dependentSchemas must be an object")
                            })?;
                            for (name, subschema) in schemas {
                                self.check_schema(
                                    subschema,
                                    &format!("{child_path}/{}", escape_pointer(name)),
                                )?;
                            }
                        }
                        "minimum" | "maximum" | "exclusiveMinimum" | "exclusiveMaximum" => {
                            if !value.is_number() {
                                return Err(invalid_schema(
                                    &child_path,
                                    format!("{keyword} must be a number"),
                                ));
                            }
                        }
                        "minLength" | "maxLength" | "minItems" | "maxItems" | "minProperties"
                        | "maxProperties" => {
                            if value.as_u64().is_none() {
                                return Err(invalid_schema(
                                    &child_path,
                                    format!("{keyword} must be a non-negative integer"),
                                ));
                            }
                        }
                        "uniqueItems" => {
                            if !value.is_boolean() {
                                return Err(invalid_schema(
                                    &child_path,
                                    "uniqueItems must be a boolean",
                                ));
                            }
                        }
                        "pattern" => {
                            let pattern = expect_string(&child_path, "pattern", value)?;
                            parse_pattern(pattern).map_err(|message| {
                                SchemaError::InvalidPattern {
                                    path: child_path.clone(),
                                    pattern: pattern.to_string(),
                                    message,
                                }
                            })?;
                        }
                        "format" => {
                            let format = expect_string(&child_path, "format", value)?;
                            if !SUPPORTED_FORMATS.contains(&format) {
                                return Err(SchemaError::UnsupportedFormat {
                                    path: child_path,
                                    format: format.to_string(),
                                });
                            }
                        }
                        _ => unreachable!("keyword checked against SUPPORTED_KEYWORDS"),
                    }
                }
                Ok(())
            }
            _ => Err(invalid_schema(path, "schema must be an object or boolean")),
        }
    }

    fn validate_node(
        &self,
        schema: &Value,
        instance: &Value,
        instance_path: &str,
        schema_path: &str,
        depth: usize,
    ) -> Result<(), ValidationError> {
        if depth > MAX_DEPTH {
            return Err(ValidationError::new(
                instance_path,
                schema_path,
                "schema recursion limit exceeded",
            ));
        }
        match schema {
            Value::Bool(true) => Ok(()),
            Value::Bool(false) => Err(ValidationError::new(
                instance_path,
                schema_path,
                "value is rejected by boolean schema false",
            )),
            Value::Object(map) => {
                if let Some(reference) = map.get("$ref").and_then(Value::as_str) {
                    let target = self.resolve_ref(reference).map_err(|e| {
                        ValidationError::new(
                            instance_path,
                            schema_path,
                            format!("unresolvable $ref {reference}: {e}"),
                        )
                    })?;
                    self.validate_node(target, instance, instance_path, reference, depth + 1)?;
                }

                if let Some(type_schema) = map.get("type") {
                    if !matches_type(type_schema, instance) {
                        return Err(ValidationError::new(
                            instance_path,
                            schema_path,
                            format!(
                                "expected type {}, got {}",
                                describe_types(type_schema),
                                json_type(instance)
                            ),
                        ));
                    }
                }

                if let Some(options) = map.get("enum").and_then(Value::as_array) {
                    if !options.iter().any(|option| json_equal(option, instance)) {
                        return Err(ValidationError::new(
                            instance_path,
                            schema_path,
                            "value is not one of the enum options",
                        ));
                    }
                }

                if let Some(expected) = map.get("const") {
                    if !json_equal(expected, instance) {
                        return Err(ValidationError::new(
                            instance_path,
                            schema_path,
                            "value does not match const",
                        ));
                    }
                }

                if let Some(number) = value_as_number(instance) {
                    check_number_constraints(map, number, instance_path, schema_path)?;
                }
                if let Some(text) = instance.as_str() {
                    check_string_constraints(map, text, instance_path, schema_path)?;
                }
                if let Some(items) = instance.as_array() {
                    self.check_array_constraints(map, items, instance_path, schema_path, depth)?;
                }
                if let Some(object) = instance.as_object() {
                    self.check_object_constraints(map, object, instance_path, schema_path, depth)?;
                }

                if let Some(schemas) = map.get("allOf").and_then(Value::as_array) {
                    for (index, subschema) in schemas.iter().enumerate() {
                        let child = format!("{schema_path}/allOf/{index}");
                        self.validate_node(subschema, instance, instance_path, &child, depth + 1)?;
                    }
                }
                if let Some(schemas) = map.get("anyOf").and_then(Value::as_array) {
                    let mut last_error = None;
                    let mut matched = false;
                    for (index, subschema) in schemas.iter().enumerate() {
                        let child = format!("{schema_path}/anyOf/{index}");
                        match self.validate_node(
                            subschema,
                            instance,
                            instance_path,
                            &child,
                            depth + 1,
                        ) {
                            Ok(()) => {
                                matched = true;
                                break;
                            }
                            Err(error) => last_error = Some(error),
                        }
                    }
                    if !matched {
                        return Err(ValidationError::new(
                            instance_path,
                            schema_path,
                            format!(
                                "value matches none of anyOf ({})",
                                last_error
                                    .map(|e| e.message)
                                    .unwrap_or_else(|| "no branches".into())
                            ),
                        ));
                    }
                }
                if let Some(schemas) = map.get("oneOf").and_then(Value::as_array) {
                    let mut matches = 0usize;
                    for (index, subschema) in schemas.iter().enumerate() {
                        let child = format!("{schema_path}/oneOf/{index}");
                        if self
                            .validate_node(subschema, instance, instance_path, &child, depth + 1)
                            .is_ok()
                        {
                            matches += 1;
                        }
                    }
                    if matches != 1 {
                        return Err(ValidationError::new(
                            instance_path,
                            schema_path,
                            format!("value matches {matches} oneOf branches (expected exactly 1)"),
                        ));
                    }
                }
                if let Some(subschema) = map.get("not") {
                    let child = format!("{schema_path}/not");
                    if self
                        .validate_node(subschema, instance, instance_path, &child, depth + 1)
                        .is_ok()
                    {
                        return Err(ValidationError::new(
                            instance_path,
                            schema_path,
                            "value must not match 'not' schema",
                        ));
                    }
                }
                if let Some(condition) = map.get("if") {
                    let condition_path = format!("{schema_path}/if");
                    let condition_matches = self
                        .validate_node(
                            condition,
                            instance,
                            instance_path,
                            &condition_path,
                            depth + 1,
                        )
                        .is_ok();
                    let branch = if condition_matches {
                        map.get("then").map(|s| ("then", s))
                    } else {
                        map.get("else").map(|s| ("else", s))
                    };
                    if let Some((name, subschema)) = branch {
                        let child = format!("{schema_path}/{name}");
                        self.validate_node(subschema, instance, instance_path, &child, depth + 1)?;
                    }
                }
                Ok(())
            }
            _ => Err(ValidationError::new(
                instance_path,
                schema_path,
                "schema node is not an object or boolean",
            )),
        }
    }

    fn check_array_constraints(
        &self,
        map: &serde_json::Map<String, Value>,
        items: &[Value],
        instance_path: &str,
        schema_path: &str,
        depth: usize,
    ) -> Result<(), ValidationError> {
        if let Some(min) = map.get("minItems").and_then(Value::as_u64) {
            if (items.len() as u64) < min {
                return Err(ValidationError::new(
                    instance_path,
                    schema_path,
                    format!("array has {} items, minimum is {min}", items.len()),
                ));
            }
        }
        if let Some(max) = map.get("maxItems").and_then(Value::as_u64) {
            if (items.len() as u64) > max {
                return Err(ValidationError::new(
                    instance_path,
                    schema_path,
                    format!("array has {} items, maximum is {max}", items.len()),
                ));
            }
        }
        if map.get("uniqueItems").and_then(Value::as_bool) == Some(true) {
            for i in 0..items.len() {
                for j in (i + 1)..items.len() {
                    if json_equal(&items[i], &items[j]) {
                        return Err(ValidationError::new(
                            instance_path,
                            schema_path,
                            format!("array items {i} and {j} are not unique"),
                        ));
                    }
                }
            }
        }
        let prefix = map.get("prefixItems").and_then(Value::as_array);
        let prefix_len = prefix.map(Vec::len).unwrap_or(0);
        if let Some(prefix) = prefix {
            for (index, subschema) in prefix.iter().enumerate().take(items.len()) {
                let child_instance = format!("{instance_path}[{index}]");
                let child_schema = format!("{schema_path}/prefixItems/{index}");
                self.validate_node(
                    subschema,
                    &items[index],
                    &child_instance,
                    &child_schema,
                    depth + 1,
                )?;
            }
        }
        if let Some(item_schema) = map.get("items") {
            for (index, item) in items.iter().enumerate().skip(prefix_len) {
                let child_instance = format!("{instance_path}[{index}]");
                let child_schema = format!("{schema_path}/items");
                self.validate_node(item_schema, item, &child_instance, &child_schema, depth + 1)?;
            }
        }
        Ok(())
    }

    fn check_object_constraints(
        &self,
        map: &serde_json::Map<String, Value>,
        object: &serde_json::Map<String, Value>,
        instance_path: &str,
        schema_path: &str,
        depth: usize,
    ) -> Result<(), ValidationError> {
        if let Some(min) = map.get("minProperties").and_then(Value::as_u64) {
            if (object.len() as u64) < min {
                return Err(ValidationError::new(
                    instance_path,
                    schema_path,
                    format!("object has {} properties, minimum is {min}", object.len()),
                ));
            }
        }
        if let Some(max) = map.get("maxProperties").and_then(Value::as_u64) {
            if (object.len() as u64) > max {
                return Err(ValidationError::new(
                    instance_path,
                    schema_path,
                    format!("object has {} properties, maximum is {max}", object.len()),
                ));
            }
        }
        if let Some(required) = map.get("required").and_then(Value::as_array) {
            for key in required.iter().filter_map(Value::as_str) {
                if !object.contains_key(key) {
                    return Err(ValidationError::new(
                        format!("{instance_path}.{key}"),
                        schema_path,
                        "required property is missing",
                    ));
                }
            }
        }
        let properties = map.get("properties").and_then(Value::as_object);
        if let Some(properties) = properties {
            for (key, subschema) in properties {
                if let Some(value) = object.get(key) {
                    let child_instance = format!("{instance_path}.{key}");
                    let child_schema = format!("{schema_path}/properties/{}", escape_pointer(key));
                    self.validate_node(
                        subschema,
                        value,
                        &child_instance,
                        &child_schema,
                        depth + 1,
                    )?;
                }
            }
        }
        if let Some(additional) = map.get("additionalProperties") {
            for (key, value) in object {
                if properties.is_some_and(|props| props.contains_key(key)) {
                    continue;
                }
                let child_instance = format!("{instance_path}.{key}");
                let child_schema = format!("{schema_path}/additionalProperties");
                match additional {
                    Value::Bool(true) => {}
                    Value::Bool(false) => {
                        return Err(ValidationError::new(
                            child_instance,
                            schema_path,
                            format!("additional property '{key}' is not allowed"),
                        ));
                    }
                    _ => self.validate_node(
                        additional,
                        value,
                        &child_instance,
                        &child_schema,
                        depth + 1,
                    )?,
                }
            }
        }
        if let Some(dependent) = map.get("dependentSchemas").and_then(Value::as_object) {
            for (key, subschema) in dependent {
                if object.contains_key(key) {
                    let child_schema =
                        format!("{schema_path}/dependentSchemas/{}", escape_pointer(key));
                    let current = Value::Object(object.clone());
                    self.validate_node(
                        subschema,
                        &current,
                        instance_path,
                        &child_schema,
                        depth + 1,
                    )?;
                }
            }
        }
        Ok(())
    }
}

fn check_number_constraints(
    map: &serde_json::Map<String, Value>,
    number: f64,
    instance_path: &str,
    schema_path: &str,
) -> Result<(), ValidationError> {
    if let Some(min) = map.get("minimum").and_then(Value::as_f64) {
        if number < min {
            return Err(ValidationError::new(
                instance_path,
                schema_path,
                format!("number {number} is below minimum {min}"),
            ));
        }
    }
    if let Some(max) = map.get("maximum").and_then(Value::as_f64) {
        if number > max {
            return Err(ValidationError::new(
                instance_path,
                schema_path,
                format!("number {number} is above maximum {max}"),
            ));
        }
    }
    if let Some(min) = map.get("exclusiveMinimum").and_then(Value::as_f64) {
        if number <= min {
            return Err(ValidationError::new(
                instance_path,
                schema_path,
                format!("number {number} must be greater than {min}"),
            ));
        }
    }
    if let Some(max) = map.get("exclusiveMaximum").and_then(Value::as_f64) {
        if number >= max {
            return Err(ValidationError::new(
                instance_path,
                schema_path,
                format!("number {number} must be less than {max}"),
            ));
        }
    }
    Ok(())
}

fn check_string_constraints(
    map: &serde_json::Map<String, Value>,
    text: &str,
    instance_path: &str,
    schema_path: &str,
) -> Result<(), ValidationError> {
    let length = text.chars().count() as u64;
    if let Some(min) = map.get("minLength").and_then(Value::as_u64) {
        if length < min {
            return Err(ValidationError::new(
                instance_path,
                schema_path,
                format!("string length {length} is below minLength {min}"),
            ));
        }
    }
    if let Some(max) = map.get("maxLength").and_then(Value::as_u64) {
        if length > max {
            return Err(ValidationError::new(
                instance_path,
                schema_path,
                format!("string length {length} is above maxLength {max}"),
            ));
        }
    }
    if let Some(pattern) = map.get("pattern").and_then(Value::as_str) {
        let ast = parse_pattern(pattern).map_err(|message| {
            ValidationError::new(
                instance_path,
                schema_path,
                format!("invalid pattern '{pattern}': {message}"),
            )
        })?;
        match regex_matches(&ast, text) {
            Ok(true) => {}
            Ok(false) => {
                return Err(ValidationError::new(
                    instance_path,
                    schema_path,
                    format!("string does not match pattern '{pattern}'"),
                ))
            }
            Err(()) => {
                return Err(ValidationError::new(
                    instance_path,
                    schema_path,
                    format!("pattern '{pattern}' exceeded the evaluation bound"),
                ))
            }
        }
    }
    if let Some(format) = map.get("format").and_then(Value::as_str) {
        if !format_matches(format, text) {
            return Err(ValidationError::new(
                instance_path,
                schema_path,
                format!("string does not satisfy format '{format}'"),
            ));
        }
    }
    Ok(())
}

fn check_root(schema: &Value) -> Result<(), SchemaError> {
    let object = match schema {
        Value::Bool(_) => return Ok(()),
        Value::Object(object) => object,
        _ => {
            return Err(invalid_schema(
                "#",
                "schema root must be an object or boolean",
            ))
        }
    };
    if let Some(value) = object.get("$schema") {
        let value = value
            .as_str()
            .ok_or_else(|| invalid_schema("#/$schema", "$schema must be a string"))?;
        if value != DRAFT_2020_12 {
            return Err(invalid_schema(
                "#/$schema",
                format!("expected {DRAFT_2020_12}, got {value}"),
            ));
        }
    }
    Ok(())
}

fn check_type_keyword(path: &str, value: &Value) -> Result<(), SchemaError> {
    const TYPES: &[&str] = &[
        "array", "boolean", "integer", "null", "number", "object", "string",
    ];
    let check = |name: &str| {
        if TYPES.contains(&name) {
            Ok(())
        } else {
            Err(invalid_schema(path, format!("unsupported type '{name}'")))
        }
    };
    match value {
        Value::String(name) => check(name),
        Value::Array(names) => {
            if names.is_empty() {
                return Err(invalid_schema(path, "type array must not be empty"));
            }
            for name in names {
                let Some(name) = name.as_str() else {
                    return Err(invalid_schema(path, "type array must contain only strings"));
                };
                check(name)?;
            }
            Ok(())
        }
        _ => Err(invalid_schema(
            path,
            "type must be a string or array of strings",
        )),
    }
}

fn expect_string<'a>(path: &str, keyword: &str, value: &'a Value) -> Result<&'a str, SchemaError> {
    value
        .as_str()
        .ok_or_else(|| invalid_schema(path, format!("{keyword} must be a string")))
}

fn invalid_schema(path: &str, message: impl Into<String>) -> SchemaError {
    SchemaError::InvalidSchema {
        path: path.to_string(),
        message: message.into(),
    }
}

fn matches_type(type_schema: &Value, instance: &Value) -> bool {
    match type_schema {
        Value::String(name) => instance_has_type(name, instance),
        Value::Array(names) => names
            .iter()
            .filter_map(Value::as_str)
            .any(|name| instance_has_type(name, instance)),
        _ => false,
    }
}

fn instance_has_type(name: &str, instance: &Value) -> bool {
    match name {
        "null" => instance.is_null(),
        "boolean" => instance.is_boolean(),
        "object" => instance.is_object(),
        "array" => instance.is_array(),
        "number" => instance.is_number(),
        "integer" => value_as_number(instance).is_some_and(|n| n.fract() == 0.0),
        "string" => instance.is_string(),
        _ => false,
    }
}

fn describe_types(type_schema: &Value) -> String {
    match type_schema {
        Value::String(name) => name.clone(),
        Value::Array(names) => names
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("|"),
        _ => "?".into(),
    }
}

fn json_type(instance: &Value) -> &'static str {
    match instance {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(number) => {
            if number.as_f64().is_some_and(|n| n.fract() == 0.0) {
                "integer"
            } else {
                "number"
            }
        }
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn value_as_number(instance: &Value) -> Option<f64> {
    instance.as_f64().filter(|n| n.is_finite())
}

fn json_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => match (a.as_f64(), b.as_f64()) {
            (Some(a), Some(b)) => a == b,
            _ => a == b,
        },
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| json_equal(x, y))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| json_equal(value, other)))
        }
        _ => left == right,
    }
}

fn resolve_pointer<'a>(root: &'a Value, reference: &str) -> Result<&'a Value, String> {
    let Some(pointer) = reference.strip_prefix('#') else {
        return Err("only local references starting with '#' are supported".into());
    };
    if pointer.is_empty() {
        return Ok(root);
    }
    if !pointer.starts_with('/') {
        return Err("fragment must be a JSON pointer starting with '/'".into());
    }
    let mut current = root;
    for raw in pointer[1..].split('/') {
        let token = raw.replace("~1", "/").replace("~0", "~");
        current = match current {
            Value::Object(map) => map
                .get(&token)
                .ok_or_else(|| format!("object key '{token}' not found"))?,
            Value::Array(items) => {
                let index = token
                    .parse::<usize>()
                    .map_err(|_| format!("invalid array index '{token}'"))?;
                items
                    .get(index)
                    .ok_or_else(|| format!("array index {index} out of bounds"))?
            }
            _ => return Err(format!("cannot descend into scalar at '{token}'")),
        };
    }
    Ok(current)
}

fn escape_pointer(token: &str) -> String {
    token.replace('~', "~0").replace('/', "~1")
}

fn format_matches(format: &str, text: &str) -> bool {
    match format {
        "uuid" => is_uuid(text),
        "date-time" => is_date_time(text),
        "uri" => is_uri(text),
        "email" => is_email(text),
        "hostname" => is_hostname(text),
        "ipv4" => is_ipv4(text),
        "regex" => parse_pattern(text).is_ok(),
        _ => false,
    }
}

fn is_uuid(text: &str) -> bool {
    if text.len() != 36 {
        return false;
    }
    text.bytes().enumerate().all(|(index, byte)| match index {
        8 | 13 | 18 | 23 => byte == b'-',
        _ => byte.is_ascii_hexdigit(),
    })
}

fn is_date_time(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() < 20 {
        return false;
    }
    if !bytes[..4].iter().all(u8::is_ascii_digit)
        || bytes[4] != b'-'
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || bytes[7] != b'-'
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
        || !matches!(bytes[10], b'T' | b't' | b' ')
        || !bytes[11..13].iter().all(u8::is_ascii_digit)
        || bytes[13] != b':'
        || !bytes[14..16].iter().all(u8::is_ascii_digit)
        || bytes[16] != b':'
        || !bytes[17..19].iter().all(u8::is_ascii_digit)
    {
        return false;
    }
    let month = parse_two(&bytes[5..7]);
    let day = parse_two(&bytes[8..10]);
    let hour = parse_two(&bytes[11..13]);
    let minute = parse_two(&bytes[14..16]);
    let second = parse_two(&bytes[17..19]);
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return false;
    }
    let mut rest = &bytes[19..];
    if rest.first() == Some(&b'.') {
        rest = &rest[1..];
        let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
        if digits == 0 {
            return false;
        }
        rest = &rest[digits..];
    }
    match rest {
        [b'Z'] | [b'z'] => true,
        [sign, h1, h2, b':', m1, m2]
            if matches!(sign, b'+' | b'-')
                && h1.is_ascii_digit()
                && h2.is_ascii_digit()
                && m1.is_ascii_digit()
                && m2.is_ascii_digit() =>
        {
            let offset_hours = parse_two(&[*h1, *h2]);
            let offset_minutes = parse_two(&[*m1, *m2]);
            offset_hours <= 23 && offset_minutes <= 59
        }
        _ => false,
    }
}

fn parse_two(bytes: &[u8]) -> u32 {
    u32::from(bytes[0] - b'0') * 10 + u32::from(bytes[1] - b'0')
}

fn is_uri(text: &str) -> bool {
    if text.is_empty() || text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some(colon) = text.find(':') else {
        return false;
    };
    let scheme = &text[..colon];
    let mut chars = scheme.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

fn is_email(text: &str) -> bool {
    let mut parts = text.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !text.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn is_hostname(text: &str) -> bool {
    if text.is_empty() || text.len() > 253 {
        return false;
    }
    text.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

fn is_ipv4(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 4
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.len() <= 3
                && (part.len() == 1 || !part.starts_with('0'))
                && part.bytes().all(|b| b.is_ascii_digit())
                && part.parse::<u8>().is_ok()
        })
}

// ---------------------------------------------------------------------------
// Bounded regex subset used by JSON Schema `pattern`.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Regex {
    Alternate(Vec<Regex>),
    Sequence(Vec<Regex>),
    Literal(char),
    Any,
    Class(CharClass),
    Repeat {
        node: Box<Regex>,
        min: usize,
        max: Option<usize>,
    },
    StartAnchor,
    EndAnchor,
}

#[derive(Debug, Clone)]
struct CharClass {
    negated: bool,
    items: Vec<ClassItem>,
}

#[derive(Debug, Clone)]
enum ClassItem {
    Char(char),
    Range(char, char),
    Digit,
    NotDigit,
    Word,
    NotWord,
    Space,
    NotSpace,
}

impl CharClass {
    fn matches(&self, ch: char) -> bool {
        let hit = self.items.iter().any(|item| match item {
            ClassItem::Char(expected) => *expected == ch,
            ClassItem::Range(start, end) => (*start..=*end).contains(&ch),
            ClassItem::Digit => ch.is_ascii_digit(),
            ClassItem::NotDigit => !ch.is_ascii_digit(),
            ClassItem::Word => ch.is_ascii_alphanumeric() || ch == '_',
            ClassItem::NotWord => !(ch.is_ascii_alphanumeric() || ch == '_'),
            ClassItem::Space => ch.is_ascii_whitespace(),
            ClassItem::NotSpace => !ch.is_ascii_whitespace(),
        });
        if self.negated {
            !hit
        } else {
            hit
        }
    }
}

struct PatternParser {
    chars: Vec<char>,
    pos: usize,
}

fn parse_pattern(pattern: &str) -> Result<Regex, String> {
    let mut parser = PatternParser {
        chars: pattern.chars().collect(),
        pos: 0,
    };
    let ast = parser.parse_alternate()?;
    if parser.pos != parser.chars.len() {
        return Err(format!("unexpected character at offset {}", parser.pos));
    }
    Ok(ast)
}

impl PatternParser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn parse_alternate(&mut self) -> Result<Regex, String> {
        let mut branches = vec![self.parse_sequence()?];
        while self.peek() == Some('|') {
            self.pos += 1;
            branches.push(self.parse_sequence()?);
        }
        if branches.len() == 1 {
            Ok(branches.pop().expect("one branch"))
        } else {
            Ok(Regex::Alternate(branches))
        }
    }

    fn parse_sequence(&mut self) -> Result<Regex, String> {
        let mut items = Vec::new();
        while let Some(ch) = self.peek() {
            if ch == '|' || ch == ')' {
                break;
            }
            items.push(self.parse_quantified()?);
        }
        match items.len() {
            0 => Ok(Regex::Sequence(Vec::new())),
            1 => Ok(items.pop().expect("one item")),
            _ => Ok(Regex::Sequence(items)),
        }
    }

    fn parse_quantified(&mut self) -> Result<Regex, String> {
        let atom = self.parse_atom()?;
        let quantifier = match self.peek() {
            Some('*') => {
                self.pos += 1;
                Some((0, None))
            }
            Some('+') => {
                self.pos += 1;
                Some((1, None))
            }
            Some('?') => {
                self.pos += 1;
                Some((0, Some(1)))
            }
            Some('{') => Some(self.parse_brace()?),
            _ => None,
        };
        let Some((min, max)) = quantifier else {
            return Ok(atom);
        };
        if self.peek() == Some('?') {
            return Err("lazy quantifiers are not supported".into());
        }
        if let Some(max) = max {
            if min > max {
                return Err("quantifier max is smaller than min".into());
            }
            if max > MAX_REGEX_REPEAT {
                return Err(format!("quantifier bound exceeds {MAX_REGEX_REPEAT}"));
            }
        }
        if min > MAX_REGEX_REPEAT {
            return Err(format!("quantifier bound exceeds {MAX_REGEX_REPEAT}"));
        }
        Ok(Regex::Repeat {
            node: Box::new(atom),
            min,
            max,
        })
    }

    fn parse_brace(&mut self) -> Result<(usize, Option<usize>), String> {
        self.pos += 1; // '{'
        let min = self.parse_digits()?;
        match self.next() {
            Some('}') => Ok((min, Some(min))),
            Some(',') => {
                if self.peek() == Some('}') {
                    self.pos += 1;
                    Ok((min, None))
                } else {
                    let max = self.parse_digits()?;
                    if self.next() != Some('}') {
                        return Err("unterminated quantifier".into());
                    }
                    Ok((min, Some(max)))
                }
            }
            _ => Err("malformed quantifier".into()),
        }
    }

    fn parse_digits(&mut self) -> Result<usize, String> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        if self.pos == start {
            return Err("expected digits in quantifier".into());
        }
        self.chars[start..self.pos]
            .iter()
            .collect::<String>()
            .parse::<usize>()
            .map_err(|_| "quantifier is out of range".into())
    }

    fn parse_atom(&mut self) -> Result<Regex, String> {
        let Some(ch) = self.next() else {
            return Err("unexpected end of pattern".into());
        };
        match ch {
            '(' => {
                if self.peek() == Some('?') {
                    return Err("group constructs '(?' are not supported".into());
                }
                let inner = self.parse_alternate()?;
                if self.next() != Some(')') {
                    return Err("unterminated group".into());
                }
                Ok(inner)
            }
            '[' => self.parse_class(),
            '\\' => self.parse_escape_atom(),
            '.' => Ok(Regex::Any),
            '^' => Ok(Regex::StartAnchor),
            '$' => Ok(Regex::EndAnchor),
            '*' | '+' | '?' | '{' => Err("quantifier without an atom".into()),
            '}' => Err("unmatched '}'".into()),
            other => Ok(Regex::Literal(other)),
        }
    }

    fn parse_escape_atom(&mut self) -> Result<Regex, String> {
        let Some(ch) = self.next() else {
            return Err("trailing backslash".into());
        };
        match ch {
            'd' => Ok(Regex::Class(CharClass {
                negated: false,
                items: vec![ClassItem::Digit],
            })),
            'D' => Ok(Regex::Class(CharClass {
                negated: false,
                items: vec![ClassItem::NotDigit],
            })),
            'w' => Ok(Regex::Class(CharClass {
                negated: false,
                items: vec![ClassItem::Word],
            })),
            'W' => Ok(Regex::Class(CharClass {
                negated: false,
                items: vec![ClassItem::NotWord],
            })),
            's' => Ok(Regex::Class(CharClass {
                negated: false,
                items: vec![ClassItem::Space],
            })),
            'S' => Ok(Regex::Class(CharClass {
                negated: false,
                items: vec![ClassItem::NotSpace],
            })),
            'n' => Ok(Regex::Literal('\n')),
            'r' => Ok(Regex::Literal('\r')),
            't' => Ok(Regex::Literal('\t')),
            other if !other.is_ascii_alphanumeric() => Ok(Regex::Literal(other)),
            other => Err(format!("unsupported escape '\\{other}'")),
        }
    }

    fn parse_class(&mut self) -> Result<Regex, String> {
        let negated = if self.peek() == Some('^') {
            self.pos += 1;
            true
        } else {
            false
        };
        let mut items = Vec::new();
        let mut closed = false;
        while let Some(ch) = self.next() {
            if ch == ']' {
                closed = true;
                break;
            }
            let start = self.parse_class_item(ch)?;
            if self.peek() == Some('-') && self.chars.get(self.pos + 1).copied() != Some(']') {
                self.pos += 1;
                let Some(end_ch) = self.next() else {
                    return Err("unterminated character class".into());
                };
                let end = self.parse_class_item(end_ch)?;
                match (start, end) {
                    (ClassItem::Char(a), ClassItem::Char(b)) => {
                        if a > b {
                            return Err("character class range is reversed".into());
                        }
                        items.push(ClassItem::Range(a, b));
                    }
                    _ => return Err("character class ranges need literal endpoints".into()),
                }
            } else {
                items.push(start);
            }
        }
        if !closed {
            return Err("unterminated character class".into());
        }
        if items.is_empty() {
            return Err("empty character class".into());
        }
        Ok(Regex::Class(CharClass { negated, items }))
    }

    fn parse_class_item(&mut self, ch: char) -> Result<ClassItem, String> {
        if ch != '\\' {
            return Ok(ClassItem::Char(ch));
        }
        let Some(escaped) = self.next() else {
            return Err("trailing backslash in character class".into());
        };
        match escaped {
            'd' => Ok(ClassItem::Digit),
            'D' => Ok(ClassItem::NotDigit),
            'w' => Ok(ClassItem::Word),
            'W' => Ok(ClassItem::NotWord),
            's' => Ok(ClassItem::Space),
            'S' => Ok(ClassItem::NotSpace),
            'n' => Ok(ClassItem::Char('\n')),
            'r' => Ok(ClassItem::Char('\r')),
            't' => Ok(ClassItem::Char('\t')),
            other if !other.is_ascii_alphanumeric() => Ok(ClassItem::Char(other)),
            other => Err(format!("unsupported class escape '\\{other}'")),
        }
    }
}

struct MatchBudget {
    remaining: usize,
}

impl MatchBudget {
    fn spend(&mut self) -> Result<(), ()> {
        if self.remaining == 0 {
            Err(())
        } else {
            self.remaining -= 1;
            Ok(())
        }
    }
}

fn regex_matches(ast: &Regex, text: &str) -> Result<bool, ()> {
    let chars: Vec<char> = text.chars().collect();
    let mut budget = MatchBudget {
        remaining: MAX_REGEX_STEPS,
    };
    let start_positions: Vec<usize> = if starts_anchored(ast) {
        vec![0]
    } else {
        (0..=chars.len()).collect()
    };
    for start in start_positions {
        let hits = match_ast(ast, &chars, start, &mut budget)?;
        if !hits.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn starts_anchored(ast: &Regex) -> bool {
    match ast {
        Regex::StartAnchor => true,
        Regex::Sequence(items) => items.first().is_some_and(starts_anchored),
        Regex::Alternate(branches) => !branches.is_empty() && branches.iter().all(starts_anchored),
        _ => false,
    }
}

fn match_ast(
    ast: &Regex,
    chars: &[char],
    pos: usize,
    budget: &mut MatchBudget,
) -> Result<Vec<usize>, ()> {
    budget.spend()?;
    match ast {
        Regex::Alternate(branches) => {
            let mut out = Vec::new();
            for branch in branches {
                out.extend(match_ast(branch, chars, pos, budget)?);
            }
            dedup_positions(&mut out);
            Ok(out)
        }
        Regex::Sequence(items) => {
            let mut current = vec![pos];
            for item in items {
                let mut next = Vec::new();
                for &at in &current {
                    next.extend(match_ast(item, chars, at, budget)?);
                }
                dedup_positions(&mut next);
                if next.is_empty() {
                    return Ok(Vec::new());
                }
                current = next;
            }
            Ok(current)
        }
        Regex::Literal(expected) => {
            if chars.get(pos) == Some(expected) {
                Ok(vec![pos + 1])
            } else {
                Ok(Vec::new())
            }
        }
        Regex::Any => {
            if chars.get(pos).is_some_and(|c| !matches!(c, '\n' | '\r')) {
                Ok(vec![pos + 1])
            } else {
                Ok(Vec::new())
            }
        }
        Regex::Class(class) => {
            if chars.get(pos).is_some_and(|c| class.matches(*c)) {
                Ok(vec![pos + 1])
            } else {
                Ok(Vec::new())
            }
        }
        Regex::StartAnchor => {
            if pos == 0 {
                Ok(vec![pos])
            } else {
                Ok(Vec::new())
            }
        }
        Regex::EndAnchor => {
            if pos == chars.len() {
                Ok(vec![pos])
            } else {
                Ok(Vec::new())
            }
        }
        Regex::Repeat { node, min, max } => {
            let cap = chars
                .len()
                .saturating_add(1)
                .max(*min)
                .min(MAX_REGEX_REPEAT);
            let limit = max.map(|m| m.min(cap)).unwrap_or(cap);
            let mut results = Vec::new();
            if *min == 0 {
                results.push(pos);
            }
            let mut current = vec![pos];
            for count in 1..=limit {
                let mut next = Vec::new();
                for &at in &current {
                    next.extend(match_ast(node, chars, at, budget)?);
                }
                dedup_positions(&mut next);
                if next.is_empty() {
                    break;
                }
                if count >= *min {
                    results.extend(next.iter().copied());
                }
                if count >= *min && next == current {
                    break;
                }
                current = next;
            }
            dedup_positions(&mut results);
            Ok(results)
        }
    }
}

fn dedup_positions(positions: &mut Vec<usize>) {
    positions.sort_unstable();
    positions.dedup();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn validator(schema: serde_json::Value) -> SchemaValidator {
        SchemaValidator::new(&schema).unwrap()
    }

    #[test]
    fn validates_schema_metadata_and_rejects_unknown_keywords() {
        assert_eq!(
            validator(json!({"$schema": DRAFT_2020_12, "type": "string"}))
                .validate(&json!("ok"))
                .unwrap(),
            ()
        );
        let err =
            SchemaValidator::new(&json!({"$schema": "https://json-schema.org/draft-07/schema#"}))
                .unwrap_err();
        assert!(matches!(err, SchemaError::InvalidSchema { .. }));
        let err = SchemaValidator::new(&json!({"type": "object", "contains": {}})).unwrap_err();
        assert_eq!(
            err,
            SchemaError::UnsupportedKeyword {
                path: "#".into(),
                keyword: "contains".into()
            }
        );
        let err = SchemaValidator::new(
            &json!({"type": "object", "properties": {"a": {"unevaluatedProperties": false}}}),
        )
        .unwrap_err();
        assert!(matches!(err, SchemaError::UnsupportedKeyword { .. }));
        let err =
            SchemaValidator::new(&json!({"$ref": "https://example.com/schema.json"})).unwrap_err();
        assert!(matches!(err, SchemaError::InvalidReference { .. }));
        let err = SchemaValidator::new(&json!({"format": "unknown-format"})).unwrap_err();
        assert_eq!(
            err,
            SchemaError::UnsupportedFormat {
                path: "#/format".into(),
                format: "unknown-format".into()
            }
        );
        let err = SchemaValidator::new(&json!({"pattern": "(?=lookahead)"})).unwrap_err();
        assert!(matches!(err, SchemaError::InvalidPattern { .. }));
    }

    #[test]
    fn validates_types_objects_arrays_and_constraints() {
        let schema = json!({
            "type": "object",
            "required": ["name", "count"],
            "additionalProperties": false,
            "properties": {
                "name": {"type": "string", "minLength": 2, "maxLength": 5, "pattern": "^[a-z]+$"},
                "count": {"type": "integer", "minimum": 1, "maximum": 3, "exclusiveMinimum": 0},
                "tags": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": 2,
                    "uniqueItems": true,
                    "items": {"type": "string"}
                },
                "choice": {"enum": ["a", "b", 1]},
                "fixed": {"const": true},
                "nested": {
                    "type": "object",
                    "properties": {"x": {"type": "number"}},
                    "additionalProperties": {"type": "string"}
                }
            }
        });
        let v = validator(schema);
        assert!(v
            .validate(&json!({
                "name": "abc",
                "count": 2,
                "tags": ["a", "b"],
                "choice": "a",
                "fixed": true,
                "nested": {"x": 1.5, "extra": "ok"}
            }))
            .is_ok());
        assert!(v.validate(&json!({"name": "abc"})).is_err());
        assert!(v
            .validate(&json!({"name": "abc", "count": 2, "extra": 1}))
            .is_err());
        assert!(v.validate(&json!({"name": "a", "count": 2})).is_err());
        assert!(v.validate(&json!({"name": "abcdef", "count": 2})).is_err());
        assert!(v.validate(&json!({"name": "ABC", "count": 2})).is_err());
        assert!(v.validate(&json!({"name": "abc", "count": 4})).is_err());
        assert!(v.validate(&json!({"name": "abc", "count": 0})).is_err());
        assert!(v.validate(&json!({"name": "abc", "count": 2.5})).is_err());
        assert!(v
            .validate(&json!({"name": "abc", "count": 2, "tags": []}))
            .is_err());
        assert!(v
            .validate(&json!({"name": "abc", "count": 2, "tags": ["a", "a"]}))
            .is_err());
        assert!(v
            .validate(&json!({"name": "abc", "count": 2, "choice": "c"}))
            .is_err());
        assert!(v
            .validate(&json!({"name": "abc", "count": 2, "fixed": false}))
            .is_err());
        assert!(v
            .validate(&json!({"name": "abc", "count": 2, "nested": {"extra": 1}}))
            .is_err());
        // Draft 2020-12 treats a number with a zero fraction as an integer.
        assert!(v.validate(&json!({"name": "abc", "count": 2.0})).is_ok());
    }

    #[test]
    fn validates_combinators_conditionals_and_dependencies() {
        let v = validator(json!({
            "$defs": {
                "base": {"type": "object", "required": ["kind"], "properties": {"kind": {"type": "string"}}}
            },
            "$ref": "#/$defs/base",
            "properties": {
                "kind": {"type": "string"},
                "value": true
            },
            "allOf": [{"required": ["kind"]}],
            "anyOf": [{"properties": {"kind": {"const": "a"}}}, {"properties": {"kind": {"const": "b"}}}],
            "not": {"properties": {"forbidden": {"const": true}}, "required": ["forbidden"]},
            "if": {"properties": {"kind": {"const": "a"}}, "required": ["kind"]},
            "then": {"required": ["value"]},
            "else": {"properties": {"other": {"type": "boolean"}}},
            "dependentSchemas": {
                "value": {
                    "required": ["kind"],
                    "properties": {"kind": {"enum": ["a", "b"]}}
                }
            }
        }));
        assert!(v.validate(&json!({"kind": "a", "value": 1})).is_ok());
        assert!(v.validate(&json!({"kind": "a"})).is_err());
        assert!(v.validate(&json!({"kind": "b", "other": "no"})).is_err());
        assert!(v.validate(&json!({"kind": "b", "other": true})).is_ok());
        assert!(v.validate(&json!({"kind": "c"})).is_err());
        assert!(v
            .validate(&json!({"kind": "a", "value": 1, "forbidden": true}))
            .is_err());

        let one = validator(json!({
            "oneOf": [
                {"required": ["only"]},
                {"required": ["other"]}
            ]
        }));
        assert!(one.validate(&json!({"only": 1})).is_ok());
        assert!(one.validate(&json!({"other": 1})).is_ok());
        assert!(one.validate(&json!({"only": 1, "other": 1})).is_err());
        assert!(one.validate(&json!({})).is_err());
    }

    #[test]
    fn validates_prefix_items_and_property_counts() {
        let v = validator(json!({
            "type": "array",
            "prefixItems": [
                {"type": "integer", "minimum": 0},
                {"type": "string", "pattern": "^x+$"}
            ],
            "items": {"type": "boolean"},
            "maxItems": 4
        }));
        assert!(v.validate(&json!([1, "xxx", true])).is_ok());
        assert!(v.validate(&json!([-1, "xxx"])).is_err());
        assert!(v.validate(&json!([1, "no"])).is_err());
        assert!(v.validate(&json!([1, "xx", 3])).is_err());
        assert!(v.validate(&json!([1, "xx", true, true, true])).is_err());

        let v = validator(json!({"type": "object", "minProperties": 1, "maxProperties": 2}));
        assert!(v.validate(&json!({"a": 1})).is_ok());
        assert!(v.validate(&json!({})).is_err());
        assert!(v.validate(&json!({"a": 1, "b": 2, "c": 3})).is_err());
    }

    #[test]
    fn validates_boolean_schemas_and_root_refs() {
        let v = validator(json!({
            "$defs": {"yes": true, "no": false},
            "type": "object",
            "properties": {"a": {"$ref": "#/$defs/yes"}, "b": {"$ref": "#/$defs/no"}}
        }));
        assert!(v.validate(&json!({"a": 1})).is_ok());
        assert!(v.validate(&json!({"b": 1})).is_err());
        assert!(v.validate_def("yes", &json!(null)).is_ok());
        assert!(v.validate_def("no", &json!(null)).is_err());

        assert!(validator(json!(true)).validate(&json!(null)).is_ok());
        assert!(validator(json!(false)).validate(&json!(null)).is_err());
    }

    #[test]
    fn validates_patterns_with_anchors_search_and_classes() {
        let anchored = validator(json!({"type": "string", "pattern": "^[A-Za-z0-9_-]{1,4}$"}));
        assert!(anchored.validate(&json!("ab_1")).is_ok());
        assert!(anchored.validate(&json!("abcde")).is_err());
        assert!(anchored.validate(&json!("a b")).is_err());
        let search = validator(json!({"type": "string", "not": {"pattern": "[^A-Za-z0-9_.:-]"}}));
        assert!(search.validate(&json!("ok.name:1-2")).is_ok());
        assert!(search.validate(&json!("bad name")).is_err());
        let v = validator(json!({"type": "string", "pattern": "^(ab|cd)+$"}));
        assert!(v.validate(&json!("abcdab")).is_ok());
        assert!(v.validate(&json!("abce")).is_err());
        let digits = validator(json!({"type": "string", "pattern": "^\\d{2,3}$"}));
        assert!(digits.validate(&json!("12")).is_ok());
        assert!(digits.validate(&json!("1234")).is_err());
    }

    #[test]
    fn validates_structural_formats() {
        let uuid = validator(json!({"type": "string", "format": "uuid"}));
        assert!(uuid
            .validate(&json!("123e4567-e89b-12d3-a456-426614174000"))
            .is_ok());
        assert!(uuid.validate(&json!("not-a-uuid")).is_err());
        let time = validator(json!({"type": "string", "format": "date-time"}));
        assert!(time.validate(&json!("2026-12-25T12:34:56Z")).is_ok());
        assert!(time.validate(&json!("2026-12-25T12:34:56.5+08:00")).is_ok());
        assert!(time.validate(&json!("2026-13-25T12:34:56Z")).is_err());
        let uri = validator(json!({"type": "string", "format": "uri"}));
        assert!(uri.validate(&json!("urn:goldendive:protocol:v1")).is_ok());
        assert!(uri.validate(&json!("no scheme")).is_err());
        let email = validator(json!({"type": "string", "format": "email"}));
        assert!(email.validate(&json!("a@example.com")).is_ok());
        assert!(email.validate(&json!("a@localhost")).is_err());
        let ipv4 = validator(json!({"type": "string", "format": "ipv4"}));
        assert!(ipv4.validate(&json!("127.0.0.1")).is_ok());
        assert!(ipv4.validate(&json!("256.0.0.1")).is_err());
    }
}
