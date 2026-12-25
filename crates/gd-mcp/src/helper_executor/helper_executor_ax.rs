use super::*;

impl HelperExecutor {
    pub(super) fn dispatch_ax_extension(
        &self,
        plan: &ActionPlan,
        step: &Step,
        app: &str,
    ) -> Option<CoreResult<Receipt>> {
        let receipt = match step.op.as_str() {
            "ax.directory" | "ax.directory.local" | "ax.directory.window" => {
                let mut args = Map::new();
                args.insert("app".into(), Value::String(app.to_string()));
                copy_fields(
                    &step.args,
                    &mut args,
                    &[
                        "window_id",
                        "window",
                        "wid",
                        "window_title",
                        "direction",
                        "name",
                        "names",
                        "limit",
                    ],
                );
                let payload = match self.request(&step.op, args) {
                    Ok(payload) => payload,
                    Err(error) => return Some(Err(error)),
                };
                let mut receipt = receipt_from_payload(plan, step, &step.op, &payload);
                if receipt.route.is_none() {
                    receipt = receipt.with_route_op(&step.op);
                }
                receipt
            }
            "ax.query" | "ax.controls" | "ax.controls.table" => {
                let mut args = Map::new();
                args.insert("app".into(), Value::String(app.to_string()));
                copy_fields(
                    &step.args,
                    &mut args,
                    &[
                        "capture_id",
                        "choice",
                        "pick_id",
                        "pick",
                        "ordinal",
                        "candidate",
                        "turn_id",
                        "query_id",
                        "auth_card_id",
                    ],
                );
                let payload = match self.request(&step.op, args) {
                    Ok(payload) => payload,
                    Err(error) => return Some(Err(error)),
                };
                let mut receipt = receipt_from_payload(plan, step, &step.op, &payload);
                if receipt.route.is_none() {
                    receipt = receipt.with_route_op(&step.op);
                }
                receipt
            }
            _ => return None,
        };
        Some(Ok(receipt))
    }

    pub(super) fn dispatch_open_folder(
        &self,
        plan: &ActionPlan,
        step: &Step,
    ) -> CoreResult<Receipt> {
        let mut args = Map::new();
        copy_fields(
            &step.args,
            &mut args,
            &[
                "token",
                "directory_token",
                "gesture",
                "route",
                "mode",
                "row",
                "name",
            ],
        );
        if let Some(app) = step
            .args
            .get("app")
            .and_then(Value::as_str)
            .filter(|app| !app.trim().is_empty())
            .or(plan.app.as_deref())
        {
            args.insert("app".into(), Value::String(app.to_string()));
        }
        let has_token = ["token", "directory_token"].iter().any(|key| {
            args.get(*key)
                .and_then(Value::as_str)
                .is_some_and(|token| !token.trim().is_empty())
        });
        if !has_token {
            return Err(CoreError::new(
                "invalid_args",
                "open_folder requires a token or directory_token",
            ));
        }
        let payload = self.request("open_folder", args)?;
        Ok(receipt_from_payload(plan, step, "open_folder", &payload))
    }
}
