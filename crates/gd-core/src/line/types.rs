use std::collections::HashMap;
use std::ops::{Deref, DerefMut};

use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub verb: String,
    pub args: Value,
    pub line: String,
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    pub raw: String,
    pub reason: String,
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ParsedLine {
    Command(Command),
    Rejected(Rejected),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub id: u32,
    pub enabled: bool,
    pub can_type: bool,
}

/// Element table the model was shown this turn: an optional table id and the
/// raw element objects by id (StarDive `commands.py` element table semantics).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ElementTable {
    table: Option<String>,
    elements: HashMap<u32, Element>,
    data: HashMap<u32, Value>,
}

impl ElementTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_table(mut self, table: impl Into<String>) -> Self {
        self.table = Some(table.into());
        self
    }

    pub fn set_table_id(&mut self, table: Option<String>) {
        self.table = table;
    }

    pub fn table_id(&self) -> Option<&str> {
        self.table.as_deref()
    }

    pub fn insert(&mut self, id: u32, element: Element) -> Option<Element> {
        let data = json!({
            "id": element.id,
            "enabled": element.enabled,
            "can_type": element.can_type,
        });
        self.data.insert(id, data);
        self.elements.insert(id, element)
    }

    /// Insert a raw element object (the dictionary the model was shown).
    pub fn insert_value(&mut self, id: u32, element: Value) -> Option<Value> {
        let enabled = element
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let can_type = element
            .get("can_type")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        self.elements.insert(
            id,
            Element {
                id,
                enabled,
                can_type,
            },
        );
        self.data.insert(id, element)
    }

    pub fn get(&self, id: &u32) -> Option<&Element> {
        self.elements.get(id)
    }

    pub fn get_element(&self, id: u32) -> Option<&Value> {
        self.data.get(&id)
    }

    pub fn len(&self) -> usize {
        self.elements.len()
    }

    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }
}

impl Deref for ElementTable {
    type Target = HashMap<u32, Element>;

    fn deref(&self) -> &Self::Target {
        &self.elements
    }
}

impl DerefMut for ElementTable {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.elements
    }
}
