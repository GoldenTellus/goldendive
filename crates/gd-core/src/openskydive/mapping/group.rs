//! OpenSkydive `act_together` plans -> validated PlanGroup mapping.
use std::collections::HashSet;

use gd_protocol::Mode;
use serde_json::{Map, Value};

use crate::adapter::{MappingClass, MappingError};
use crate::ir::PlanGroup;
use crate::openskydive::mapping::err;
use crate::openskydive::mapping::plan::plan_from_value;
use crate::openskydive::mapping::OpenSkydiveContext;

pub fn group_from_value(
    base_plan_id: &str,
    mode: Mode,
    input: &Value,
    ctx: &OpenSkydiveContext<'_>,
) -> Result<PlanGroup, MappingError> {
    let object = input.as_object().ok_or_else(|| {
        err(
            MappingClass::Validation,
            None,
            None,
            "act_together args must be an object with plans",
        )
    })?;
    let list = object
        .get("plans")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            err(
                MappingClass::Validation,
                None,
                Some("plans"),
                "plans must be a list of 2-5 act plans",
            )
        })?;
    if !(2..=5).contains(&list.len()) {
        return Err(err(
            MappingClass::Validation,
            None,
            Some("plans"),
            "plans must be a list of 2-5 act plans",
        ));
    }
    let mut seen = HashSet::new();
    let mut plans = Vec::with_capacity(list.len());
    for (index, item) in list.iter().enumerate() {
        let item_obj = item.as_object().ok_or_else(|| {
            err(
                MappingClass::Validation,
                Some(index),
                Some("plans"),
                format!("plan {} must be an object", index + 1),
            )
        })?;
        let raw_cursor = item_obj
            .get("cursor")
            .and_then(Value::as_str)
            .map(|c| c.trim().chars().take(24).collect::<String>())
            .unwrap_or_default();
        let cursor = if raw_cursor.is_empty() {
            (index + 1).to_string()
        } else {
            raw_cursor
        };
        if !seen.insert(cursor.clone()) {
            return Err(err(
                MappingClass::Validation,
                Some(index),
                Some("cursor"),
                format!("duplicate cursor name '{cursor}'"),
            ));
        }
        let source = if let Some(nested) = item_obj.get("plan") {
            nested.clone()
        } else {
            let mut flat = Map::new();
            for (key, value) in item_obj {
                if key != "cursor" {
                    flat.insert(key.clone(), value.clone());
                }
            }
            Value::Object(flat)
        };
        let plan_id = format!("{base_plan_id}-{cursor}");
        let mut plan = plan_from_value(plan_id, mode, &source, ctx)?;
        plan.cursor = Some(cursor);
        plans.push(plan);
    }
    PlanGroup::new(plans)
        .map_err(|reason| err(MappingClass::Validation, None, Some("plans"), reason))
}
