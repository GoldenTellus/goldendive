//! Frozen 12-client Connected Agents catalog ported from OpenSkydive
//! (`app/Sources/OpenSkydive/AgentCatalog.swift` + `AgentPrompts.swift`, MIT).
//!
//! IDs, order, aliases, config paths and hand steps mirror the upstream
//! catalog. Server label and loopback URL point at goldendive instead of
//! OpenSkydive. `verified_upstream` reflects only whether OpenSkydive ships a
//! verified `docs/clients/<guide>.md`; it is provenance, not live goldendive
//! end-to-end verification. Cursor is intentionally absent: it is not part of
//! the frozen upstream 12.

use super::{AgentPresetView, DEFAULT_MCP_URL};

fn mcp_url(id: &str) -> String {
    format!("{DEFAULT_MCP_URL}?client={id}")
}

fn fenced(lang: &str, body: &str) -> String {
    format!("```{lang}\n{body}\n```")
}

fn intro(name: &str, url: &str) -> String {
    format!(
        "Connect goldendive to {name} for me. goldendive is a computer-use MCP server running on this Mac at {url} (Streamable HTTP, no credentials)."
    )
}

fn compose(intro: &str, steps: &[String]) -> String {
    let mut out = String::from(intro);
    for (index, step) in steps.iter().enumerate() {
        out.push_str("\n\n");
        out.push_str(&format!("{}. {step}", index + 1));
    }
    out
}

fn restart(name: &str) -> String {
    format!("Then tell me to restart {name}: it loads MCP servers when it starts.")
}

fn check() -> String {
    "Once the goldendive tools are available, open Calculator, call observe on it and tell me what its display shows. Use only the goldendive tools for this, no shell commands.".into()
}

fn hand_file(path: &str) -> String {
    format!("Add this to {path}, keeping any entries already there:")
}

fn file_step(path: &str, lang: &str, snippet: &str) -> String {
    format!(
        "Add it to {path}. Create the file if it does not exist; if it does, back it up first, then merge this entry in and keep every other entry:\n\n{}",
        fenced(lang, snippet)
    )
}

fn command_step(snippet: &str) -> String {
    format!("Run this command:\n\n{}", fenced("sh", snippet))
}

fn file_prompt(
    id: &str,
    name: &str,
    path: &str,
    lang: &str,
    snippet: &str,
    extra: &[String],
) -> String {
    let url = mcp_url(id);
    let mut steps = vec![file_step(path, lang, snippet)];
    steps.extend(extra.iter().cloned());
    steps.push(restart(name));
    steps.push(check());
    compose(&intro(name, &url), &steps)
}

fn command_prompt(id: &str, name: &str, command: &str, extra: &[String]) -> String {
    let url = mcp_url(id);
    let mut steps = vec![command_step(command)];
    steps.extend(extra.iter().cloned());
    steps.push(restart(name));
    steps.push(check());
    compose(&intro(name, &url), &steps)
}

fn paste_hint(name: &str, verb: &str) -> String {
    format!("Paste it into {name} and send it: {name} {verb}.")
}

fn dsh_snippet(url: &str) -> String {
    format!(
        "- insert:\n    - id: mcp-goldendive\n      name: '@deepseek-ai/dsh-mcp-client'\n      config:\n        serverName: goldendive\n        transport: streamable-http\n        url: {url}\n        toolCallTimeoutMs: 120000"
    )
}

fn mcp_servers_snippet(url: &str, timeout: Option<u32>) -> String {
    let extra = timeout
        .map(|value| format!(",\n      \"timeout\": {value}"))
        .unwrap_or_default();
    format!(
        "{{\n  \"mcpServers\": {{\n    \"goldendive\": {{\n      \"type\": \"http\",\n      \"url\": \"{url}\"{extra}\n    }}\n  }}\n}}"
    )
}

fn opencode_snippet(url: &str) -> String {
    format!(
        "{{\n  \"$schema\": \"https://opencode.ai/config.json\",\n  \"mcp\": {{\n    \"servers\": {{\n      \"goldendive\": {{\n        \"type\": \"remote\",\n        \"url\": \"{url}\",\n        \"oauth\": false,\n        \"timeout\": {{ \"execution\": 120000 }}\n      }}\n    }}\n  }}\n}}"
    )
}

fn hermes_snippet(url: &str) -> String {
    format!("mcp_servers:\n  goldendive:\n    url: \"{url}\"\n    timeout: 180")
}

fn preset(mut value: AgentPresetView) -> AgentPresetView {
    value.verified_upstream = value.guide.is_some();
    value
}

