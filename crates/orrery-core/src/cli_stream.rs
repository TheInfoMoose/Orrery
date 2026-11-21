use serde_json::{Map, Value};

use crate::stream_log::StreamEventKind;

pub const SUMMARY_MAX_CHARS: usize = 160;
pub const AGY_ARG_KEYS: [&str; 5] = ["CommandLine", "Path", "AbsolutePath", "Url", "Query"];
pub const CLAUDE_ARG_KEYS: [&str; 6] = [
    "command",
    "file_path",
    "path",
    "pattern",
    "url",
    "description",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedLine {
    pub kind: StreamEventKind,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct CliStreamDecoder {
    pending: String,
}

impl CliStreamDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn decode(&mut self, line: &str) -> Vec<DecodedLine> {
        if line.trim().is_empty() {
            return Vec::new();
        }

        let map = match serde_json::from_str::<Value>(line) {
            Ok(Value::Object(map)) => map,
            _ => return self.flush_with_output(line),
        };

        if let Some(event) = map.get("event").and_then(Value::as_str) {
            return self.decode_agy(event, &map);
        }

        if let Some(ty) = map.get("type").and_then(Value::as_str) {
            return self.decode_claude(ty, &map);
        }

        self.flush_with_output(line)
    }

    pub fn finish(&mut self) -> Vec<DecodedLine> {
        self.flush()
    }

    fn flush(&mut self) -> Vec<DecodedLine> {
        let pending = std::mem::take(&mut self.pending);
        split_output_lines(&pending)
    }

    fn flush_with_output(&mut self, line: &str) -> Vec<DecodedLine> {
        let mut out = self.flush();
        out.push(DecodedLine {
            kind: StreamEventKind::Output,
            text: line.trim_end().to_string(),
        });
        out
    }

    fn decode_agy(&mut self, event: &str, map: &Map<String, Value>) -> Vec<DecodedLine> {
        match event {
            "init" => {
                let mut out = self.flush();
                let model = map
                    .get("init")
                    .and_then(|v| v.get("model"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty());
                out.push(DecodedLine {
                    kind: StreamEventKind::SystemNotice,
                    text: format_session_started(model),
                });
                out
            }
            "step_update" => {
                let Some(su) = map.get("step_update").and_then(Value::as_object) else {
                    return Vec::new();
                };
                let step_type = su.get("step_type").and_then(Value::as_str);
                let state = su.get("state").and_then(Value::as_str);

                match (step_type, state) {
                    (Some("agent_response"), _) => {
                        if let Some(delta) = su.get("text_delta").and_then(Value::as_str) {
                            self.pending.push_str(delta);
                        }
                        if state == Some("DONE") {
                            self.flush()
                        } else {
                            Vec::new()
                        }
                    }
                    (Some("tool"), Some("ACTIVE")) => {
                        let mut out = self.flush();
                        let tool_name = su
                            .get("tool_name")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .unwrap_or("tool");
                        let params = su
                            .get("tool_info")
                            .and_then(|v| v.get("parameters"))
                            .unwrap_or(&Value::Null);
                        let summary = summarize_args(params, &AGY_ARG_KEYS);
                        out.push(DecodedLine {
                            kind: StreamEventKind::ToolCall,
                            text: format_tool_call(tool_name, &summary),
                        });
                        out
                    }
                    _ => Vec::new(),
                }
            }
            "result" => {
                let mut out = self.flush();
                let res = map.get("result");
                let status = res
                    .and_then(|v| v.get("status"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty());
                let mut text = match status {
                    Some(status) => format!("result: {status}"),
                    None => "result".to_string(),
                };
                if let Some(secs) = res
                    .and_then(|v| v.get("duration_seconds"))
                    .and_then(Value::as_f64)
                {
                    text.push_str(&format!(" in {secs:.1}s"));
                }
                if let Some(tokens) = res
                    .and_then(|v| v.get("usage"))
                    .and_then(|v| v.get("total_tokens"))
                    .and_then(Value::as_u64)
                {
                    text.push_str(&format!(", {tokens} tokens"));
                }
                out.push(DecodedLine {
                    kind: StreamEventKind::SystemNotice,
                    text,
                });
                out
            }
            _ => Vec::new(),
        }
    }

    fn decode_claude(&mut self, ty: &str, map: &Map<String, Value>) -> Vec<DecodedLine> {
        match ty {
            "system" if map.get("subtype").and_then(Value::as_str) == Some("init") => {
                let mut out = self.flush();
                let model = map
                    .get("model")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty());
                out.push(DecodedLine {
                    kind: StreamEventKind::SystemNotice,
                    text: format_session_started(model),
                });
                out
            }
            "assistant" => {
                let mut out = self.flush();
                if let Some(content) = map
                    .get("message")
                    .and_then(|v| v.get("content"))
                    .and_then(Value::as_array)
                {
                    for block in content {
                        match block.get("type").and_then(Value::as_str) {
                            Some("text") => {
                                if let Some(text) = block.get("text").and_then(Value::as_str) {
                                    out.extend(split_output_lines(text));
                                }
                            }
                            Some("tool_use") => {
                                let name = block
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or("tool");
                                let input = block.get("input").unwrap_or(&Value::Null);
                                let summary = summarize_args(input, &CLAUDE_ARG_KEYS);
                                out.push(DecodedLine {
                                    kind: StreamEventKind::ToolCall,
                                    text: format_tool_call(name, &summary),
                                });
                            }
                            _ => {}
                        }
                    }
                }
                out
            }
            "result" => {
                let mut out = self.flush();
                let subtype = map
                    .get("subtype")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty());
                let mut text = match subtype {
                    Some(subtype) => format!("result: {subtype}"),
                    None => "result".to_string(),
                };
                if let Some(ms) = map.get("duration_ms").and_then(Value::as_f64) {
                    let secs = ms / 1000.0;
                    text.push_str(&format!(" in {secs:.1}s"));
                }
                if let Some(turns) = map.get("num_turns").and_then(Value::as_u64) {
                    text.push_str(&format!(", {turns} turns"));
                }
                out.push(DecodedLine {
                    kind: StreamEventKind::SystemNotice,
                    text,
                });
                out
            }
            _ => Vec::new(),
        }
    }
}

pub fn summarize_args(value: &Value, keys: &[&str]) -> String {
    let raw = match value {
        Value::Object(map) => {
            if let Some(found) = keys.iter().find_map(|key| {
                map.get(*key)
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
            }) {
                found.to_string()
            } else if map.is_empty() {
                String::new()
            } else {
                value.to_string()
            }
        }
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    };

    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() > SUMMARY_MAX_CHARS {
        let mut truncated: String = collapsed.chars().take(SUMMARY_MAX_CHARS - 1).collect();
        truncated.push('…');
        truncated
    } else {
        collapsed
    }
}

fn split_output_lines(text: &str) -> Vec<DecodedLine> {
    text.split('\n')
        .map(str::trim_end)
        .filter(|piece| !piece.is_empty())
        .map(|piece| DecodedLine {
            kind: StreamEventKind::Output,
            text: piece.to_string(),
        })
        .collect()
}

fn format_session_started(model: Option<&str>) -> String {
    match model {
        Some(model) => format!("session started (model {model})"),
        None => "session started".to_string(),
    }
}

fn format_tool_call(name: &str, summary: &str) -> String {
    if summary.is_empty() {
        name.to_string()
    } else {
        format!("{name} {summary}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn plain_lines_pass_through() {
        let mut dec = CliStreamDecoder::new();
        assert_eq!(
            dec.decode("compiling crate"),
            vec![DecodedLine {
                kind: StreamEventKind::Output,
                text: "compiling crate".to_string(),
            }]
        );
        assert!(dec.decode("   ").is_empty());
        assert_eq!(
            dec.decode("[1,2]"),
            vec![DecodedLine {
                kind: StreamEventKind::Output,
                text: "[1,2]".to_string(),
            }]
        );
    }

    #[test]
    fn agy_text_deltas_join_until_done() {
        let mut dec = CliStreamDecoder::new();
        assert!(
            dec.decode(
                r#"{"event":"step_update","step_update":{"step_type":"agent_response","state":"ACTIVE","text_delta":"Validated STEP 1"}}"#
            )
            .is_empty()
        );
        assert!(
            dec.decode(
                r#"{"event":"step_update","step_update":{"step_type":"agent_response","state":"ACTIVE","text_delta":" against the plan"}}"#
            )
            .is_empty()
        );
        assert_eq!(
            dec.decode(
                r#"{"event":"step_update","step_update":{"step_type":"agent_response","state":"DONE","text_delta":".\nReport written.\n"}}"#
            ),
            vec![
                DecodedLine {
                    kind: StreamEventKind::Output,
                    text: "Validated STEP 1 against the plan.".to_string(),
                },
                DecodedLine {
                    kind: StreamEventKind::Output,
                    text: "Report written.".to_string(),
                },
            ]
        );
    }

    #[test]
    fn agy_tool_call_is_one_line() {
        let mut dec = CliStreamDecoder::new();
        assert_eq!(
            dec.decode(
                r#"{"event":"step_update","step_update":{"step_type":"tool","state":"ACTIVE","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"git -C /workspace diff -- src/lib.rs"}}}}"#
            ),
            vec![DecodedLine {
                kind: StreamEventKind::ToolCall,
                text: "run_command git -C /workspace diff -- src/lib.rs".to_string(),
            }]
        );
        assert!(
            dec.decode(
                r#"{"event":"step_update","step_update":{"step_type":"tool","state":"DONE","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"git -C /workspace diff -- src/lib.rs"}}}}"#
            )
            .is_empty()
        );
        assert_eq!(
            dec.decode(
                r#"{"event":"step_update","step_update":{"step_type":"tool","state":"ACTIVE","tool_name":"finish"}}"#
            ),
            vec![DecodedLine {
                kind: StreamEventKind::ToolCall,
                text: "finish".to_string(),
            }]
        );
    }

    #[test]
    fn agy_init_and_result_notices() {
        let mut dec = CliStreamDecoder::new();
        assert_eq!(
            dec.decode(
                r#"{"event":"init","conversation_id":"c-1","init":{"model":"gemini-4-neon-medium","tools":["run_command","view_file"]}}"#
            ),
            vec![DecodedLine {
                kind: StreamEventKind::SystemNotice,
                text: "session started (model gemini-4-neon-medium)".to_string(),
            }]
        );
        assert_eq!(
            dec.decode(r#"{"event":"init","init":{}}"#),
            vec![DecodedLine {
                kind: StreamEventKind::SystemNotice,
                text: "session started".to_string(),
            }]
        );
        assert_eq!(
            dec.decode(
                r#"{"event":"result","result":{"status":"SUCCESS","duration_seconds":16.46,"usage":{"total_tokens":26836}}}"#
            ),
            vec![DecodedLine {
                kind: StreamEventKind::SystemNotice,
                text: "result: SUCCESS in 16.5s, 26836 tokens".to_string(),
            }]
        );
        assert_eq!(
            dec.decode(r#"{"event":"result","result":{}}"#),
            vec![DecodedLine {
                kind: StreamEventKind::SystemNotice,
                text: "result".to_string(),
            }]
        );
    }

    #[test]
    fn claude_code_blocks_decode() {
        let mut dec = CliStreamDecoder::new();
        assert_eq!(
            dec.decode(r#"{"type":"system","subtype":"init","model":"claude-haiku"}"#),
            vec![DecodedLine {
                kind: StreamEventKind::SystemNotice,
                text: "session started (model claude-haiku)".to_string(),
            }]
        );
        assert_eq!(
            dec.decode(
                r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Reading the plan.\n\nThen the diff."},{"type":"tool_use","name":"Bash","input":{"command":"git status"}},{"type":"thinking","thinking":"hidden"}]}}"#
            ),
            vec![
                DecodedLine {
                    kind: StreamEventKind::Output,
                    text: "Reading the plan.".to_string(),
                },
                DecodedLine {
                    kind: StreamEventKind::Output,
                    text: "Then the diff.".to_string(),
                },
                DecodedLine {
                    kind: StreamEventKind::ToolCall,
                    text: "Bash git status".to_string(),
                },
            ]
        );
        assert!(
            dec.decode(r#"{"type":"user","message":{"content":[]}}"#)
                .is_empty()
        );
        assert_eq!(
            dec.decode(
                r#"{"type":"result","subtype":"success","duration_ms":12340,"num_turns":3}"#
            ),
            vec![DecodedLine {
                kind: StreamEventKind::SystemNotice,
                text: "result: success in 12.3s, 3 turns".to_string(),
            }]
        );
    }

    #[test]
    fn summarize_args_picks_truncates_and_collapses() {
        assert_eq!(
            summarize_args(
                &json!({"Path":"/workspace/a.rs","CommandLine":"ls"}),
                &AGY_ARG_KEYS
            ),
            "ls"
        );
        assert_eq!(summarize_args(&json!({"a":1}), &AGY_ARG_KEYS), r#"{"a":1}"#);
        assert_eq!(summarize_args(&json!({}), &AGY_ARG_KEYS), "");
        assert_eq!(summarize_args(&Value::Null, &AGY_ARG_KEYS), "");
        assert_eq!(summarize_args(&json!("a\n   b"), &AGY_ARG_KEYS), "a b");

        let long = summarize_args(&json!({"command": "x".repeat(300)}), &CLAUDE_ARG_KEYS);
        assert_eq!(long.chars().count(), SUMMARY_MAX_CHARS);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn pending_text_flushes_before_tool_and_on_finish() {
        let mut dec = CliStreamDecoder::new();
        assert!(
            dec.decode(
                r#"{"event":"step_update","step_update":{"step_type":"agent_response","state":"ACTIVE","text_delta":"half "}}"#
            )
            .is_empty()
        );
        assert_eq!(
            dec.decode(
                r#"{"event":"step_update","step_update":{"step_type":"tool","state":"ACTIVE","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"git -C /workspace diff -- src/lib.rs"}}}}"#
            ),
            vec![
                DecodedLine {
                    kind: StreamEventKind::Output,
                    text: "half".to_string(),
                },
                DecodedLine {
                    kind: StreamEventKind::ToolCall,
                    text: "run_command git -C /workspace diff -- src/lib.rs".to_string(),
                },
            ]
        );
        assert!(
            dec.decode(
                r#"{"event":"step_update","step_update":{"step_type":"agent_response","state":"ACTIVE","text_delta":"tail"}}"#
            )
            .is_empty()
        );
        assert_eq!(
            dec.finish(),
            vec![DecodedLine {
                kind: StreamEventKind::Output,
                text: "tail".to_string(),
            }]
        );
        assert!(dec.finish().is_empty());
    }

    #[test]
    fn unknown_json_passes_through_or_drops() {
        let mut dec = CliStreamDecoder::new();
        assert_eq!(
            dec.decode(r#"{"foo":1}"#),
            vec![DecodedLine {
                kind: StreamEventKind::Output,
                text: r#"{"foo":1}"#.to_string(),
            }]
        );
        assert!(dec.decode(r#"{"event":"heartbeat"}"#).is_empty());
        assert!(
            dec.decode(r#"{"type":"stream_event","event":{}}"#)
                .is_empty()
        );
    }
}
