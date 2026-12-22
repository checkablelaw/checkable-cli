use checkable_seal::{Value, parse, write};
use std::io::{self, BufRead, Write};

const PROTOCOL_VERSION: &str = "2025-06-18";

/// Gives the answer, or the refusal a caller can read and act on.
type Run<'a> = Box<dyn Fn(&Value) -> Result<Value, Value> + 'a>;

pub struct Tool<'a> {
    pub name: &'a str,
    pub description: &'a str,
    pub input_schema: Value,
    /// Whether a call changes something elsewhere, so that a host asks the person first.
    pub sends: bool,
    pub run: Run<'a>,
}

/// Answers MCP over newline-delimited JSON-RPC 2.0 until `input` ends. It logs nothing about a message, since a
/// message can hold an unpublished report.
pub fn serve(tools: &[Tool], mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        if input.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        if line.trim_ascii().is_empty() {
            continue;
        }
        let reply = match parse(&line) {
            Ok(message) => handle(tools, &message),
            Err(_) => Some(error(Value::Null, -32700, "parse error")),
        };
        if let Some(reply) = reply {
            writeln!(output, "{}", write(&reply))?;
            output.flush()?;
        }
    }
}

fn handle(tools: &[Tool], message: &Value) -> Option<Value> {
    let id = message.get("id").cloned();
    let usable = match &id {
        None | Some(Value::String(_)) => true,
        Some(Value::Number(n)) => !n.as_str().contains(['.', 'e', 'E']),
        Some(_) => false,
    };
    if !usable {
        return Some(error(Value::Null, -32600, "invalid request"));
    }
    let (Some("2.0"), Some(method)) = (
        message.get("jsonrpc").and_then(Value::as_str),
        message.get("method").and_then(Value::as_str),
    ) else {
        return Some(error(id.unwrap_or(Value::Null), -32600, "invalid request"));
    };
    // A message without an id is a notification: it gets no reply, and a tool call sent that way never runs.
    let id = id?;
    let result = match method {
        "initialize" => object(vec![
            ("protocolVersion", Value::str(PROTOCOL_VERSION)),
            ("capabilities", object(vec![("tools", object(vec![]))])),
            (
                "serverInfo",
                object(vec![
                    ("name", Value::str("check")),
                    ("version", Value::str(env!("CARGO_PKG_VERSION"))),
                ]),
            ),
        ]),
        "ping" => object(vec![]),
        "tools/list" => object(vec![("tools", Value::Array(tools.iter().map(listed).collect()))]),
        "tools/call" => {
            let name = message.at(&["params", "name"]).and_then(Value::as_str);
            let Some(tool) = tools.iter().find(|t| Some(t.name) == name) else {
                return Some(error(id, -32602, "unknown tool"));
            };
            called((tool.run)(message.at(&["params", "arguments"]).unwrap_or(&Value::Null)))
        }
        _ => return Some(error(id, -32601, "method not found")),
    };
    Some(object(vec![
        ("jsonrpc", Value::str("2.0")),
        ("id", id),
        ("result", result),
    ]))
}

fn listed(tool: &Tool) -> Value {
    object(vec![
        ("name", Value::str(tool.name)),
        ("description", Value::str(tool.description)),
        ("inputSchema", tool.input_schema.clone()),
        ("annotations", object(vec![("readOnlyHint", Value::Bool(!tool.sends))])),
    ])
}

fn called(outcome: Result<Value, Value>) -> Value {
    let refused = outcome.is_err();
    let (Ok(answer) | Err(answer)) = outcome;
    object(vec![
        (
            "content",
            Value::Array(vec![object(vec![
                ("type", Value::str("text")),
                ("text", Value::String(write(&answer))),
            ])]),
        ),
        ("structuredContent", answer),
        ("isError", Value::Bool(refused)),
    ])
}

fn error(id: Value, code: i64, message: &str) -> Value {
    object(vec![
        ("jsonrpc", Value::str("2.0")),
        ("id", id),
        (
            "error",
            object(vec![("code", Value::int(code)), ("message", Value::str(message))]),
        ),
    ])
}