pub fn presets() -> Vec<AgentPresetView> {
    vec![
        // 1. DeepSeek Harness
        {
            let url = mcp_url("deepseek-harness");
            let snippet = dsh_snippet(&url);
            preset(AgentPresetView {
                id: "deepseek-harness".into(),
                name: "DeepSeek Harness".into(),
                kind: "cli".into(),
                summary: "DeepSeek's agent harness (dsh), in the terminal or its web UI.".into(),
                aliases: vec!["dsh-mcp-client".into()],
                detects: true,
                bundle_id: None,
                config_path: Some("~/.dsh/cordis.patch.yml".into()),
                snippet_language: Some("yaml".into()),
                snippet: Some(snippet.clone()),
                hand_steps: vec![
                    hand_file("~/.dsh/cordis.patch.yml"),
                    restart("DeepSeek Harness"),
                ],
                prompt: file_prompt(
                    "deepseek-harness",
                    "DeepSeek Harness",
                    "~/.dsh/cordis.patch.yml",
                    "yaml",
                    &snippet,
                    &[],
                ),
                paste_hint: paste_hint("DeepSeek Harness", "edits its own settings"),
                endpoint: url,
                verified_upstream: false,
                guide: Some("deepseek-harness".into()),
            })
        },
        // 2. WorkBuddy
        {
            let url = mcp_url("workbuddy");
            let snippet = mcp_servers_snippet(&url, None);
            let extra = vec!["In WorkBuddy, open Experts · Skills · Connectors → Connectors → Custom connectors and click Trust next to goldendive.".to_string()];
            preset(AgentPresetView {
                id: "workbuddy".into(),
                name: "WorkBuddy".into(),
                kind: "desktop".into(),
                summary: "The WorkBuddy desktop agent for Mac.".into(),
                aliases: vec!["workbuddy".into()],
                detects: true,
                bundle_id: Some("com.workbuddy.workbuddy-ai".into()),
                config_path: Some("~/.workbuddy-ai/mcp.json".into()),
                snippet_language: Some("json".into()),
                snippet: Some(snippet.clone()),
                hand_steps: vec![
                    hand_file("~/.workbuddy-ai/mcp.json"),
                    restart("WorkBuddy"),
                    extra[0].clone(),
                ],
                prompt: file_prompt(
                    "workbuddy",
                    "WorkBuddy",
                    "~/.workbuddy-ai/mcp.json",
                    "json",
                    &snippet,
                    &extra,
                ),
                paste_hint: paste_hint("WorkBuddy", "edits its own settings"),
                endpoint: url,
                verified_upstream: false,
                guide: Some("workbuddy".into()),
            })
        },
        // 3. Doubao (豆包工作)
        {
            let url = mcp_url("doubao");
            let snippet = format!("服务器名称: goldendive\n传输类型: HTTP\n服务器 URL: {url}");
            preset(AgentPresetView {
                id: "doubao".into(),
                name: "Doubao (豆包工作)".into(),
                kind: "desktop".into(),
                summary: "Doubao for Mac in work mode, through a custom connector.".into(),
                aliases: vec![],
                detects: true,
                bundle_id: Some("com.bot.pc.doubao".into()),
                config_path: None,
                snippet_language: Some("text".into()),
                snippet: Some(snippet),
                hand_steps: vec![
                    "Open 插件 · 技能 (⇧⌘S) → 添加 → 新建自定义连接器, fill in the form and save:".into(),
                    "管理 → 连接器 then lists goldendive with its switch on.".into(),
                ],
                prompt: compose(
                    &intro("Doubao (豆包工作)", &url),
                    &[
                        format!("Add a custom connector for it: 服务器名称 goldendive, 传输类型 HTTP, 服务器 URL {url}, no custom headers. If you cannot add it yourself, walk me through it: 插件 · 技能 (⇧⌘S) → 添加 → 新建自定义连接器, fill in those fields and save."),
                        check(),
                    ],
                ),
                paste_hint: "Paste it into a new 豆包工作 chat and send it.".into(),
                endpoint: url,
                verified_upstream: false,
                guide: Some("doubao".into()),
            })
        },
        // 4. Cindy
        {
            let url = mcp_url("cindy");
            preset(AgentPresetView {
                id: "cindy".into(),
                name: "Cindy".into(),
                kind: "desktop".into(),
                summary: "The Cindy desktop app, for its Claude Code, Codex and Pi engines.".into(),
                aliases: vec!["cindy".into()],
                detects: true,
                bundle_id: Some("com.xd.cindy".into()),
                config_path: None,
                snippet_language: Some("text".into()),
                snippet: Some(url.clone()),
                hand_steps: vec![
                    "Settings → Tools → External tools → Add MCP server: name goldendive, transport HTTP, this URL, no token or headers. Save.".into(),
                ],
                prompt: format!(
                    "Use request_mcp_setup to open the MCP form for me: name goldendive, URL {url}, transport Streamable HTTP. It needs no credentials."
                ),
                paste_hint: "Paste it into any Cindy chat: Cindy opens the form filled in; click Save.".into(),
                endpoint: url,
                verified_upstream: false,
                guide: Some("cindy".into()),
            })
        },
        // 5. Claude Code
        {
            let url = mcp_url("claude-code");
            let command =
                format!("claude mcp add --scope user --transport http goldendive '{url}'");
            preset(AgentPresetView {
                id: "claude-code".into(),
                name: "Claude Code".into(),
                kind: "cli".into(),
                summary: "Anthropic's coding agent, in the terminal or an editor.".into(),
                aliases: vec!["claude-code".into()],
                detects: true,
                bundle_id: None,
                config_path: None,
                snippet_language: Some("sh".into()),
                snippet: Some(command.clone()),
                hand_steps: vec!["Run this in Terminal:".into(), restart("Claude Code")],
                prompt: command_prompt("claude-code", "Claude Code", &command, &[]),
                paste_hint: paste_hint("Claude Code", "runs the command itself"),
                endpoint: url,
                verified_upstream: false,
                guide: None,
            })
        },
        // 6. Codex
        {
            let url = mcp_url("codex");
            let command = format!("codex mcp add goldendive --url '{url}'");
            preset(AgentPresetView {
                id: "codex".into(),
                name: "Codex".into(),
                kind: "cli".into(),
                summary: "OpenAI's coding agent CLI.".into(),
                aliases: vec!["codex".into()],
                detects: true,
                bundle_id: None,
                config_path: None,
                snippet_language: Some("sh".into()),
                snippet: Some(command.clone()),
                hand_steps: vec!["Run this in Terminal:".into(), restart("Codex")],
                prompt: command_prompt("codex", "Codex", &command, &[]),
                paste_hint: paste_hint("Codex", "runs the command itself"),
                endpoint: url,
                verified_upstream: false,
                guide: None,
            })
        },
        // 7. OpenCode
        {
            let url = mcp_url("opencode");
            let snippet = opencode_snippet(&url);
            let extra =
                vec!["Run `opencode mcp list` and check that goldendive is connected.".to_string()];
            preset(AgentPresetView {
                id: "opencode".into(),
                name: "OpenCode".into(),
                kind: "cli".into(),
                summary: "The open-source coding agent for the terminal.".into(),
                aliases: vec!["opencode".into()],
                detects: true,
                bundle_id: None,
                config_path: Some("~/.config/opencode/opencode.json".into()),
                snippet_language: Some("json".into()),
                snippet: Some(snippet.clone()),
                hand_steps: vec![
                    hand_file("~/.config/opencode/opencode.json"),
                    restart("OpenCode"),
                    extra[0].clone(),
                ],
                prompt: file_prompt(
                    "opencode",
                    "OpenCode",
                    "~/.config/opencode/opencode.json",
                    "json",
                    &snippet,
                    &extra,
                ),
                paste_hint: paste_hint("OpenCode", "edits its own settings"),
                endpoint: url,
                verified_upstream: false,
                guide: Some("opencode".into()),
            })
        },
        // 8. Oh My Pi
        {
            let url = mcp_url("oh-my-pi");
            let snippet = mcp_servers_snippet(&url, Some(120_000));
            preset(AgentPresetView {
                id: "oh-my-pi".into(),
                name: "Oh My Pi".into(),
                kind: "cli".into(),
                summary: "The omp coding agent.".into(),
                aliases: vec!["omp-coding-agent".into()],
                detects: true,
                bundle_id: None,
                config_path: Some("~/.omp/agent/mcp.json".into()),
                snippet_language: Some("json".into()),
                snippet: Some(snippet.clone()),
                hand_steps: vec![hand_file("~/.omp/agent/mcp.json"), restart("Oh My Pi")],
                prompt: file_prompt(
                    "oh-my-pi",
                    "Oh My Pi",
                    "~/.omp/agent/mcp.json",
                    "json",
                    &snippet,
                    &[],
                ),
                paste_hint: paste_hint("Oh My Pi", "edits its own settings"),
                endpoint: url,
                verified_upstream: false,
                guide: Some("oh-my-pi".into()),
            })
        },
        // 9. Hermes Agent
        {
            let url = mcp_url("hermes-agent");
            let snippet = hermes_snippet(&url);
            let extra = vec![
                "Run `hermes mcp test goldendive` and check that it lists the tools.".to_string(),
            ];
            preset(AgentPresetView {
                id: "hermes-agent".into(),
                name: "Hermes Agent".into(),
                kind: "cli".into(),
                summary: "Nous Research's open-source agent.".into(),
                aliases: vec!["hermes".into()],
                detects: true,
                bundle_id: None,
                config_path: Some("~/.hermes/config.yaml".into()),
                snippet_language: Some("yaml".into()),
                snippet: Some(snippet.clone()),
                hand_steps: vec![
                    hand_file("~/.hermes/config.yaml"),
                    restart("Hermes Agent"),
                    extra[0].clone(),
                ],
                prompt: file_prompt(
                    "hermes-agent",
                    "Hermes Agent",
                    "~/.hermes/config.yaml",
                    "yaml",
                    &snippet,
                    &extra,
                ),
                paste_hint: paste_hint("Hermes Agent", "edits its own settings"),
                endpoint: url,
                verified_upstream: false,
                guide: Some("hermes-agent".into()),
            })
        },
        // 10. OpenClaw
        {
            let url = mcp_url("openclaw");
            let command = format!(
                "openclaw mcp add goldendive --url '{url}' --transport streamable-http --timeout 180\nopenclaw mcp probe goldendive"
            );
            preset(AgentPresetView {
                id: "openclaw".into(),
                name: "OpenClaw".into(),
                kind: "cli".into(),
                summary: "The open-source personal agent.".into(),
                aliases: vec!["openclaw".into()],
                detects: true,
                bundle_id: None,
                config_path: None,
                snippet_language: Some("sh".into()),
                snippet: Some(command.clone()),
                hand_steps: vec!["Run this in Terminal:".into(), restart("OpenClaw")],
                prompt: command_prompt("openclaw", "OpenClaw", &command, &[]),
                paste_hint: paste_hint("OpenClaw", "runs the command itself"),
                endpoint: url,
                verified_upstream: false,
                guide: Some("openclaw".into()),
            })
        },
        // 11. Orca
        {
            let url = mcp_url("orca");
            let command = "orca plugin install https://github.com/Mars-CRM-Agent/openskydive-orca"
                .to_string();
            preset(AgentPresetView {
                id: "orca".into(),
                name: "Orca".into(),
                kind: "desktop".into(),
                summary: "Orca's plugin offers the MCP server to every agent Orca launches (upstream OpenSkydive plugin; a goldendive-branded plugin is not published yet).".into(),
                aliases: vec![],
                detects: false,
                bundle_id: None,
                config_path: None,
                snippet_language: Some("sh".into()),
                snippet: Some(command.clone()),
                hand_steps: vec![
                    "In Orca, open Settings → Plugins and install the upstream OpenSkydive plugin from the community catalog, or run:".into(),
                    "Settings → MCP servers → From plugins: choose the agents and workspaces it is on for.".into(),
                ],
                prompt: compose(
                    &intro("Orca", &url),
                    &[
                        command_step(&command),
                        "Then tell me to open Orca Settings → MCP servers → From plugins and choose the agents goldendive is on for.".into(),
                    ],
                ),
                paste_hint: "Paste it into an agent running in Orca, or run the command yourself.".into(),
                endpoint: url,
                verified_upstream: false,
                guide: Some("orca".into()),
            })
        },
        // 12. Grok Bot
        {
            let url = mcp_url("grok-bot");
            let hand = "In Grok Bot, keep Settings → Computer → Execution on this computer at \"Ask every time\".".to_string();
            preset(AgentPresetView {
                id: "grok-bot".into(),
                name: "Grok Bot".into(),
                kind: "desktop".into(),
                summary: "Runs in the cloud and reaches this Mac through \"Execution on this computer\".".into(),
                aliases: vec![],
                detects: false,
                bundle_id: None,
                config_path: None,
                snippet_language: None,
                snippet: None,
                hand_steps: vec![hand.clone()],
                prompt: format!(
                    "Connect goldendive to Grok Bot for me. goldendive is a computer-use MCP server running on this Mac at {url} (Streamable HTTP, no credentials). {hand} Then: <your task>"
                ),
                paste_hint: "Start a Grok Bot chat with it, with your task in place of <your task>. Approve each command card after reading it.".into(),
                endpoint: url,
                verified_upstream: false,
                guide: Some("grok-bot".into()),
            })
        },
    ]
}
