# gd-ref (dev-only)

`gd-ref.v1` reference sidecar protocol types + `gd-ref-fake` binary. **Not shipped**: `publish = false`; release builds must only build `gd-cli`/`gd-desktop` and never include `gd-ref-fake`.

Current status: JSONL hello/request/response/error handling, `ping`, `echo` (debug-only), `safety.check` (gd-safety diagnostic, not upstream oracle), `lines.parse` / `lines.feed` (gd-core line DSL initial subset, not upstream oracle), `stream.feed` (gd-model StreamGuard diagnostic), `grounding.parse` (gd-vision diagnostic), `cancel` (ack stub), `shutdown`, EOF/non-UTF-8/malformed/bad-version/line-limit handling. Remaining documented ops return `not_implemented`. See `docs/sidecar-contract.md` and `docs/adr/0007-reference-sidecar.md`.