pub fn object(members: Vec<(&str, Value)>) -> Value {
    Value::Object(members.into_iter().map(|(n, v)| (n.to_string(), v)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// The replies to `lines`, and how often the one tool ran. It refuses any arguments without a `case`.
    fn talk(lines: &str) -> (Vec<Value>, usize) {
        let runs = Cell::new(0);
        let tools = [Tool {
            name: "echo_case",
            description: "Gives the case back.",
            input_schema: parse(br#"{"type":"object"}"#).unwrap(),
            sends: true,
            run: Box::new(|arguments| {
                runs.set(runs.get() + 1);
                match arguments.get("case") {
                    Some(case) => Ok(object(vec![("case", case.clone())])),
                    None => Err(object(vec![("error", Value::str("case_required"))])),
                }
            }),
        }];
        let mut out = Vec::new();
        serve(&tools, lines.as_bytes(), &mut out).unwrap();
        let replies = out
            .split(|b| *b == b'\n')
            .filter(|l| !l.is_empty())
            .map(|l| parse(l).unwrap())
            .collect();
        (replies, runs.get())
    }

    fn code(reply: &Value) -> Option<f64> {
        reply.at(&["error", "code"]).and_then(Value::as_f64)
    }

    #[test]
    fn a_call_returns_the_answer_as_structure_and_as_the_same_json_text() {
        let (replies, runs) = talk(
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"echo_case","arguments":{"case":"line\nbreak"}}}"#,
        );
        assert_eq!((replies.len(), runs), (1, 1));
        let result = replies[0].get("result").unwrap();
        assert_eq!(replies[0].get("id"), Some(&Value::int(7)));
        assert_eq!(result.get("isError"), Some(&Value::Bool(false)));
        let answer = result.get("structuredContent").unwrap();
        assert_eq!(answer.get("case"), Some(&Value::str("line\nbreak")));
        let text = result.get("content").unwrap().as_array().unwrap()[0]
            .get("text")
            .unwrap();
        assert_eq!(&parse(text.as_str().unwrap().as_bytes()).unwrap(), answer);
    }

    #[test]
    fn a_refusal_is_a_readable_result_marked_as_an_error() {
        let (replies, _) =
            talk(r#"{"jsonrpc":"2.0","id":"a","method":"tools/call","params":{"name":"echo_case","arguments":{}}}"#);
        let result = replies[0].get("result").unwrap();
        assert_eq!(result.get("isError"), Some(&Value::Bool(true)));
        assert_eq!(
            result.at(&["structuredContent", "error"]),
            Some(&Value::str("case_required"))
        );
    }

    #[test]
    fn a_tool_never_runs_from_a_notification_an_unknown_name_or_a_bad_id() {
        let (replies, runs) = talk(concat!(
            r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"echo_case","arguments":{"case":1}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"echo","arguments":{"case":1}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":null,"method":"tools/call","params":{"name":"echo_case","arguments":{"case":1}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":1.5,"method":"tools/call","params":{"name":"echo_case","arguments":{"case":1}}}"#,
        ));
        assert_eq!(runs, 0);
        let codes: Vec<_> = replies.iter().map(code).collect();
        assert_eq!(codes, [Some(-32602.0), Some(-32600.0), Some(-32600.0)]);
    }

    #[test]
    fn a_line_that_is_not_json_does_not_end_the_session_and_is_not_repeated() {
        let (replies, _) = talk("private-marker {\n\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n");
        assert_eq!(code(&replies[0]), Some(-32700.0));
        assert!(!write(&replies[0]).contains("private-marker"));
        let tools = replies[1].at(&["result", "tools"]).unwrap().as_array().unwrap();
        assert_eq!(tools[0].get("name"), Some(&Value::str("echo_case")));
        assert!(tools[0].has("inputSchema"));
        assert_eq!(tools[0].at(&["annotations", "readOnlyHint"]), Some(&Value::Bool(false)));
    }
}
